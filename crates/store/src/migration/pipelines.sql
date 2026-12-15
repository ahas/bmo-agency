-- The pipelines a job may run (docs/job-review.md, 「Stages」): a name and its latest version, and every version
-- written, each a definition of nodes and edges that is never changed once written. A removed pipeline keeps its
-- versions; a job started on one keeps the version it started on. Times are epoch milliseconds, as the store's
-- other times are.

CREATE TABLE IF NOT EXISTS "pipelines" (
  "name" TEXT PRIMARY KEY,
  "version" BIGINT NOT NULL,
  "removed_at" BIGINT
);

CREATE TABLE IF NOT EXISTS "pipeline_versions" (
  "name" TEXT NOT NULL,
  "version" BIGINT NOT NULL,
  "definition" JSONB NOT NULL,
  "written_by" TEXT NOT NULL,
  "written_at" BIGINT NOT NULL,
  PRIMARY KEY ("name", "version")
);
