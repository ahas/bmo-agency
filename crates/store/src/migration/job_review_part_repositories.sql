-- The repository each part of the work order is meant for, a JSON list in the order of "review_parts", kept on
-- the job so the next part of the same repository goes on in the session of the part before it
-- (docs/job-review.md, 「Parts」).

ALTER TABLE "jobs" ADD COLUMN "review_part_repositories" text;
