-- A person's own roles and their changes over a role they did not make (docs/store.md, 「Its tables」). A role with
-- an "owner_account" is that account's own. "role_layers" holds what one account lays over a role: a field left null
-- keeps the role's value, "off" is 1 where the account takes no run of it, and it goes with its role.

ALTER TABLE "roles" ADD COLUMN "owner_account" bigint;

CREATE TABLE IF NOT EXISTS "role_layers" (
  "role" text NOT NULL REFERENCES "roles" ("name") ON DELETE CASCADE ON UPDATE CASCADE,
  "account" bigint NOT NULL,
  "prompt" text,
  "description" text,
  "bundles" text,
  "skills" text,
  "off" bigint NOT NULL DEFAULT 0,
  "updated_at" bigint NOT NULL,
  PRIMARY KEY ("role", "account")
);
