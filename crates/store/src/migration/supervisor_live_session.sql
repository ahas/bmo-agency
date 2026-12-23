-- Which session answers a supervisor's live talk, the road a separate one takes and whether the two sessions pass
-- words; null holds each to its default (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "live_answer" text;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_road" text;
ALTER TABLE "supervisor_settings" ADD COLUMN "live_exchange" bigint;
