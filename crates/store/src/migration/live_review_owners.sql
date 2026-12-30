-- The owners of the supervisors that reviewed their live talks, a platform's as null, kept as one settings row
-- where there is one; the per-supervisor column goes (docs/store.md, 「The settings table」).

INSERT INTO "settings" ("key", "value")
SELECT 'live_review_owners', jsonb_agg(DISTINCT "supervisors"."owner_account")::text
  FROM "supervisor_settings"
  JOIN "supervisors" ON "supervisors"."name" = "supervisor_settings"."agent"
 WHERE "supervisor_settings"."live_review" <> 0
HAVING COUNT(*) > 0;

ALTER TABLE "supervisor_settings" DROP COLUMN "live_review";
