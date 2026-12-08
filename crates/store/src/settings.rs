//! What the settings table holds that more than one reader takes (docs/store.md, 「The settings table」): a
//! whole number a setting was written as, read as `parseInt` reads one, and the moments settings are written in.

/// A whole number at the head of a text, as `parseInt` reads one.
pub fn leading_integer(text: &str) -> Option<i64> {
  let text = text.trim_start();
  let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
  let length = digits.bytes().take_while(u8::is_ascii_digit).count();

  if length == 0 {
    return None;
  }

  text[..text.len() - digits.len() + length].parse().ok()
}

/// The first moment, counted in seconds, past every date a deployment meets: a moment at or past it is read as
/// counted in milliseconds.
pub const MILLISECOND_MOMENTS: i64 = 100_000_000_000;

/// A moment in epoch seconds, whichever unit it was written in: one at or past `MILLISECOND_MOMENTS` is taken as
/// milliseconds and brought to the second it names.
pub fn epoch_seconds(moment: i64) -> i64 {
  if moment.abs() >= MILLISECOND_MOMENTS { moment.div_euclid(1000) } else { moment }
}
