-- Every road names the account it goes out on (docs/provider-order.md, 「A row's roads, in their order」): the first
-- road's account on an agent's and a supervisor's row, a supervisor's roads after its first, and an api-key account's
-- workspace.
ALTER TABLE "role_agents" ADD COLUMN IF NOT EXISTS "account" text;
ALTER TABLE "supervisors" ADD COLUMN IF NOT EXISTS "account" text;
ALTER TABLE "supervisors" ADD COLUMN IF NOT EXISTS "fallbacks" text NOT NULL DEFAULT '[]';
ALTER TABLE "claude_accounts" ADD COLUMN IF NOT EXISTS "workspace" text;
