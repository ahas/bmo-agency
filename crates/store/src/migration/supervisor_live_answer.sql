-- A supervisor's live talk is answered by its own session alone: the model that answered first and the switch that
-- sent it the room's recent messages go, and a run such an answer left open is closed as cut
-- (docs/supervisors.md, 「The live talk」).

ALTER TABLE "supervisor_settings" DROP COLUMN "live_model";
ALTER TABLE "supervisor_settings" DROP COLUMN "live_recent_on";
UPDATE "runs" SET "finished_at" = "started_at", "outcome" = 'cut'
  WHERE "finished_at" IS NULL AND "work_unit" LIKE 'live:%';
