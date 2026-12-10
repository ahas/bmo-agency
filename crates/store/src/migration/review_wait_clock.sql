-- When a job's present review wait began with no turn running, when its orderer was last told of it, and when it
-- was raised to the owner's room (docs/job-review.md, 「The checks」).
ALTER TABLE "jobs" ADD COLUMN "review_since" bigint;
ALTER TABLE "jobs" ADD COLUMN "review_told_at" bigint;
ALTER TABLE "jobs" ADD COLUMN "review_wait_raised_at" bigint;
