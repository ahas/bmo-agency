-- The store's record of what it installed from a GitHub repository: the ref and commit it pinned and the newest
-- commit it has seen upstream, so the store can tell the person an update stands and move the copy onto it
-- (docs/person-nodes.md, 「Installing from a repository」).

CREATE TABLE "catalogue_github" (
  "company" bigint NOT NULL,
  "item" text NOT NULL,
  "repository" text NOT NULL,
  "git_ref" text NOT NULL,
  "commit" text NOT NULL,
  "account" text NOT NULL,
  "checked_at" bigint NOT NULL DEFAULT 0,
  "upstream" text NOT NULL DEFAULT '',
  "waiting" bigint NOT NULL DEFAULT 0,
  PRIMARY KEY ("company", "item")
);
