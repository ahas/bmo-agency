-- What a supervisor's separate live talk session runs with; null is the default (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "live_effort" text;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_thinking" bigint;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_advisor" text;
