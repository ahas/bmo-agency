-- The parts an investigation divided its work into, and the report that division stands on, kept on the job so
-- every part's implementation and verification is handed what the investigation found (docs/job-review.md,
-- 「Parts」). A job launched before this column stood names no parts and runs as one line.

ALTER TABLE "jobs" ADD COLUMN "review_parts" text;
ALTER TABLE "jobs" ADD COLUMN "review_finding" text;
