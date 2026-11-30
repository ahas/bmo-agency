-- The unit that declared a role, where a unit did rather than the policy's seed or a person (docs/agent-roles.md,
-- 「A role a unit declares」): the unit changes it as it starts and takes it, with its agents, as it is removed.

ALTER TABLE "roles" ADD COLUMN "declared_by" text;
