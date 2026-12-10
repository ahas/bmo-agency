-- What each stage of a job's plan actually ran on: the agent, its role and the road its turn went out on, kept
-- per stage number as the stage settles its seat, so a read of the job answers each stage's own seat beside the
-- plan (docs/job-review.md, 「Stages」). A stage the job has not reached keeps nothing, and a job launched before
-- this column stood answers its stages from the seat the job itself holds.

ALTER TABLE "jobs" ADD COLUMN "stage_taken" text;
