-- The most tokens a run's thinking may spend, where its provider's program reads a cap
-- (docs/provider-order.md, 「Effort and thinking」): the road's own, on a supervisor and on a role's agent.

ALTER TABLE "supervisors" ADD COLUMN "thinking_budget" bigint;
ALTER TABLE "role_agents" ADD COLUMN "thinking_budget" bigint;
