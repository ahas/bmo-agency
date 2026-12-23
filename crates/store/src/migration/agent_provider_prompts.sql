-- The provider prompts an agent lays over its role's, a JSON object by provider; null lays none, and an empty text
-- gives the runs on its provider none (docs/role-agents.md, 「What an agent row holds」).

ALTER TABLE "role_agents" ADD COLUMN "provider_prompts" text;
