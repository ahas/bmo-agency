-- An agent's display name, apart from the key every reference names it by; null where its key stands for it
-- (docs/role-agents.md, 「What an agent row holds」).
ALTER TABLE "role_agents" ADD COLUMN IF NOT EXISTS "label" text;
