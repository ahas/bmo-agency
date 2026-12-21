-- The hours an account's agents rest at a provider, standing over the provider's peak hours: one row a provider the
-- account set, its windows a JSON list of days, starts, ends and timezone (empty where they rest at none of it), and
-- when it was last written in epoch milliseconds. No row leaves the provider's peak hours to hold.

CREATE TABLE IF NOT EXISTS "account_rest_hours" (
  "account" bigint NOT NULL,
  "provider" text NOT NULL,
  "windows" text NOT NULL,
  "updated_at" bigint NOT NULL,
  PRIMARY KEY ("account", "provider")
);
