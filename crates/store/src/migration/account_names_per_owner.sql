-- A Claude account's name stands apart within its owner's own accounts alone: the platform's, one person's or one
-- organisation unit's. Nobody sees another owner's names, so a name another owner holds refuses nothing
-- (docs/cache-fallback.md, 「The Claude Code provider's accounts」). Its id stays one across every owner.

DROP INDEX IF EXISTS "claude_accounts_name";

CREATE UNIQUE INDEX "claude_accounts_owner_name"
  ON "claude_accounts" (COALESCE("owner_account", -1), COALESCE("owner_unit", -1), "name");
