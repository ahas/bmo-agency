-- The registration that answers a supervisor's live talk, none where the live talk is off, and whether its
-- room's recent messages go with a turn, off where none was saved (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "live_model" text;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_recent_on" bigint;
