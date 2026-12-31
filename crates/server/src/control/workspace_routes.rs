//! An item's workspace across the boundary (docs/worker-slots.md, 「An item's workspace」): its job branch read in
//! every repository it stands in, the files the items at work change alike, and the item's checkouts cleaned once
//! no job of it is at work.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{Workspace, WorkspaceCleaned, WorkspaceJob};
use serde_json::json;

use super::{Call, Refused, Route, answer};
use crate::places::Ground;
use crate::places::loan_branch::job_branch;
use crate::places::workspace;

// The item the path names.
fn item_of(call: &Call) -> Result<i64, Refused> {
  call
    .param("itemId")
    .and_then(|item| item.parse::<i64>().ok())
    .filter(|item| *item > 0)
    .ok_or_else(|| {
      Refused::new(StatusCode::BAD_REQUEST, "an item's number is required").with_code("bad-request")
    })
}

// Whether a job of the item is at work now.
async fn at_work(ground: &Ground, item: i64) -> Result<bool, Refused> {
  Ok(
    crate::queue::holds::jobs_at_work(&ground.db)
      .await?
      .iter()
      .any(|(_, of, _)| *of == item),
  )
}

/// `GET /items/{itemId}/workspace`: the item's job branch in every repository it stands in, its jobs and the
/// clashes of its branch.
pub struct WorkspaceRead;

impl Route for WorkspaceRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/items/{itemId}/workspace";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let item = item_of(&call)?;
    let ground = call.shared_ground();
    let ground = ground.as_ref();
    let jobs = crate::job_facts::latest_of_item(&ground.db, item)
      .await?
      .iter()
      .filter_map(|row| {
        let state: String = row.try_get("", "state").ok()?;
        let stage = row.try_get::<Option<i64>>("", "review_stage").ok().flatten().unwrap_or(0);
        let stages = row
          .try_get::<Option<String>>("", "review_stages")
          .ok()
          .flatten()
          .and_then(|stages| serde_json::from_str::<Vec<serde_json::Value>>(&stages).ok())
          .map_or(1, |stages| stages.len().max(1) as i64);

        Some(WorkspaceJob {
          id: row.try_get("", "id").ok()?,
          last_stage: state == "reviewing" && stage >= stages,
          state,
          worker_name: row.try_get("", "worker_name").ok()?,
        })
      })
      .collect();
    let mut clashes = workspace::overlaps(ground).await?;

    clashes.overlaps.retain(|overlap| overlap.items.contains(&item));
    clashes.main_clashes.retain(|clash| clash.item == item);

    Ok(answer(
      StatusCode::OK,
      json!(Workspace {
        item_id: item,
        branch: job_branch(item),
        at_work: at_work(ground, item).await?,
        jobs,
        branches: workspace::branches(ground, item).await?,
        overlaps: clashes.overlaps,
        main_clashes: clashes.main_clashes,
      }),
    ))
  }
}

crate::moved!(WorkspaceRead {
  id: "readItemsByItemIdWorkspace",
  tag: "workspaces",
  summary: "An item's workspace: its job branch in every repository it stands in, with the commits ahead and behind the main, the changed files and the diff, the checkout it stands in and its dev server's address and the last lines of its log; the item's jobs, each saying whether a pass now hands it its close; and the files it changes alike with another item at work.",
  params: [ITEM_ID_IN_PATH],
  answers: [200: Workspace],
  codes: ["bad-request"],
});

/// `GET /workspace-overlaps`: what the branches of the live items clash on, with main and with each other.
pub struct WorkspaceOverlapList;

impl Route for WorkspaceOverlapList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/workspace-overlaps";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let ground = call.shared_ground();
    let clashes = workspace::overlaps(&ground).await?;

    Ok(answer(StatusCode::OK, json!(clashes)))
  }
}

crate::moved!(WorkspaceOverlapList {
  id: "listWorkspaceOverlaps",
  tag: "workspaces",
  summary: "The files two live items change alike in one repository, with those whose merge would clash, and each branch's clash with main.",
  answers: [200: WorkspaceOverlaps],
});

/// `POST /items/{itemId}/workspace/clean`: the item's checkouts cleaned, refused while a job of it is at work.
pub struct WorkspaceClean;

impl Route for WorkspaceClean {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/items/{itemId}/workspace/clean";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let item = item_of(&call)?;

    let ground = call.shared_ground();

    if at_work(&ground, item).await? {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("a job of item {item} is at work, so its workspace stays"),
        )
        .with_code("job-at-work"),
      );
    }

    let lines = workspace::clean(&ground, item).await?;

    Ok(answer(StatusCode::OK, json!(WorkspaceCleaned { lines })))
  }
}

crate::moved!(WorkspaceClean {
  id: "createItemsByItemIdWorkspaceClean",
  tag: "workspaces",
  summary: "Clean an item's workspace once no job of it is at work: its dev server taken down, what it left running swept, its lent checkout given back to the main and taken away, and its landed branches deleted.",
  params: [ITEM_ID_IN_PATH],
  answers: [200: WorkspaceCleaned],
  codes: ["bad-request", "job-at-work"],
});
