-- Each role holding no declaration is given one, `platform-<role>`, made of its first switched-on agent of no owner,
-- its owner none and marked declared (docs/role-agents.md, 「What an agent is」). A role with none holds no
-- declaration.
INSERT INTO "role_agents"
  ("name", "role", "provider", "model", "effort", "thinking", "answer_tokens", "enabled", "keeps_cache", "fold_ratio",
   "prompt", "bundles", "skills", "added_at", "sessions", "owner_account", "owner_unit", "home_node", "advisor",
   "follows_asker", "fallbacks", "label", "account", "place", "rest", "declared")
SELECT DISTINCT ON (a."role")
       'platform-' || a."role", a."role", a."provider", a."model", a."effort", a."thinking", a."answer_tokens", 1,
       a."keeps_cache", a."fold_ratio", a."prompt", a."bundles", a."skills", a."added_at", a."sessions", NULL, NULL,
       NULL, a."advisor", a."follows_asker", a."fallbacks", NULL, a."account", NULL, 1, 1
FROM "role_agents" a
WHERE a."enabled" = 1
  AND a."declared" = 0
  AND a."owner_unit" IS NULL
  AND a."owner_account" IS NULL
  AND NOT EXISTS (SELECT 1 FROM "role_agents" d WHERE d."role" = a."role" AND d."declared" = 1 AND d."declared_by" IS NULL)
ORDER BY a."role", a."name"
ON CONFLICT ("name") DO NOTHING
