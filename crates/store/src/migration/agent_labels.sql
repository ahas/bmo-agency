-- Every agent shown by its key alone is given its role's label, numbered from 2 by the order its owner's agents of
-- that role were added in, so every agent stands by a name (docs/role-agents.md, 「What an agent row holds」). An
-- agent whose given label another agent of the same owner is already shown or keyed by keeps none, and its next
-- write names it.
UPDATE "role_agents" AS agent
SET "label" = given."label"
FROM (
  SELECT
    ra."name",
    COALESCE(NULLIF(TRIM(r."label"), ''), ra."role")
      || CASE WHEN row_number() OVER owners = 1 THEN '' ELSE ' ' || row_number() OVER owners END AS "label"
  FROM "role_agents" ra
  LEFT JOIN "roles" r ON r."name" = ra."role"
  WINDOW owners AS (PARTITION BY ra."owner_account", ra."owner_unit", ra."role" ORDER BY ra."added_at", ra."name")
) AS given
WHERE agent."name" = given."name"
  AND agent."label" IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM "role_agents" other
    WHERE other."name" <> agent."name"
      AND other."owner_account" IS NOT DISTINCT FROM agent."owner_account"
      AND other."owner_unit" IS NOT DISTINCT FROM agent."owner_unit"
      AND (LOWER(COALESCE(other."label", other."name")) = LOWER(given."label") OR LOWER(other."name") = LOWER(given."label"))
  );
