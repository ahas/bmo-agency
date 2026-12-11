-- The job a job was resumed from: set when the owner has a supervisor launch a stopped job's item again from
-- the stage it stopped at, empty for a job launched from its first stage (docs/job-review.md, 「A stopped job
-- resumed」).

ALTER TABLE "jobs" ADD COLUMN "resumed_from" bigint;
