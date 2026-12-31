//! A ground of a test's own where voices and personas are chosen: an account service that answers every setting as
//! unset, a stand-in of the speech service filling `receiver/speech`, and a mirror of GitHub in a folder.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use agency_server::peers::voices;
use agency_server::places::Ground;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, put};
use serde_json::{Value, json};

use crate::support::grounds::seeded_with;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

pub(crate) const TEAMMATE: i64 = 21;
pub(crate) const NEIGHBOUR: i64 = 31;

const ADMINISTRATOR: i64 = 1;

pub(crate) struct Voiced {
  pub(crate) scratch: Scratch,
  _home: tempfile::TempDir,
  _attached: tempfile::TempDir,
  _relations: Stub,
  pub(crate) ground: Arc<Ground>,
  pub(crate) speech: Speech,
  pub(crate) mirror: tempfile::TempDir,
}

// Every kind resolved as no link said anything, down the path of a member of unit 40 of company 3.
fn account_service() -> axum::Router {
  axum::Router::new()
    .route(
      "/chain/kinds/{key}/resolve",
      get(|Query(query): Query<BTreeMap<String, String>>| async move {
        let person = query.get("person").map(|person| format!("person:{person}"));
        let path: Vec<String> =
          ["platform", "unit:3", "unit:40"].map(str::to_owned).into_iter().chain(person).collect();

        axum::Json(json!({ "value": null, "path": path }))
      }),
    )
    .route("/chain/kinds/{key}", put(|| async { axum::Json(json!({})) }))
}

/// The ground stood with `more` settings beside the mirror and the account service.
pub(crate) async fn voiced(more: BTreeMap<String, String>) -> Voiced {
  let scratch = Scratch::new().await;
  let relations = Stub::serving(scratch.db(), "chain-token", account_service()).await;
  let home = tempfile::tempdir().unwrap();
  let mirror = tempfile::tempdir().unwrap();
  let mut variables: BTreeMap<String, String> = relations.variables().into_iter().collect();

  variables.insert("BMO_CATALOGUE_GITHUB_BASE".to_owned(), mirror.path().display().to_string());
  variables.extend(more);

  let mut ground = seeded_with(scratch.db(), home.path(), &variables).await;
  let speech = Speech::default();
  let attached = speech.serve().await;

  ground.peers.voices = voices::of_machine(attached.path());
  relations.admin(ADMINISTRATOR);

  Voiced {
    scratch,
    _home: home,
    _attached: attached,
    _relations: relations,
    ground: Arc::new(ground),
    speech,
    mirror,
  }
}

// The speech service standing in: each account's voices by name, and whether it answers.
#[derive(Clone, Default)]
pub(crate) struct Speech {
  pub(crate) voices: Arc<Mutex<BTreeMap<(String, String), Value>>>,
  down: Arc<Mutex<bool>>,
}

impl Speech {
  pub(crate) fn of(&self, account: i64) -> Vec<String> {
    let account = account.to_string();

    self
      .voices
      .lock()
      .unwrap()
      .keys()
      .filter(|(of, _)| *of == account)
      .map(|(_, name)| name.clone())
      .collect()
  }

  pub(crate) fn keep(&self, account: i64, name: &str) {
    self.voices.lock().unwrap().insert((account.to_string(), name.to_owned()), json!({}));
  }

  pub(crate) fn stands(&self, account: i64, name: &str, state: &str) {
    self
      .voices
      .lock()
      .unwrap()
      .insert((account.to_string(), name.to_owned()), json!({ "state": state }));
  }

  pub(crate) fn set_down(&self, down: bool) {
    *self.down.lock().unwrap() = down;
  }

  fn owner(&self, headers: &HeaderMap) -> Result<String, StatusCode> {
    if *self.down.lock().unwrap() {
      return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    Ok(caller(headers))
  }

  // The stand-in served, and the data root that names it as what fills the slot.
  async fn serve(&self) -> tempfile::TempDir {
    let app = axum::Router::new()
      .route(
        "/voices",
        get(|State(speech): State<Speech>, headers: HeaderMap| async move {
          let account = speech.owner(&headers)?;
          let voices = speech.voices.lock().unwrap();
          let items: Vec<Value> = voices
            .iter()
            .filter(|((of, _), _)| *of == account)
            .map(|((_, name), asked)| {
              json!({ "name": name, "kept": { "state": asked["state"].as_str().unwrap_or("ready"), "asked": asked } })
            })
            .collect();

          Ok::<_, StatusCode>(axum::Json(json!({ "items": items, "more": false })))
        }),
      )
      .route(
        "/voices/{name}",
        put(
          |State(speech): State<Speech>,
           UrlPath(name): UrlPath<String>,
           headers: HeaderMap,
           axum::Json(mut body): axum::Json<Value>| async move {
            let account = speech.owner(&headers)?;

            for file in body["files"].as_array_mut().into_iter().flatten() {
              if file.get("sha256").is_none() {
                file["sha256"] = json!("b".repeat(64));
                file["bytes"] = json!(1024);
              }
            }

            speech.voices.lock().unwrap().insert((account, name), body);
            Ok::<_, StatusCode>(StatusCode::OK)
          },
        )
        .delete(
          |State(speech): State<Speech>, UrlPath(name): UrlPath<String>, headers: HeaderMap| async move {
            let account = speech.owner(&headers)?;

            speech.voices.lock().unwrap().remove(&(account, name));
            Ok::<_, StatusCode>(StatusCode::NO_CONTENT)
          },
        ),
      )
      .with_state(self.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let data = tempfile::tempdir().unwrap();

    crate::support::attached::filled(data.path(), voices::SLOT, &address);
    data
  }
}

fn caller(headers: &HeaderMap) -> String {
  headers
    .get("owner-key")
    .and_then(|key| key.to_str().ok())
    .unwrap_or_default()
    .to_owned()
}

/// A repository `owner/name` of `files` made under `base`, answered by its commit.
pub(crate) fn repository<T: AsRef<[u8]>>(
  base: &Path,
  owner: &str,
  name: &str,
  files: &BTreeMap<String, T>,
) -> String {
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
