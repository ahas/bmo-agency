//! What a route says of itself for the document, written where it registers (`moved!`). Its method and path are
//! the route's own.

use schemars::generate::SchemaGenerator;
use schemars::{JsonSchema, Schema};

use super::Param;

/// The schema of one type, referred to where the generator keeps its definitions.
pub type Typed = fn(&mut SchemaGenerator) -> Schema;

pub fn schema_of<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
  generator.subschema_for::<T>()
}

/// One success answer: its status, its JSON type where it gives JSON, and whether it streams.
pub struct Answered {
  pub status: u16,
  pub body: Option<Typed>,
  pub stream: bool,
}

pub struct Described {
  pub id: &'static str,
  /// None where the tag is the path's first segment.
  pub tag: Option<&'static str>,
  pub summary: &'static str,
  pub params: &'static [Param],
  /// The request body's type, where the route takes one.
  pub body: Option<Typed>,
  /// Whether that body may be left out.
  pub optional: bool,
  pub answers: &'static [Answered],
  /// The codes beside `unauthorized` the route can answer.
  pub codes: &'static [&'static str],
}

/// A route's description, as the braces of `moved!` hold it: types are named as `openapi::wire` has them, and
/// parameters are those of `openapi::params` or written in place.
#[macro_export]
macro_rules! described {
  (
    id: $id:literal,
    $(tag: $tag:literal,)?
    summary: $summary:expr,
    $(params: [$($param:expr),* $(,)?],)?
    $(body: $body:ident,)?
    $(optional: $optional:literal,)?
    answers: [$($status:literal $(: $answer:ident)? $(+ $stream:ident)?),* $(,)?]
    $(, codes: [$($code:expr),* $(,)?])?
    $(,)?
  ) => {{
    #[allow(unused_imports)]
    use $crate::openapi::{Param, params::*};

    $crate::openapi::Described {
      id: $id,
      tag: $crate::described!(@given $($tag)?),
      summary: $summary,
      params: &[$($($param),*)?],
      body: $crate::described!(@typed $($body)?),
      optional: false $(|| $optional)?,
      answers: &[$($crate::openapi::Answered {
        status: $status,
        body: $crate::described!(@typed $($answer)?),
        stream: $crate::described!(@stream $($stream)?),
      }),*],
      codes: &[$($($code),*)?],
    }
  }};
  (@given) => { None };
  (@given $value:literal) => { Some($value) };
  (@typed) => { None };
  (@typed $name:ident) => { Some($crate::openapi::schema_of::<$crate::openapi::wire::$name>) };
  (@stream) => { false };
  (@stream stream) => { true };
}
