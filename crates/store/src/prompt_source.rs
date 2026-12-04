//! The prompts the release gives a store: which row each one fills, the shape a text is told by, and the
//! record of every text each slot has been given by a release (docs/store.md, 「Its seeds」,
//! docs/agent-roles.md, 「The roles the policy seeds」, docs/base-prompts.md, 「How a seed reaches the
//! store」).
//!
//! Every prompt row says for itself whose text it holds, in the column each of the three prompt tables
//! keeps. The record here answers that question for the rows that stood before the column existed, once, as
//! the store takes its shape; from then on no reader needs it.

use sea_orm::ConnectionTrait;
use sha2::{Digest, Sha256};

use crate::statements::{Fault, all, run};

/// One prompt the release can fill a row with, addressed by its kind and its key.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Slot {
  /// A role's own prompt, by role name.
  Role(String),
  /// A role's prompt for the runs of one provider, by role name and provider.
  Provider(String, String),
  /// A base prompt, by its name.
  Base(String),
}

impl Slot {
  /// The kind's word, which is what a caller addresses the slot by.
  pub fn kind(&self) -> &'static str {
    match self {
      Self::Role(_) => "role",
      Self::Provider(..) => "provider",
      Self::Base(_) => "base",
    }
  }

  /// The slot's key: a role's name, a role's name and a provider parted by `/`, or a base prompt's name.
  pub fn key(&self) -> String {
    match self {
      Self::Role(name) | Self::Base(name) => name.clone(),
      Self::Provider(name, provider) => format!("{name}/{provider}"),
    }
  }
}

/// A prompt's text as one text is told from another: trailing whitespace off every line and off the end. A
/// file's own last line break and the one a caller's write leaves out are then no difference, which is what
/// a text kept in a row and the text that gave it are judged by.
pub fn shape(text: &str) -> String {
  text
    .split('\n')
    .map(|line| line.trim_end_matches(|letter: char| letter.is_ascii_whitespace()))
    .collect::<Vec<_>>()
    .join("\n")
    .trim_end_matches('\n')
    .to_owned()
}

/// The mark a text is known by: the SHA-256 of its shaped bytes, in lower-case hexadecimal.
pub fn mark(text: &str) -> String {
  let mut digest = Sha256::new();
  digest.update(shape(text).as_bytes());

  hex::encode(digest.finalize())
}

/// Whether a release has given this text for this slot. A row holding one was filled by the repository; a
/// row holding none of them, an empty text among them, holds what a person wrote.
pub fn given_by_a_release(slot: &Slot, text: &str) -> bool {
  let (kind, key) = (slot.kind(), slot.key());
  let mark = mark(text);

  RELEASED_TEXTS
    .iter()
    .find(|(at, at_key, _)| *at == kind && *at_key == key)
    .is_some_and(|(_, _, marks)| marks.iter().any(|released| *released == mark))
}

/// The rows standing when the mark began, each marked by whose text it holds: a text a release has given for
/// its slot follows the release, and any other text is a person's own and stays as it is. A row holding no text
/// at all is not one the release wrote, so it stays too. A base prompt a caller saved is
/// their own whatever its text, since its row already names the save where a seed names nobody
/// (`docs/store.md`, 「The mark's beginning」).
pub async fn mark_whose_text_each_prompt_holds<C: ConnectionTrait>(db: &C) -> Result<(), Fault> {
  for row in all(db, r#"SELECT "name", "prompt" FROM "roles" WHERE "prompt" IS NOT NULL"#, vec![]).await? {
    let name: String = row.try_get("", "name")?;
    let text: String = row.try_get("", "prompt")?;

    if given_by_a_release(&Slot::Role(name.clone()), &text) {
      run(db, r#"UPDATE "roles" SET "follows_release" = 1 WHERE "name" = $1"#, vec![name.into()]).await?;
    }
  }

  for row in all(db, r#"SELECT "role", "provider", "prompt" FROM "role_provider_prompts""#, vec![]).await? {
    let role: String = row.try_get("", "role")?;
    let provider: String = row.try_get("", "provider")?;
    let text: String = row.try_get("", "prompt")?;

    if given_by_a_release(&Slot::Provider(role.clone(), provider.clone()), &text) {
      run(
        db,
        r#"UPDATE "role_provider_prompts" SET "follows_release" = 1 WHERE "role" = $1 AND "provider" = $2"#,
        vec![role.into(), provider.into()],
      )
      .await?;
    }
  }

  for row in all(db, r#"SELECT "name", "text" FROM "base_prompts""#, vec![]).await? {
    let name: String = row.try_get("", "name")?;
    let text: String = row.try_get("", "text")?;

    if given_by_a_release(&Slot::Base(name.clone()), &text) {
      run(
        db,
        r#"UPDATE "base_prompts" SET "follows_release" = 1 WHERE "name" = $1"#,
        vec![name.into()],
      )
      .await?;
    }
  }

  // A save by a caller outranks the text it left behind.
  run(
    db,
    r#"UPDATE "base_prompts" SET "follows_release" = 0 WHERE "updated_by" IS NOT NULL"#,
    vec![],
  )
  .await?;

  Ok(())
}

/// Every prompt slot a release has given a text for, with each text it has given it, by mark. It is a
/// record of what was released, kept so a store is classified on a machine that holds no repository
/// history. A text released after the record began needs no entry: the row that takes it is recorded as
/// following the release at the moment it takes it.
const RELEASED_TEXTS: &[(&str, &str, &[&str])] = &[
  (
    "base",
    "claude-code",
    &["347725314734762661398369a8bdcf6ef77bca0ed71a2873f2c145b003821221"],
  ),
  (
    "base",
    "dsh",
    &[
      "6d7e487dedcfc3d22412bc1bf40fce06594a3fa023c2433f382a5da0dca38084",
      "7b308c64eac4844b8253689b35dd8af90c24358334a266594942268d36a63036",
      "8a3191b614ce096b24b3710a9df06c1a206bfa60a20f7f00eb0e6b3e5fe7ac73",
      "b6f62e0a5ba964ce060895e524a98427442220ba48862c4f8ff6ca2af0b79b48",
    ],
  ),
  (
    "provider",
    "coder/claude-code",
    &[
      "0f294f3e7f45daee4bd67939b02274b0eca9b90b6c7464733cb92f286e84d895",
      "172c130d157040a080a2ebffa7478b3231c503b4fda0db84d001e4404cd8f691",
      "1cf7cfab7e1df0b778cbea2c246a6b6e8b9a81b721c46d4cb78ef50390808ad0",
      "4cec047c60497f4d37826089ca24aa0024d76053e157785ece0a84d14562653f",
      "bc26a6ba00b7373bc8ee362b741a37679c8bfdefee194f4b77e85ceb56b9f68f",
    ],
  ),
  (
    "role",
    "actor",
    &[
      "8f0cb814e66246c1826e1a19450b33c69d20cc7dbe0df051ec5f20fc043392b7",
      "af344d387b509bc684960ec6383b561e526ca32761b89ceb4b632de81b2b5ef3",
      "b9793f2dcde98e57f19cdb4389e111a31eb10ad2a4cbc69b67caeb2931e4e7ea",
      "c48f0def9b96d7654e276d42d1d617367b147f69640055fd704690301fd1a2aa",
    ],
  ),
  (
    "role",
    "app-reviewer",
    &[
      "60ae2e6a9d829f56ce09c40bd2dfdb318e7d3fc0c553534938199e2f52b21c69",
      "648c20e009e18e7adad7ee0ef1947738683e0d67721a4383a1f7f6efda768d14",
      "e483a3ef36a94677c0001b615efc05d9bf64c3d97b84de6611b0c8a698ff10db",
    ],
  ),
  (
    "role",
    "coder",
    &[
      "0a9837424a1799e808a11ec40b9111f560475116754d0876b589cc0ebdac4636",
      "0e5694867ed994e4a16fa02f3a8730dfd0f8461a3e28ebd62064e9abd80cddca",
      "1614bb3074c9525f4356e3b7a34d65c275d4e04d8088977d5d70817a82ee22b6",
      "25dfb4efdabe4fc3abf4802f0182d0c4546e2d20ec78f51d0a6a76302d9ea1ef",
      "3d9ef44c781956b2e923cd8b7beeac0a565691b8cf28fae4a5e9fbb665eee5da",
      "45c6930aad6df5c9248411ed870720d99d7429a052b8f31b3d0d1ab673661632",
      "4beda34ea6181dabec939e905f8ea7771e443dcf1ecfd6de2070eb410ae252bd",
      "54e829ba6efe557cd62d820b5cf0576fd579763de482a82a58aa6449867f7426",
      "64f6b9f1d935af49f3a52784dd11071acf77f9cbedb874face5311dc5ca4d148",
      "69d797be7d746c750255ff1609183871e6ff0652577fb1a00a65cd51d760937b",
      "6d229d25dff3e1f1e62f592bde8a388b906b6e646a12f3a3aac72c058e3e265a",
      "6e7408a2694626a0dc20175bb260f2218560f1baa74f4582c1b36345496f577c",
      "72a4b157f749170d35548f2fdbb25d3f6c7abf4c9cef3c006a35516ba2f55c26",
      "99b016d5960d28979aace20b7ef47dddb1997282f9da83cc33a41be9e00499bb",
      "cabe54a5017652cfc1f2fa5921719bd3e43ba551d868e0261ad167a1bb21c229",
      "ce7a0638e21d898751ba84e89aef8ca64f3bfc6469790862a57762753584ae2f",
      "d0e39a6a6411a1784fce8bae10406f326c14bc70fce8a3eafa0e6a2c8b8a2aee",
      "deb0f215e55187de36c195d9e2338141d9cd6ff81abc2327370ed12dd695c2ff",
      "e0b573b0fd06be9f8ce20c334922c9716722246f30f1aa2caef218cf65e5f8a0",
      "fae89075685e0cf743f0eada873f59436d1decd85cd101e77bcb0e3ac0dd2ad1",
    ],
  ),
  (
    "role",
    "delegator",
    &[
      "31209e457b8416a6dbbba4e4f6c7207dcc44ad101169696e57a5fd0b200e471c",
      "3cb560c13bb713a31baf1de17406897e58e688fa02bf1d1038b4772360311e2b",
    ],
  ),
  (
    "role",
    "doppelganger",
    &[
      "0932d1469d09826953bcb0d01fb1de7d3b35eed4d4fac78a27035478dd7cd4d0",
      "e802346f5846a7b6c8edde3677a6130ee40ce812f977605bffd4e5b9d46b3011",
    ],
  ),
  (
    "role",
    "helper",
    &[
      "31757d1c0d7c2ba702e3e2d6d693e4cb3e6d051af002181f2529ed32d236fb31",
      "464826c090d96899ea5754813bbd3bc0199c7b0232bfcc57f4b13827171284d3",
      "5d04b13e59f57fd805fd9aba4dea308c0cc84deadc6481386b5e96615974cf9a",
    ],
  ),
  (
    "role",
    "producer",
    &[
      "0d58a745f7efc70aae602e288e7e1f52776240bba5affacd1c4e1edfde981ace",
      "2871fd9aacfd0d4500418757444f527a82329d268d8b5dd058e45ec340c046e0",
      "4944d14f0a67434670a54b35ad82b140f5bcd1ef387b18b5cbbc9e87149535ee",
      "4b3bc3bfbb1f6131e94f6f6230e98fecf5848a7b089719889576c20408abeb69",
      "7c737d4ee1738407b3a32f93573a502a7f6c91e984546187b96c8c84ab32fe2e",
      "ab4096fc7b1af5a7c05ef828afd38ecb502882639b4d5f18a48146672dc8c385",
      "f6f9809cadd5dd664a3d75744d65f4958b10389529a6a2807591f1354e2ba4e8",
    ],
  ),
  (
    "role",
    "translator",
    &[
      "1fb8f0179a09bd3bbc28f02bfc2432cffea3e4e193eafe5fee276c6d1e607ea6",
      "aba526167753b1a380c00b55dad8815206ce311e9c5032b9ac50714b342b42bc",
      "e33d75ad78682350d1400346d3fbd509303a645f19a552871f051722330721eb",
    ],
  ),
  (
    "role",
    "video",
    &[
      "00fe0fc8986d21449559a9117afa4656546429070a9527784f75f28a7b0edf5d",
      "0d58a745f7efc70aae602e288e7e1f52776240bba5affacd1c4e1edfde981ace",
    ],
  ),
];
