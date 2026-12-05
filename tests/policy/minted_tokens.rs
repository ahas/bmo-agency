use policy::minted_tokens::*;

#[test]
fn a_minted_tokens_random_part_is_long_enough_for_the_sk_key_shape() {
  assert!(MINTED_TOKENS.prefix.starts_with("sk-"));
  assert!(MINTED_TOKENS.prefix.len() - "sk-".len() + MINTED_TOKENS.random_bytes * 2 >= 20);
}
