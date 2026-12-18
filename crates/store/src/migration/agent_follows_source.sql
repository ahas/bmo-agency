-- A copy of an agent follows its source (docs/role-agents.md, 「A seat copied into a place」): `overrides` names the
-- settings a project set for itself, which the source's changes do not reach, and `ending` marks a copy whose
-- source is gone, kept off until its work ends.

ALTER TABLE "role_agents" ADD COLUMN "overrides" text;
ALTER TABLE "role_agents" ADD COLUMN "ending" bigint NOT NULL DEFAULT 0;

-- A copy keeps as its own every setting whose value differs from its source's now, since nothing records who set it.
UPDATE "role_agents" AS c
SET "overrides" = found.names
FROM (
  SELECT c."name" AS "name",
         (SELECT json_agg(v.setting ORDER BY v.ordinal)::text
            FROM (VALUES
              (1, 'label', c."label" IS DISTINCT FROM s."label"),
              (2, 'homeNode', c."home_node" IS DISTINCT FROM s."home_node"),
              (3, 'roads',
                 nullif(c."provider", '') IS DISTINCT FROM nullif(s."provider", '')
                 OR nullif(c."account", '') IS DISTINCT FROM nullif(s."account", '')
                 OR nullif(c."model", '') IS DISTINCT FROM nullif(s."model", '')
                 OR nullif(c."effort", '') IS DISTINCT FROM nullif(s."effort", '')
                 OR nullif(c."thinking", '') IS DISTINCT FROM nullif(s."thinking", '')
                 OR c."thinking_budget" IS DISTINCT FROM s."thinking_budget"
                 OR c."answer_tokens" IS DISTINCT FROM s."answer_tokens"
                 OR nullif(c."advisor", '') IS DISTINCT FROM nullif(s."advisor", '')
                 OR nullif(c."subagent_model", '') IS DISTINCT FROM nullif(s."subagent_model", '')
                 OR jsonb_strip_nulls(coalesce(nullif(c."fallbacks", ''), '[]')::jsonb)
                    IS DISTINCT FROM jsonb_strip_nulls(coalesce(nullif(s."fallbacks", ''), '[]')::jsonb)),
              (4, 'followsAsker', c."follows_asker" IS DISTINCT FROM s."follows_asker"),
              (5, 'enabled', s."project_use" <> 0 AND c."enabled" IS DISTINCT FROM s."enabled"),
              (6, 'prompt', nullif(c."prompt", '') IS DISTINCT FROM nullif(s."prompt", '')),
              (7, 'bundles', coalesce(nullif(c."bundles", '[]'), '') IS DISTINCT FROM coalesce(nullif(s."bundles", '[]'), '')),
              (8, 'skills', coalesce(nullif(c."skills", '[]'), '') IS DISTINCT FROM coalesce(nullif(s."skills", '[]'), '')),
              (9, 'mcpOff', coalesce(nullif(c."mcp_off", '[]'), '') IS DISTINCT FROM coalesce(nullif(s."mcp_off", '[]'), '')),
              (10, 'keepsCache', c."keeps_cache" IS DISTINCT FROM s."keeps_cache"),
              (11, 'sessions', c."sessions" IS DISTINCT FROM s."sessions"),
              (12, 'foldRatio', c."fold_ratio" IS DISTINCT FROM s."fold_ratio")
            ) AS v(ordinal, setting, differs)
           WHERE v.differs) AS names
  FROM "role_agents" c
  JOIN "role_agents" s
    ON s."name" = c."copied_from"
   AND s."owner_account" IS NOT DISTINCT FROM c."owner_account"
   AND s."owner_unit" IS NOT DISTINCT FROM c."owner_unit"
) AS found
WHERE c."name" = found."name" AND found.names IS NOT NULL;
