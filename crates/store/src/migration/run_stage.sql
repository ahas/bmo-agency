-- The stage of the item's work order a job turn's run works, written on the run as it opens so every figure the
-- run keeps is counted to a stage of the item (docs/run-records.md, 「The run ledger」). Counted from 1, the same
-- number the item's review writes its entries under (docs/job-review.md, 「The record」). A run naming no stage
-- works none: every run that is no job's turn, and a job's turn opened before the stage stood kept.

ALTER TABLE "runs" ADD COLUMN "stage" bigint;
