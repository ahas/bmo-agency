-- The hearing and voice registrations a supervisor's live talk uses and how long it waits for a line to end; null
-- is the default of each (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "live_hearing" bigint;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_voice" bigint;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_silence_ms" bigint;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_patience_ms" bigint;
