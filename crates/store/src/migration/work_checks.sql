-- The checks run when a coder says the work is done (docs/job-review.md, 「The worker's word that the work is
-- done」): a name that never changes, its label, the command that runs in a checkout, the words handed back to the
-- coder where it fails, the repositories it is for (a JSON list, none meaning every one), whether it runs once a
-- job or once for every changed repository, whether it is on, and how long it may run. "work_check_seeded" holds
-- the name of every check the policy has given, so one the owner removed stays removed.

CREATE TABLE IF NOT EXISTS "work_checks" (
  "name" TEXT PRIMARY KEY,
  "label" TEXT NOT NULL,
  "command" TEXT NOT NULL,
  "words" TEXT NOT NULL,
  "repositories" TEXT NOT NULL DEFAULT '[]',
  "once" BOOLEAN NOT NULL DEFAULT false,
  "enabled" BOOLEAN NOT NULL DEFAULT true,
  "timeout_seconds" BIGINT NOT NULL,
  "updated_at" BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS "work_check_seeded" (
  "name" TEXT PRIMARY KEY
);
