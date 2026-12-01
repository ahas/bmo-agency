-- A declaration says whether the people given an agent of it may change that agent, on by default; an agent given
-- of a declaration names it, so a fixed declaration's change is laid on every agent given of it (docs/role-agents.md,
-- 「The agents an account is given」).

ALTER TABLE "role_agents" ADD COLUMN "editable" bigint NOT NULL DEFAULT 1;
ALTER TABLE "role_agents" ADD COLUMN "declared_from" text;

-- A person's first seat of a role stands given of the platform's declaration of it, where one is held.
UPDATE "role_agents" AS "seat" SET "declared_from" = "declaration"."name"
  FROM "role_agents" AS "declaration"
  WHERE "declaration"."declared" = 1 AND "declaration"."owner_unit" IS NULL
    AND "declaration"."role" = "seat"."role" AND "seat"."declared" = 0 AND "seat"."owner_account" IS NOT NULL
    AND "seat"."name" = "seat"."role" || '-u' || "seat"."owner_account";

-- A unit holds no seat, so a slot request no longer keeps the units of its account's path.
ALTER TABLE "role_slot_requests" DROP COLUMN "units";
