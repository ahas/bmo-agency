-- The road of its list an agent runs on now (docs/role-agents.md, 「An agent's roads」), as
-- {"provider", "model", "account"}: none for the first of the list.
ALTER TABLE "role_agents" ADD COLUMN "road_in_use" text;
