//! The installed items' routes on a server of its own, asked in the catalogue's own words
//! (docs/api.md, 「installed items」): a first copy that fails is taken back, a copy is taken away and nothing else
//! with it, and no call naming a person is answered.

use std::time::Duration;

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
    "files": { "skills/helper/SKILL.md": skill("helper"), "prompts/tone/prompt.md": "Be brief." },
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
}
