-- The kind of place a record's agent names: a supervisor's name and a repository's are two name spaces, so a
-- supervisor and a checkout of one name keep their records apart by it (docs/agents.md, 「Two axes」;
-- docs/run-records.md). `supervisor`, `checkout` or `role`; none where the writer names none.
ALTER TABLE "agent_log" ADD COLUMN "agent_kind" text;
ALTER TABLE "runs" ADD COLUMN "agent_kind" text;

-- What a standing line outside every job already says of its writer: a supervisor's own line, or a checkout's under a
-- name only a checkout ever had. A job's line is never a supervisor's, which its job says, so the lines of jobs keep
-- none and are not rewritten.
UPDATE "agent_log" SET "agent_kind" = 'supervisor'
  WHERE "job_id" IS NULL AND "agent" IN (SELECT "name" FROM "supervisors");
UPDATE "agent_log" SET "agent_kind" = 'checkout'
  WHERE "job_id" IS NULL AND "agent_kind" IS NULL
    AND "agent" IN (SELECT "worker_name" FROM "jobs") AND "agent" NOT IN (SELECT "name" FROM "supervisors");

UPDATE "runs" SET "agent_kind" = 'supervisor' WHERE "agent" IN (SELECT "name" FROM "supervisors");
UPDATE "runs" SET "agent_kind" = 'checkout'
  WHERE "agent_kind" IS NULL AND "agent" IN (SELECT "worker_name" FROM "jobs");
