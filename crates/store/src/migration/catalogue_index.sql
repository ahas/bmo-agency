-- The public plugin lists the store reads, each file kept as it was last read so it is searched while the list
-- cannot be reached (docs/api.md, 「catalogue」), and whether an installed repository was found in one.

CREATE TABLE "catalogue_index" (
  "address" text NOT NULL PRIMARY KEY,
  "etag" text NOT NULL DEFAULT '',
  "body" text NOT NULL DEFAULT '',
  "read_at" bigint NOT NULL DEFAULT 0,
  "asked_at" bigint NOT NULL DEFAULT 0,
  "failure" text NOT NULL DEFAULT ''
);

ALTER TABLE "catalogue_github" ADD COLUMN "listed" bigint NOT NULL DEFAULT 0;
