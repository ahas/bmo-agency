-- A supervisor that serves the platform is marked so (docs/supervisors.md, 「Serving the platform」). The
-- supervisors standing at this migration that the settings' administrator owns, or that no one owns yet and the
-- seed files under the administrator, are the platform's operators and are marked; every other is a person's.

ALTER TABLE "supervisors" ADD COLUMN "serves_platform" bigint DEFAULT 0 NOT NULL;

UPDATE "supervisors" SET "serves_platform" = 1
WHERE "owner_unit" IS NULL
  AND ("owner_account" IS NULL
    OR "owner_account" = (
      SELECT substring(btrim("value") FROM '^[+-]?[0-9]+')::bigint FROM "settings" WHERE "key" = 'users_administrator'
    ));
