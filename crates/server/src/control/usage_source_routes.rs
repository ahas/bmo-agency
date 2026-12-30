//! A person's own usage sources as the routes keep them (docs/usage-sources.md; docs/api.md, 「accounts, rest and
//! usage」): each an address the person named, added, read, changed and removed by that person alone, the
//! administrator among them for their own; a source of another person's stands nowhere for the caller.

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use policy::control_words::{CONTROL_WORDS, UsageSourceWords};
use policy::fill_marks;
use serde_json::{Value, json};
use store::{all, one, run};

use super::claude_account_changes::plain_secret;
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::now_ms;
use crate::places::Ground;
use crate::usage_sources::{self, NAME_MOST, SOURCES_MOST};

fn words() -> &'static UsageSourceWords {
  &CONTROL_WORDS.usage_sources
}

// The person a call on their own sources acts for, and whether the relations answer them `admin` on the platform;
// the refusal of a call naming none.
fn person(call: &Call) -> impl std::future::Future<Output = Result<(i64, bool), Refused>> + Send + 'static {
  let acting = Acting::of(call);
  let ground = call.shared_ground();

  async move {
    match acting.await? {
      Acting::Person(user) => Ok((user, crate::relations::is_admin(&ground, user).await?)),
      Acting::Service => {
        Err(Refused::new(StatusCode::FORBIDDEN, &words().no_person).with_code("forbidden"))
      }
    }
  }
}

fn unknown(id: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, fill_marks(&words().unknown, &[("id", id)]))
    .with_code("unknown-source")
}

const COLUMNS: &str =
  r#""id", "name", "url", "secret", "enabled", "added_at", "meters", "read_at", "failure", "failed_at""#;

// One source as its person reads it: the secret is a name, never a value.
fn item(row: &sea_orm::QueryResult) -> Result<Value, Refused> {
  let meters = row
    .try_get::<Option<String>>("", "meters")?
    .and_then(|kept| serde_json::from_str::<Value>(&kept).ok())
    .unwrap_or_else(|| json!([]));

  Ok(json!({
    "id": row.try_get::<i64>("", "id")?,
    "name": row.try_get::<String>("", "name")?,
    "url": row.try_get::<String>("", "url")?,
    "secret": row.try_get::<Option<String>>("", "secret")?,
    "enabled": row.try_get::<bool>("", "enabled")?,
    "addedAt": row.try_get::<i64>("", "added_at")?,
    "meters": meters,
    "readAt": row.try_get::<Option<i64>>("", "read_at")?,
    "failure": row.try_get::<Option<String>>("", "failure")?,
    "failedAt": row.try_get::<Option<i64>>("", "failed_at")?,
  }))
}

async fn own_source(
  db: &impl sea_orm::ConnectionTrait,
  user: i64,
  id: &str,
) -> Result<Option<sea_orm::QueryResult>, Refused> {
  let Ok(id) = id.trim().parse::<i64>() else { return Ok(None) };

  Ok(
    one(
      db,
      &format!(r#"SELECT {COLUMNS} FROM "usage_sources" WHERE "id" = $1 AND "owner_account" = $2"#),
      vec![id.into(), user.into()],
    )
    .await?,
  )
}

fn name_given(value: &Value) -> Result<String, Refused> {
  value.as_str().and_then(usage_sources::checked_name).ok_or_else(|| {
    Refused::failed(fill_marks(&words().name, &[("most", &NAME_MOST.to_string())])).with_field("name")
  })
}

// An address given, checked as a person may name it: a platform administrator any, another person the internet's
// alone.
async fn url_given(value: &Value, administrator: bool) -> Result<String, Refused> {
  let address = value
    .as_str()
    .and_then(usage_sources::checked_url)
    .ok_or_else(|| Refused::failed(&words().url).with_field("url"))?;

  if !administrator {
    usage_sources::reach(&address, true).await.map_err(|_| {
      Refused::new(StatusCode::UNPROCESSABLE_ENTITY, &words().private_address)
        .with_code("private-address")
        .with_field("url")
    })?;
  }

  Ok(address.to_string())
}

fn secret_given(value: Option<&Value>) -> Result<Option<String>, Refused> {
  match value {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(text)) if text.trim().is_empty() => Ok(None),
    Some(Value::String(text)) => plain_secret(text)
      .map(|name| Some(name.to_owned()))
      .ok_or_else(|| Refused::failed(&words().secret).with_field("secret")),
    Some(_) => Err(Refused::failed(&words().secret).with_field("secret")),
  }
}

// A source just added or changed read at once, so its figures stand before the clock's next pass.
fn read_soon(ground: std::sync::Arc<Ground>, id: i64) {
  tokio::spawn(async move {
    if let Err(why) = usage_sources::pass(&ground, Some(id)).await {
      eprintln!("usage source {id} could not be read: {why}");
    }
  });
}

/// `GET /usage-sources`: the signed-in person's own usage sources, each with its last reading.
pub struct UsageSourceList;

impl Route for UsageSourceList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/usage-sources";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (user, _) = person(&call).await?;
    let rows = all(
      call.store(),
      &format!(r#"SELECT {COLUMNS} FROM "usage_sources" WHERE "owner_account" = $1 ORDER BY "id""#),
      vec![user.into()],
    )
    .await?;
    let items = rows.iter().map(item).collect::<Result<Vec<_>, _>>()?;

    Ok(answer(StatusCode::OK, json!({ "items": items })))
  }
}

crate::moved!(UsageSourceList {
  id: "listUsageSources",
  tag: "accounts",
  summary: "The signed-in person's own usage sources with their last readings.",
  answers: [200: UsageSourcePage],
  codes: ["forbidden"],
});

/// `POST /usage-sources`: a usage source of the signed-in person's added, read at once.
pub struct UsageSourceAdd;

impl Route for UsageSourceAdd {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/usage-sources";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (user, administrator) = person(&call).await?;
    let body = call.body().await?;
    let name = name_given(body.get("name").unwrap_or(&Value::Null))?;
    let url = url_given(body.get("url").unwrap_or(&Value::Null), administrator).await?;
    let secret = secret_given(body.get("secret"))?;
    let db = call.store();
    let held = one(
      db,
      r#"SELECT COUNT(*) AS "n" FROM "usage_sources" WHERE "owner_account" = $1"#,
      vec![user.into()],
    )
    .await?
    .map(|row| row.try_get::<i64>("", "n"))
    .transpose()?
    .unwrap_or(0);

    if held >= SOURCES_MOST {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          fill_marks(&words().too_many, &[("most", &SOURCES_MOST.to_string())]),
        )
        .with_code("too-many-sources"),
      );
    }

    let added = one(
      db,
      &format!(
        r#"INSERT INTO "usage_sources" ("owner_account", "name", "url", "secret", "added_at")
           VALUES ($1, $2, $3, $4, $5) RETURNING {COLUMNS}"#
      ),
      vec![user.into(), name.into(), url.into(), secret.into(), now_ms().into()],
    )
    .await?
    .ok_or_else(|| Refused::failed("the usage source was not written"))?;
    let id: i64 = added.try_get("", "id")?;

    read_soon(call.shared_ground(), id);

    Ok(answer(StatusCode::CREATED, item(&added)?))
  }
}

crate::moved!(UsageSourceAdd {
  id: "createUsageSource",
  tag: "accounts",
  summary: "Add a usage source of the signed-in person's.",
  body: UsageSourceAsk,
  answers: [201: UsageSource],
  codes: ["bad-request", "forbidden", "private-address", "too-many-sources"],
});

/// `PATCH /usage-sources/{sourceId}`: one of the person's usage sources renamed, moved to another address, given
/// another key or none, or turned on or off. A new address or key drops the last reading and reads it at once.
pub struct UsageSourceChange;

impl Route for UsageSourceChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/usage-sources/{sourceId}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (user, administrator) = person(&call).await?;
    let id = call.param("sourceId").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let name = body.get("name").filter(|value| !value.is_null()).map(name_given).transpose()?;
    let url = match body.get("url").filter(|value| !value.is_null()) {
      Some(value) => Some(url_given(value, administrator).await?),
      None => None,
    };
    let secret = body.get("secret").map(|value| secret_given(Some(value))).transpose()?;
    let enabled = match body.get("enabled") {
      None | Some(Value::Null) => None,
      Some(Value::Bool(enabled)) => Some(*enabled),
      Some(_) => return Err(Refused::failed(&words().enabled).with_field("enabled")),
    };

    if name.is_none() && url.is_none() && secret.is_none() && enabled.is_none() {
      return Err(Refused::failed(&words().nothing));
    }

    let db = call.store();
    let source = own_source(db, user, &id).await?.ok_or_else(|| unknown(&id))?;
    let source_id: i64 = source.try_get("", "id")?;
    let held_url: String = source.try_get("", "url")?;
    let held_secret: Option<String> = source.try_get("", "secret")?;
    let moved = url.as_ref().is_some_and(|url| *url != held_url)
      || secret.as_ref().is_some_and(|secret| *secret != held_secret);

    run(
      db,
      r#"UPDATE "usage_sources" SET
           "name" = COALESCE($2, "name"),
           "url" = COALESCE($3, "url"),
           "secret" = CASE WHEN $4 THEN $5 ELSE "secret" END,
           "enabled" = COALESCE($6, "enabled"),
           "meters" = CASE WHEN $7 THEN NULL ELSE "meters" END,
           "read_at" = CASE WHEN $7 THEN NULL ELSE "read_at" END,
           "failure" = CASE WHEN $7 THEN NULL ELSE "failure" END,
           "failed_at" = CASE WHEN $7 THEN NULL ELSE "failed_at" END
         WHERE "id" = $1"#,
      vec![
        source_id.into(),
        name.into(),
        url.into(),
        secret.is_some().into(),
        secret.flatten().into(),
        enabled.into(),
        moved.into(),
      ],
    )
    .await?;

    let changed = own_source(db, user, &id).await?.ok_or_else(|| unknown(&id))?;

    if moved || enabled == Some(true) {
      read_soon(call.shared_ground(), source_id);
    }

    Ok(answer(StatusCode::OK, item(&changed)?))
  }
}

crate::moved!(UsageSourceChange {
  id: "changeUsageSource",
  tag: "accounts",
  summary: "Change one of the person's usage sources: its name, address, key or switch.",
  params: [SOURCE_ID_IN_PATH],
  body: UsageSourceChange,
  answers: [200: UsageSource],
  codes: ["bad-request", "forbidden", "private-address", "unknown-source"],
});

/// `DELETE /usage-sources/{sourceId}`: one of the person's usage sources removed with its reading; its secret
/// stays where the console keeps it.
pub struct UsageSourceRemove;

impl Route for UsageSourceRemove {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/usage-sources/{sourceId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (user, _) = person(&call).await?;
    let id = call.param("sourceId").unwrap_or_default().to_owned();
    let db = call.store();
    let source = own_source(db, user, &id).await?.ok_or_else(|| unknown(&id))?;

    run(
      db,
      r#"DELETE FROM "usage_sources" WHERE "id" = $1"#,
      vec![source.try_get::<i64>("", "id")?.into()],
    )
    .await?;

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(UsageSourceRemove {
  id: "deleteUsageSource",
  tag: "accounts",
  summary: "Remove one of the person's usage sources.",
  params: [SOURCE_ID_IN_PATH],
  answers: [204],
  codes: ["forbidden", "unknown-source"],
});
