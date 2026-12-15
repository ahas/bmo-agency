-- Where each node of a job's pipeline stands, as JSON text (docs/job-review.md, 「Stages」). A job launched before
-- this column stood holds none and is read off its stage number.

ALTER TABLE "jobs" ADD COLUMN "review_nodes" text;
