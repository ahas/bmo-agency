//! A token agency mints itself as a credential (docs/own-llm.md, 「The keys」): the policy's prefix followed by
//! random bytes in lowercase hex, so the shared secret shapes find it by its prefix alone. Readers compare a
//! token whole or by its digest, so one minted before without the prefix keeps working.

use policy::minted_tokens::MINTED_TOKENS;

/// A fresh token.
pub fn fresh() -> String {
  let mut random = vec![0u8; MINTED_TOKENS.random_bytes];

  getrandom::fill(&mut random).expect("the system's random source answers");

  format!("{}{}", MINTED_TOKENS.prefix, hex::encode(random))
}
