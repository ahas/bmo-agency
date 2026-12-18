-- The model a run's subagents run on, where its provider's program reads one (docs/provider-order.md,
-- 「The subagent model」): the road's own, on a role's agent.

ALTER TABLE "role_agents" ADD COLUMN "subagent_model" text;
