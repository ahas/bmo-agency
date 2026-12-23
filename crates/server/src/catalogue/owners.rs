//! Who owns each shared plugin, kept as the owner relation of `agency/plugin:<company>-<id>`
//! (docs/account-isolation.md, 「Relations」): filed from the catalogue's records, asked where its listing is set.

use std::collections::BTreeSet;

use crate::relations::{Kind, Relation, Subject, Tuple};

use super::{Fault, Kept, Reader};
use crate::places::Ground;

fn object(company: i64, id: &str) -> String {
  Kind::Plugin.object(format!("{company}-{id}"))
}

/// Files each plugin's owner as its record names it, and sets the relations right where one changed. What cannot be
/// written is said and left to the next read and the reconcile beat.
pub(super) async fn file(ground: &Ground, company: i64, owners: &[(&str, &str)]) {
  let mut changed = false;

  for &(id, owner) in owners {
    let written = store::run(
      &ground.db,
      r#"INSERT INTO "catalogue_owners" ("object", "owner_account") VALUES ($1, $2)
         ON CONFLICT ("object") DO UPDATE SET "owner_account" = EXCLUDED."owner_account"
         WHERE "catalogue_owners"."owner_account" <> EXCLUDED."owner_account""#,
      vec![object(company, id).into(), owner.into()],
    )
    .await;

    match written {
      Ok(rows) => changed |= rows > 0,
      Err(why) => eprintln!("catalogue: the owner of {id} was not filed: {why}"),
    }
  }

  if changed && let Err(why) = crate::relations::reconcile(ground).await {
    eprintln!("catalogue: the owner relations were not set right: {why}");
  }
}

fn editing(reader: &Reader, id: &str) -> Tuple {
  Tuple::new(Subject::User(reader.person()), Relation::Editor, object(reader.company(), id))
}

/// Those of the plugins whose listing the reader sets; none where the account service does not answer.
pub(super) async fn editable(ground: &Ground, reader: &Reader, apps: &[Kept]) -> BTreeSet<String> {
  let asked: Vec<Tuple> = apps.iter().map(|app| editing(reader, &app.id)).collect();

  match crate::relations::of(ground).checks(&asked).await {
    Ok(allowed) => apps
      .iter()
      .zip(allowed)
      .filter(|(_, may)| *may)
      .map(|(app, _)| app.id.clone())
      .collect(),
    Err(why) => {
      eprintln!("catalogue: {why}");
      BTreeSet::new()
    }
  }
}

/// Refuses the reader who does not set the plugin's listing, and where that could not be asked.
pub(super) async fn may_edit(ground: &Ground, reader: &Reader, id: &str) -> Result<(), Fault> {
  match crate::relations::edits(ground, reader.person(), &object(reader.company(), id)).await {
    Ok(true) => Ok(()),
    Ok(false) => Err(Fault::Forbidden(format!("the listing of {id} is not the person's to set"))),
    Err(why) => {
      eprintln!("catalogue: {why}");
      Err(Fault::Unchecked)
    }
  }
}
