//! Where a person's secrets are read from (docs/tools.md, 「Whose secret space」): their own space first, and the
//! platform's beside it where the relations answer them `admin` on the platform, as the console's secret store keeps
//! a platform administrator's secrets there; nothing is moved between the two.

use agency_server::platform_reads::Asker;
use agency_server::secret_spaces::{holding, named, of_owner, of_person};
use tool_call::secret_space::SecretSpace;

use crate::support::grounds::ground_on;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_s_secret_is_read_from_their_own_space_then_the_platform_s() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let stub = Stub::new().await;

  stub.name_to(&data);
  stub.admin(1);

  let ground = ground_on(scratch.db().clone(), home.path());
  let own = SecretSpace::Person("1".to_owned());

  std::fs::create_dir_all(data.join("env/users/1")).unwrap();
  std::fs::write(data.join("env/kept-key"), "platform").unwrap();
  std::fs::write(data.join("env/users/1/own-key"), "own").unwrap();
  std::fs::write(data.join("env/shared-key"), "platform").unwrap();
  std::fs::write(data.join("env/users/1/shared-key"), "own").unwrap();

  // A platform administrator reads both, their own first; a record names the store's space for them.
  let spaces = of_person(&ground, "1").await;

  assert_eq!(spaces, [own.clone(), SecretSpace::Platform]);
  assert_eq!(named(&spaces), Some(SecretSpace::Platform));
  assert_eq!(holding(&spaces, &data, "own-key"), Some(own.clone()));
  assert_eq!(holding(&spaces, &data, "kept-key"), Some(SecretSpace::Platform));
  assert_eq!(
    holding(&spaces, &data, "shared-key"),
    Some(own.clone()),
    "their own space is read first"
  );
  assert_eq!(holding(&spaces, &data, "users/1/own-key"), Some(own.clone()));
  assert_eq!(
    holding(&spaces, &data, "missing"),
    Some(own.clone()),
    "a secret held nowhere is named in their own space"
  );
  assert_eq!(std::fs::read_to_string(data.join("env/kept-key")).unwrap(), "platform", "nothing moved");

  // Anyone else reads their own alone, a file of the platform's never found for them.
  let person = of_person(&ground, "5").await;

  assert_eq!(person, [SecretSpace::Person("5".to_owned())]);
  assert_eq!(named(&person), Some(SecretSpace::Person("5".to_owned())));
  assert_eq!(holding(&person, &data, "kept-key"), Some(SecretSpace::Person("5".to_owned())));

  // What a person owns is read as theirs, whoever asks.
  assert_eq!(of_owner(&ground, Some(5), &Asker::Own).await.unwrap(), person);

  // A standing the account service does not answer leaves the administrator their own space alone.
  stub.answering(false);

  assert_eq!(of_person(&ground, "1").await, [own]);
}
