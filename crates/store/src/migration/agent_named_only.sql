-- An agent held for the runs that name it: let in on a run naming it by its key and on no other, never a candidate
-- for a launch naming a model and a role, nor for a run naming no agent (docs/role-agents.md, 「Which agent a run
-- takes」). Off keeps every agent as it was.
ALTER TABLE "role_agents" ADD COLUMN "named_only" bigint DEFAULT 0 NOT NULL;
