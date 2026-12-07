-- A supervisor is a person's: an organisation unit holds none and only declares agents for its people
-- (docs/agent-ownership.md, 「What the supervisor's row carries」). A supervisor standing under a unit at this
-- migration is filed under the settings' administrator, the owner every platform supervisor is filed under, or
-- under nobody where the settings name none, which the settling files under the administrator once one stands.

UPDATE "supervisors" SET "owner_account" = (
    SELECT substring(btrim("value") FROM '^[+-]?[0-9]+')::bigint FROM "settings" WHERE "key" = 'users_administrator'
  )
WHERE "owner_unit" IS NOT NULL AND "owner_account" IS NULL;

ALTER TABLE "supervisors" DROP COLUMN "owner_unit";
