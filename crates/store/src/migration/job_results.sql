-- The files a job named as made for whoever asked for the work, a JSON array of each one's name and SHA-256
-- (docs/job-review.md, 「The worker's word that the work is done」).

ALTER TABLE "jobs" ADD COLUMN "results" text;
