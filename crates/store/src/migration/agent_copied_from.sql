-- The seat an agent was copied of, none for an agent that is no copy (docs/role-agents.md, 「A seat copied into a
-- place」).

ALTER TABLE "role_agents" ADD COLUMN "copied_from" text;
