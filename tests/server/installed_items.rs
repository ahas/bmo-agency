//! The installed items' routes on a server of its own, asked in the catalogue's own words
//! (docs/api.md, 「installed items」): a first copy that fails is taken back, a copy is taken away and nothing else
//! with it, and no call naming a person is answered.

use std::time::Duration;

use agency_server::installed_items;
use serde_json::{Value, json};
use store::all;

use crate::support::grounds::standalone;
use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

fn skill(name: &str) -> String {
  format!("---\nname: {name}\ndescription: Says how.\n---\n\nSay how.\n")
}

fn part(kind: &str, name: &str, path: &str) -> Value {
  json!({ "kind": kind, "name": name, "path": path, "titles": {}, "descriptions": {},
          "permissions": { "network": [], "secrets": [] }, "tools": [], "hooks": [], "server": null })
}

// A placing of a plugin of a skill, a system prompt and whatever `more` names, the account's first.
fn placing(more: &[Value]) -> Value {
  let mut parts =
    vec![part("skill", "helper", "skills/helper"), part("system-prompt", "tone", "prompts/tone")];

  parts.extend_from_slice(more);
  json!({
    "key": "shared-3-21-pack",
    "version": "1",
    "hash": "unused-for-items-in-folders",
    "files": { "skills/helper/SKILL.md": skill("helper"), "prompts/tone/prompt.md": "---\nname: tone\ndescription: Says how.\n---\nBe brief." },
    "parts": parts,
    "every": parts,
    "lessons": [],
    "first": true,
  })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_first_copy_is_taken_back_and_no_call_for_a_person_is_answered() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  // Every right passes, so what is asked here is what the routes themselves hold.
  standalone(&data);

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let at = format!("http://127.0.0.1:{}", server.port);
  let client = reqwest::Client::builder().timeout(Duration::from_secs(60)).build().unwrap();
  let asked = async |request: reqwest::RequestBuilder| {
    let answer = request.bearer_auth(TOKEN).send().await.unwrap();

    (answer.status().as_u16(), answer.json::<Value>().await.unwrap_or(Value::Null))
  };
  let skills = async || {
    let (_, said) = asked(client.get(format!("{at}/personal-skills/21"))).await;
    let mut names: Vec<String> = said["skills"]
      .as_array()
      .unwrap()
      .iter()
      .map(|one| one["name"].as_str().unwrap().to_owned())
      .collect();

    names.sort();
    names
  };
  let pieces = async || {
    all(scratch.db(), r#"SELECT "item" FROM "catalogue_pieces""#, vec![])
      .await
      .unwrap()
      .len()
  };
  let items = format!("{at}/installed-items/21/pack");
  let own = json!({ "files": { "SKILL.md": skill("mine") } });
  let (status, said) = asked(client.put(format!("{at}/personal-skills/21/mine")).json(&own)).await;

  assert_eq!(status, 200, "{said}");

  // The persona carries no file, so the copy fails once the skill and the prompt stand.
  let broken = placing(&[part("persona", "ghost", "personas/ghost")]);
  let (status, said) = asked(client.post(format!("{items}/place")).json(&broken)).await;

  assert!(status >= 400, "{said}");
  assert_eq!(skills().await, ["mine"]);
  assert_eq!(pieces().await, 0);

  let (status, said) = asked(client.post(format!("{items}/place")).json(&placing(&[]))).await;

  assert_eq!(status, 200, "{said}");
  assert_eq!(skills().await, ["helper", "mine"]);
  assert_eq!(pieces().await, 1);
  assert_eq!(installed_items::prompt_pieces(scratch.db(), "21").await, ["Be brief."]);

  let held = json!({ "key": "shared-3-21-pack", "every": placing(&[])["every"] });

  for (request, what) in [
    (client.post(format!("{items}/remove")).json(&held), "a removal"),
    (client.get(format!("{at}/own-items/21/skill/mine")), "an own item"),
    (client.post(format!("{at}/review-runs")).json(&json!({ "input": "x" })), "a review"),
  ] {
    let (status, said) = asked(request.header("Owner-Key", "21")).await;

    assert_eq!((status, said["code"].as_str()), (403, Some("forbidden")), "{what}: {said}");
  }

  let (status, said) = asked(client.get(format!("{at}/own-items/21/skill/mine"))).await;

  assert_eq!((status, &said["files"]["SKILL.md"]), (200, &json!(skill("mine"))), "{said}");

  let (status, said) = asked(client.post(format!("{items}/remove")).json(&held)).await;

  assert_eq!(status, 200, "{said}");
  assert_eq!(skills().await, ["mine"]);
  assert_eq!(pieces().await, 0);
  assert!(installed_items::prompt_pieces(scratch.db(), "21").await.is_empty());
}

#[test]
fn a_memory_pack_becomes_lessons_keyed_under_the_item_and_only_whole_tips_and_checks_stand() {
  let pack = vec![
    json!({ "key": "notes-first", "type": "tip", "text": "Read the notes first.", "recallCondition": "the week is asked about", "importance": 6 }),
    json!({ "key": "verify", "type": "check", "text": "Check the date.", "recallCondition": "a date is written" }),
    json!({ "key": "long", "type": "tip", "text": "Keep it short.", "recallCondition": "é".repeat(301) }),
    json!({ "key": "a-fact", "type": "fact", "text": "Not a lesson.", "recallCondition": "never" }),
    json!({ "key": "no-condition", "type": "tip", "text": "Missing its situation." }),
  ];
  let lessons = installed_items::pack_lessons("shared-3-17-week", "app-shared-3-17-week-21", &pack);

  assert_eq!(
    lessons
      .iter()
      .map(|lesson| (lesson.key.as_str(), lesson.kind.as_str(), lesson.importance))
      .collect::<Vec<_>>(),
    [
      ("shared-3-17-week.notes-first", "tip", Some(6)),
      ("shared-3-17-week.verify", "check", None),
      ("shared-3-17-week.long", "tip", None)
    ]
  );
  // A recall condition alone becomes the situation, unless it is longer than one may be.
  assert_eq!(
    lessons
      .iter()
      .map(|lesson| (lesson.situations.clone(), lesson.always))
      .collect::<Vec<_>>(),
    [
      (Some(vec!["the week is asked about".to_owned()]), Some(true)),
      (Some(vec!["a date is written".to_owned()]), Some(true)),
      (None, Some(true))
    ]
  );
  assert!(
    lessons
      .iter()
      .all(|lesson| lesson.actor_name.as_deref() == Some("app-shared-3-17-week-21"))
  );
}
