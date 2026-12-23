-- Who owns each shared plugin, as its catalogue record says it: the row its owner relation is written from.
CREATE TABLE "catalogue_owners" (
  "object" text PRIMARY KEY,
  "owner_account" text NOT NULL
);
