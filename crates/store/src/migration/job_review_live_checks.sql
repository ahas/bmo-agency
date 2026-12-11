-- The checks owed once the change is live, named by the word that ran a stage on, kept on the job so the final
-- report carries them to the orderer (docs/job-review.md, 「The worker's word that the work is done」).

ALTER TABLE "jobs" ADD COLUMN "review_live_checks" text;
