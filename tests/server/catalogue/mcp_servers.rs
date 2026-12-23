//! An MCP server shared and installed with its secret.

use super::*;

// A stand-in of a PC's runner holding one MCP server, `tracker`, remote at `mcp.example.com`, signing in with the
// person's secret `tracker_token`: it answers each ask as the runner's passage does, a place that carries no secret
// with what it wants, and writes every ask down.
const TRACKER: &str = "[server]\nname = \"tracker\"\ntitle = \"Tracker\"\ndescription = \"Reads the team's issues.\"\ntransport = \"remote\"\nurl = \"https://mcp.example.com/mcp\"\nauth = \"bearer\"\nsecret = \"tracker_token\"\n";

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
