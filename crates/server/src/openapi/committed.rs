//! What the committed document holds over one made from the routes linked into this binary: the routes of the
//! others, what those refer to, and the order everything stands in.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

/// `made` in the order `committed` has its keys, what `committed` has not after it by name.
pub(super) fn in_order(committed: &Value, mut made: Map<String, Value>) -> Map<String, Value> {
  let mut ordered = Map::new();

  for key in committed.as_object().into_iter().flat_map(Map::keys) {
    if let Some(value) = made.shift_remove(key) {
      ordered.insert(key.clone(), value);
    }
  }

  let mut new: Vec<(String, Value)> = made.into_iter().collect();

  new.sort_by(|one, other| one.0.cmp(&other.0));
  ordered.extend(new);
  ordered
}

/// Every component the operations in `from` refer to, through other components too, each read from `made`
/// where it stands there and else from `committed`: added to `made`.
pub(super) fn carry_referred(
  from: &[Value],
  section: &str,
  committed: &Value,
  made: &mut Map<String, Value>,
) {
  let mut reached = BTreeSet::new();
  let mut unread: Vec<Value> = from.to_vec();

  while let Some(value) = unread.pop() {
    match value {
      Value::Array(items) => unread.extend(items),
      Value::Object(fields) => {
        if let Some(pointer) =
          fields.get("$ref").and_then(Value::as_str).and_then(|at| at.strip_prefix('#'))
          && reached.insert(pointer.to_owned())
        {
          let own = pointer.strip_prefix(&format!("/components/{section}/"));
          let held = own.and_then(|name| made.get(name)).or_else(|| committed.pointer(pointer));
          let held = held.cloned();

          if let (Some(name), Some(held)) = (own, &held) {
            made.entry(name.to_owned()).or_insert_with(|| held.clone());
          }
          unread.extend(held);
        }
        unread.extend(fields.into_iter().map(|(_, field)| field));
      }
      _ => {}
    }
  }
}
