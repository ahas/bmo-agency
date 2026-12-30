//! The skills and MCP servers an account attaches to its agents (docs/person-nodes.md, 「Attaching skills and MCP
//! servers」): the account's holders and what each line takes; a holder's lists set whole, refused on a line that
//! takes none of a kind, for a holder or an item not the account's; an attached skill placed in its own agent's plugin
//! alone, and a supervisor's own plugin; a launch placing attached skills on a line that takes none refused; and the
//! keys of the account's MCP servers each record withholds, by its holder and its line, and every one, the attached
//! among them, where what is attached cannot be known; agency's own record of them made to agree with the tool host's
//! listing; attached skills placed whole or not at all; and the built-ins each holder is handed, listed with whether it
//! uses each, set whole, held off its plugin and its runs' MCP tools, and refused where a declaration holds them
//! (「Built-in skills and MCP tools」). The tool host's registry and catalogue stand in as files
//! the test writes.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use agency_server::apps;
use agency_server::apps::{Issued, Withheld};
use agency_server::attachments;
use agency_server::attachments::Holder;
use agency_server::lines::Trees;
use agency_server::lines::worker::role_run;
use agency_server::personal_apps;
use agency_server::places::Ground;
use agency_server::role_agents;
use agency_server::role_agents::{Group, composed_as};
use axum::http::StatusCode;
use serde_json::json;

use crate::support::common::executable;
use crate::support::grounds::seeded_with;
use crate::support::rows::room_settings;
use crate::support::scratch::Scratch;

// The tool host standing in: an owner's personal tools and a company's catalogue read from files the test writes.
const POCKET: &str = r#"#!/usr/bin/env python3
import json, os, sys
args = sys.argv[1:]
root = args[args.index("--data-root") + 1]
def opt(name):
    return args[args.index(name) + 1] if name in args else None
def held(name):
    file = os.path.join(root, "stand-in", name + ".json")
    return open(file).read() if os.path.exists(file) else "[]"
if args[2] == "list":
    print(held("owner-" + opt("--owner")))
elif args[2] == "extension" and args[3] == "list":
    print(held("extensions"))
elif args[2] == "catalogue" and args[3] == "list":
    print(json.dumps({"apps": json.loads(held("catalogue-" + opt("--company"))), "seenAt": None}))
else:
    sys.stderr.write("bmo-pocket: no verb here\n"); sys.exit(2)
"#;

const ACCOUNT: &str = "40";
const ADMINISTRATOR: &str = "1";

struct Stood {
  _scratch: Scratch,
  home: tempfile::TempDir,
  ground: Ground,
}

impl Stood {
  fn data(&self) -> &Path {
    &self.ground.roots.data
  }

  fn stand_in(&self, name: &str, value: serde_json::Value) {
    let folder = self.data().join("stand-in");

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{name}.json")), value.to_string()).unwrap();
  }

  // The ground again, its account service standing in on a loopback port of its own: no app among the kinds it
  // lists, and every kind resolving true, so a person's file names their MCP servers alone and keeps the network
  // and secrets.
  async fn with_chain(&self) -> Ground {
    self.with_chain_blocking(None).await
  }

  // The same, the organisation offering one app and keeping it from everybody where one is named.
  async fn with_chain_blocking(&self, blocked: Option<&'static str>) -> Ground {
    self.chained(blocked, None).await
  }

  // The same, `maintainer` alone having the maintainer's switch on where one is named, else everybody.
  async fn chained(&self, blocked: Option<&'static str>, maintainer: Option<&'static str>) -> Ground {
    let kinds: Vec<serde_json::Value> =
      blocked.iter().map(|app| json!({ "key": format!("app.{app}.offered") })).collect();
    let app = axum::Router::new()
      .route(
        "/chain/kinds",
        axum::routing::get(move || async move { axum::Json(json!({ "kinds": kinds })) }),
      )
      .route(
        "/chain/kinds/{key}/resolve",
        axum::routing::get(
          move |axum::extract::Path(key): axum::extract::Path<String>,
                axum::extract::Query(asked): axum::extract::Query<HashMap<String, String>>| async move {
            let kept = blocked.is_some_and(|app| key.starts_with(&format!("app.{app}.")));
            let other = key == "agency.maintainer"
              && maintainer.is_some_and(|person| asked.get("person").is_none_or(|one| one != person));

            axum::Json(json!({ "value": !kept && !other }))
          },
        ),
      );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let variables = BTreeMap::from([
      ("WEB_ADDRESS".to_owned(), address),
      ("WEB_TOKEN".to_owned(), "chain-token".to_owned()),
      (
        personal_apps::POCKET_VARIABLE.to_owned(),
        self.home.path().join("fake-pocket").to_string_lossy().into_owned(),
      ),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ]);

    crate::support::grounds::ground_with(self.ground.db.clone(), self.home.path(), &variables)
  }

  // A skill of the account's own, written as a save leaves it.
  fn skill(&self, account: &str, name: &str) {
    let folder = agency_server::skills::folder_of(self.data(), account).join(name);

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
      folder.join("SKILL.md"),
      format!("---\nname: {name}\ndescription: Does {name}.\n---\nDo {name}.\n"),
    )
    .unwrap();
    std::fs::write(folder.join(".version"), "1-aaaaaa").unwrap();
  }
}

async fn stood() -> Stood {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let pocket = home.path().join("fake-pocket");

  executable(&pocket, POCKET);

  let variables = BTreeMap::from([
    (personal_apps::POCKET_VARIABLE.to_owned(), pocket.to_string_lossy().into_owned()),
    ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
  ]);
  let ground = seeded_with(scratch.db(), home.path(), &variables).await;

  crate::support::relations::Stub::on(scratch.db(), &home.path().join("data"))
    .await
    .admin(ADMINISTRATOR.parse().unwrap());
  scratch
    .run(
      &format!(
        r#"INSERT INTO "supervisors" ("name", "label", "owner_account", "session_scope", "prompt_shape", "created_at", "updated_at")
           VALUES ('forty-bmo', 'Forty''s BMO', {ACCOUNT}, 'agent', 'pieces', 1, 1)"#
      ),
      vec![],
    )
    .await;

  // Two agents of the coder role, on the worker line, and one of the voyager role, on the search line.
  for (name, role) in [("coder-u40", "coder"), ("coder-u40-02", "coder"), ("voyager-u40", "voyager")] {
    let mut agent = role_agents::of_role(scratch.db(), role).await.unwrap().remove(0);

    agent.name = name.to_owned();
    agent.owner_account = Some(ACCOUNT.parse().unwrap());
    agent.skills = None;
    role_agents::write(scratch.db(), &agent).await.unwrap();
  }

  Stood {
    _scratch: scratch,
    home,
    ground,
  }
}

#[tokio::test]
async fn a_holder_s_lists_are_set_whole_and_refused_where_its_line_takes_none() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.skill(ACCOUNT, "tidy");

  let listed = attachments::listing(ground, ACCOUNT).await.unwrap();
  let names: Vec<(&str, &str, bool, bool)> = listed
    .holders
    .iter()
    .map(|holder| (holder.kind.as_str(), holder.name.as_str(), holder.takes.skills, holder.takes.mcp))
    .collect();

  assert_eq!(
    names,
    [
      ("supervisor", "forty-bmo", true, true),
      ("agent", "coder-u40", true, true),
      ("agent", "coder-u40-02", true, true),
      ("agent", "voyager-u40", false, false),
    ]
  );
  assert_eq!(listed.skills.iter().map(|skill| skill.name.as_str()).collect::<Vec<_>>(), ["tidy"]);
  assert_eq!(listed.skills[0].origin, "own");

  let set = attachments::set(ground, ACCOUNT, ("agent", "coder-u40"), &["tidy".to_owned()], &[])
    .await
    .unwrap();

  assert_eq!(set.skills, ["tidy"]);
  assert_eq!(
    attachments::holders_of(&ground.db, ACCOUNT, "skill", "tidy").await.unwrap(),
    ["coder-u40"]
  );

  let refused = |result: Result<_, agency_server::control::Refused>| {
    let refused = result.unwrap_err();

    (refused.status, refused.code())
  };

  assert_eq!(
    refused(attachments::set(ground, ACCOUNT, ("agent", "voyager-u40"), &["tidy".to_owned()], &[]).await),
    (StatusCode::CONFLICT, "line-takes-none".to_owned())
  );
  assert_eq!(
    refused(attachments::set(ground, ACCOUNT, ("agent", "nobody"), &[], &[]).await),
    (StatusCode::NOT_FOUND, "not-found".to_owned())
  );
  assert_eq!(
    refused(attachments::set(ground, ACCOUNT, ("agent", "coder-u40"), &["missing".to_owned()], &[]).await),
    (StatusCode::NOT_FOUND, "not-found".to_owned())
  );

  // An agent of no account is no account's holder, an administrator's no more than another's.
  let deployment_s = role_agents::of_role(&ground.db, "coder")
    .await
    .unwrap()
    .into_iter()
    .find(|agent| agent.owner_account.is_none())
    .unwrap()
    .name;

  assert_eq!(
    refused(attachments::set(ground, ACCOUNT, ("agent", &deployment_s), &[], &[]).await),
    (StatusCode::FORBIDDEN, "forbidden".to_owned())
  );
  assert!(
    !attachments::listing(ground, ADMINISTRATOR)
      .await
      .unwrap()
      .holders
      .iter()
      .any(|holder| holder.name == deployment_s)
  );

  // Set again whole, the list empties.
  attachments::set(ground, ACCOUNT, ("agent", "coder-u40"), &[], &[]).await.unwrap();
  assert!(attachments::holders_of(&ground.db, ACCOUNT, "skill", "tidy").await.unwrap().is_empty());
}

// A list a person lays over a role is placed for their own seat, never in the plugin every other run of the role
// shares.
#[tokio::test]
async fn the_skills_a_person_lays_over_a_role_stand_in_their_own_seat_s_plugin_alone() {
  let stood = stood().await;
  let ground = &stood.ground;
  let trees = Trees::of(ground);
  let plain = role_run(ground, &trees, "coder", None, None, "claude-opus-5-5", "/work", "claude-code")
    .await
    .unwrap()
    .plugin_dir;
  let held = agency_server::lines::agent_plugin::held_in(&plain);

  assert!(held.len() > 1, "{held:?}");
  stood
    ._scratch
    .run(
      r#"INSERT INTO "role_layers" ("role", "account", "skills", "updated_at") VALUES ('coder', $1, $2, 0)"#,
      vec![ACCOUNT.parse::<i64>().unwrap().into(), serde_json::json!([held[0]]).to_string().into()],
    )
    .await;

  let own = composed_as(
    "coder-u40".to_owned(),
    role_run(ground, &trees, "coder", None, None, "claude-opus-5-5", "/work", "claude-code"),
  )
  .await
  .unwrap()
  .plugin_dir;
  let shared = role_run(ground, &trees, "coder", None, None, "claude-opus-5-5", "/work", "claude-code")
    .await
    .unwrap()
    .plugin_dir;

  assert!(own.ends_with("role-agents/coder-u40/plugin"), "{}", own.display());
  assert_eq!(agency_server::lines::agent_plugin::held_in(&own), held[..1]);
  assert_eq!(agency_server::lines::agent_plugin::held_in(&shared), held);
}

// A skill kept for maintainers is handed and listed to a maintainer alone, from a plugin no other run shares.
#[tokio::test]
async fn a_skill_kept_for_maintainers_reaches_a_maintainer_s_runs_alone() {
  const OTHER: &str = "41";
  const KEPT: &str = "bmo-warm-prefix";
  const OPEN: &str = "bmo-code-clean";

  let stood = stood().await;
  let mut other = role_agents::named(&stood.ground.db, "coder-u40-02").await.unwrap().unwrap();

  other.owner_account = Some(OTHER.parse().unwrap());
  role_agents::write(&stood.ground.db, &other).await.unwrap();

  let ground = &stood.chained(None, Some(ACCOUNT)).await;
  let trees = Trees::of(ground);
  let run = |agent: Option<&'static str>| {
    let trees = &trees;

    async move {
      let run = role_run(ground, trees, "coder", None, None, "claude-opus-5-5", "/work", "claude-code");
      let run = match agent {
        Some(agent) => composed_as(agent.to_owned(), run).await,
        None => run.await,
      };
      let plugin = run.unwrap().plugin_dir;

      (agency_server::lines::agent_plugin::held_in(&plugin), plugin)
    }
  };
  let holds = |held: &[String]| held.iter().any(|name| name == KEPT);

  for listed in [false, true] {
    if listed {
      for account in [ACCOUNT, OTHER] {
        stood
          ._scratch
          .run(
            r#"INSERT INTO "role_layers" ("role", "account", "skills", "updated_at") VALUES ('coder', $1, $2, 0)"#,
            vec![account.parse::<i64>().unwrap().into(), json!([KEPT, OPEN]).to_string().into()],
          )
          .await;
      }
    }

    let (shared, _) = run(None).await;
    let (on, own) = run(Some("coder-u40")).await;
    let (off, _) = run(Some("coder-u40-02")).await;

    assert!(holds(&on) && own.ends_with("role-agents/coder-u40/plugin"), "{on:?} {}", own.display());
    assert!(!holds(&off) && off.iter().any(|name| name == OPEN), "{off:?}");
    assert_eq!(run(None).await.0, shared);
  }

  for (account, agent, listed) in [(ACCOUNT, "coder-u40", true), (OTHER, "coder-u40-02", false)] {
    let list = attachments::listing(ground, account).await.unwrap();
    let holder = list.holders.iter().find(|holder| holder.name == agent).unwrap();

    assert_eq!(holder.built_in.skills.iter().any(|skill| skill.name == KEPT), listed, "{agent}");
  }

  // A save by a person who is shown no kept skill leaves the ones their agent's own list holds.
  let mut other = role_agents::named(&ground.db, "coder-u40-02").await.unwrap().unwrap();

  other.skills = Some(vec![KEPT.to_owned(), OPEN.to_owned()]);
  role_agents::write(&ground.db, &other).await.unwrap();
  attachments::set_built_in(ground, OTHER, ("agent", "coder-u40-02"), &built_in_set(&[], &[]))
    .await
    .unwrap();

  let saved = role_agents::named(&ground.db, "coder-u40-02").await.unwrap().unwrap();

  assert_eq!(saved.skills.unwrap(), [KEPT]);
}

// "the carries-manifest assembly includes an attached skill only for its agent"
#[tokio::test]
async fn an_attached_skill_reaches_its_own_agent_s_plugin_alone() {
  let stood = stood().await;
  let ground = &stood.ground;
  let trees = Trees::of(ground);

  stood.skill(ACCOUNT, "tidy");
  attachments::set(ground, ACCOUNT, ("agent", "coder-u40"), &["tidy".to_owned()], &[])
    .await
    .unwrap();
  attachments::set(ground, ACCOUNT, ("supervisor", "forty-bmo"), &["tidy".to_owned()], &[])
    .await
    .unwrap();

  let run_as = |agent: &'static str| {
    let (ground, trees) = (ground, &trees);

    composed_as(
      agent.to_owned(),
      role_run(ground, trees, "coder", None, None, "claude-opus-5-5", "/work", "claude-code"),
    )
  };
  let attached = run_as("coder-u40").await.unwrap().plugin_dir;
  let other = run_as("coder-u40-02").await.unwrap().plugin_dir;

  assert!(attached.join("skills/tidy/SKILL.md").is_file(), "{}", attached.display());
  assert!(attached.ends_with("role-agents/coder-u40/plugin"));
  assert!(!other.join("skills/tidy").exists(), "{}", other.display());

  // The role's own skills stand beside it.
  let role_skills = agency_server::lines::agent_plugin::held_in(&other);

  for skill in &role_skills {
    assert!(attached.join("skills").join(skill).is_dir(), "{skill}");
  }

  // A supervisor's plugin of its own holds agency's own skills and those attached to it; one holding none
  // attached, agency's own alone.
  let plugin = attachments::supervisor_plugin(ground, "forty-bmo", "forty-bmo").await.unwrap().unwrap();

  assert!(plugin.join("skills/tidy/SKILL.md").is_file());
  assert!(plugin.join("skills/bmo-agency/SKILL.md").is_file());
  assert!(plugin.join(".claude-plugin/plugin.json").is_file());
  assert!(plugin.ends_with("supervisor-skills/forty-bmo/plugin"));

  let bare = attachments::supervisor_plugin(ground, "nobody-bmo", "nobody-bmo")
    .await
    .unwrap()
    .unwrap();

  assert_eq!(agency_server::lines::agent_plugin::held_in(&bare), ["bmo-agency", "bmo-drawing"]);
}

// "one attached under the name of an own skill is left out and said in the log": the release's text stands
// (docs/supervisors.md, 「The skills it is handed」).
#[tokio::test]
async fn a_skill_attached_under_an_own_skill_s_name_never_stands_in_for_it() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.skill(ACCOUNT, "bmo-agency");
  attachments::set(ground, ACCOUNT, ("supervisor", "forty-bmo"), &["bmo-agency".to_owned()], &[])
    .await
    .unwrap();

  let plugin = attachments::supervisor_plugin(ground, "forty-bmo", "forty-bmo").await.unwrap().unwrap();
  let released =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/skills/bmo-agency/SKILL.md")).unwrap();

  assert_eq!(std::fs::read_to_string(plugin.join("skills/bmo-agency/SKILL.md")).unwrap(), released);
}

// "a launch asked to place attached skills on a line that takes none is refused"
#[tokio::test]
async fn attached_skills_on_a_line_that_takes_none_are_refused() {
  let stood = stood().await;
  let ground = &stood.ground;
  let tidy = vec![("tidy".to_owned(), stood.data().join("tidy"))];

  for line in ["search", "browse", "plain", "gate", "translate"] {
    let refused = attachments::place_on(line, "an agent", tidy.clone()).unwrap_err();

    assert_eq!(refused.code, "line-takes-none", "{line}");
    assert!(attachments::place_on(line, "an agent", Vec::new()).unwrap().is_empty(), "{line}");
  }

  for line in ["worker", "chat"] {
    assert_eq!(attachments::place_on(line, "an agent", tidy.clone()).unwrap(), tidy, "{line}");
  }

  // A row standing for a holder whose line takes none: its launch is refused, never placed.
  stood.skill(ACCOUNT, "tidy");
  sea_orm::ConnectionTrait::execute_unprepared(
    &ground.db,
    r#"INSERT INTO "agent_attachments" VALUES ('40', 'agent', 'voyager-u40', 'skill', 'tidy', 1)"#,
  )
  .await
  .unwrap();
  assert!(
    attachments::attached_skills(ground, "search", &Holder::agent("voyager-u40"))
      .await
      .is_err()
  );
}

// "every record's withheld-apps file names the key of every MCP server of the record's account not attached to its
// holder, and every one where its line takes none; the administrator's names those alone, personal both true"
#[tokio::test]
async fn each_record_withholds_the_mcp_servers_its_holder_is_not_attached_to() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.stand_in(
    "owner-40",
    json!([
      { "name": "tracker", "app": "own-40-tracker", "entries": [{ "name": "my/list_issues", "title": "Issues" }] },
      { "name": "files", "app": "shared-3-17-files", "entries": [] },
      { "name": "weekly", "app": "shared-3-17-weekly", "entries": [] },
      { "name": "notes", "entries": [] },
    ]),
  );
  stood.stand_in(
    "catalogue-3",
    json!([
      { "id": "17-files", "kind": "mcp", "key": "shared-3-17-files", "name": "files", "title": "Files",
        "titles": { "en": "Files" }, "description": "", "maker": "17", "owner": "17", "unit": "40", "targets": [],
        "versions": [] },
      { "id": "17-weekly", "key": "shared-3-17-weekly", "name": "weekly", "title": "Weekly", "description": "",
        "maker": "17", "owner": "17", "unit": "40", "targets": [], "versions": [] },
    ]),
  );

  let items: Vec<(String, bool)> = attachments::mcp_items(ground, ACCOUNT, true)
    .await
    .unwrap()
    .into_iter()
    .map(|item| (item.name, item.own))
    .collect();

  assert_eq!(
    items,
    [("tracker".to_owned(), true), ("files".to_owned(), false)],
    "an app is no MCP server"
  );

  attachments::set(ground, ACCOUNT, ("agent", "coder-u40"), &[], &["tracker".to_owned()])
    .await
    .unwrap();

  let withheld = |holder: Option<Holder>, line: &'static str| async move {
    let withheld = attachments::withheld_mcp(ground, ACCOUNT, holder.as_ref(), Some(line), None)
      .await
      .unwrap();

    assert_eq!(withheld.why, None, "what is attached was known");
    withheld.keys
  };
  let both = ["own-40-tracker".to_owned(), "shared-3-17-files".to_owned()].into();

  assert_eq!(
    withheld(Some(Holder::agent("coder-u40")), "worker").await,
    ["shared-3-17-files".to_owned()].into()
  );
  assert_eq!(withheld(Some(Holder::agent("coder-u40-02")), "worker").await, both);
  assert_eq!(withheld(Some(Holder::supervisor("forty-bmo")), "chat").await, both);
  assert_eq!(withheld(Some(Holder::agent("coder-u40")), "search").await, both, "the line takes none");
  assert_eq!(withheld(None, "worker").await, both, "a record naming no holder");

  // The account's file names its MCP servers alone, and keeps the network and secrets its chain allows.
  stood.stand_in("owner-1", json!([{ "name": "tracker", "app": "own-1-tracker", "entries": [] }]));

  let file = stood.data().join("withheld.json");
  let issued = Issued {
    holder: Some(Holder::supervisor("forty-bmo")),
    line: Some("chat".to_owned()),
    place: None,
  };

  apps::write_for(&stood.with_chain().await, &file, ADMINISTRATOR, &issued).await;

  let written: Withheld = apps::read(&file).unwrap();

  assert_eq!(written.apps, Some(["own-1-tracker".to_owned()].into()));
  assert!(written.personal.network && written.personal.secrets);
  assert_eq!(written.holder, issued.holder);
  assert_eq!(written.attached, None, "nothing attached was withheld for want of knowing");
}

// The tool host's listing of an account's personal tools, standing in as text that does not read.
fn listing_unread(stood: &Stood, account: &str) {
  std::fs::write(stood.data().join("stand-in").join(format!("owner-{account}.json")), "not a listing")
    .unwrap();
}

// "agency keeps its own record of each account's MCP servers, made to agree with the tool host's listing where it
// reads: every server listed written, a row whose key no listed tool stands under taken away"
#[tokio::test]
async fn the_record_of_the_mcp_servers_is_made_to_agree_with_the_listing() {
  let stood = stood().await;
  let ground = &stood.ground;

  attachments::record_server(&ground.db, ACCOUNT, "gone", "own-40-gone").await.unwrap();
  attachments::record_server(&ground.db, ACCOUNT, "files", "shared-3-17-files")
    .await
    .unwrap();
  stood.stand_in(
    "owner-40",
    json!([
      { "name": "tracker", "app": "own-40-tracker", "entries": [] },
      { "name": "files", "app": "shared-3-17-files", "entries": [] },
    ]),
  );

  // The catalogue holds no record of the shared key: the listing alone cannot class it, so its row stands.
  let withheld = attachments::withheld_mcp(ground, ACCOUNT, None, Some("worker"), None).await.unwrap();

  assert_eq!(withheld.keys, ["own-40-tracker".to_owned(), "shared-3-17-files".to_owned()].into());
  assert_eq!(withheld.why, None);
  assert_eq!(
    attachments::recorded_servers(&ground.db, ACCOUNT).await.unwrap(),
    BTreeMap::from([
      ("files".to_owned(), "shared-3-17-files".to_owned()),
      ("tracker".to_owned(), "own-40-tracker".to_owned()),
    ])
  );

  // Gone from the listing, the server leaves the record.
  stood.stand_in("owner-40", json!([{ "name": "tracker", "app": "own-40-tracker", "entries": [] }]));
  attachments::withheld_mcp(ground, ACCOUNT, None, Some("worker"), None).await.unwrap();
  assert_eq!(
    attachments::recorded_servers(&ground.db, ACCOUNT).await.unwrap(),
    BTreeMap::from([("tracker".to_owned(), "own-40-tracker".to_owned())])
  );

  attachments::forget_server(&ground.db, ACCOUNT, "tracker").await.unwrap();
  assert!(attachments::recorded_servers(&ground.db, ACCOUNT).await.unwrap().is_empty());
}

// "where the tool host's listing cannot be read, the file names the key of every MCP server agency's record holds, the
// attached ones among them, and its `attached` says why"
#[tokio::test]
async fn an_unread_listing_withholds_every_recorded_mcp_server_attached_or_not() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.stand_in("owner-40", json!([{ "name": "tracker", "app": "own-40-tracker", "entries": [] }]));
  attachments::set(ground, ACCOUNT, ("agent", "coder-u40"), &[], &["tracker".to_owned()])
    .await
    .unwrap();
  attachments::record_server(&ground.db, ACCOUNT, "weekly", "own-40-weekly")
    .await
    .unwrap();

  let holder = Holder::agent("coder-u40");
  let both: std::collections::BTreeSet<String> =
    ["own-40-tracker".to_owned(), "own-40-weekly".to_owned()].into();

  // The listing reads: the attached server reaches its holder; the recorded one it no longer lists has left.
  let read = attachments::withheld_mcp(ground, ACCOUNT, Some(&holder), Some("worker"), None)
    .await
    .unwrap();

  assert!(read.keys.is_empty(), "{read:?}");
  attachments::record_server(&ground.db, ACCOUNT, "weekly", "own-40-weekly")
    .await
    .unwrap();

  // The listing does not read: every recorded server is withheld, the attached one too, and why is said.
  listing_unread(&stood, ACCOUNT);

  let unread = attachments::withheld_mcp(ground, ACCOUNT, Some(&holder), Some("worker"), None)
    .await
    .unwrap();

  assert_eq!(unread.keys, both);
  assert!(unread.why.as_deref().is_some_and(|why| why.contains("listing")), "{unread:?}");

  // The account's file says so in its `attached`.
  attachments::record_server(&ground.db, ADMINISTRATOR, "tracker", "own-1-tracker")
    .await
    .unwrap();
  listing_unread(&stood, ADMINISTRATOR);

  let file = stood.data().join("withheld.json");
  let issued = Issued {
    holder: Some(Holder::supervisor("forty-bmo")),
    line: Some("chat".to_owned()),
    place: None,
  };

  apps::write_for(&stood.with_chain().await, &file, ADMINISTRATOR, &issued).await;

  let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

  assert_eq!(raw["apps"], json!(["own-1-tracker"]));
  assert_eq!(raw["attached"]["withheld"], true, "{raw}");
  assert!(raw["attached"]["why"].as_str().unwrap().contains("listing"), "{raw}");
}

// "where agency's own record cannot be read, the file is written with `apps` null, which the tool host takes as every
// app withheld, keeping its account, holder and line"
#[tokio::test]
async fn an_unread_record_writes_a_file_the_tool_host_takes_as_every_app_withheld() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.stand_in("owner-1", json!([{ "name": "tracker", "app": "own-1-tracker", "entries": [] }]));
  sea_orm::ConnectionTrait::execute_unprepared(&ground.db, r#"DROP TABLE "mcp_servers""#)
    .await
    .unwrap();

  let refused = attachments::withheld_mcp(ground, ADMINISTRATOR, None, Some("chat"), None)
    .await
    .unwrap_err();

  assert!(refused.contains("record"), "{refused}");

  let file = stood.data().join("withheld.json");
  let issued = Issued {
    holder: Some(Holder::supervisor("forty-bmo")),
    line: Some("chat".to_owned()),
    place: None,
  };

  apps::write_for(&stood.with_chain().await, &file, ADMINISTRATOR, &issued).await;

  let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

  assert_eq!(raw["apps"], serde_json::Value::Null, "{raw}");
  assert_eq!(raw["attached"]["withheld"], true, "{raw}");

  let written = apps::read(&file).unwrap();

  assert_eq!(written.apps, None);
  assert_eq!((written.account.as_str(), written.holder), (ADMINISTRATOR, issued.holder));
}

// "where a holder's attachments or an attached skill's folder do not read whole, none of its attached skills is
// placed: the run carries the plugin it carries with nothing attached, and a supervisor agency's own skills alone"
#[tokio::test]
async fn attached_skills_that_do_not_read_whole_are_none_placed() {
  let stood = stood().await;
  let ground = &stood.ground;
  let trees = Trees::of(ground);
  let both = ["tidy".to_owned(), "sort".to_owned()];

  stood.skill(ACCOUNT, "tidy");
  stood.skill(ACCOUNT, "sort");
  attachments::set(ground, ACCOUNT, ("agent", "coder-u40"), &both, &[]).await.unwrap();
  attachments::set(ground, ACCOUNT, ("supervisor", "forty-bmo"), &both, &[])
    .await
    .unwrap();

  let plugin_of = |agent: &'static str| {
    let (ground, trees) = (ground, &trees);

    async move {
      composed_as(
        agent.to_owned(),
        role_run(ground, trees, "coder", None, None, "claude-opus-5-5", "/work", "claude-code"),
      )
      .await
      .unwrap()
      .plugin_dir
    }
  };
  let bare = plugin_of("coder-u40-02").await;

  assert!(plugin_of("coder-u40").await.join("skills/sort/SKILL.md").is_file());

  // One attached skill's folder no longer reads: neither is placed, never the one that reads alone.
  std::fs::remove_file(agency_server::skills::folder_of(stood.data(), ACCOUNT).join("sort/SKILL.md"))
    .unwrap();

  assert!(
    attachments::attached_skills(ground, "worker", &Holder::agent("coder-u40"))
      .await
      .unwrap()
      .is_empty()
  );
  assert_eq!(plugin_of("coder-u40").await, bare, "the role's plugin alone");
  assert_eq!(own_alone(ground).await, ["bmo-agency", "bmo-drawing"], "agency's own skills alone");

  // The attachments themselves do not read: none placed, and the launch goes on.
  stood.skill(ACCOUNT, "sort");
  sea_orm::ConnectionTrait::execute_unprepared(&ground.db, r#"DROP TABLE "agent_attachments""#)
    .await
    .unwrap();
  assert_eq!(plugin_of("coder-u40").await, bare);
  assert_eq!(own_alone(ground).await, ["bmo-agency", "bmo-drawing"], "agency's own skills alone");
}

// The skills of forty-bmo's plugin.
async fn own_alone(ground: &Ground) -> Vec<String> {
  let plugin = attachments::supervisor_plugin(ground, "forty-bmo", "forty-bmo").await.unwrap().unwrap();

  agency_server::lines::agent_plugin::held_in(&plugin)
}

#[test]
fn an_own_key_holds_the_account_and_the_name_within_an_app_key() {
  assert_eq!(attachments::own_key("40", "issue_tracker"), "own-40-issue-tracker");

  let long = attachments::own_key("40", &"a".repeat(60));

  assert!(long.len() <= 50 && long.starts_with("own-40-"), "{long}");
  assert_eq!(long.len(), "own-40-".len() + 12);
}

// The built-in extensions the tool host lists: one contributing tools, which is a set a holder may be held off, and
// one contributing none, which is no MCP tool set.
fn extensions(stood: &Stood) {
  stood.stand_in(
    "extensions",
    json!([
      { "name": "mail", "title": "Mail", "titles": { "ko": "Mail ko" }, "description": "Send mail.",
        "contributes": { "tools": ["mail_send"] } },
      { "name": "theme", "title": "Theme", "contributes": { "screens": ["theme"] } },
    ]),
  );
}

fn built_in_set(skills: &[String], mcp: &[&str]) -> bmo_agency_client::AttachmentBuiltInSet {
  bmo_agency_client::AttachmentBuiltInSet {
    skills: skills.to_vec(),
    mcp: mcp.iter().map(|name| (*name).to_owned()).collect(),
  }
}

#[tokio::test]
async fn an_agent_s_built_ins_are_listed_set_whole_and_withheld_from_its_runs() {
  let stood = stood().await;
  let ground = &stood.ground;

  extensions(&stood);

  let listed = attachments::listing(ground, ACCOUNT).await.unwrap();
  let coder = listed.holders.iter().find(|holder| holder.name == "coder-u40").unwrap();
  let mcp: Vec<(&str, bool)> =
    coder.built_in.mcp.iter().map(|item| (item.name.as_str(), item.on)).collect();

  assert_eq!(mcp, [("mail", true)], "an extension that contributes no tools is no MCP tool set");
  assert_eq!(coder.built_in.mcp[0].titles.get("ko").map(String::as_str), Some("Mail ko"));
  assert!(!coder.built_in.skills.is_empty(), "the role's skills are the agent's built-ins");
  assert!(coder.built_in.skills.iter().all(|item| item.on));
  assert!(!coder.built_in_fixed);

  // Every skill but the first used and the tool set held off: the skills become the agent's own list.
  let role: Vec<String> = coder.built_in.skills.iter().map(|item| item.name.clone()).collect();
  let kept = role[1..].to_vec();

  attachments::set_built_in(ground, ACCOUNT, ("agent", "coder-u40"), &built_in_set(&kept, &[]))
    .await
    .unwrap();

  let agent = role_agents::named(&ground.db, "coder-u40").await.unwrap().unwrap();

  assert_eq!(agent.skills, Some(kept.clone()));
  assert_eq!(agent.mcp_off, ["mail"]);

  let listed = attachments::listing(ground, ACCOUNT).await.unwrap();
  let coder = listed.holders.iter().find(|holder| holder.name == "coder-u40").unwrap();

  assert!(!coder.built_in.skills.iter().find(|item| item.name == role[0]).unwrap().on);
  assert!(!coder.built_in.mcp[0].on);

  // Its runs' withheld-apps file names the held-off set; the other agent's does not.
  let keys = |holder: &'static str| async move {
    attachments::withheld_mcp(ground, ACCOUNT, Some(&Holder::agent(holder)), Some("worker"), None)
      .await
      .unwrap()
      .keys
  };

  assert!(keys("coder-u40").await.contains("mail"));
  assert!(!keys("coder-u40-02").await.contains("mail"));

  // A name it is not handed is refused, and set back to all it follows its role again.
  let refused =
    attachments::set_built_in(ground, ACCOUNT, ("agent", "coder-u40"), &built_in_set(&role, &["theme"]))
      .await
      .unwrap_err();

  assert_eq!((refused.status, refused.code()), (StatusCode::NOT_FOUND, "not-found".to_owned()));

  attachments::set_built_in(ground, ACCOUNT, ("agent", "coder-u40"), &built_in_set(&role, &["mail"]))
    .await
    .unwrap();

  let agent = role_agents::named(&ground.db, "coder-u40").await.unwrap().unwrap();

  assert_eq!(agent.skills, None);
  assert!(agent.mcp_off.is_empty());
}

#[tokio::test]
async fn a_supervisor_held_off_a_built_in_skill_and_tool_set_is_handed_neither() {
  let stood = stood().await;
  let ground = &stood.ground;

  extensions(&stood);

  let listed = attachments::listing(ground, ACCOUNT).await.unwrap();
  let supervisor = listed.holders.iter().find(|holder| holder.name == "forty-bmo").unwrap();

  assert!(supervisor.built_in.skills.iter().any(|item| item.name == "bmo-agency" && item.on));

  attachments::set_built_in(ground, ACCOUNT, ("supervisor", "forty-bmo"), &built_in_set(&[], &[]))
    .await
    .unwrap();

  let plugin = attachments::supervisor_plugin(ground, "forty-bmo", "forty-bmo").await.unwrap();

  assert!(
    plugin.is_none_or(|plugin| !plugin.join("skills/bmo-agency").exists()),
    "a held-off own skill is left out"
  );

  let keys =
    attachments::withheld_mcp(ground, ACCOUNT, Some(&Holder::supervisor("forty-bmo")), Some("chat"), None)
      .await
      .unwrap()
      .keys;

  assert!(keys.contains("mail"));

  let listed = attachments::listing(ground, ACCOUNT).await.unwrap();
  let supervisor = listed.holders.iter().find(|holder| holder.name == "forty-bmo").unwrap();

  assert!(supervisor.built_in.skills.iter().all(|item| !item.on));
  assert!(supervisor.built_in.mcp.iter().all(|item| !item.on));
}

#[tokio::test]
async fn a_declaration_holding_its_extensions_fixed_refuses_a_change_to_the_built_ins() {
  let stood = stood().await;
  let ground = &stood.ground;

  extensions(&stood);

  let mut declaration = role_agents::of_role(&ground.db, "coder").await.unwrap().remove(0);

  declaration.name = "coder-p".to_owned();
  declaration.owner_account = None;
  declaration.declared = true;
  declaration.set_fixed(&[Group::Extensions]);
  role_agents::write(&ground.db, &declaration).await.unwrap();

  let mut agent = role_agents::named(&ground.db, "coder-u40").await.unwrap().unwrap();

  agent.declared_from = Some("coder-p".to_owned());
  role_agents::write(&ground.db, &agent).await.unwrap();

  let listed = attachments::listing(ground, ACCOUNT).await.unwrap();
  let coder = listed.holders.iter().find(|holder| holder.name == "coder-u40").unwrap();
  let role: Vec<String> = coder.built_in.skills.iter().map(|item| item.name.clone()).collect();

  assert!(coder.built_in_fixed);

  // Unchanged, the set goes through; a change is refused.
  attachments::set_built_in(ground, ACCOUNT, ("agent", "coder-u40"), &built_in_set(&role, &["mail"]))
    .await
    .unwrap();

  let refused =
    attachments::set_built_in(ground, ACCOUNT, ("agent", "coder-u40"), &built_in_set(&role, &[]))
      .await
      .unwrap_err();

  assert_eq!((refused.status, refused.code()), (StatusCode::FORBIDDEN, "declared-fixed".to_owned()));
  assert!(role_agents::named(&ground.db, "coder-u40").await.unwrap().unwrap().mcp_off.is_empty());
}

const ROOM_PLACE: &str = "own-7_forty-bmo";

async fn extensions_of_room(stood: &Stood, extensions: serde_json::Value) {
  stood._scratch.run(r#"DELETE FROM "room_session_settings""#, vec![]).await;
  room_settings(&stood.ground.db, "forty-bmo", 7, &[("extensions", extensions.to_string().into())]).await;
}

#[tokio::test]
async fn a_room_s_skills_stand_in_its_own_folder_and_leave_the_supervisor_s_as_it_was() {
  let stood = stood().await;
  let ground = &stood.ground;
  let held = |plugin: &Path| agency_server::lines::agent_plugin::held_in(plugin);
  let plugin_in =
    async |place: &str| attachments::supervisor_plugin(ground, "forty-bmo", place).await.unwrap().unwrap();

  stood.skill(ACCOUNT, "tidy");
  stood.skill(ACCOUNT, "sweep");
  attachments::set(ground, ACCOUNT, ("supervisor", "forty-bmo"), &["tidy".to_owned()], &[])
    .await
    .unwrap();

  let main = plugin_in("forty-bmo").await;
  let before = held(&main);

  extensions_of_room(
    &stood,
    json!({ "skills": {
      "added": [{ "name": "sweep", "builtIn": false }, { "name": "gone", "builtIn": false }],
      "removed": [{ "name": "tidy", "builtIn": false }],
    } }),
  )
  .await;

  let room = plugin_in(ROOM_PLACE).await;

  assert!(room.ends_with(format!("room-skills/{ROOM_PLACE}/plugin")), "{}", room.display());
  assert_eq!(held(&room), ["bmo-agency", "bmo-drawing", "sweep"]);
  assert!(room.join(".claude-plugin/plugin.json").is_file());
  assert_eq!(plugin_in("forty-bmo").await, main);
  assert_eq!(held(&main), before);
  assert_eq!(plugin_in("own-8_forty-bmo").await, main);

  // A skill the account no longer holds drops out of the room's.
  std::fs::remove_dir_all(agency_server::skills::folder_of(stood.data(), ACCOUNT).join("sweep")).unwrap();
  assert_eq!(held(&plugin_in(ROOM_PLACE).await), ["bmo-agency", "bmo-drawing"]);

  extensions_of_room(
    &stood,
    json!({ "skills": { "removed": [{ "name": "bmo-agency", "builtIn": true }] } }),
  )
  .await;
  assert_eq!(held(&plugin_in(ROOM_PLACE).await), ["bmo-drawing", "tidy"]);
}

#[tokio::test]
async fn a_room_s_mcp_servers_are_withheld_and_opened_in_that_room_alone_and_never_past_the_organisation() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.stand_in(
    "owner-40",
    json!([
      { "name": "tracker", "app": "own-40-tracker", "entries": [] },
      { "name": "files", "app": "own-40-files", "entries": [] },
    ]),
  );
  attachments::set(ground, ACCOUNT, ("supervisor", "forty-bmo"), &[], &["tracker".to_owned()])
    .await
    .unwrap();
  extensions_of_room(
    &stood,
    json!({ "mcp": {
      "added": [{ "name": "files", "builtIn": false }],
      "removed": [{ "name": "tracker", "builtIn": false }],
    } }),
  )
  .await;

  let holder = Holder::supervisor("forty-bmo");
  let withheld = async |account: &str, place: Option<&str>| {
    attachments::withheld_mcp(ground, account, Some(&holder), Some("chat"), place)
      .await
      .unwrap()
      .keys
  };

  assert_eq!(withheld(ACCOUNT, None).await, ["own-40-files".to_owned()].into());
  assert_eq!(withheld(ACCOUNT, Some("own-8_forty-bmo")).await, ["own-40-files".to_owned()].into());
  assert_eq!(withheld(ACCOUNT, Some(ROOM_PLACE)).await, ["own-40-tracker".to_owned()].into());

  // A server is added of the owner's own account alone, whatever another account names alike.
  stood.stand_in("owner-1", json!([{ "name": "files", "app": "own-1-files", "entries": [] }]));
  assert_eq!(withheld(ADMINISTRATOR, Some(ROOM_PLACE)).await, ["own-1-files".to_owned()].into());

  // The place's record says the same as it is written and as a send resolves it again from its folder, and an app
  // the organisation keeps back stays withheld though the room adds it.
  let place = stood.data().join("agent-places").join(ROOM_PLACE);
  let file = apps::place_file(&place);
  let issued = Issued {
    holder: Some(holder.clone()),
    line: Some("chat".to_owned()),
    place: apps::place_name(&place),
  };

  std::fs::create_dir_all(&place).unwrap();
  apps::write_for(&stood.with_chain().await, &file, ACCOUNT, &issued).await;

  let written: Withheld = apps::read(&file).unwrap();

  assert_eq!(written.apps, Some(["own-40-tracker".to_owned()].into()));

  let blocked = stood.with_chain_blocking(Some("own-40-files")).await;

  assert!(apps::refresh(&blocked, &place).await.is_some());

  let written: Withheld = apps::read(&file).unwrap();

  assert_eq!(written.apps, Some(["own-40-files".to_owned(), "own-40-tracker".to_owned()].into()));
}
