-- A custom provider is owned as every other row is: by a person's account or by an organisation unit, never both
-- (docs/providers.md, 「Who owns a custom provider」). A provider standing before this migration names neither until its
-- owner is given.
ALTER TABLE "custom_providers" ADD COLUMN IF NOT EXISTS "owner_account" bigint;
ALTER TABLE "custom_providers" ADD COLUMN IF NOT EXISTS "owner_unit" bigint;
