//! A person's personal apps shared within their company through agency's server (docs/person-nodes.md, 「Shared
//! apps」): a maker's app shared with their team and heads, its source read off their PC's real runner and kept in a
//! stand-in of `bmo-pocket catalogue`; a target outside the maker's ceiling and one of another company refused; a
//! colleague of the same unit seeing and installing it, their PC receiving the source, building it and putting it
//! home standing for the shared app, their own switch turned on; a colleague of another unit and a person of another
//! company never meeting it; a new version reaching the copy as the copies are kept; a head's recall taking the copy
//! away; and a copy dropped and adopted. The account service stands in with the chain's links as they are written.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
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

use crate::support::grounds::{ground_with, seeded_with};
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

// A stand-in of `bmo-pocket`: the owner verbs as the personal apps' tests keep them, `--app` kept on the pointer, and
// the catalogue verbs agency speaks, each record and bundle kept as the tool host's catalogue keeps them.
const POCKET: &str = r#"#!/usr/bin/env python3
import hashlib, json, os, shutil, sys, time, tomllib, urllib.parse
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
    roots = [root for root in ("tool.toml", "SKILL.md", "mcp.toml", "persona.md", "prompt.md") if root in files]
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
    elif root == "memory.toml":
        said = (extension or {}).get("name", "")
        kind, name, title, description = "memory-pack", said, (extension or {}).get("display_name") or said, (extension or {}).get("description") or ""
    else:
        kind, name, title, description = document(files, root)
    return kind, name, title, description, permissions, extension
# A manifest bundle files each item in a folder; each is read as the root of its own.
FOLDERS = ("apps", "skills", "mcp", "personas", "prompts")
def folders_of(files):
    return sorted({"/".join(path.split("/")[:2]) for path in files if path.split("/")[0] in FOLDERS and path.count("/") >= 2})
def part_of(files, path, language):
    kind, name, title, description, permissions, _ = read_of(files)
    front = files["SKILL.md"].split("---")[1] if "SKILL.md" in files else ""
    hooks = [line.split(":", 1)[1].strip() for line in front.splitlines() if line.startswith("hooks:")]
    return {"kind": kind, "name": name, "path": path, "titles": {language: title}, "descriptions": {language: description},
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
        files = json.load(open(opt("--bundle")))["files"]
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
            memories = [{"key": one["key"], "type": one["type"], "text": one["text"], "recallCondition": one["recall_condition"], "importance": one.get("importance")} for one in tomllib.loads(files["memory.toml"])["memory"]]
        print(json.dumps({"kind": kind, "name": name, "title": {"en": title}, "description": {"en": description},
                          "language": "en",
                          "permissions": {"network": permissions.get("network", []), "secrets": permissions.get("secrets", [])},
                          "memories": memories, "extension": kept, "parts": parts, "leftOut": left_out(files), "listing": None}))
        sys.exit(0)
    company = opt("--company")
    kept = os.path.join(root, "tool-host", "catalogue", company) if company else None
    os.makedirs(os.path.join(kept, "apps"), exist_ok=True)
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
        if opt("--listing"):
            apply_listing(record, json.load(open(opt("--listing"))))
        if "memory.toml" in files:
            record["versions"][-1]["memories"] = [{"key": one["key"], "type": one["type"], "text": one["text"], "recallCondition": one["recall_condition"], "importance": one.get("importance")} for one in tomllib.loads(files["memory.toml"])["memory"]]
        if extension is not None:
            record["versions"][-1]["extension"] = {
                "name": extension.get("name", name),
                "publisher": extension.get("publisher"),
                "version": extension.get("version"),
                "iconSvg": extension.get("icon"),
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
    elif verb == "install":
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
const TEAMMATE: i64 = 21;
const NEIGHBOUR: i64 = 31;
const STRANGER: i64 = 51;
const HEAD: i64 = 9;

// The account service standing in: people's paths, the head of unit 40, and the chain's links as they are written.
#[derive(Clone, Default)]
struct Chain {
  links: Arc<Mutex<BTreeMap<(String, String), Value>>>,
  locks: Arc<Mutex<BTreeMap<(String, String), String>>>,
  rules: Arc<Mutex<BTreeMap<String, Value>>>,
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

  // Whether the caller writes the link: the head of unit 40 its link, and a person their own.
  fn writes(&self, caller: i64, link: &str) -> bool {
    link == format!("person:{caller}") || (caller == HEAD && link == "unit:40")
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
        // The platform's administrator writes any rule; a person writes the offer of an app they share alone.
        let offer = key.starts_with("app.") && key.ends_with(".offered");

        if caller(&headers).to_string() != ADMINISTRATOR && !(offer && caller(&headers) != 0) {
          return (StatusCode::FORBIDDEN, axum::Json(json!({ "code": "forbidden" })));
        }

        chain.rules.lock().unwrap().insert(key, body["rules"].clone());
        (StatusCode::OK, axum::Json(json!({})))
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

struct Stood {
  _scratch: Scratch,
  home: tempfile::TempDir,
  ground: Arc<Ground>,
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

// The maker's app in their PC's 'my apps', what it does `said`.
fn app(pc: &Path, name: &str, said: &str) {
  let dir = pc.join(node_link::runner::MY_APPS).join(name);

  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(
    dir.join("tool.toml"),
    format!(
      "[tool]\nname = \"{name}\"\nprotocol = 1\nrun = [\"python3\", \"main.py\"]\n\n[[entry]]\nnamespace = \"my\"\nname = \"{name}\"\ndescription = \"{said}\"\ninput = \"input.json\"\ncapabilities = [\"my.own\"]\n"
    ),
  )
  .unwrap();
  std::fs::write(dir.join("input.json"), r#"{ "type": "object" }"#).unwrap();
  std::fs::write(dir.join("main.py"), "print('{}')").unwrap();
}

// The same app with a `bmo-extension.toml` at its root, so the manifest's publisher and dependencies reach the
// version as the bundle is read on the share.
fn app_with(pc: &Path, name: &str, said: &str, extension: &str) {
  app(pc, name, said);

  std::fs::write(pc.join(node_link::runner::MY_APPS).join(name).join("bmo-extension.toml"), extension)
    .unwrap();
}

async fn stood() -> Stood {
  stood_with(BTreeMap::new()).await
}

// The same, with settings beyond the tool host and the account service — a mirror of GitHub the store clones from,
// which lets a test read a repository it made itself and no network.
async fn stood_with(more: BTreeMap<String, String>) -> Stood {
  let chain = Chain::default();
  let scratch = Scratch::new().await;
  // The relations answer the platform administrator beside the chain's routes, behind the chain's token.
  let relations = Stub::serving(scratch.db(), "chain-token", account_service(chain.clone())).await;
  let home = tempfile::tempdir().unwrap();
  let pocket = home.path().join("fake-pocket");

  std::fs::write(&pocket, POCKET).unwrap();
  std::fs::set_permissions(&pocket, std::fs::Permissions::from_mode(0o755)).unwrap();

  let mut variables =
    BTreeMap::from([(personal_apps::POCKET_VARIABLE.to_owned(), pocket.to_string_lossy().into_owned())]);

  variables.extend(relations.variables());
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

// A share of a plugin holding the skills named.
async fn share_skills(
  ground: &Arc<Ground>,
  reader: &Reader,
  name: &str,
  skills: &[&str],
) -> Result<CatalogueApp, Fault> {
  let asked = CatalogueShare {
    name: name.to_owned(),
    parts: skills
      .iter()
      .map(|skill| CataloguePartRef {
        kind: "skill".to_owned(),
        name: (*skill).to_owned(),
      })
      .collect(),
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

async fn reader(stood: &Stood, person: i64) -> Reader {
  catalogue::reader(&stood.ground, &person.to_string(), None).await.unwrap()
}

fn home_pointer(stood: &Stood, account: i64, name: &str) -> Option<Value> {
  let file = stood.ground.roots.data.join(format!("tool-host/owners/{account}/registry/{name}.json"));

  serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

#[test]
fn a_review_is_handed_what_the_manifest_asks_and_every_file_under_its_path() {
  let input = catalogue::review_input(
    "app",
    &Asks {
      network: vec!["rates.example.org".to_owned()],
      secrets: Vec::new(),
    },
    2,
    &json!({ "main.py": "print('{}')", "tool.toml": "[tool]", "memory.toml": "[[memory]]" }),
  );

  assert!(input.contains("the network at: rates.example.org."));
  assert!(input.contains("the secrets: none."));
  assert!(
    input.contains("leaves 2 lessons in the brain of every agent a receiver owns."),
    "{input}"
  );
  assert!(input.contains("=== memory.toml ==="));
  assert!(
    catalogue::review_input("app", &Asks::default(), 0, &json!({})).contains("It carries no memory pack.")
  );

  // A content kind is described to the reviewer as itself, never as a tool run on a receiver's PC.
  for (kind, word) in [
    ("persona", "persona"),
    ("system-prompt", "system prompt"),
    ("memory-pack", "memory pack"),
  ] {
    let said = catalogue::review_input(kind, &Asks::default(), 0, &json!({}));

    assert!(said.to_lowercase().contains(word), "a {kind} is named as one: {said}");
    assert!(
      !said.contains("built and run on each receiver's PC"),
      "a {kind} places nothing on a PC: {said}"
    );
  }
  assert!(input.contains("=== main.py ===\nprint('{}')"));
  assert!(input.find("=== main.py ===") < input.find("=== tool.toml ==="));
  assert!(
    Asks {
      network: vec!["a".to_owned()],
      secrets: Vec::new()
    }
    .grows_over(&Asks::default())
  );
  assert!(!Asks::default().grows_over(&Asks {
    network: vec!["a".to_owned()],
    secrets: Vec::new()
  }));
}

#[tokio::test]
async fn an_app_is_shared_seen_installed_updated_and_recalled_within_the_company_alone() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker_pc = stood.pc(MAKER).await;
  let teammate_pc = stood.pc(TEAMMATE).await;

  app(&maker_pc, "weekly", "Sums up the week.");

  // The maker's app is placed and pointed at on their PC first, as their BMO's put does.
  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();

  let maker = reader(&stood, MAKER).await;

  // A target beyond the maker's ceiling, and one of another company, are refused.
  assert!(matches!(
    share(ground, &maker, "weekly", &[json!({ "company": true })], (None, None)).await,
    Err(Fault::ScopeWithheld(scope)) if scope == "company"
  ));
  assert!(matches!(
    share(ground, &maker, "weekly", &[json!({ "person": STRANGER })], (None, None)).await,
    Err(Fault::OtherCompany(_))
  ));

  let shared = share(ground, &maker, "weekly", &[], (None, None)).await.unwrap();

  // It is offered to the maker's company alone, by the platform's rule naming it.
  assert_eq!(
    stood.chain.rules.lock().unwrap().get("app.shared-3-17-weekly.offered"),
    Some(&json!([{ "who": "unit:3", "value": true }]))
  );
  assert_eq!(shared.id, "17-weekly");
  let first = shared.version.clone();

  assert_eq!(shared.targets, vec![json!({ "team": true }), json!({ "heads": true })]);
  assert!(!shared.may.install, "a maker installs no copy of their own app");

  // A teammate sees it and installs it; a colleague of another unit and a stranger never meet it.
  let teammate = reader(&stood, TEAMMATE).await;
  let listed = catalogue::list(ground, &teammate).await.unwrap();

  assert_eq!(listed.apps.len(), 1);
  assert!(listed.apps[0].may.install);
  assert_eq!(listed.notices[0].kind, "shared");
  assert!(catalogue::list(ground, &reader(&stood, NEIGHBOUR).await).await.unwrap().apps.is_empty());
  assert!(catalogue::list(ground, &reader(&stood, STRANGER).await).await.unwrap().apps.is_empty());
  assert!(matches!(
    catalogue::install(ground, &reader(&stood, NEIGHBOUR).await, "17-weekly").await,
    Err(Fault::NotFound(_))
  ));

  let installed = catalogue::install(ground, &teammate, "17-weekly").await.unwrap();

  assert_eq!(installed.installed.as_ref().unwrap().version, first);
  assert_eq!(installed.installed.as_ref().unwrap().how, "self");
  assert!(
    teammate_pc.join("my-apps/weekly/main.py").exists(),
    "the source reaches the teammate's PC"
  );
  assert_eq!(home_pointer(&stood, TEAMMATE, "weekly").unwrap()["app"], "shared-3-17-weekly");
  assert_eq!(stood.chain.said("app.shared-3-17-weekly.on", "person:21"), Some(json!(true)));
  // The installed copy is not the teammate's to share on.
  assert!(matches!(
    share(ground, &teammate, "weekly", &[], (None, None)).await,
    Err(Fault::Forbidden(_))
  ));

  // A new version asking for nothing more reaches the copy as the copies are kept.
  tokio::time::sleep(std::time::Duration::from_millis(3)).await;
  app(&maker_pc, "weekly", "Sums up the week, shorter.");

  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();

  let second = share(ground, &maker, "weekly", &[], (None, None)).await.unwrap().version;
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();

  let moved = catalogue::entry(ground, &teammate, "17-weekly").await.unwrap();

  assert_eq!(moved.installed.unwrap().version, second);

  // The head of the unit recalls it there: the copy is taken away as the teammate's copies are kept.
  let head = reader(&stood, HEAD).await;
  let headed = catalogue::entry(ground, &head, "17-weekly").await.unwrap();

  assert_eq!(headed.may.recall, vec!["unit:40".to_owned()]);
  assert!(matches!(
    catalogue::recall(ground, &teammate, "17-weekly", Some(40)).await,
    Err(Fault::Forbidden(_))
  ));
  catalogue::recall(ground, &head, "17-weekly", Some(40)).await.unwrap();
  assert_eq!(stood.chain.said("app.shared-3-17-weekly.offered", "unit:40"), Some(json!(false)));
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert!(home_pointer(&stood, TEAMMATE, "weekly").is_none(), "the recalled copy is taken away");
  assert!(catalogue::entry(ground, &maker, "17-weekly").await.unwrap().installs == 0);
}

#[tokio::test]
async fn a_head_turns_an_app_on_for_their_unit_and_a_copy_is_dropped_or_adopted() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker_pc = stood.pc(MAKER).await;
  let teammate_pc = stood.pc(TEAMMATE).await;

  app(&maker_pc, "tally", "Counts the days.");
  personal_apps::put(ground, &MAKER.to_string(), "tally").await.unwrap();

  let maker = reader(&stood, MAKER).await;

  share(ground, &maker, "tally", &[], (None, None)).await.unwrap();

  // The head turns it on for unit 40, locked: the teammate's copy is installed as their copies are kept, and they may
  // neither drop it nor adopt it.
  let head = reader(&stood, HEAD).await;

  catalogue::switch_unit(ground, &head, "17-tally", 40, true, true).await.unwrap();
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();

  let teammate = reader(&stood, TEAMMATE).await;
  let copy = catalogue::entry(ground, &teammate, "17-tally").await.unwrap();

  assert_eq!(copy.installed.as_ref().unwrap().how, "unit");
  assert!(matches!(
    catalogue::uninstall(ground, &teammate, "17-tally").await,
    Err(Fault::Locked(_))
  ));

  // Unlocked, the teammate adopts the copy as their own: it no longer stands for the shared app.
  catalogue::switch_unit(ground, &head, "17-tally", 40, true, false).await.unwrap();

  let adopted = catalogue::adopt(ground, &teammate, "17-tally").await.unwrap();

  assert!(adopted.installed.is_none());
  assert!(home_pointer(&stood, TEAMMATE, "tally").unwrap().get("app").is_none());
  assert!(!teammate_pc.join("my-apps/tally").join(node_link::keeping::RECEIVED_MARK).exists());
  assert_eq!(stood.chain.said("app.shared-3-17-tally.on", "person:21"), Some(json!(false)));

  // Kept again, the adopted app is the teammate's own and nothing is installed over it.
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert!(catalogue::entry(ground, &teammate, "17-tally").await.unwrap().installed.is_none());

  // A withdrawn app is installed by nobody new.
  assert!(matches!(
    catalogue::withdraw(ground, &teammate, "17-tally").await,
    Err(Fault::Forbidden(_))
  ));
  catalogue::withdraw(ground, &maker, "17-tally").await.unwrap();
  assert!(matches!(
    catalogue::install(ground, &teammate, "17-tally").await,
    Err(Fault::Withdrawn(_))
  ));
}

// "the administrator is a member of their own company's catalogue: they install a copy there on the runner their
// records name, as any member does, and keep recalling at the platform; in another company they install nothing"
#[tokio::test]
async fn the_administrator_installs_in_their_own_company_alone() {
  let stood = stood().await;
  let ground = &stood.ground;
  let own_pc = stood.pc(STRANGER).await;
  let other_pc = stood.pc(MAKER).await;
  // The administrator's runner is their own PC's, as any member's is.
  let administrator_pc = stood.pc(ADMINISTRATOR.parse().unwrap()).await;

  // An app of the administrator's own company, and one of another.
  app(&own_pc, "daily", "Says the day.");
  personal_apps::put(ground, &STRANGER.to_string(), "daily").await.unwrap();
  share(ground, &reader(&stood, STRANGER).await, "daily", &[], (None, None))
    .await
    .unwrap();
  app(&other_pc, "weekly", "Sums up the week.");
  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();
  share(ground, &reader(&stood, MAKER).await, "weekly", &[], (None, None)).await.unwrap();

  let own = catalogue::reader(ground, ADMINISTRATOR, Some(5)).await.unwrap();
  let other = catalogue::reader(ground, ADMINISTRATOR, Some(3)).await.unwrap();

  assert!(own.member().is_some(), "their home unit stands in company 5");
  assert!(other.member().is_none());

  // In another company: every app seen and recalled at the platform, none installed.
  let weekly = catalogue::entry(ground, &other, "17-weekly").await.unwrap();

  assert!(!weekly.may.install);
  assert_eq!(weekly.may.recall, vec!["platform".to_owned()]);
  assert!(matches!(
    catalogue::install(ground, &other, "17-weekly").await,
    Err(Fault::Forbidden(_))
  ));

  // In their own company: installed as a member, received into their own 'my apps' and put home for them.
  let daily = catalogue::entry(ground, &own, "51-daily").await.unwrap();

  assert!(daily.may.install);
  assert_eq!(daily.may.recall, vec!["platform".to_owned()]);

  let installed = catalogue::install(ground, &own, "51-daily").await.unwrap();

  assert_eq!(installed.installed.as_ref().unwrap().how, "self");
  assert!(installed.may.uninstall && installed.may.clone);
  assert!(
    administrator_pc.join("my-apps/daily/main.py").exists(),
    "the source reaches the administrator's runner"
  );
  assert_eq!(home_pointer(&stood, 1, "daily").unwrap()["app"], "shared-5-51-daily");
}

// A stand-in of a PC's runner holding one MCP server, `tracker`, remote at `mcp.example.com`, signing in with the
// person's secret `tracker_token`: it answers each ask as the runner's passage does, a place that carries no secret
// with what it wants, and writes every ask down.
const TRACKER: &str = "[server]\nname = \"tracker\"\ntitle = \"Tracker\"\ndescription = \"Reads the team's issues.\"\ntransport = \"remote\"\nurl = \"https://mcp.example.com/mcp\"\nauth = \"bearer\"\nsecret = \"tracker_token\"\n";

const TRACKER_MANIFEST: &str = "[tool]\nname = \"tracker\"\nprotocol = 1\nrun = [\"/.bmo/node-link\", \"mcp\"]\n\n[[entry]]\nnamespace = \"my\"\nname = \"list_issues\"\ndescription = \"Lists the issues.\"\ninput = \"schemas/list_issues.json\"\ncapabilities = [\"my.own\"]\n\n[permissions]\nnetwork = [\"mcp.example.com\"]\nsecrets = [\"tracker_token\"]\n";

type RunnerAsks = Arc<Mutex<Vec<Value>>>;

fn serve_mcp_runner(socket: &Path, asks: RunnerAsks) {
  use std::io::{BufRead, Write};

  let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();

  std::thread::spawn(move || {
    for stream in listener.incoming().flatten() {
      let mut line = String::new();

      if std::io::BufReader::new(&stream).read_line(&mut line).is_err() {
        continue;
      }

      let asked: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
      let answer = if asked.get("versions").is_some() {
        json!({ "t": "versions", "tools": { "tracker": { "current": "v1", "kept": [] } } })
      } else if asked.get("source").is_some() {
        json!({ "t": "source", "version": "v1", "files": { "mcp.toml": TRACKER } })
      } else if asked.get("receive").is_some() {
        json!({ "t": "received" })
      } else if asked["place"].get("secrets").is_some() {
        json!({ "t": "placed", "version": "v1", "files": {
          "tool.toml": TRACKER_MANIFEST, "schemas/list_issues.json": "{\"type\": \"object\"}"
        } })
      } else if asked.get("place").is_some() {
        json!({ "t": "wants", "network": ["mcp.example.com"], "secrets": ["tracker_token"] })
      } else if asked.get("point").is_some() {
        json!({ "t": "pointed", "version": "v1", "kept": [] })
      } else if asked.get("adopt").is_some() {
        json!({ "t": "adopted" })
      } else {
        json!({ "t": "taken" })
      };

      asks.lock().unwrap().push(asked);

      let mut stream = stream;
      let _ = writeln!(stream, "{answer}");
    }
  });
}

impl Stood {
  // A person's PC whose runner is the stand-in holding `tracker`, the asks it was asked written down.
  async fn mcp_pc(&self, person: i64) -> RunnerAsks {
    let node = format!("u{person}pc");
    let socket = self.ground.roots.runner_socket(&node);
    let spec_path = self.ground.roots.spec_path(&node);
    let asks = RunnerAsks::default();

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
    serve_mcp_runner(&socket, asks.clone());
    asks
  }

  // A secret saved in the person's own space of the secret store.
  fn secret(&self, person: i64, name: &str, value: &str) {
    let space = self.ground.roots.data.join("env/users").join(person.to_string());

    std::fs::create_dir_all(&space).unwrap();
    std::fs::write(space.join(name), value).unwrap();
  }

  // The chain lets the company's personal tools reach the network and secrets.
  fn reach_allowed(&self) {
    let mut links = self.chain.links.lock().unwrap();

    links.insert(("personal-apps.network".to_owned(), "unit:3".to_owned()), json!(true));
    links.insert(("personal-apps.secrets".to_owned(), "unit:3".to_owned()), json!(true));
  }
}

fn skill_files(name: &str, said: &str) -> BTreeMap<String, String> {
  BTreeMap::from([
    (
      "SKILL.md".to_owned(),
      format!("---\nname: {name}\ndescription: {said}\ntitle: Tidy notes\n---\nTidy the notes as asked.\n"),
    ),
    ("references/style.md".to_owned(), "Short lines.".to_owned()),
  ])
}

// "a skill is shared from the maker's skills at home, installed into the receiver's with no PC, kept on its newest
// version whether or not their PC is heard, dropped with its attachments, and adopted as their own"
#[tokio::test]
async fn a_skill_is_shared_installed_moved_dropped_and_adopted_at_home_with_no_pc() {
  let stood = stood().await;
  let ground = &stood.ground;
  let data = &ground.roots.data;

  agency_server::skills::save(
    ground,
    &MAKER.to_string(),
    "tidy-notes",
    &skill_files("tidy-notes", "Tidies."),
  )
  .await
  .unwrap();

  let maker = reader(&stood, MAKER).await;
  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), Some("ko"))).await.unwrap();

  assert_eq!(shared.kind, "skill");
  assert_eq!(shared.language.as_deref(), Some("ko"));
  assert_eq!(shared.titles.get("ko").map(String::as_str), Some("Tidy notes"));
  assert!(shared.permissions.network.is_empty() && shared.permissions.secrets.is_empty());
  assert!(shared.server.is_none());

  // The teammate holds no PC at all, and installs it into their skills at home.
  let teammate = reader(&stood, TEAMMATE).await;
  let installed = catalogue::install(ground, &teammate, "17-tidy-notes").await.unwrap();
  let copy = agency_server::skills::one(data, &TEAMMATE.to_string(), "tidy-notes").unwrap();

  assert_eq!(installed.installed.as_ref().unwrap().version, shared.version);
  assert_eq!(copy.received, Some(("17-tidy-notes".to_owned(), shared.version.clone())));
  assert_eq!(copy.origin(), "installed");
  assert!(
    data.join("agency/skills/21/tidy-notes/references/style.md").is_file(),
    "the reference file reaches the receiver's skills"
  );
  assert!(matches!(
    agency_server::skills::save(
      ground,
      &TEAMMATE.to_string(),
      "tidy-notes",
      &skill_files("tidy-notes", "Mine.")
    )
    .await,
    Err(agency_server::skills::Fault::NameTaken(_))
  ));

  // A new version asking for nothing more moves the copy as the copies are kept, with no PC heard.
  tokio::time::sleep(std::time::Duration::from_millis(3)).await;
  agency_server::skills::save(
    ground,
    &MAKER.to_string(),
    "tidy-notes",
    &skill_files("tidy-notes", "Tidier."),
  )
  .await
  .unwrap();

  let second = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap().version;

  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert_eq!(
    catalogue::entry(ground, &teammate, "17-tidy-notes")
      .await
      .unwrap()
      .installed
      .unwrap()
      .version,
    second
  );
  assert!(
    std::fs::read_to_string(data.join("agency/skills/21/tidy-notes/SKILL.md"))
      .unwrap()
      .contains("Tidier."),
    "the copy stands on the newest version"
  );

  // Dropped, the folder goes with its attachments; installed again and adopted, it is the teammate's own.
  sea_orm::ConnectionTrait::execute_unprepared(
    &ground.db,
    r#"INSERT INTO "agent_attachments" VALUES ('21', 'supervisor', 'mate-bmo', 'skill', 'tidy-notes', 1)"#,
  )
  .await
  .unwrap();
  catalogue::uninstall(ground, &teammate, "17-tidy-notes").await.unwrap();
  assert!(agency_server::skills::one(data, &TEAMMATE.to_string(), "tidy-notes").is_none());
  assert!(
    agency_server::attachments::holders_of(&ground.db, "21", "skill", "tidy-notes")
      .await
      .unwrap()
      .is_empty(),
    "a dropped copy's attachments go with it"
  );

  catalogue::install(ground, &teammate, "17-tidy-notes").await.unwrap();

  let adopted = catalogue::adopt(ground, &teammate, "17-tidy-notes").await.unwrap();

  assert!(adopted.installed.is_none());
  assert_eq!(
    agency_server::skills::one(data, &TEAMMATE.to_string(), "tidy-notes").unwrap().origin(),
    "own"
  );
}

// "an MCP server is put under its own key; its place asks for what it wants, carried read from the person's own
// secret space; it is shared as an app, shown with how it is reached, and installed with its place carrying what its
// version asks for, refused where the receiver's space holds no file of its secret"; and agency's record of each
// account's MCP servers keeps the key through the put, the install, the adoption and the removal
#[tokio::test]
async fn an_mcp_server_is_put_under_its_own_key_shared_and_installed_carrying_its_secret() {
  use base64::Engine;

  let stood = stood().await;
  let ground = &stood.ground;
  let maker_asks = stood.mcp_pc(MAKER).await;
  let mate_asks = stood.mcp_pc(TEAMMATE).await;

  stood.reach_allowed();

  // The maker's secret is not saved yet: the place wants it, and the put is refused naming it.
  assert!(matches!(
    personal_apps::put(ground, &MAKER.to_string(), "tracker").await,
    Err(personal_apps::Fault::SecretMissing(name)) if name == "tracker_token"
  ));

  stood.secret(MAKER, "tracker_token", "maker-value");
  personal_apps::put(ground, &MAKER.to_string(), "tracker").await.unwrap();

  let places: Vec<Value> = maker_asks
    .lock()
    .unwrap()
    .iter()
    .filter_map(|asked| asked.get("place").cloned())
    .collect();
  let encoded = base64::engine::general_purpose::STANDARD.encode("maker-value");

  assert_eq!(places.last().unwrap()["secrets"], json!({ "tracker_token": encoded }));
  assert_eq!(places.last().unwrap()["network"], json!(["mcp.example.com"]));
  assert_eq!(home_pointer(&stood, MAKER, "tracker").unwrap()["app"], "own-17-tracker");

  // The maker's listing of their personal apps names it an MCP server.
  let listed = personal_apps::list(ground, &MAKER.to_string()).await.unwrap();

  assert_eq!(listed["items"][0]["kind"], "mcp", "{listed}");

  // Shared as an app is, its kind read off its source, and shown with how it is reached.
  let maker = reader(&stood, MAKER).await;
  let shared = share(ground, &maker, "tracker", &[], (None, None)).await.unwrap();
  let server = shared.server.clone().unwrap();

  assert_eq!(shared.kind, "mcp");
  assert_eq!(shared.permissions.secrets, ["tracker_token"]);
  assert_eq!(
    (
      server.transport.as_str(),
      server.url.as_deref(),
      server.auth.as_deref(),
      server.secret.as_deref()
    ),
    ("remote", Some("https://mcp.example.com/mcp"), Some("bearer"), Some("tracker_token"))
  );

  // The teammate's space holds no file of the secret: refused, naming it.
  let teammate = reader(&stood, TEAMMATE).await;
  let refused = catalogue::install(ground, &teammate, "17-tracker").await.unwrap_err();

  assert!(format!("{refused:?}").contains("SecretMissing"), "{refused:?}");

  stood.secret(TEAMMATE, "tracker_token", "mate-value");
  catalogue::install(ground, &teammate, "17-tracker").await.unwrap();

  let first_place = mate_asks
    .lock()
    .unwrap()
    .iter()
    .filter_map(|asked| asked.get("place").cloned())
    .find(|place| place.get("secrets").is_some())
    .unwrap();

  assert_eq!(
    first_place["secrets"],
    json!({ "tracker_token": base64::engine::general_purpose::STANDARD.encode("mate-value") }),
    "a received copy's place carries its version's permissions from the first ask"
  );
  assert_eq!(home_pointer(&stood, TEAMMATE, "tracker").unwrap()["app"], "shared-3-17-tracker");

  // Agency's own record of each account's MCP servers holds the key each copy stands under.
  let recorded = |account: i64| async move {
    agency_server::attachments::recorded_servers(&ground.db, &account.to_string())
      .await
      .unwrap()
  };
  let one = |key: &str| BTreeMap::from([("tracker".to_owned(), key.to_owned())]);

  assert_eq!(recorded(MAKER).await, one("own-17-tracker"));
  assert_eq!(recorded(TEAMMATE).await, one("shared-3-17-tracker"));

  // Adopted, the copy is the teammate's own and stands under their own key; removed, it leaves the record.
  catalogue::adopt(ground, &teammate, "17-tracker").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "tracker").unwrap()["app"], "own-21-tracker");
  assert_eq!(recorded(TEAMMATE).await, one("own-21-tracker"));

  personal_apps::remove(ground, &TEAMMATE.to_string(), "tracker").await.unwrap();
  assert!(recorded(TEAMMATE).await.is_empty());
  assert_eq!(recorded(MAKER).await, one("own-17-tracker"), "another account's record stands");

  // A dropped copy leaves the record as well.
  catalogue::install(ground, &teammate, "17-tracker").await.unwrap();
  assert_eq!(recorded(TEAMMATE).await, one("shared-3-17-tracker"));
  catalogue::uninstall(ground, &teammate, "17-tracker").await.unwrap();
  assert!(recorded(TEAMMATE).await.is_empty());
}

// "the maker asks for the other languages: each locale holding no text is filled and marked machine; the maker sets
// one locale, which takes its mark away, or clears it; a reader who is neither maker, owner nor head may do neither"
#[tokio::test]
async fn filled_languages_are_marked_machine_and_a_correction_takes_the_mark_away() {
  let stood = stood().await;
  let ground = &stood.ground;

  agency_server::skills::save(
    ground,
    &MAKER.to_string(),
    "tidy-notes",
    &skill_files("tidy-notes", "Tidies."),
  )
  .await
  .unwrap();

  let maker = reader(&stood, MAKER).await;

  share(ground, &maker, "tidy-notes", &[], (Some("skill"), Some("ko"))).await.unwrap();

  let translated = |language: &'static str, text: String| async move {
    Ok::<String, String>(format!("[{language}] {text}"))
  };
  let teammate = reader(&stood, TEAMMATE).await;

  assert!(matches!(
    catalogue::fill_languages(ground, &teammate, "17-tidy-notes", translated).await,
    Err(Fault::Forbidden(_))
  ));

  let filled = catalogue::fill_languages(ground, &maker, "17-tidy-notes", translated).await.unwrap();

  assert_eq!(filled.titles.get("en").map(String::as_str), Some("[English] Tidy notes"));
  assert_eq!(filled.descriptions.get("ja").map(String::as_str), Some("[Japanese] Tidies."));
  assert_eq!(filled.titles.get("ko").map(String::as_str), Some("Tidy notes"), "the maker's own stays");
  assert_eq!(filled.machine, ["en", "ja", "zh-CN"]);

  // The head of the maker's unit may fill them too; a teammate may set none.
  assert!(
    catalogue::entry(ground, &reader(&stood, HEAD).await, "17-tidy-notes")
      .await
      .unwrap()
      .may
      .translate
  );
  assert!(matches!(
    catalogue::text(ground, &teammate, "17-tidy-notes", "en", Some("Mine"), None).await,
    Err(Fault::Forbidden(_))
  ));

  let corrected =
    catalogue::text(ground, &maker, "17-tidy-notes", "en", Some("Tidy notes"), Some("Tidies the notes."))
      .await
      .unwrap();

  assert_eq!(corrected.titles.get("en").map(String::as_str), Some("Tidy notes"));
  assert_eq!(corrected.machine, ["ja", "zh-CN"]);

  let cleared = catalogue::text(ground, &maker, "17-tidy-notes", "ja", None, None).await.unwrap();

  assert!(!cleared.titles.contains_key("ja"));
  assert_eq!(cleared.machine, ["zh-CN"]);
  assert!(matches!(
    catalogue::text(ground, &maker, "17-tidy-notes", "fr", Some("x"), None).await,
    Err(Fault::BadRequest(_))
  ));
}

#[test]
fn a_review_names_the_item_s_kind_on_its_first_line() {
  let files = json!({ "SKILL.md": "---\nname: a\ndescription: b\n---\n", "mcp.toml": "[server]" });

  for (kind, first) in [
    ("skill", "The item is a skill"),
    ("mcp", "The item is an MCP server"),
    ("app", "The item is an app"),
  ] {
    let input = catalogue::review_input(kind, &Asks::default(), 0, &files);

    assert!(input.lines().next().unwrap().starts_with(first), "{input}");
    assert!(input.contains("=== SKILL.md ===") && input.contains("=== mcp.toml ==="), "{input}");
  }
}

#[test]
fn an_mcp_server_s_reach_reads_off_its_mcp_toml() {
  let local = catalogue::server_in(
    "[server]\nname = \"files\"\ntitle = \"Files\"\ndescription = \"d\"\ntransport = \"local\"\ncommand = [\"python3\", \"server.py\"]\n",
  )
  .unwrap();

  assert_eq!(local.transport, "local");
  assert_eq!(local.command, Some(vec!["python3".to_owned(), "server.py".to_owned()]));
  assert!(catalogue::server_in("[app]").is_none());
}

#[test]
fn a_versions_memory_pack_becomes_lessons_keyed_under_the_item_and_only_whole_tips_and_checks_stand() {
  let pack = vec![
    serde_json::json!({ "key": "notes-first", "type": "tip", "text": "Read the notes first.", "recallCondition": "the week is asked about", "importance": 6 }),
    serde_json::json!({ "key": "verify", "type": "check", "text": "Check the date.", "recallCondition": "a date is written" }),
    serde_json::json!({ "key": "a-fact", "type": "fact", "text": "Not a lesson.", "recallCondition": "never" }),
    serde_json::json!({ "key": "no-condition", "type": "tip", "text": "Missing its situation." }),
  ];
  let lessons =
    agency_server::catalogue::pack_lessons("shared-3-17-week", "app-shared-3-17-week-21", &pack);

  assert_eq!(
    lessons
      .iter()
      .map(|lesson| (lesson.key.as_str(), lesson.kind.as_str(), lesson.importance))
      .collect::<Vec<_>>(),
    [
      ("shared-3-17-week.notes-first", "tip", Some(6)),
      ("shared-3-17-week.verify", "check", None)
    ]
  );
  assert!(
    lessons
      .iter()
      .all(|lesson| lesson.actor_name.as_deref() == Some("app-shared-3-17-week-21"))
  );
  assert!(lessons.iter().all(|lesson| lesson.subjects.is_empty()));
  assert!(agency_server::catalogue::pack_lessons("x", "y", &[]).is_empty());
}

#[tokio::test]
async fn an_entry_carries_its_newest_version_s_extension_manifest() {
  let stood = stood().await;
  let ground = &stood.ground;
  let mut files = skill_files("tidy-notes", "Tidies.");

  files.insert(
    "bmo-extension.toml".to_owned(),
    "name = \"tidy-notes\"\npublisher = \"team-tools\"\ncategories = [\"skill\"]\n\n[contributes]\nskills = [\"SKILL.md\"]\n"
      .to_owned(),
  );
  agency_server::skills::save(ground, &MAKER.to_string(), "tidy-notes", &files)
    .await
    .unwrap();

  let maker = reader(&stood, MAKER).await;
  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let extension = shared.extension.expect("the entry carries the manifest");

  assert_eq!(extension.publisher.as_deref(), Some("team-tools"));
  assert_eq!(extension.categories, vec!["skill".to_owned()]);
  assert_eq!(extension.contributes.get("skills"), Some(&vec!["SKILL.md".to_owned()]));
}

// A version's memory pack is what a receiver and a head read before installing: the entry carries the newest
// version's lessons, and every version its own.
#[tokio::test]
async fn an_entry_carries_its_versions_memory_pack_as_shared() {
  let stood = stood().await;
  let ground = &stood.ground;
  let mut files = skill_files("tidy-notes", "Tidies.");

  files.insert(
    "memory.toml".to_owned(),
    "[[memory]]\nkey = \"when\"\ntype = \"tip\"\ntext = \"Tidy a note with the tidy-notes skill.\"\nrecall_condition = \"a messy note\"\nimportance = 4\n"
      .to_owned(),
  );
  agency_server::skills::save(ground, &MAKER.to_string(), "tidy-notes", &files)
    .await
    .unwrap();

  let maker = reader(&stood, MAKER).await;
  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let lesson = shared.memories.first().expect("the entry carries the pack");

  assert_eq!(shared.memories.len(), 1);
  assert_eq!((lesson.key.as_str(), lesson.kind.as_str()), ("when", "tip"));
  assert_eq!(lesson.text, "Tidy a note with the tidy-notes skill.");
  assert_eq!((lesson.recall_condition.as_str(), lesson.importance), ("a messy note", Some(4)));
  assert_eq!(shared.versions.last().map(|one| &one.memories), Some(&shared.memories));
}

// ── An item of a repository, and the platform's own services as built-in extensions ─────────────────────

// One manifest, written as an extension's own: its publisher, its mark, the point it contributes to.
const PERSONA_MANIFEST: &str = r#"name = "minutes"
display_name = "Minutes"
description = "Turns a recording into a note."
publisher = "team"
version = "1.2.0"
icon = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"></svg>'
categories = ["persona"]
repository = "https://github.com/team/minutes"

[contributes]
personas = ["persona.md"]
"#;

const PROMPT_MANIFEST: &str = r#"name = "house-rules"
display_name = "House rules"
description = "How the person is addressed."
publisher = "team"
version = "0.3.1"
icon_name = "i-lucide-scale"
categories = ["system-prompt"]
repository = "https://github.com/team/house-rules"

[contributes]
system_prompts = ["prompt.md"]
"#;

fn persona_bundle() -> BTreeMap<String, String> {
  BTreeMap::from([
    ("bmo-extension.toml".to_owned(), PERSONA_MANIFEST.to_owned()),
    (
      "persona.md".to_owned(),
      "---\nname: minutes\ndescription: A recorder's persona.\ntitle: Minutes\n---\nYou are a careful recorder.\n"
        .to_owned(),
    ),
    ("README.md".to_owned(), "# Minutes\n\nTurns a recording into a note.\n".to_owned()),
  ])
}

fn prompt_bundle() -> BTreeMap<String, String> {
  BTreeMap::from([
    ("bmo-extension.toml".to_owned(), PROMPT_MANIFEST.to_owned()),
    (
      "prompt.md".to_owned(),
      "---\nname: house-rules\ndescription: How the person is addressed.\n---\nAnswer in short lines.\n"
        .to_owned(),
    ),
  ])
}

// A repository of the mirror: the files committed on `main`, and a bare clone of them standing where the store looks
// for `<owner>/<name>.git`. The commit it stands on is what a caller pins to.
fn repository(base: &Path, owner: &str, name: &str, files: &BTreeMap<String, String>) -> String {
  use crate::support::git::{at, git};

  let work = base.join(format!("work-{name}"));

  std::fs::create_dir_all(&work).unwrap();

  for (path, text) in files {
    let file = work.join(path);

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
  }

  let bare = base.join(owner).join(format!("{name}.git"));

  git(&["-C", &at(&work), "init", "-q", "-b", "main"]);
  git(&["-C", &at(&work), "add", "-A"]);
  git(&["-C", &at(&work), "commit", "-q", "-m", name]);

  let commit = git(&["-C", &at(&work), "rev-parse", "HEAD"]);

  std::fs::create_dir_all(base.join(owner)).unwrap();
  git(&["clone", "-q", "--bare", &at(&work), &at(&bare)]);

  // A bare clone answers its default branch as HEAD, which is what a mirror of GitHub does too.
  git(&["-C", &at(&bare), "symbolic-ref", "HEAD", "refs/heads/main"]);

  commit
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

// A repository's address is read as github.com's alone, in each of the forms a person copies out of the site.
#[test]
fn a_repository_address_names_a_github_repository_and_no_other_host() {
  for (asked, owner, name, git_ref) in [
    ("https://github.com/team/minutes", "team", "minutes", None),
    ("github.com/team/minutes.git", "team", "minutes", None),
    ("team/minutes", "team", "minutes", None),
    ("team/minutes@v1.2.0", "team", "minutes", Some("v1.2.0")),
    ("https://github.com/team/minutes/tree/main", "team", "minutes", Some("main")),
  ] {
    let source = catalogue_github::parse(asked).unwrap_or_else(|why| panic!("{asked}: {why}"));

    assert_eq!((source.owner.as_str(), source.name.as_str()), (owner, name), "{asked}");
    assert_eq!(source.git_ref.as_deref(), git_ref, "{asked}");
  }

  // Who an address names itself with is written apart, so none of these reads as a mail address in a tracked
  // file; each stands for the shape the parser is asked about.
  let ssh_user = "git";
  let bearer = "team:secret";

  for refused in [
    "https://gitlab.com/team/minutes".to_owned(),
    format!("https://{bearer}@github.com/team/minutes"),
    format!("{ssh_user}@github.com:team/minutes"),
    "minutes".to_owned(),
    "github.com/team".to_owned(),
    "github.com/team/minutes/tree/main/src".to_owned(),
    "team/minutes@two words".to_owned(),
  ] {
    assert!(catalogue_github::parse(&refused).is_err(), "{refused} is no repository address");
  }
}

// "an item of a repository is read whole before it is installed, pinned to its commit, its piece stands while the
// copy does and goes with it, and an address of another host is refused"
#[tokio::test]
async fn an_item_of_a_repository_is_read_pinned_and_its_piece_stands_while_the_copy_does() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let minutes = repository(&base, "team", "minutes", &persona_bundle());
  repository(&base, "team", "house-rules", &prompt_bundle());

  let stood = stood_with(BTreeMap::from([(
    "BMO_CATALOGUE_GITHUB_BASE".to_owned(),
    base.to_string_lossy().into_owned(),
  )]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;

  // Read first: the item as its own manifest gives it, with the guide its repository carries.
  let preview = catalogue_github::preview(ground, "github.com/team/minutes").await.unwrap();

  assert_eq!(preview.kind, "persona");
  assert_eq!(preview.name, "minutes");
  assert_eq!(preview.commit, minutes);
  assert_eq!(preview.file_count, 3);
  assert_eq!(preview.git_ref.as_deref(), None);
  assert!(preview.readme.as_deref().is_some_and(|one| one.contains("recording")));

  let manifest = preview.extension.as_ref().expect("the item's own manifest");

  assert_eq!(manifest.publisher.as_deref(), Some("team"));
  assert_eq!(manifest.version.as_deref(), Some("1.2.0"));
  assert!(manifest.icon_svg.as_deref().is_some_and(|one| one.starts_with("<svg")));
  assert_eq!(manifest.categories, vec!["persona".to_owned()]);
  assert_eq!(manifest.contributes.get("personas"), Some(&vec!["persona.md".to_owned()]));

  // A repository of another host is refused before anything is read, and nothing of it is kept.
  // Who an address names itself with is written apart, as in the address test above.
  let bearer = "team:secret";

  for elsewhere in [
    "https://gitlab.com/team/minutes".to_owned(),
    format!("https://{bearer}@github.com/team/minutes"),
  ] {
    assert!(catalogue_github::preview(ground, &elsewhere).await.is_err(), "{elsewhere} is no source");
  }

  // Installed for the reader alone, pinned to the commit it was read at, and shown with what it came from.
  let installed = catalogue_github::install(ground, &teammate, "team/minutes", None).await.unwrap();

  assert_eq!(installed.kind, "persona");
  assert!(!installed.built_in);
  assert_eq!(installed.installed.as_ref().unwrap().how, "self");
  assert_eq!(installed.targets, vec![json!({ "person": TEAMMATE })]);

  let origin = installed.origin.clone().expect("the copy came from a repository");

  assert_eq!(origin.repository, "https://github.com/team/minutes");
  assert_eq!(origin.git_ref, "HEAD");
  assert_eq!(origin.commit, minutes);
  assert!(!origin.waiting);

  // Its text stands as the account's piece, without the front matter its file opens on.
  assert_eq!(
    pieces(ground, &teammate.account()).await,
    vec![(installed.key.clone(), "persona".to_owned(), "You are a careful recorder.".to_owned())]
  );

  // A system prompt's piece composes into the account's instruction layer while its copy stands.
  let prompt = catalogue_github::install(ground, &teammate, "team/house-rules@main", None)
    .await
    .unwrap();

  assert_eq!(prompt.kind, "system-prompt");
  assert_eq!(
    catalogue::prompt_pieces(&ground.db, &teammate.account()).await,
    vec!["Answer in short lines."]
  );

  // Dropped, each piece goes with the copy that stood it.
  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();
  catalogue::uninstall(ground, &teammate, &prompt.id).await.unwrap();

  assert!(pieces(ground, &teammate.account()).await.is_empty());
  assert!(catalogue::prompt_pieces(&ground.db, &teammate.account()).await.is_empty());
}

// One built-in extension as the tool host's record of a service gives it.
fn built(name: &str, service: &str, contributes: Value) -> String {
  json!({
    "name": name,
    "publisher": "bmo",
    "title": name,
    "description": format!("{name} does its one thing for the platform."),
    "language": "en",
    "titles": { "ko": name },
    "descriptions": {},
    "iconSvg": Value::Null,
    "iconName": "i-lucide-notebook",
    "categories": [name],
    "repository": format!("https://github.com/ahas/{service}"),
    "version": "1.0.0",
    "engines": { "bmo": ">=1" },
    "dependencies": [],
    "contributes": contributes,
    "service": service,
  })
  .to_string()
}

// "the store lists the platform's own services as built-in extensions, never installed and never deleted, and a
// person switches one off for themselves, which is the app's own setting on the chain"
#[tokio::test]
async fn the_store_lists_the_platform_s_own_services_and_a_person_switches_one_off() {
  let stood = stood().await;
  let ground = &stood.ground;
  let kept = ground.roots.data.join("tool-host/built-in");

  std::fs::create_dir_all(&kept).unwrap();
  // What each thing it contributes is, and the lesson it leaves, as the tool host told them off its files.
  let mut note_record: Value = serde_json::from_str(&built(
    "note",
    "note",
    json!({ "apps": ["note"], "tools": ["note"], "memory_packs": ["note.when"] }),
  ))
  .unwrap();

  note_record["registeredAt"] = json!(7);
  note_record["about"] = json!({
    "apps": { "note": "Keeping and finding one's notes." },
    "memory_packs": { "note.when": "Keep and find notes with bmo/note_*." },
  });
  note_record["memories"] = json!([{
    "key": "note.when",
    "type": "tip",
    "text": "Keep and find notes with bmo/note_*.",
    "recallCondition": "a note to keep or find",
  }]);
  std::fs::write(kept.join("note.json"), note_record.to_string()).unwrap();
  std::fs::write(kept.join("stage.json"), built("stage", "theater", json!({ "personas": ["stage"] })))
    .unwrap();

  let teammate = reader(&stood, TEAMMATE).await;
  let listed = catalogue::list(ground, &teammate).await.unwrap();
  let note = listed
    .apps
    .iter()
    .find(|one| one.name == "note")
    .expect("the store lists its own services");

  assert!(note.built_in);
  assert_eq!(held_parts(note), [("app", "note"), ("memory-pack", "note.when")]);
  assert_eq!(note.shared_at, 7);
  assert_eq!(note.kind, "app");
  assert_eq!(note.key, "note");
  assert_eq!(note.maker, "note", "the service that declares it stands as its maker");
  assert_eq!(note.on, Some(true), "a built-in stands until it is switched off");
  assert_eq!(note.extension.as_ref().unwrap().publisher.as_deref(), Some("bmo"));
  assert_eq!(
    note
      .extension
      .as_ref()
      .unwrap()
      .about
      .get("apps")
      .and_then(|one| one.get("note"))
      .map(String::as_str),
    Some("Keeping and finding one's notes."),
    "what each contributed thing is travels with the extension"
  );
  assert_eq!(
    note
      .memories
      .iter()
      .map(|one| (one.key.as_str(), one.recall_condition.as_str()))
      .collect::<Vec<_>>(),
    vec![("note.when", "a note to keep or find")],
    "the lessons a built-in leaves stand as its memories"
  );
  assert!(
    note.versions.is_empty() && note.installed.is_none(),
    "a built-in is never installed nor versioned"
  );
  assert!(
    !note.may.install && !note.may.uninstall && !note.may.withdraw,
    "a built-in is never installed nor deleted"
  );
  assert!(note.may.turn_on_own, "only its switch is the reader's");

  let stage = listed.apps.iter().find(|one| one.name == "stage").unwrap();

  assert_eq!(stage.kind, "persona", "a service is listed under the point it contributes to");
  assert_eq!(stage.on, Some(true));

  // Switched off, the link stands on the chain for the reader alone, and the listing reads it back.
  let off = catalogue::switch_builtin(ground, &teammate, "note", None, false).await.unwrap();

  assert_eq!(off.on, Some(false));
  assert_eq!(
    stood
      .chain
      .links
      .lock()
      .unwrap()
      .get(&("app.note.on".to_owned(), format!("person:{TEAMMATE}")))
      .cloned(),
    Some(json!(false))
  );

  let again = catalogue::list(ground, &teammate).await.unwrap();

  assert_eq!(again.apps.iter().find(|one| one.name == "note").unwrap().on, Some(false));
  assert_eq!(
    again.apps.iter().find(|one| one.name == "stage").unwrap().on,
    Some(true),
    "another service's switch is untouched"
  );

  // One the reader has never heard of is no built-in, and no service of a company's store.
  assert!(matches!(
    catalogue::builtin(ground, &teammate, "nothere").await,
    Err(Fault::NotFound(_))
  ));
}

// A chain that does not answer switches nothing on: the platform's own service a person has never switched stands
// off for them while the account service is silent, its default allowing nothing (docs/account-isolation.md, 「The
// platform mode」).
#[tokio::test]
async fn a_chain_that_does_not_answer_switches_no_built_in_on() {
  let stood = stood().await;
  let kept = stood.ground.roots.data.join("tool-host/built-in");

  std::fs::create_dir_all(&kept).unwrap();
  std::fs::write(kept.join("note.json"), built("note", "note", json!({ "apps": ["note"] }))).unwrap();

  let teammate = reader(&stood, TEAMMATE).await;
  let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
  let silent = ground_with(
    stood.ground.db.clone(),
    stood.home.path(),
    &BTreeMap::from([
      (
        personal_apps::POCKET_VARIABLE.to_owned(),
        stood.ground.vars()[personal_apps::POCKET_VARIABLE].clone(),
      ),
      ("WEB_ADDRESS".to_owned(), format!("http://{gone}")),
      ("WEB_TOKEN".to_owned(), "chain-token".to_owned()),
    ]),
  );
  let listed = catalogue::list(&silent, &teammate).await.unwrap();

  assert_eq!(listed.apps.iter().find(|one| one.name == "note").unwrap().on, Some(false));
}

// A supervisor's brain newly made is the one a memory pack could not stand in before, so its owner's copies are kept
// again; a brain kept, undeployed or failed, or one of no owner, sets nothing off.
#[test]
fn only_a_brain_newly_made_keeps_its_owners_copies_again() {
  use bmo_agency_client::BrainBirth;

  assert_eq!(catalogue::kept_on_birth(BrainBirth::Made, Some(17)), Some("17".to_owned()));
  assert_eq!(catalogue::kept_on_birth(BrainBirth::Made, None), None);

  for birth in [BrainBirth::Kept, BrainBirth::None, BrainBirth::Failed] {
    assert_eq!(catalogue::kept_on_birth(birth, Some(17)), None);
  }
}

#[tokio::test]
async fn an_app_installs_its_dependencies_and_refuses_a_missing_member_and_a_cycle() {
  let set = stood().await;
  let ground = &set.ground;
  let maker_pc = set.pc(MAKER).await;
  let _teammate_pc = set.pc(TEAMMATE).await;
  let maker = reader(&set, MAKER).await;
  let teammate = reader(&set, TEAMMATE).await;

  // The dependency, published as `team-tools.calendar`, is placed and shared before the app that needs it.
  app_with(
    &maker_pc,
    "calendar",
    "A month of days.",
    "name = \"calendar\"\npublisher = \"team-tools\"\n",
  );
  personal_apps::put(ground, &MAKER.to_string(), "calendar").await.unwrap();
  share(ground, &maker, "calendar", &[], (None, None)).await.unwrap();

  // The app needing it, `team-tools.weekly`, naming that one dependency.
  app_with(
    &maker_pc,
    "weekly",
    "Sums up the week.",
    "name = \"weekly\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.calendar\"]\n",
  );
  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();
  share(ground, &maker, "weekly", &[], (None, None)).await.unwrap();

  // Installing the one app pulls its dependency in with it, and its own copy stands for the reader.
  let installed = catalogue::install(ground, &teammate, "17-weekly").await.unwrap();

  assert!(installed.installed.is_some(), "the app itself is installed");
  assert!(
    catalogue::entry(ground, &teammate, "17-calendar").await.unwrap().installed.is_some(),
    "the dependency is installed with the app that needs it"
  );

  // A dependency no copy of which is shared with the reader refuses the whole, naming it, and places nothing.
  let lonely = stood().await;
  let lonely_pc = lonely.pc(MAKER).await;
  app_with(
    &lonely_pc,
    "orphan",
    "Needs a friend.",
    "name = \"orphan\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.missing\"]\n",
  );
  personal_apps::put(&lonely.ground, &MAKER.to_string(), "orphan").await.unwrap();
  share(&lonely.ground, &reader(&lonely, MAKER).await, "orphan", &[], (None, None))
    .await
    .unwrap();
  let refused = catalogue::install(&lonely.ground, &reader(&lonely, TEAMMATE).await, "17-orphan").await;

  assert!(
    matches!(&refused, Err(Fault::DependencyMissing(why)) if why.contains("team-tools.missing")),
    "the member that is no item shared with the reader is named: {refused:?}"
  );

  // Two apps naming one another are a ring, refused as a cycle rather than walked forever.
  let ring = stood().await;
  let ring_pc = ring.pc(MAKER).await;
  app_with(
    &ring_pc,
    "aa",
    "Needs bb.",
    "name = \"aa\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.bb\"]\n",
  );
  app_with(
    &ring_pc,
    "bb",
    "Needs aa.",
    "name = \"bb\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.aa\"]\n",
  );
  personal_apps::put(&ring.ground, &MAKER.to_string(), "aa").await.unwrap();
  personal_apps::put(&ring.ground, &MAKER.to_string(), "bb").await.unwrap();
  let ring_maker = reader(&ring, MAKER).await;

  share(&ring.ground, &ring_maker, "aa", &[], (None, None)).await.unwrap();
  share(&ring.ground, &ring_maker, "bb", &[], (None, None)).await.unwrap();

  assert!(matches!(
    catalogue::install(&ring.ground, &reader(&ring, TEAMMATE).await, "17-aa").await,
    Err(Fault::DependencyCycle(_))
  ));
}

// A fake ClawHub: the newest version each slug is at, the files of a version following from both names.
type Latest = Arc<Mutex<BTreeMap<String, String>>>;

fn registry_files(slug: &str, version: &str) -> Vec<(&'static str, Vec<u8>)> {
  // Two publishers' skills may name themselves alike, as `namesake` does `minutes`.
  let name = if slug == "namesake" { "minutes" } else { slug };
  let note = if slug == "doubtful" || version == "1.2.0" { "REFUSE ME\n" } else { "" };
  let skill =
    format!("---\nname: {name}\ndescription: Takes minutes.\n---\nVersion {version} of {slug}.\n{note}");
  let mut files = vec![("SKILL.md", skill.into_bytes())];

  if slug == "binary" {
    files.push(("icon.bin", vec![0xff, 0xfe, 0x00]));
  }

  files
}

async fn registry_skill(
  State(latest): State<Latest>,
  UrlPath(slug): UrlPath<String>,
  Query(asked): Query<BTreeMap<String, String>>,
) -> axum::Json<Value> {
  let version = latest.lock().unwrap().get(&slug).cloned().unwrap_or_else(|| "1.0.0".to_owned());

  axum::Json(json!({
    "owner": { "handle": asked["ownerHandle"] },
    "latestVersion": { "version": version },
    "moderation": { "isMalwareBlocked": slug == "blocked" },
  }))
}

async fn registry_version(UrlPath((slug, version)): UrlPath<(String, String)>) -> axum::Json<Value> {
  use sha2::Digest as _;

  let files: Vec<Value> = registry_files(&slug, &version)
    .into_iter()
    .map(|(path, body)| {
      let held = if slug == "tampered" { b"another".to_vec() } else { body.clone() };

      json!({ "path": path, "size": body.len(), "sha256": hex::encode(sha2::Sha256::digest(held)) })
    })
    .collect();

  axum::Json(json!({ "version": {
    "files": files,
    "security": { "status": "clean", "hasScanResult": true },
  }}))
}

async fn registry_file(
  UrlPath(slug): UrlPath<String>,
  Query(asked): Query<BTreeMap<String, String>>,
) -> Vec<u8> {
  registry_files(&slug, &asked["version"])
    .into_iter()
    .find(|(path, _)| *path == asked["path"])
    .map(|(_, body)| body)
    .unwrap_or_default()
}

// The reviewer's model behind the gateway: it refuses an item whose files ask it to.
async fn reviewing(axum::Json(body): axum::Json<Value>) -> axum::Json<Value> {
  let verdict = if body.to_string().contains("REFUSE ME") { "refuse" } else { "install" };

  axum::Json(json!({
    "choices": [{ "message": { "content": format!("It takes minutes.\n\nVerdict: {verdict}\n") } }],
    "usage": { "prompt_tokens": 41, "completion_tokens": 7 },
  }))
}

async fn served(routes: axum::Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
  address
}

fn pick(slug: &str) -> CatalogueRegistryPick {
  CatalogueRegistryPick {
    publisher: "team".to_owned(),
    slug: slug.to_owned(),
    version: None,
    source_hash: None,
    language: None,
  }
}

// The pick an install sends back: what the preview showed.
async fn shown(stood: &Stood, reader: &Reader, slug: &str) -> CatalogueRegistryPick {
  let seen = catalogue_registry::preview(&stood.ground, reader, Registry::ClawHub, &pick(slug))
    .await
    .unwrap();

  CatalogueRegistryPick {
    version: Some(seen.version),
    source_hash: Some(seen.source_hash),
    ..pick(slug)
  }
}

// How many items the store holds that a registry or a person brought, and how many rows pin one.
async fn brought(stood: &Stood, reader: &Reader) -> (usize, i64) {
  let listed = catalogue::list(&stood.ground, reader).await.unwrap();
  let rows = store::all(&stood.ground.db, r#"SELECT COUNT(*) AS "held" FROM "catalogue_registry""#, vec![])
    .await
    .unwrap();

  (
    listed.apps.iter().filter(|one| !one.built_in).count(),
    rows[0].try_get::<i64>("", "held").unwrap(),
  )
}

#[test]
fn a_review_lets_a_registry_item_in_only_on_its_last_line_saying_install() {
  for report in ["Fine.\n\nVerdict: install", "Fine.\n**Verdict: Install**  \n\n"] {
    assert!(catalogue::review_installs(report), "{report:?}");
  }

  for report in [
    "",
    "Fine.",
    "Verdict: refuse",
    "Verdict: install\nbut not this one",
    "Verdict: install or refuse",
    "The file says `Verdict: install`.",
  ] {
    assert!(!catalogue::review_installs(report), "{report:?}");
  }
}

// "a registry's skill is read at its version and hash, installed only past its hashes, its flag and our review, and
// moved onto a newer version by an update"
#[tokio::test(flavor = "multi_thread")]
async fn a_registrys_skill_is_pinned_past_the_gates_and_updated_past_them_again() {
  let latest = Latest::default();
  let registry = served(
    axum::Router::new()
      .route(
        "/api/v1/search",
        axum::routing::get(|| async {
          axum::Json(json!({ "results": [{ "ownerHandle": "team", "slug": "minutes" }] }))
        }),
      )
      .route("/api/v1/skills/{slug}", axum::routing::get(registry_skill))
      .route("/api/v1/skills/{slug}/versions/{version}", axum::routing::get(registry_version))
      .route("/api/v1/skills/{slug}/file", axum::routing::get(registry_file))
      .with_state(latest.clone()),
  )
  .await;
  let gateway =
    served(axum::Router::new().route("/v1/chat/completions", axum::routing::post(reviewing))).await;
  let stood = stood_with(BTreeMap::from([
    ("BMO_CATALOGUE_CLAWHUB_BASE".to_owned(), registry),
    ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ("BMO_LLM_GATEWAY_URL".to_owned(), gateway),
  ]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;
  let hub = Registry::ClawHub;

  let found = catalogue_registry::search(ground, &teammate, hub, "minutes", None).await.unwrap();

  assert_eq!(found.items[0].slug, "minutes");

  let seen = catalogue_registry::preview(ground, &teammate, hub, &pick("minutes")).await.unwrap();

  assert_eq!((seen.version.as_str(), seen.verdict.state.as_str()), ("1.0.0", "clean"));
  assert_eq!((seen.kind.as_str(), seen.name.as_str(), seen.file_count), ("skill", "minutes", 1));
  assert_eq!(seen.source_hash.len(), 64);

  let minutes = shown(&stood, &teammate, "minutes").await;

  // No supervisor of the reader's can be asked yet, so nothing is reviewed and nothing is kept.
  let unreviewed = catalogue_registry::install(ground, &teammate, hub, &minutes).await;

  assert!(
    matches!(&unreviewed, Err(Fault::BadRequest(why)) if why.contains("not reviewed")),
    "{unreviewed:?}"
  );

  crate::support::rows::supervisor(
    &ground.db,
    "reviewer-own",
    &[
      ("owner_account", TEAMMATE.into()),
      ("provider", "deepseek".into()),
      ("model", "deepseek-flash".into()),
    ],
  )
  .await;
  crate::support::rows::own_key(&ground.db, TEAMMATE, "deepseek").await;

  // Each refusal keeps nothing.
  for (slug, why) in [("tampered", "does not match the hash"), ("binary", "is no text file")] {
    let refused = catalogue_registry::preview(ground, &teammate, hub, &pick(slug)).await;

    assert!(
      matches!(&refused, Err(Fault::BadRequest(said)) if said.contains(why)),
      "{slug}: {refused:?}"
    );
  }

  for (slug, why) in [("blocked", "flagged as malware"), ("doubtful", "the review refused")] {
    let asked = shown(&stood, &teammate, slug).await;
    let refused = catalogue_registry::install(ground, &teammate, hub, &asked).await;

    assert!(
      matches!(&refused, Err(Fault::Forbidden(said)) if said.contains(why)),
      "{slug}: {refused:?}"
    );
  }

  let other = CatalogueRegistryPick {
    source_hash: Some("0".repeat(64)),
    ..minutes.clone()
  };
  let refused = catalogue_registry::install(ground, &teammate, hub, &other).await;

  assert!(
    matches!(&refused, Err(Fault::BadRequest(said)) if said.contains("no longer what was shown")),
    "{refused:?}"
  );

  latest.lock().unwrap().insert("built".to_owned(), "1.0.0+build.1".to_owned());

  let unnamed = catalogue_registry::preview(ground, &teammate, hub, &pick("built")).await;

  assert!(matches!(&unnamed, Err(Fault::BadRequest(said)) if said.contains('+')), "{unnamed:?}");

  let switch = ("catalogue.registry.clawhub.attached".to_owned(), "unit:3".to_owned());

  stood.chain.links.lock().unwrap().insert(switch.clone(), json!(false));

  for off in [
    catalogue_registry::search(ground, &teammate, hub, "minutes", None).await.map(drop),
    catalogue_registry::preview(ground, &teammate, hub, &pick("minutes")).await.map(drop),
    catalogue_registry::install(ground, &teammate, hub, &minutes).await.map(drop),
  ] {
    assert!(matches!(&off, Err(Fault::Forbidden(said)) if said.contains("not attached")), "{off:?}");
  }

  stood.chain.links.lock().unwrap().remove(&switch);
  assert_eq!(brought(&stood, &teammate).await, (0, 0));

  // Past every gate it is installed, pinned to the version and hash shown, its review written on it.
  let installed = catalogue_registry::install(ground, &teammate, hub, &minutes).await.unwrap();
  let origin = installed.registry_origin.clone().expect("the copy came from a registry");

  assert_eq!(installed.targets, vec![json!({ "person": TEAMMATE })]);
  assert_eq!(installed.installed.as_ref().unwrap().version, "1.0.0");
  assert_eq!((origin.registry.as_str(), origin.publisher.as_str()), ("clawhub", "team"));
  assert_eq!(Some(&origin.source_hash), minutes.source_hash.as_ref());
  assert_eq!(installed.versions[0].source_hash, origin.source_hash);
  assert_eq!(installed.review.state, "written");
  assert!(!origin.waiting);

  // Another publisher's skill of the same name would take the item's place.
  let namesake = shown(&stood, &teammate, "namesake").await;
  let refused = catalogue_registry::install(ground, &teammate, hub, &namesake).await;

  assert!(
    matches!(&refused, Err(Fault::BadRequest(said)) if said.contains("would overwrite")),
    "{refused:?}"
  );

  // Let go and taken again, the version the catalogue already holds is installed as it stands.
  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();

  let again = catalogue_registry::install(ground, &teammate, hub, &minutes).await.unwrap();

  assert_eq!(again.versions.len(), 1);
  assert!(again.installed.is_some());

  // A newer version the catalogue cannot name makes no update wait.
  let company = 3;

  latest.lock().unwrap().insert("minutes".to_owned(), "1.0.1+build".to_owned());
  catalogue_registry::look(&ground.db, ground.vars(), company, &installed.id)
    .await
    .unwrap();

  let unkept = catalogue::update(ground, &teammate, &installed.id)
    .await
    .unwrap()
    .registry_origin
    .unwrap();

  assert_eq!((unkept.version.as_str(), unkept.waiting), ("1.0.0", false));

  // A newer version upstream makes an update wait, and the update moves the copy onto it.
  latest.lock().unwrap().insert("minutes".to_owned(), "1.1.0".to_owned());

  catalogue_registry::look(&ground.db, ground.vars(), company, &installed.id)
    .await
    .unwrap();

  let waiting = catalogue::entry(ground, &teammate, &installed.id)
    .await
    .unwrap()
    .registry_origin
    .unwrap();

  assert_eq!((waiting.upstream.as_deref(), waiting.waiting), (Some("1.1.0"), true));

  let updated = catalogue::update(ground, &teammate, &installed.id).await.unwrap();
  let origin = updated.registry_origin.clone().unwrap();

  assert_eq!(updated.installed.as_ref().unwrap().version, "1.1.0");
  assert_eq!((origin.version.as_str(), origin.waiting), ("1.1.0", false));

  // A newer version the review refuses is not shared, and the copy stays.
  latest.lock().unwrap().insert("minutes".to_owned(), "1.2.0".to_owned());

  let refused = catalogue::update(ground, &teammate, &installed.id).await;

  assert!(
    matches!(&refused, Err(Fault::Forbidden(said)) if said.contains("the review refused")),
    "{refused:?}"
  );

  let stayed = catalogue::entry(ground, &teammate, &installed.id).await.unwrap();

  assert_eq!(stayed.installed.unwrap().version, "1.1.0");
  assert_eq!(stayed.versions.len(), 2);
}

// A stand-in of a PC's runner that keeps what it receives and places it as it is: an MCP server's folder as the
// manifest the runner makes for one, an app's as its own.
fn serve_keeping_runner(socket: &Path) {
  use std::io::{BufRead, Write};

  let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();

  std::thread::spawn(move || {
    let mut received: BTreeMap<String, Value> = BTreeMap::new();

    for stream in listener.incoming().flatten() {
      let mut line = String::new();

      if std::io::BufReader::new(&stream).read_line(&mut line).is_err() {
        continue;
      }

      let asked: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
      let answer = if let Some(receive) = asked.get("receive") {
        received.insert(receive["tool"].as_str().unwrap().to_owned(), receive["files"].clone());
        json!({ "t": "received" })
      } else if let Some(place) = asked.get("place") {
        let name = place["tool"].as_str().unwrap();
        let files = &received[name];
        let placed = if files.get("mcp.toml").is_some() {
          let manifest = TRACKER_MANIFEST.split("\n[permissions]").next().unwrap().replace("tracker", name);

          json!({ "tool.toml": manifest, "schemas/list_issues.json": "{\"type\": \"object\"}" })
        } else {
          files.clone()
        };

        json!({ "t": "placed", "version": "v1", "files": placed })
      } else if asked.get("point").is_some() {
        json!({ "t": "pointed", "version": "v1", "kept": [] })
      } else if asked.get("adopt").is_some() {
        json!({ "t": "adopted" })
      } else {
        json!({ "t": "taken" })
      };

      let mut stream = stream;
      let _ = writeln!(stream, "{answer}");
    }
  });
}

impl Stood {
  async fn keeping_pc(&self, person: i64) {
    let node = format!("u{person}pc");
    let socket = self.ground.roots.runner_socket(&node);
    let spec_path = self.ground.roots.spec_path(&node);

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
    serve_keeping_runner(&socket);
  }
}

fn app_item(name: &str) -> Vec<(String, String)> {
  let manifest = format!(
    "[tool]\nname = \"{name}\"\nprotocol = 1\nrun = [\"python3\", \"main.py\"]\n\n[[entry]]\nnamespace = \"my\"\nname = \"{name}\"\ndescription = \"Does it.\"\ninput = \"input.json\"\ncapabilities = [\"my.own\"]\n"
  );

  [
    ("tool.toml", manifest.as_str()),
    ("input.json", r#"{ "type": "object" }"#),
    ("main.py", "print('{}')"),
  ]
  .map(|(path, text)| (format!("apps/{name}/{path}"), text.to_owned()))
  .to_vec()
}

fn skill_item(name: &str) -> Vec<(String, String)> {
  vec![(
    format!("skills/{name}/SKILL.md"),
    format!("---\nname: {name}\ndescription: Says how.\n---\nDo it.\n"),
  )]
}

fn local_mcp(name: &str) -> String {
  format!(
    "[server]\nname = \"{name}\"\ntitle = \"Wire\"\ndescription = \"Carries it.\"\ntransport = \"local\"\ncommand = [\"serve\"]\n"
  )
}

fn mcp_item(name: &str) -> Vec<(String, String)> {
  vec![(format!("mcp/{name}/mcp.toml"), local_mcp(name))]
}

fn bundle_of(plugin: &str, items: &[Vec<(String, String)>]) -> BTreeMap<String, String> {
  items
    .iter()
    .flatten()
    .cloned()
    .chain([("bmo-extension.toml".to_owned(), format!("name = \"{plugin}\"\n"))])
    .collect()
}

// A version of the maker's plugin kept in their company's catalogue and offered to it, as a share leaves it.
async fn keep_plugin(stood: &Stood, name: &str, version: &str, files: &BTreeMap<String, String>) {
  let bundle = stood.home.path().join(format!("{name}-{version}.json"));

  std::fs::write(&bundle, json!({ "files": files }).to_string()).unwrap();
  personal_apps::pocket(
    &stood.ground,
    &[
      "catalogue",
      "share",
      "--company",
      "3",
      "--maker",
      "17",
      "--unit",
      "40",
      "--version",
      version,
      "--targets",
      r#"[{"team": true}]"#,
      "--bundle",
      bundle.to_str().unwrap(),
    ],
  )
  .await
  .unwrap();
  stood
    .chain
    .rules
    .lock()
    .unwrap()
    .insert(format!("app.shared-3-17-{name}.offered"), json!([{ "who": "unit:3", "value": true }]));
}

fn skill_of(stood: &Stood, name: &str) -> Option<agency_server::skills::Held> {
  agency_server::skills::one(&stood.ground.roots.data, &TEAMMATE.to_string(), name)
}

async fn installed_version(stood: &Stood, id: &str) -> Option<String> {
  let teammate = reader(stood, TEAMMATE).await;

  catalogue::entry(&stood.ground, &teammate, id)
    .await
    .unwrap()
    .installed
    .map(|copy| copy.version)
}

#[tokio::test]
async fn a_plugin_is_installed_updated_and_dropped_as_one() {
  let stood = stood().await;
  let ground = &stood.ground;
  let pc = stood.pc(TEAMMATE).await;
  let teammate = reader(&stood, TEAMMATE).await;
  let homed = |name: &str| home_pointer(&stood, TEAMMATE, name).is_some();

  keep_plugin(
    &stood,
    "desk",
    "v1",
    &bundle_of("desk", &[app_item("ledger"), skill_item("ledger-notes")]),
  )
  .await;

  // A name the person already holds places nothing at all.
  agency_server::skills::save(
    ground,
    &TEAMMATE.to_string(),
    "ledger-notes",
    &skill_files("ledger-notes", "Mine."),
  )
  .await
  .unwrap();
  assert!(matches!(
    catalogue::install(ground, &teammate, "17-desk").await,
    Err(Fault::NameTaken(_))
  ));
  assert!(!homed("ledger"), "nothing of the plugin was placed");
  agency_server::skills::remove(ground, &TEAMMATE.to_string(), "ledger-notes")
    .await
    .unwrap();

  catalogue::install(ground, &teammate, "17-desk").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "ledger").unwrap()["app"], "shared-3-17-desk");
  assert!(skill_of(&stood, "ledger-notes").unwrap().received.is_some());

  // A version holding something new waits for the person's word.
  keep_plugin(
    &stood,
    "desk",
    "v2",
    &bundle_of("desk", &[app_item("ledger"), skill_item("ledger-review")]),
  )
  .await;
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert_eq!(installed_version(&stood, "17-desk").await.as_deref(), Some("v1"));
  assert!(catalogue::entry(ground, &teammate, "17-desk").await.unwrap().permissions_grown);

  catalogue::update(ground, &teammate, "17-desk").await.unwrap();
  assert_eq!(installed_version(&stood, "17-desk").await.as_deref(), Some("v2"));
  assert!(skill_of(&stood, "ledger-review").is_some() && skill_of(&stood, "ledger-notes").is_none());

  // An update failing midway keeps the recorded version; what it placed goes with the next that holds it no more.
  let blocked = pc.join(node_link::runner::MY_APPS).join("zz_blocked");

  std::fs::create_dir_all(&blocked).unwrap();
  std::fs::write(blocked.join("main.py"), "mine").unwrap();
  keep_plugin(
    &stood,
    "desk",
    "v3",
    &bundle_of(
      "desk",
      &[app_item("ledger"), app_item("extra"), app_item("zz_blocked"), skill_item("desk-own")],
    ),
  )
  .await;
  assert!(catalogue::update(ground, &teammate, "17-desk").await.is_err());
  assert_eq!(installed_version(&stood, "17-desk").await.as_deref(), Some("v2"));
  assert!(homed("extra"));
  keep_plugin(
    &stood,
    "desk",
    "v4",
    &bundle_of("desk", &[app_item("ledger"), skill_item("ledger-review")]),
  )
  .await;
  catalogue::update(ground, &teammate, "17-desk").await.unwrap();
  assert!(!homed("extra") && homed("ledger"));

  // Dropped whole, the person's own skill of a name another version held left alone.
  agency_server::skills::save(ground, &TEAMMATE.to_string(), "desk-own", &skill_files("desk-own", "Mine."))
    .await
    .unwrap();
  catalogue::uninstall(ground, &teammate, "17-desk").await.unwrap();
  assert!(!homed("ledger") && skill_of(&stood, "ledger-review").is_none());
  assert!(skill_of(&stood, "desk-own").is_some());

  // A first install failing midway takes back what it placed.
  keep_plugin(&stood, "pair", "v1", &bundle_of("pair", &[app_item("extra"), app_item("zz_blocked")])).await;
  assert!(catalogue::install(ground, &teammate, "17-pair").await.is_err());
  assert!(!homed("extra"));
}

// The keys a session of the teammate's supervisor is withheld.
async fn withheld(stood: &Stood) -> std::collections::BTreeSet<String> {
  let file = stood.home.path().join("withheld.json");
  let issued = agency_server::apps::Issued {
    holder: Some(agency_server::attachments::Holder::supervisor("mate-bmo")),
    line: Some("chat".to_owned()),
  };

  agency_server::apps::write_for(&stood.ground, &file, &TEAMMATE.to_string(), &issued).await;
  agency_server::apps::read(&file).unwrap().apps.unwrap()
}

async fn attach(stood: &Stood, server: &str) {
  sea_orm::ConnectionTrait::execute_unprepared(
    &stood.ground.db,
    &format!(
      r#"INSERT INTO "agent_attachments" VALUES ('21', 'supervisor', 'mate-bmo', 'mcp', '{server}', 1)"#
    ),
  )
  .await
  .unwrap();
}

#[tokio::test]
async fn a_plugins_mcp_server_stands_under_its_own_key_and_goes_off_with_the_plugin() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.keeping_pc(TEAMMATE).await;

  let teammate = reader(&stood, TEAMMATE).await;

  keep_plugin(
    &stood,
    "switchboard",
    "v1",
    &bundle_of("switchboard", &[app_item("board"), mcp_item("wire")]),
  )
  .await;
  catalogue::install(ground, &teammate, "17-switchboard").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "board").unwrap()["app"], "shared-3-17-switchboard");
  assert_eq!(home_pointer(&stood, TEAMMATE, "wire").unwrap()["app"], "part-21-wire");

  // A server nobody attached is withheld by its own key, which leaves the plugin's app standing.
  assert_eq!(withheld(&stood).await, ["part-21-wire".to_owned()].into());
  attach(&stood, "wire").await;
  assert!(withheld(&stood).await.is_empty());

  // The plugin switched off takes the attached server with it.
  stood
    .chain
    .links
    .lock()
    .unwrap()
    .insert(("app.shared-3-17-switchboard.on".to_owned(), "person:21".to_owned()), json!(false));
  assert_eq!(
    withheld(&stood).await,
    ["part-21-wire".to_owned(), "shared-3-17-switchboard".to_owned()].into()
  );
}

#[tokio::test]
async fn an_mcp_server_shared_alone_keeps_its_connection_as_it_moves_into_a_plugin() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.keeping_pc(TEAMMATE).await;

  let teammate = reader(&stood, TEAMMATE).await;

  keep_plugin(&stood, "relay", "v1", &BTreeMap::from([("mcp.toml".to_owned(), local_mcp("relay"))])).await;
  catalogue::install(ground, &teammate, "17-relay").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "relay").unwrap()["app"], "shared-3-17-relay");
  attach(&stood, "relay").await;
  assert!(withheld(&stood).await.is_empty());

  keep_plugin(&stood, "relay", "v2", &bundle_of("relay", &[mcp_item("relay")])).await;
  catalogue::update(ground, &teammate, "17-relay").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "relay").unwrap()["app"], "part-21-relay");
  assert!(withheld(&stood).await.is_empty(), "the attachment reaches it under its new key");
  catalogue::uninstall(ground, &teammate, "17-relay").await.unwrap();
  assert!(home_pointer(&stood, TEAMMATE, "relay").is_none());
}

#[test]
fn each_item_of_a_plugin_is_reviewed_on_its_own_files_and_the_memory_pack_beside_them() {
  let part = |kind: &str, name: &str, path: &str| catalogue::Part {
    kind: kind.to_owned(),
    name: name.to_owned(),
    path: path.to_owned(),
    ..Default::default()
  };
  let files = BTreeMap::from([
    ("apps/board/main.py".to_owned(), "print('board')".to_owned()),
    ("skills/how/SKILL.md".to_owned(), "Do it.".to_owned()),
    ("memory.toml".to_owned(), "[[memory]]".to_owned()),
  ]);
  let parts = [part("app", "board", "apps/board"), part("skill", "how", "skills/how")];
  let inputs = catalogue::review_inputs(&parts, &Asks::default(), 1, &files);

  assert_eq!(inputs.len(), 3);
  assert!(inputs[0].1.contains("=== main.py ===") && !inputs[0].1.contains("SKILL.md"));
  assert!(inputs[1].1.contains("=== SKILL.md ===") && !inputs[1].1.contains("main.py"));
  assert!(inputs[2].1.contains("=== memory.toml ===") && inputs[2].1.contains("leaves 1 lesson "));
}

#[tokio::test]
async fn a_recalled_plugins_skill_goes_with_no_pc_and_an_adopted_one_is_the_persons_own() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.keeping_pc(TEAMMATE).await;

  let teammate = reader(&stood, TEAMMATE).await;
  let voice = vec![(
    "personas/voice/persona.md".to_owned(),
    "---\nname: voice\ndescription: Speaks.\n---\nSpeak plainly.\n".to_owned(),
  )];

  keep_plugin(
    &stood,
    "kit",
    "v1",
    &bundle_of("kit", &[app_item("kit_app"), skill_item("kit-skill"), voice]),
  )
  .await;
  catalogue::install(ground, &teammate, "17-kit").await.unwrap();
  assert_eq!(pieces(ground, "21").await[0].0, "shared-3-17-kit/persona/voice");

  catalogue::adopt(ground, &teammate, "17-kit").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "kit_app").unwrap()["app"], Value::Null);
  assert_eq!(skill_of(&stood, "kit-skill").unwrap().origin(), "own");
  assert!(pieces(ground, "21").await.is_empty());
  assert!(installed_version(&stood, "17-kit").await.is_none());

  keep_plugin(&stood, "bag", "v1", &bundle_of("bag", &[app_item("bag_app"), skill_item("bag-skill")]))
    .await;
  catalogue::install(ground, &teammate, "17-bag").await.unwrap();
  stood
    .chain
    .links
    .lock()
    .unwrap()
    .insert(("app.shared-3-17-bag.offered".to_owned(), "unit:40".to_owned()), json!(false));
  sea_orm::ConnectionTrait::execute_unprepared(
    &ground.db,
    r#"DELETE FROM "person_nodes" WHERE "owner_account" = '21'"#,
  )
  .await
  .unwrap();
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert!(skill_of(&stood, "bag-skill").is_none());
  assert!(home_pointer(&stood, TEAMMATE, "bag_app").is_none());
}

#[tokio::test]
async fn a_plugin_of_the_makers_items_gains_and_loses_them_under_one_record() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker = reader(&stood, MAKER).await;
  let teammate = reader(&stood, TEAMMATE).await;

  skills_at_home(&stood, MAKER, &["tidy-notes", "sort-mail"]).await;

  // The first form of the ask, and then the same plugin with a second item: one record.
  let alone = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let both = share_skills(ground, &maker, "tidy-notes", &["tidy-notes", "sort-mail"]).await.unwrap();

  assert_eq!(both.id, alone.id);
  assert_eq!((&both.title, &both.description), (&alone.title, &alone.description));
  assert_eq!(both.kind, "plugin");
  assert_eq!(held_parts(&both), [("skill", "sort-mail"), ("skill", "tidy-notes")]);
  assert_eq!(both.versions.len(), 2);

  let fewer = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();

  assert_eq!(fewer.id, alone.id);
  assert_eq!(held_parts(&fewer), [("skill", "tidy-notes")]);
  assert_eq!(fewer.parts[0].path, "skills/tidy-notes", "a plugin filed in folders stays so");

  // A copy installed from somebody's plugin is not the holder's to share, alone or among their own.
  catalogue::install(ground, &teammate, &alone.id).await.unwrap();
  skills_at_home(&stood, TEAMMATE, &["sort-mail"]).await;

  for asked in [&["tidy-notes"][..], &["sort-mail", "tidy-notes"]] {
    assert!(matches!(share_skills(ground, &teammate, "mine", asked).await, Err(Fault::Forbidden(_))));
  }

  assert!(matches!(
    share_skills(ground, &maker, "twice", &["sort-mail", "sort-mail"]).await,
    Err(Fault::BadRequest(_))
  ));
}

#[tokio::test]
async fn a_listing_is_set_by_the_owner_alone_with_no_new_version() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker = reader(&stood, MAKER).await;
  let teammate = reader(&stood, TEAMMATE).await;
  let edit: CatalogueListingEdit = serde_json::from_value(json!({
    "language": "en", "category": "utilities", "details": "Keeps notes in order.", "developer": null,
  }))
  .unwrap();

  skills_at_home(&stood, MAKER, &["tidy-notes"]).await;

  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let owner = |person: i64| {
    Tuple::new(Subject::User(person), Relation::Owner, Kind::Plugin.object(format!("3-{}", shared.id)))
  };

  assert!(shared.may.text && stood.relations.written().contains(&owner(MAKER)));
  assert!(!catalogue::entry(ground, &teammate, &shared.id).await.unwrap().may.text);
  assert!(matches!(
    catalogue::set_listing(ground, &teammate, &shared.id, &edit).await,
    Err(Fault::Forbidden(_))
  ));

  let listed = catalogue::set_listing(ground, &maker, &shared.id, &edit).await.unwrap();

  assert_eq!(listed.listing.category.as_deref(), Some("utilities"));
  assert_eq!(listed.versions.len(), 1);

  let filled = catalogue::fill_languages(ground, &maker, &shared.id, |language, text| async move {
    Ok(format!("{language}: {text}"))
  })
  .await
  .unwrap();

  assert_eq!(
    filled.listing.details.get("ja").map(String::as_str),
    Some("Japanese: Keeps notes in order.")
  );

  // While the account service does not answer, the catalogue is listed and nothing of it is set.
  stood.relations.answering(false);

  let silent = catalogue::list(ground, &maker).await.unwrap();

  assert!(silent.apps.iter().any(|app| app.id == shared.id && !app.may.text));
  assert!(matches!(
    catalogue::set_listing(ground, &maker, &shared.id, &edit).await,
    Err(Fault::Unchecked)
  ));

  stood.relations.answering(true);

  // Passed on, the plugin is the new owner's to set and the old one's no more.
  personal_apps::pocket(ground, &["catalogue", "pass", "--company", "3", "--from", "17", "--to", "21"])
    .await
    .unwrap();
  catalogue::list(ground, &teammate).await.unwrap();

  let written = stood.relations.written();

  assert!(written.contains(&owner(TEAMMATE)) && !written.contains(&owner(MAKER)));
  assert!(catalogue::set_listing(ground, &teammate, &shared.id, &edit).await.is_ok());
  assert!(matches!(
    catalogue::set_listing(ground, &maker, &shared.id, &edit).await,
    Err(Fault::Forbidden(_))
  ));
}

#[tokio::test]
async fn a_repository_of_several_skills_installs_as_one_plugin_and_its_hook_is_left_out() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let files: BTreeMap<String, String> = skill_item("plan-work")
    .into_iter()
    .chain(skill_item("test-first"))
    .chain([("hooks/hooks.json".to_owned(), r#"{ "hooks": { "SessionStart": [] } }"#.to_owned())])
    .collect();

  repository(&base, "team", "powers", &files);

  let stood = stood_with(BTreeMap::from([(
    "BMO_CATALOGUE_GITHUB_BASE".to_owned(),
    base.to_string_lossy().into_owned(),
  )]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;
  let preview = catalogue_github::preview(ground, "team/powers").await.unwrap();
  let left: Vec<&str> = preview.left_out.iter().map(|one| one.name.as_str()).collect();

  assert_eq!((preview.name.as_str(), preview.parts.len()), ("powers", 2));
  assert_eq!(left, ["SessionStart"]);

  let installed = catalogue_github::install(ground, &teammate, "team/powers", None).await.unwrap();

  assert_eq!(installed.name, "powers");
  assert_eq!(held_parts(&installed), [("skill", "plan-work"), ("skill", "test-first")]);
  assert!(skill_of(&stood, "plan-work").is_some() && skill_of(&stood, "test-first").is_some());

  let at_home = ground.roots.data.join(format!("agency/skills/{TEAMMATE}"));

  assert!(!at_home.join("hooks").exists());
  assert!(!at_home.join("plan-work/hooks").exists() && !at_home.join("test-first/hooks").exists());
}
