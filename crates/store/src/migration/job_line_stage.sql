-- The stage of the item's work order a job's line was written under, the number the run ledger keeps on the send's
-- run (docs/run-records.md, 「Agent log」). A line filed before the column stood takes the stage of the ledger's run
-- whose unit and span hold it. A job's lines are never pruned, so the fill is whole; a line no staged run holds
-- keeps none.

ALTER TABLE "agent_log" ADD COLUMN "stage" bigint;

UPDATE "agent_log" l SET "stage" = r."stage" FROM "runs" r
 WHERE l."job_id" IS NOT NULL AND r."stage" IS NOT NULL
   AND l."run" = r."work_unit" AND l."at" >= r."started_at" AND l."at" <= r."finished_at";
