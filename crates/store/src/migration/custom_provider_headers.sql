-- A custom provider's headers: what every request to its addresses carries beside its key, by name, kept as a JSON
-- object of names and values (docs/providers.md, 「The form」). A provider standing before this migration carries
-- none.
ALTER TABLE "custom_providers" ADD COLUMN IF NOT EXISTS "headers" text NOT NULL DEFAULT '{}';
