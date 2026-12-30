//! A person's personal apps shared within their company through agency's server (docs/person-nodes.md, 「Shared
//! apps」), against a stand-in of `bmo-pocket catalogue`, a PC's real runner and the account service's chain links:
//! the grounds the tests of each kind of item stand on.

mod apps;
mod builtins;
mod mcp_servers;
mod plugins;
mod registry;
pub(crate) mod repositories;
mod skills;
mod texts;
pub(crate) mod voices;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agency_server::catalogue;
use agency_server::catalogue::{Asks, Fault, Reader};
use agency_server::catalogue_github;
use agency_server::catalogue_registry::{self, Registry};
use agency_server::personal_apps;
use agency_server::places::Ground;
use agency_server::relations::{Kind, Relation, Subject, Tuple};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use bmo_agency_client::{
  CatalogueApp, CatalogueListingEdit, CataloguePartRef, CatalogueRegistryPick, CatalogueShare,
};
use serde_json::{Value, json};

use crate::support::common::executable;
use crate::support::grounds::{ground_with, seeded_with};
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

// A stand-in of `bmo-pocket`: the owner verbs as the personal apps' tests keep them, `--app` kept on the pointer, and
// the catalogue verbs agency speaks, each record and bundle kept as the tool host's catalogue keeps them.
const POCKET: &str = r#"#!/usr/bin/env python3
import base64, fcntl, hashlib, json, os, shutil, sys, time, tomllib, urllib.parse
args = sys.argv[1:]
root = args[args.index("--data-root") + 1]
# A record is written whole under a name of its own and moved into place, so a reader running beside it never
# reads a file half written.
def write_json(path, value):
    with open(path + ".writing-%d" % os.getpid(), "w") as out:
        json.dump(value, out)
    os.replace(path + ".writing-%d" % os.getpid(), path)
def opt(name, default=None):
    return args[args.index(name) + 1] if name in args else default
def kinds(files):
    roots = [root for root in ("tool.toml", "SKILL.md", "mcp.toml", "persona.md", "prompt.md", "voice.toml") if root in files]
    if not roots and "memory.toml" in files:
        roots = ["memory.toml"]
    return roots
def document(files, root):
    front = dict(line.split(":", 1) for line in files[root].split("---")[1].strip().splitlines())
    said = front["name"].strip()
    kind = "skill" if root == "SKILL.md" else ("persona" if root == "persona.md" else "system-prompt")
    title = front.get("title", "").strip() or said
    description = front.get("summary", "").strip() or front["description"].strip()
    return kind, said, title, description
def read_of(files):
    roots = kinds(files)
    root = roots[0]
    extension = tomllib.loads(files["bmo-extension.toml"]) if "bmo-extension.toml" in files else None
    permissions = {}
    if root == "tool.toml":
        manifest = tomllib.loads(files["tool.toml"])
        kind, name, title, description = "app", manifest["tool"]["name"], manifest["tool"]["name"], manifest["entry"][0]["description"]
        permissions = manifest.get("permissions", {})
    elif root == "mcp.toml":
        server = tomllib.loads(files["mcp.toml"])["server"]
        kind, name, title, description = "mcp", server["name"], server["title"], server["description"]
        permissions = {key: list(value) for key, value in server.get("permissions", {}).items()}
        if server["transport"] == "remote":
            permissions.setdefault("network", []).append(urllib.parse.urlparse(server["url"]).netloc)
            if server.get("secret"):
                permissions.setdefault("secrets", []).append(server["secret"])
    elif root == "voice.toml":
        voice = tomllib.loads(files["voice.toml"])["voice"]
        kind, name, title, description = "voice", voice["name"], voice["title"], voice["description"]
    elif root == "memory.toml":
        said = (extension or {}).get("name", "")
        kind, name, title, description = "memory-pack", said, (extension or {}).get("display_name") or said, (extension or {}).get("description") or ""
    else:
        kind, name, title, description = document(files, root)
    return kind, name, title, description, permissions, extension
# A manifest bundle files each item in a folder; each is read as the root of its own.
FOLDERS = ("apps", "skills", "mcp", "personas", "prompts", "voices")
def folders_of(files):
    return sorted({"/".join(path.split("/")[:2]) for path in files if path.split("/")[0] in FOLDERS and path.count("/") >= 2})
def part_of(files, path, language):
    kind, name, title, description, permissions, _ = read_of(files)
    front = files["SKILL.md"].split("---")[1] if "SKILL.md" in files else ""
    hooks = [line.split(":", 1)[1].strip() for line in front.splitlines() if line.startswith("hooks:")]
    shown = {}
    if kind == "voice":
        held = tomllib.loads(files["voice.toml"])
        shown = {"voice": dict({key: held["voice"][key] for key in ("speaks", "source", "license")},
                               files=[{"name": one["name"], "bytes": one["bytes"]} for one in held["file"]],
                               repository=held.get("origin", {}).get("repository"))}
    return {**shown, "kind": kind, "name": name, "path": path, "titles": {language: title}, "descriptions": {language: description},
            "permissions": {"network": permissions.get("network", []), "secrets": permissions.get("secrets", [])},
            "tools": [], "hooks": hooks}
def plugin_of(files, language):
    folders = folders_of(files)
    if not folders:
        kind, name, title, description, permissions, extension = read_of(files)
        return kind, name, title, description, permissions, extension, [part_of(files, "", language)]
    # A repository written for another tool carries no manifest and is named by --name.
    extension = tomllib.loads(files["bmo-extension.toml"]) if "bmo-extension.toml" in files else None
    parts = [part_of({path[len(one) + 1:]: text for path, text in files.items() if path.startswith(one + "/")}, one, language) for one in folders]
    permissions = {key: sorted({value for part in parts for value in part["permissions"][key]}) for key in ("network", "secrets")}
    name = extension["name"] if extension else opt("--name")
    title, description = (((extension or {}).get(key) or name) for key in ("display_name", "description"))
    title, description = (one.get(language, name) if isinstance(one, dict) else one for one in (title, description))
    return (parts[0]["kind"] if len(parts) == 1 else "plugin"), name, title, description, permissions, extension, parts
def left_out(files):
    events = json.loads(files.get("hooks/hooks.json", "{}")).get("hooks", {})
    return [{"kind": "hook", "name": event, "path": "hooks/hooks.json"} for event in events]
# The listing a manifest's pictures give and where each one's bytes stand, a PNG named by its path among the
# bundle's pictures and an SVG among its files; a PNG icon past 512 KiB is refused as the tool host refuses it.
def pictured(bundle, extension):
    listing, held = {}, {}
    def picture(path):
        raster = path.endswith(".png")
        data = base64.b64decode(bundle["pictures"][path]) if raster else bundle["files"][path].encode()
        sha = hashlib.sha256(data).hexdigest()
        held[sha] = path
        return data, {"sha256": sha, "type": "image/png" if raster else "image/svg+xml"}
    if (extension or {}).get("icon", "").endswith(".png"):
        data, icon = picture(extension["icon"])
        if len(data) > 512 * 1024:
            sys.stderr.write("bmo-pocket: picture-too-large: the icon holds more than 524288 bytes\n"); sys.exit(1)
        listing["icon"] = {"picture": icon}
    if (extension or {}).get("pictures"):
        listing["pictures"] = [picture(path)[1] for path in extension["pictures"]]
    return listing, held
def apply_listing(record, edit):
    language = edit.get("language") or record.get("language") or "en"
    for key, held in (("title", "titles"), ("description", "descriptions")):
        if key in edit:
            record[held][language] = edit[key]
    listing = record.setdefault("listing", {})
    if edit.get("details"):
        listing.setdefault("details", {})[language] = edit["details"]
    for key in ("category", "icon", "links", "developer"):
        if key in edit:
            listing[key] = edit[key]
    # The tool host names a kept picture's type, which an edit keeping it by hash does not say.
    if (listing.get("icon") or {}).get("picture"):
        listing["icon"]["picture"].setdefault("type", "image/png")
def source_hash(files):
    digest = hashlib.sha256()
    for path in sorted(files, key=lambda one: one.encode()):
        data = files[path].encode()
        digest.update(path.encode() + b"\0" + str(len(data)).encode() + b"\0" + data)
    return digest.hexdigest()
if args[2] == "catalogue":
    verb = args[3]
    if verb == "promotions":
        print("[]"); sys.exit(0)
    # A read of a bundle names no company: it keeps nothing, so it needs no shelf to keep it in.
    if verb == "preview":
        # A read of a bundle names no company and keeps nothing.
        bundle = json.load(open(opt("--bundle")))
        files = bundle["files"]
        kind, name, title, description, permissions, extension, parts = plugin_of(files, "en")
        kept = {"name": name, "publisher": None, "version": None, "iconSvg": None, "iconName": None,
                "categories": [], "repository": None, "engines": {}, "dependencies": [], "contributes": {}}
        if extension is not None:
            kept.update({"name": extension.get("name", name), "publisher": extension.get("publisher"),
                         "version": extension.get("version"), "iconSvg": extension.get("icon"),
                         "iconName": extension.get("icon_name"), "categories": extension.get("categories", []),
                         "repository": extension.get("repository"), "engines": extension.get("engines", {}),
                         "dependencies": extension.get("dependencies", []),
                         "contributes": extension.get("contributes", {})})
        memories = []
        if "memory.toml" in files:
            memories = [{"key": one["key"], "type": one["type"], "text": one["text"], "situations": one["situations"], "importance": one.get("importance")} for one in tomllib.loads(files["memory.toml"])["memory"]]
        listing, picture_files = pictured(bundle, extension)
        if "icon" in listing:
            kept["iconSvg"] = None
        print(json.dumps({"kind": kind, "name": name, "title": {"en": title}, "description": {"en": description},
                          "language": "en",
                          "permissions": {"network": permissions.get("network", []), "secrets": permissions.get("secrets", [])},
                          "memories": memories, "extension": kept, "parts": parts, "leftOut": left_out(files), "listing": listing or None, "pictureFiles": picture_files}))
        sys.exit(0)
    company = opt("--company")
    kept = os.path.join(root, "tool-host", "catalogue", company) if company else None
    os.makedirs(os.path.join(kept, "apps"), exist_ok=True)
    # One verb at a time: a review written in the background would put back the record as it read it, over a
    # version shared meanwhile.
    held = open(os.path.join(kept, ".lock"), "w")
    fcntl.flock(held, fcntl.LOCK_EX)
    def load(id_):
        file = os.path.join(kept, "apps", id_ + ".json")
        if not os.path.exists(file):
            sys.stderr.write("bmo-pocket: the catalogue of %s holds no app %s\n" % (company, id_)); sys.exit(1)
        return json.load(open(file))
    def save(record):
        write_json(os.path.join(kept, "apps", record["id"] + ".json"), record)
        print(json.dumps(record))
    positional = [word for at, word in enumerate(args[4:]) if not word.startswith("--") and not args[4 + at - 1].startswith("--")]
    if verb == "list":
        apps = [json.load(open(os.path.join(kept, "apps", file))) for file in sorted(os.listdir(os.path.join(kept, "apps"))) if file.endswith(".json")]
        seen = os.path.join(kept, "seen", (opt("--reader") or "") + ".json")
        print(json.dumps({"apps": apps, "seenAt": json.load(open(seen))["at"] if os.path.exists(seen) else None}))
    elif verb == "show":
        print(json.dumps(load(positional[0])))
    elif verb == "share":
        bundle = json.load(open(opt("--bundle")))
        files = bundle["files"]
        if not folders_of(files) and len(kinds(files)) != 1:
            sys.stderr.write("bmo-pocket: the bundle names no kind, or several\n"); sys.exit(1)
        language = opt("--language") or "en"
        kind, name, title, description, permissions, extension, parts = plugin_of(files, language)
        maker = opt("--maker")
        id_ = maker + "-" + name
        file = os.path.join(kept, "apps", id_ + ".json")
        record = json.load(open(file)) if os.path.exists(file) else {"id": id_, "kind": kind, "key": "shared-%s-%s-%s" % (company, maker, name.replace("_", "-")), "name": name, "maker": maker, "owner": maker, "unit": opt("--unit"), "targets": [], "versions": [], "withdrawn": None, "installs": {}, "promotion": None, "sharedAt": 1, "updatedAt": 1, "titles": {}, "descriptions": {}, "machine": []}
        record.update({"kind": kind, "title": title, "description": description, "language": language})
        record["titles"][language] = title
        record["descriptions"][language] = description
        version = opt("--version")
        os.makedirs(os.path.join(kept, "sources", id_), exist_ok=True)
        write_json(os.path.join(kept, "sources", id_, version + ".json"), bundle)
        record["targets"] = json.loads(opt("--targets"))
        record["withdrawn"] = None
        record["versions"].append({"version": version, "sourceHash": source_hash(bundle["files"]), "permissions": {"network": permissions.get("network", []), "secrets": permissions.get("secrets", [])}, "sharedAt": int(time.time() * 1000), "review": {"state": "pending"}, "approval": {"required": "--review-required" in args, "by": None}, "parts": parts, "leftOut": left_out(files)})
        listing = pictured(bundle, extension)[0]
        if listing:
            record["listing"] = listing
        if opt("--listing"):
            apply_listing(record, json.load(open(opt("--listing"))))
        if "memory.toml" in files:
            record["versions"][-1]["memories"] = [{"key": one["key"], "type": one["type"], "text": one["text"], "situations": one["situations"], "importance": one.get("importance")} for one in tomllib.loads(files["memory.toml"])["memory"]]
        if extension is not None:
            record["versions"][-1]["extension"] = {
                "name": extension.get("name", name),
                "publisher": extension.get("publisher"),
                "version": extension.get("version"),
                "iconSvg": None if "icon" in listing else extension.get("icon"),
                "iconName": extension.get("icon_name"),
                "categories": extension.get("categories", []),
                "repository": extension.get("repository"),
                "engines": extension.get("engines", {}),
                "dependencies": extension.get("dependencies", []),
                "contributes": extension.get("contributes", {}),
            }
        save(record)
    elif verb == "listing":
        record = load(positional[0])
        apply_listing(record, json.load(open(opt("--listing"))))
        save(record)
    elif verb == "pass":
        for file in os.listdir(os.path.join(kept, "apps")):
            record = json.load(open(os.path.join(kept, "apps", file)))
            if record["owner"] == opt("--from"):
                record["owner"] = opt("--to")
                write_json(os.path.join(kept, "apps", file), record)
        print("[]")
    elif verb == "source":
        record = load(positional[0])
        version = opt("--version") or record["versions"][-1]["version"]
        shared = [one for one in record["versions"] if one["version"] == version][0]
        files = json.load(open(os.path.join(kept, "sources", record["id"], version + ".json")))["files"]
        print(json.dumps({"version": version, "sourceHash": shared["sourceHash"], "files": files}))
    elif verb == "picture":
        record = load(positional[0])
        sha = opt("--sha256")
        listing = record.get("listing", {})
        named = [one for one in [(listing.get("icon") or {}).get("picture")] + listing.get("pictures", []) if one and one["sha256"] == sha]
        if not named:
            sys.stderr.write("bmo-pocket: picture-missing: the listing of %s holds no picture %s\n" % (record["id"], sha)); sys.exit(1)
        folder = os.path.join(kept, "sources", record["id"])
        for file in os.listdir(folder):
            bundle = json.load(open(os.path.join(folder, file)))
            for data in [base64.b64decode(one) for one in bundle.get("pictures", {}).values()] + [one.encode() for one in bundle["files"].values()]:
                if hashlib.sha256(data).hexdigest() == sha:
                    print(json.dumps({"type": named[0]["type"], "data": base64.b64encode(data).decode()})); sys.exit(0)
        sys.exit(1)
    elif verb == "install":
        if os.path.exists(os.path.join(root, "refuse-install")):
            sys.stderr.write("bmo-pocket: the install is refused here\n"); sys.exit(1)
        record = load(positional[0])
        record["installs"][opt("--account")] = {"version": opt("--version"), "how": opt("--how"), "at": 1}
        save(record)
    elif verb == "uninstall":
        record = load(positional[0])
        record["installs"].pop(opt("--account"), None)
        save(record)
    elif verb == "withdraw":
        record = load(positional[0]); record["withdrawn"] = 5; save(record)
    elif verb == "review":
        record = load(positional[0])
        for one in record["versions"]:
            if one["version"] == opt("--version"):
                one["review"] = {"state": opt("--state"), "report": open(opt("--report")).read(), "at": 1}
        save(record)
    elif verb == "text":
        record = load(positional[0])
        locale = opt("--locale")
        if "--clear" in args:
            record["titles"].pop(locale, None); record["descriptions"].pop(locale, None)
        else:
            record["titles"][locale] = opt("--title"); record["descriptions"][locale] = opt("--description")
            if opt("--details"):
                record.setdefault("listing", {}).setdefault("details", {})[locale] = opt("--details")
        record["machine"] = [one for one in record["machine"] if one != locale] + ([locale] if "--machine" in args else [])
        save(record)
    elif verb == "seen":
        os.makedirs(os.path.join(kept, "seen"), exist_ok=True)
        write_json(os.path.join(kept, "seen", opt("--account") + ".json"), {"at": 7})
        print(json.dumps({"at": 7}))
    else:
        sys.stderr.write("bmo-pocket: no verb %s here\n" % verb); sys.exit(2)
    sys.exit(0)
if args[2] == "extension":
    if args[3] == "list":
        kept = os.path.join(root, "tool-host", "built-in")
        ones = []
        if os.path.isdir(kept):
            for file in sorted(os.listdir(kept)):
                if file.endswith(".json"):
                    ones.append(json.load(open(os.path.join(kept, file))))
        print(json.dumps(ones))
    else:
        sys.stderr.write("bmo-pocket: no extension verb %s here\n" % args[3]); sys.exit(2)
    sys.exit(0)
verb = args[2]
owner = opt("--owner")
owned = os.path.join(root, "tool-host", "owners", owner)
pointers = os.path.join(owned, "registry")
if verb == "put":
    version = opt("--version")
    folder = args[-1]
    manifest = tomllib.loads(open(os.path.join(folder, "tool.toml")).read())
    name = manifest["tool"]["name"]
    placed = os.path.join(owned, "tools", name, version)
    if not os.path.isdir(placed):
        shutil.copytree(folder, placed)
    os.makedirs(pointers, exist_ok=True)
    pointer = {"name": name, "version": version, "dir": placed, "origin": "machine:" + owner, "owner": owner, "putAt": 5}
    if opt("--app"):
        pointer["app"] = opt("--app")
    write_json(os.path.join(pointers, name + ".json"), pointer)
    print("put %s's %s %s" % (owner, name, version))
elif verb == "list":
    rows = []
    for file in sorted(os.listdir(pointers)) if os.path.isdir(pointers) else []:
        if not file.endswith(".json"):
            continue
        pointer = json.load(open(os.path.join(pointers, file)))
        manifest = tomllib.loads(open(os.path.join(pointer["dir"], "tool.toml")).read())
        entries = [{"name": "my/" + entry["name"], "description": entry["description"]} for entry in manifest.get("entry", [])]
        rows.append(dict(pointer, entries=entries, permissions={"network": [], "secrets": []}))
    print(json.dumps(rows))
elif verb == "take":
    name = args[-1]
    pointer = os.path.join(pointers, name + ".json")
    if not os.path.exists(pointer):
        sys.stderr.write("bmo-pocket: %s holds no personal tool %s\n" % (owner, name)); sys.exit(1)
    os.remove(pointer)
    print("took %s's %s" % (owner, name))
"#;

const ADMINISTRATOR: &str = "1";
const MAKER: i64 = 17;
pub(crate) const TEAMMATE: i64 = 21;
pub(crate) const NEIGHBOUR: i64 = 31;
const HEAD: i64 = 9;

// The account service standing in: people's paths, the head of unit 40, and the chain's links as they are written.
#[derive(Clone, Default)]
struct Chain {
  links: Arc<Mutex<BTreeMap<(String, String), Value>>>,
  locks: Arc<Mutex<BTreeMap<(String, String), String>>>,
  rules: Arc<Mutex<BTreeMap<String, Value>>>,
  // The status every write of a platform rule is answered with, where a test sets one.
  rules_answer: Arc<Mutex<Option<StatusCode>>>,
}

fn units_of(person: i64) -> Vec<i64> {
  match person {
    MAKER | TEAMMATE | HEAD => vec![3, 40],
    NEIGHBOUR => vec![3, 41],
    _ => vec![5, 50],
  }
}

fn path_of(units: &[i64], person: Option<i64>) -> Vec<String> {
  std::iter::once("platform".to_owned())
    .chain(units.iter().map(|unit| format!("unit:{unit}")))
    .chain(person.map(|person| format!("person:{person}")))
    .collect()
}

impl Chain {
  fn said(&self, key: &str, link: &str) -> Option<Value> {
    self.links.lock().unwrap().get(&(key.to_owned(), link.to_owned())).cloned()
  }

  fn locked_above(&self, key: &str, path: &[String]) -> bool {
    let locks = self.locks.lock().unwrap();

    path
      .iter()
      .any(|link| locks.get(&(key.to_owned(), link.clone())).is_some_and(|one| one == "lock"))
  }

  // A kind resolved down a path: an offered flag narrows, every other kind takes its nearest word.
  fn resolve(&self, key: &str, path: &[String]) -> Value {
    if key == "personal-apps.share-scope" {
      return json!({ "value": ["team", "heads"], "path": path });
    }

    if key.ends_with(".offered") {
      let company = path.get(1).cloned().unwrap_or_default();
      let offered = self.rules.lock().unwrap().get(key).and_then(Value::as_array).is_some_and(|rules| {
        rules.iter().any(|rule| rule["who"] == json!(company) && rule["value"] == true)
      });
      let off = path.iter().skip(1).any(|link| self.said(key, link) == Some(json!(false)));

      return json!({ "value": offered && !off, "path": path });
    }

    let nearest = path.iter().rev().find_map(|link| {
      self.said(key, link).filter(|value| !value.is_null()).map(|value| (link.clone(), value))
    });

    match nearest {
      Some((from, value)) => json!({ "value": value, "from": from, "path": path }),
      None => json!({ "value": null, "path": path }),
    }
  }

  // Whether the caller writes the link: the administrator the platform, the head of unit 40 its link, and a
  // person their own.
  fn writes(&self, caller: i64, link: &str) -> bool {
    link == format!("person:{caller}")
      || (caller == HEAD && link == "unit:40")
      || (caller.to_string() == ADMINISTRATOR && link == "platform")
  }

  // The one platform rule taken from a person who does not write the platform, offering an app they share to
  // their own company, unless it was recalled there.
  fn offer(&self, caller: i64, key: &str, rules: &Value) -> (StatusCode, &'static str) {
    let company = units_of(caller)[0];
    let name = key
      .strip_prefix(&format!("app.shared-{company}-{caller}-"))
      .and_then(|rest| rest.strip_suffix(".offered"));
    let offer = json!({ "who": format!("unit:{company}"), "value": true });

    if !name.is_some_and(|name| !name.is_empty() && !name.contains('.'))
      || rules.as_array().map(Vec::as_slice) != Some(std::slice::from_ref(&offer))
    {
      return (StatusCode::FORBIDDEN, "forbidden");
    }

    let mut held = self.rules.lock().unwrap();
    let mut standing = held.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let recalled = match standing.iter().find(|rule| rule["who"] == offer["who"]) {
      Some(rule) if rule["value"] == true => return (StatusCode::OK, "written"),
      Some(_) => true,
      None => {
        self.said(key, "platform") == Some(json!(false)) || self.locked_above(key, &path_of(&[], None))
      }
    };

    if recalled {
      return (StatusCode::CONFLICT, "recalled");
    }

    standing.push(offer);
    held.insert(key.to_owned(), Value::Array(standing));
    (StatusCode::OK, "written")
  }
}

fn caller(headers: &HeaderMap) -> i64 {
  headers.get("owner-key").and_then(|key| key.to_str().ok()?.parse().ok()).unwrap_or(0)
}

fn account_service(chain: Chain) -> axum::Router {
  use axum::routing::{get, put};

  axum::Router::new()
    .route(
      "/chain/kinds",
      get(|State(chain): State<Chain>| async move {
        let kinds: Vec<Value> = chain.rules.lock().unwrap().keys().map(|key| json!({ "key": key })).collect();

        axum::Json(json!({ "kinds": kinds }))
      }),
    )
    .route(
      "/chain/kinds/{key}/resolve",
      get(|State(chain): State<Chain>, UrlPath(key): UrlPath<String>, Query(query): Query<BTreeMap<String, String>>| async move {
        let path = match (query.get("person"), query.get("unit")) {
          (Some(person), _) => {
            let person: i64 = person.parse().unwrap();

            path_of(&units_of(person), Some(person))
          }
          (_, Some(unit)) => {
            let unit: i64 = unit.parse().unwrap();

            path_of(&if unit == 41 { vec![3, 41] } else if unit / 10 == 5 { vec![5, unit] } else { vec![3, unit] }, None)
          }
          _ => Vec::new(),
        };

        axum::Json(chain.resolve(&key, &path))
      }),
    )
    .route(
      "/chain/kinds/{key}",
      put(|| async { axum::Json(json!({})) }),
    )
    .route(
      "/chain/kinds/{key}/links/{link}",
      get(|State(chain): State<Chain>, UrlPath((key, link)): UrlPath<(String, String)>, headers: HeaderMap| async move {
        let caller = caller(&headers);

        if !chain.writes(caller, &link) {
          return (StatusCode::FORBIDDEN, axum::Json(json!({ "code": "forbidden" })));
        }

        let above = path_of(&units_of(caller), None);
        let writable = !link.starts_with("person:") || !chain.locked_above(&key, &above);

        (StatusCode::OK, axum::Json(json!({ "link": link, "writable": writable })))
      }),
    )
    .route(
      "/chain/kinds/{key}/links/{link}/value",
      put(|State(chain): State<Chain>, UrlPath((key, link)): UrlPath<(String, String)>, headers: HeaderMap, axum::Json(body): axum::Json<Value>| async move {
        let caller = caller(&headers);

        if !chain.writes(caller, &link) {
          return (StatusCode::FORBIDDEN, axum::Json(json!({ "code": "forbidden" })));
        }

        if link.starts_with("person:") && chain.locked_above(&key, &path_of(&units_of(caller), None)) {
          return (StatusCode::CONFLICT, axum::Json(json!({ "code": "locked" })));
        }

        chain.links.lock().unwrap().insert((key, link), body["value"].clone());
        (StatusCode::OK, axum::Json(json!({})))
      }),
    )
    .route(
      "/chain/kinds/{key}/links/{link}/delegation",
      put(|State(chain): State<Chain>, UrlPath((key, link)): UrlPath<(String, String)>, headers: HeaderMap, axum::Json(body): axum::Json<Value>| async move {
        if !chain.writes(caller(&headers), &link) {
          return (StatusCode::FORBIDDEN, axum::Json(json!({ "code": "forbidden" })));
        }

        chain.locks.lock().unwrap().insert((key, link), body["delegation"].as_str().unwrap_or_default().to_owned());
        (StatusCode::OK, axum::Json(json!({})))
      }),
    )
    .route(
      "/chain/kinds/{key}/links/platform/rules",
      put(|State(chain): State<Chain>, UrlPath(key): UrlPath<String>, headers: HeaderMap, axum::Json(body): axum::Json<Value>| async move {
        if let Some(status) = *chain.rules_answer.lock().unwrap() {
          return (status, axum::Json(json!({})));
        }

        let caller = caller(&headers);
        let (status, code) = if caller.to_string() == ADMINISTRATOR {
          chain.rules.lock().unwrap().insert(key, body["rules"].clone());
          (StatusCode::OK, "written")
        } else {
          chain.offer(caller, &key, &body["rules"])
        };

        (status, axum::Json(json!({ "code": code })))
      }),
    )
    .route(
      "/units/{unit}",
      get(|UrlPath(unit): UrlPath<i64>| async move { axum::Json(json!({ "id": unit, "heads": [HEAD], "left": [], "path": [] })) }),
    )
    .route(
      "/units/{unit}/subtree",
      get(|| async {
        axum::Json(json!({ "units": [{ "id": 40, "heads": [{ "user": HEAD }], "members": [{ "user": MAKER }, { "user": TEAMMATE }] }] }))
      }),
    )
    .with_state(chain)
}

pub(crate) struct Stood {
  pub(crate) _scratch: Scratch,
  home: tempfile::TempDir,
  pub(crate) ground: Arc<Ground>,
  chain: Chain,
  relations: Stub,
}

impl Stood {
  // A person's PC: its own data root, holding 'my apps' and its runner's root, its runner answering on the link's
  // runner socket by the real runner of this build.
  async fn pc(&self, person: i64) -> PathBuf {
    let node = format!("u{person}pc");
    let data = self.home.path().join(format!("pc-{person}"));
    let root = data.join(node_link::runner::PERSONAL_TOOLS);
    let socket = self.ground.roots.runner_socket(&node);
    let spec_path = self.ground.roots.spec_path(&node);

    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(spec_path.parent().unwrap()).unwrap();
    sea_orm::ConnectionTrait::execute_unprepared(
      &self.ground.db,
      &format!(
        r#"INSERT INTO "person_nodes" ("owner_account", "node", "co_owned", "set_at") VALUES ('{person}', '{node}', false, 1)"#
      ),
    )
    .await
    .unwrap();
    std::fs::write(
      &spec_path,
      json!({
        "node": node, "ssh": [], "root": "/pc", "binary": "/pc/deploy/bin/node-link",
        "herdr": { "local": "/h.sock", "remote": "/rh.sock" }, "bridge": "/b.sock", "deploy": "/d",
        "control": "/c.sock", "proc": "/proc-here", "state": "/state.json",
        "runner": socket, "runner_owner": person.to_string(),
      })
      .to_string(),
    )
    .unwrap();
    serve_runner(&socket, &root, &person.to_string());
    data
  }
}

// The real runner of this build, started for each connection on the socket, the connection its passage.
fn serve_runner(socket: &Path, root: &Path, owner: &str) {
  let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
  let (root, owner) = (root.to_path_buf(), owner.to_owned());

  std::thread::spawn(move || {
    for stream in listener.incoming().flatten() {
      let input = stream.try_clone().unwrap();
      let mut child = std::process::Command::new(crate::support::binary::path("node-link"))
        .args(["runner", "--root"])
        .arg(&root)
        .args(["--owner", &owner])
        .stdin(std::process::Stdio::from(std::os::fd::OwnedFd::from(input)))
        .stdout(std::process::Stdio::from(std::os::fd::OwnedFd::from(stream)))
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();

      std::thread::spawn(move || {
        let _ = child.wait();
      });
    }
  });
}

async fn stood() -> Stood {
  stood_with(BTreeMap::new()).await
}

// The same, with settings beyond the tool host and the account service — a mirror of GitHub the store clones from,
// which lets a test read a repository it made itself and no network.
pub(crate) async fn stood_with(more: BTreeMap<String, String>) -> Stood {
  let chain = Chain::default();
  let scratch = Scratch::new().await;
  // The relations answer the platform administrator beside the chain's routes, behind the chain's token.
  let relations = Stub::serving(scratch.db(), "chain-token", account_service(chain.clone())).await;
  let home = tempfile::tempdir().unwrap();
  let pocket = home.path().join("fake-pocket");

  executable(&pocket, POCKET);

  let mut variables =
    BTreeMap::from([(personal_apps::POCKET_VARIABLE.to_owned(), pocket.to_string_lossy().into_owned())]);

  variables.extend(relations.variables());
  // A closed address, so no read of a repository reaches the default public list.
  variables.insert("BMO_CATALOGUE_INDEX_BASE".to_owned(), "http://127.0.0.1:9".to_owned());
  variables.extend(more);
  let ground = seeded_with(scratch.db(), home.path(), &variables).await;

  relations.admin(ADMINISTRATOR.parse().unwrap());

  Stood {
    _scratch: scratch,
    home,
    ground: Arc::new(ground),
    chain,
    relations,
  }
}

// A share of one item by its name, as the console's first form asks it.
async fn share(
  ground: &Arc<Ground>,
  reader: &Reader,
  name: &str,
  targets: &[Value],
  (kind, language): (Option<&str>, Option<&str>),
) -> Result<CatalogueApp, Fault> {
  let asked = CatalogueShare {
    name: name.to_owned(),
    targets: targets.to_vec(),
    kind: kind.map(str::to_owned),
    language: language.map(str::to_owned),
    ..CatalogueShare::default()
  };

  catalogue::share(ground, reader, &asked).await
}

async fn skills_at_home(stood: &Stood, account: i64, names: &[&str]) {
  for name in names {
    agency_server::skills::save(&stood.ground, &account.to_string(), name, &skill_files(name, "Says how."))
      .await
      .unwrap();
  }
}

fn held_parts(app: &CatalogueApp) -> Vec<(&str, &str)> {
  app.parts.iter().map(|part| (part.kind.as_str(), part.name.as_str())).collect()
}

pub(crate) async fn reader(stood: &Stood, person: i64) -> Reader {
  catalogue::reader(&stood.ground, &person.to_string(), None).await.unwrap()
}

fn home_pointer(stood: &Stood, account: i64, name: &str) -> Option<Value> {
  let file = stood.ground.roots.data.join(format!("tool-host/owners/{account}/registry/{name}.json"));

  serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

const TRACKER_MANIFEST: &str = "[tool]\nname = \"tracker\"\nprotocol = 1\nrun = [\"/.bmo/node-link\", \"mcp\"]\n\n[[entry]]\nnamespace = \"my\"\nname = \"list_issues\"\ndescription = \"Lists the issues.\"\ninput = \"schemas/list_issues.json\"\ncapabilities = [\"my.own\"]\n\n[permissions]\nnetwork = [\"mcp.example.com\"]\nsecrets = [\"tracker_token\"]\n";

fn skill_files(name: &str, said: &str) -> BTreeMap<String, String> {
  BTreeMap::from([
    (
      "SKILL.md".to_owned(),
      format!("---\nname: {name}\ndescription: {said}\ntitle: Tidy notes\n---\nTidy the notes as asked.\n"),
    ),
    ("references/style.md".to_owned(), "Short lines.".to_owned()),
  ])
}

// The pieces stood for an account, as the store's own table keeps them.
async fn pieces(ground: &Ground, account: &str) -> Vec<(String, String, String)> {
  use sea_orm::{ConnectionTrait, Statement};

  ground
    .db
    .query_all(Statement::from_string(
      ground.db.get_database_backend(),
      format!(r#"SELECT "item", "kind", "text" FROM "catalogue_pieces" WHERE "account" = '{account}' ORDER BY "item", "kind""#),
    ))
    .await
    .unwrap()
    .iter()
    .map(|row| {
      (
        row.try_get::<String>("", "item").unwrap(),
        row.try_get::<String>("", "kind").unwrap(),
        row.try_get::<String>("", "text").unwrap(),
      )
    })
    .collect()
}

fn skill_item(name: &str) -> Vec<(String, String)> {
  vec![(
    format!("skills/{name}/SKILL.md"),
    format!("---\nname: {name}\ndescription: Says how.\n---\nDo it.\n"),
  )]
}

fn skill_of(stood: &Stood, name: &str) -> Option<agency_server::skills::Held> {
  agency_server::skills::one(&stood.ground.roots.data, &TEAMMATE.to_string(), name)
}
