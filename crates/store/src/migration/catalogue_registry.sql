-- The store's record of what it installed from an outside skill registry: the version and source hash it pinned,
-- the verdict it was installed under and the newest version it has seen upstream.

CREATE TABLE "catalogue_registry" (
  "company" bigint NOT NULL,
  "item" text NOT NULL,
  "registry" text NOT NULL,
  "publisher" text NOT NULL,
  "slug" text NOT NULL,
  "version" text NOT NULL,
  "source_hash" text NOT NULL,
  "verdict" text NOT NULL,
  "account" text NOT NULL,
  "checked_at" bigint NOT NULL DEFAULT 0,
  "upstream" text NOT NULL DEFAULT '',
  "waiting" bigint NOT NULL DEFAULT 0,
  PRIMARY KEY ("company", "item")
);
