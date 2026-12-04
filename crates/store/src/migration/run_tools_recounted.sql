-- A closed run standing at nought calls while `tool` lines of its unit stand within its span was counted under its
-- agent's name alone, which a job's lines never stand under. Such a run is counted again as a run is counted as it
-- closes: every `tool` line of its unit within its span. A job's lines are never pruned, so the count is whole; a run
-- whose span holds no `tool` line keeps its real nought (docs/run-records.md, 「The run ledger」).

UPDATE "runs" r SET "tool_count" = (SELECT COUNT(*) FROM "agent_log" l
                                     WHERE l."run" = r."work_unit" AND l."kind" = 'tool'
                                       AND l."at" >= r."started_at" AND l."at" <= r."finished_at")
 WHERE r."finished_at" IS NOT NULL AND r."tool_count" = 0
   AND EXISTS (SELECT 1 FROM "agent_log" l
                WHERE l."run" = r."work_unit" AND l."kind" = 'tool'
                  AND l."at" >= r."started_at" AND l."at" <= r."finished_at");
