//! The installed voices of an account held at the speech service to the copies it holds, against a stand-in of the
//! service filling `receiver/speech`.

use super::repositories::{filtering, repository, voice_item};
use super::*;
use agency_server::peers::voices;
use axum::routing::{get, put};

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

    Ok(caller(headers).to_string())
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

// A store whose repository `team/narrator` holds a voice and a skill, with the speech service standing in.
pub(crate) struct Narrator {
  pub(crate) stood: Stood,
  pub(crate) speech: Speech,
  pub(crate) mirror: tempfile::TempDir,
  commit: String,
  _attached: tempfile::TempDir,
}

pub(crate) async fn narrator() -> Narrator {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let persona = (
    "personas/guide/persona.md".to_owned(),
    "---\nname: guide\ndescription: Leads the way.\ntitle: Guide\n---\nYou are a patient guide.\n"
      .to_owned(),
  );
  let files: BTreeMap<String, String> = voice_item("narrator")
    .into_iter()
    .chain(skill_item("plan-work"))
    .chain([persona])
    .collect();
  let commit = repository(&base, "team", "narrator", &files);
  let filtered = filtering(&base, "team", "narrator");
  let mut stood = stood_with(BTreeMap::from([("BMO_CATALOGUE_GITHUB_BASE".to_owned(), filtered)])).await;
  let speech = Speech::default();
  let attached = speech.serve().await;

  Arc::get_mut(&mut stood.ground).unwrap().peers.voices = voices::of_machine(attached.path());

  Narrator {
    stood,
    speech,
    mirror,
    commit,
    _attached: attached,
  }
}

impl Narrator {
  pub(crate) async fn install(&self) -> (Reader, CatalogueApp, String) {
    let teammate = reader(&self.stood, TEAMMATE).await;
    let installed =
      catalogue_github::install(&self.stood.ground, &teammate, "team/narrator", None, None, None)
        .await
        .unwrap();
    let name = agency_server::installed_items::installed_voice_name(
      &teammate.account(),
      &format!("{}/voice/narrator", installed.key),
    );

    (teammate, installed, name)
  }

  // The repository moved on to hold the skill alone.
  fn drop_voice(&self) {
    use crate::support::git::{at, git};

    let work = self.mirror.path().join("work-narrator");
    let bare = self.mirror.path().join("team/narrator.git");

    git(&["-C", &at(&work), "rm", "-q", "-r", "voices"]);
    git(&["-C", &at(&work), "commit", "-q", "-m", "skill alone"]);
    git(&["-C", &at(&work), "push", "-q", &at(&bare), "main"]);
  }
}

#[tokio::test]
async fn an_installed_voice_stands_at_the_speech_service_while_the_copy_holds_it() {
  let narrator = narrator().await;
  let ground = &narrator.stood.ground;
  // A voice the person added themselves, and an installed one no copy stands for.
  narrator.speech.keep(TEAMMATE, "o-00000000000000aa");
  narrator.speech.keep(TEAMMATE, "i-00000000000000bb");

  let (teammate, installed, name) = narrator.install().await;
  let mut standing = vec![name.clone(), "o-00000000000000aa".to_owned()];

  standing.sort();
  assert_eq!(narrator.speech.of(TEAMMATE), standing);

  let asked = narrator.speech.voices.lock().unwrap()[&(TEAMMATE.to_string(), name)].clone();

  assert_eq!(
    asked,
    json!({
      "item": format!("{}/voice/narrator", installed.key),
      "title": "A narrator",
      "speaks": "ko",
      "source": "Recorded by the team.",
      "license": "CC BY 4.0",
      "licenseUrl": "https://creativecommons.org/licenses/by/4.0/",
      "repository": "https://github.com/team/narrator",
      "commit": narrator.commit,
      "reading": { "referenceWords": "A short sentence.", "topP": 0.7, "speed": 1.2, "pauses": 0.5 },
      "files": [{
        "name": "reference.wav",
        "path": "voices/narrator/reference.wav",
        "sha256": "a".repeat(64),
        "bytes": 614400,
      }],
    })
  );

  // An update that no longer holds the voice takes it from the service.
  narrator.drop_voice();
  catalogue::update(ground, &teammate, &installed.id).await.unwrap();
  assert_eq!(narrator.speech.of(TEAMMATE), ["o-00000000000000aa"]);
}

#[tokio::test]
async fn a_voice_goes_as_its_copy_is_dropped_or_recalled_and_a_failed_install_leaves_none() {
  let narrator = narrator().await;
  let ground = &narrator.stood.ground;
  let refuse = ground.roots.data.join("refuse-install");

  std::fs::write(&refuse, "").unwrap();

  let teammate = reader(&narrator.stood, TEAMMATE).await;

  assert!(
    catalogue_github::install(ground, &teammate, "team/narrator", None, None, None)
      .await
      .is_err()
  );
  assert_eq!(narrator.speech.of(TEAMMATE), Vec::<String>::new());
  std::fs::remove_file(&refuse).unwrap();

  let (teammate, installed, name) = narrator.install().await;

  assert_eq!(narrator.speech.of(TEAMMATE), std::slice::from_ref(&name));
  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();
  assert_eq!(narrator.speech.of(TEAMMATE), Vec::<String>::new());

  catalogue::install(ground, &teammate, &installed.id).await.unwrap();
  assert_eq!(narrator.speech.of(TEAMMATE), [name]);

  // No longer offered, the copy is taken away as the person's copies are kept.
  narrator
    .stood
    .chain
    .links
    .lock()
    .unwrap()
    .insert((format!("app.{}.offered", installed.key), "unit:40".to_owned()), json!(false));
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert_eq!(narrator.speech.of(TEAMMATE), Vec::<String>::new());
}

#[tokio::test]
async fn a_speech_service_that_does_not_answer_holds_nothing_up_and_is_settled_later() {
  let narrator = narrator().await;
  let ground = &narrator.stood.ground;

  narrator.speech.set_down(true);

  let (teammate, installed, name) = narrator.install().await;

  narrator.speech.set_down(false);
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert_eq!(narrator.speech.of(TEAMMATE), std::slice::from_ref(&name));

  narrator.speech.set_down(true);
  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();
  narrator.speech.set_down(false);
  assert_eq!(narrator.speech.of(TEAMMATE), [name]);
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert_eq!(narrator.speech.of(TEAMMATE), Vec::<String>::new());
}
