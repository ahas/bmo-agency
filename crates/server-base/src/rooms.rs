//! What a table's owner declares of its rows as a room is forgotten or moved, beside the code that owns the table;
//! the forgetting and the move are the server's.

/// Rows of a swept table that stay as its room is forgotten: those matching `stays`, a condition on the
/// table's own columns, for the reason given.
pub struct Stays {
  pub table: &'static str,
  pub stays: &'static str,
  pub why: &'static str,
}

inventory::collect!(Stays);

/// Declares which rows of a table stay as a room is forgotten, beside the code that owns the table.
#[macro_export]
macro_rules! room_stays {
  ($stays:expr) => {
    ::inventory::submit! { $stays }
  };
}

/// A table whose rows keep the number they were written under as their room is moved, for the reason given.
pub struct Unmoved {
  pub table: &'static str,
  pub why: &'static str,
}

inventory::collect!(Unmoved);

/// Declares a table whose rows stay as a room is moved, beside the code that owns the table.
#[macro_export]
macro_rules! room_unmoved {
  ($unmoved:expr) => {
    ::inventory::submit! { $unmoved }
  };
}
