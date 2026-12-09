-- What each stage of a job's plan names for its seat, and the place and account its launch was for, kept on the
-- job as its launch read them so the stage's turn resolves the same seat after a restart (docs/job-review.md,
-- 「Stages」). The stage of a job launched before this column stood is its one stage, whose seat is the job's own.

ALTER TABLE "jobs" ADD COLUMN "stage_seats" text;
