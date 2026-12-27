-- Whether a supervisor reviews a live talk once it has ended; null is off (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "live_review" bigint;
