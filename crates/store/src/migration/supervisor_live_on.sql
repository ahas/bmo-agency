-- Whether a supervisor's live talk is on, apart from the model that answers it; on where one was already named
-- (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "live_on" bigint;
UPDATE "supervisor_settings" SET "live_on" = 1 WHERE "live_model" IS NOT NULL;
