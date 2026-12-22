-- The moment each held session last answered, in epoch milliseconds, seeded from the latest finished run of
-- its supervisor, or of its room (docs/sessions.md, 「A session gone cold is not asked」).

ALTER TABLE "supervisors" ADD COLUMN "answered_at" bigint;
ALTER TABLE "own_room_sessions" ADD COLUMN "answered_at" bigint;
ALTER TABLE "room_sessions" ADD COLUMN "answered_at" bigint;

UPDATE "supervisors" s SET "answered_at" =
  (SELECT MAX(r."finished_at") FROM "runs" r WHERE r."agent" = s."name")
  WHERE s."session_id" IS NOT NULL;
UPDATE "own_room_sessions" s SET "answered_at" =
  (SELECT MAX(r."finished_at") FROM "runs" r WHERE r."agent" = s."agent" AND r."chat_id" = s."chat_id")
  WHERE s."session_id" IS NOT NULL;
UPDATE "room_sessions" s SET "answered_at" =
  (SELECT MAX(r."finished_at") FROM "runs" r WHERE r."agent" = s."agent" AND r."chat_id" = s."chat_id")
  WHERE s."harness_session" IS NOT NULL;
