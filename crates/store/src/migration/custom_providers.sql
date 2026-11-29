-- Providers in one form (docs/providers.md): a custom provider the owner adds, its addresses each with its most
-- requests at once, and the models it lists, whose settings stay on the model. A model's address laid by a
-- provider names it and carries its protocol and its most; every address keeps its weight in the round new
-- sessions are placed by (docs/providers.md, 「One model at several addresses」).
CREATE TABLE IF NOT EXISTS "custom_providers" (
  "name" text PRIMARY KEY,
  "label" text NOT NULL,
  "protocol" text NOT NULL,
  "key_file" text,
  "enabled" bigint NOT NULL DEFAULT 1,
  "added_at" bigint NOT NULL
);
CREATE TABLE IF NOT EXISTS "custom_provider_addresses" (
  "provider" text NOT NULL REFERENCES "custom_providers" ("name") ON DELETE CASCADE,
  "node" text NOT NULL,
  "position" bigint NOT NULL,
  "url" text NOT NULL,
  "most_runs" bigint,
  PRIMARY KEY ("provider", "node")
);
CREATE TABLE IF NOT EXISTS "custom_provider_models" (
  "provider" text NOT NULL REFERENCES "custom_providers" ("name") ON DELETE CASCADE,
  "registration" text NOT NULL,
  "position" bigint NOT NULL,
  PRIMARY KEY ("provider", "registration")
);
ALTER TABLE "registered_model_addresses" ADD COLUMN IF NOT EXISTS "provider" text;
ALTER TABLE "registered_model_addresses" ADD COLUMN IF NOT EXISTS "protocol" text NOT NULL DEFAULT 'openai';
ALTER TABLE "registered_model_addresses" ADD COLUMN IF NOT EXISTS "most_runs" bigint;
ALTER TABLE "registered_model_addresses" ADD COLUMN IF NOT EXISTS "placed_weight" bigint NOT NULL DEFAULT 0;
