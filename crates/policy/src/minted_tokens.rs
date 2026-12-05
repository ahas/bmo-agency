//! The tokens agency mints itself as a credential (docs/own-llm.md, 「The keys」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MintedTokens {
  /// What every minted token starts with, ahead of its random part.
  pub prefix: String,
  /// How many random bytes the random part is made of, written as lowercase hex.
  pub random_bytes: usize,
}

crate::part!(pub MINTED_TOKENS: MintedTokens = "minted-tokens.toml");
