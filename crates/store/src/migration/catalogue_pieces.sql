-- The instruction pieces an installed content item leaves with the account that holds a copy: the persona its
-- agents wear and the system prompt they are given, stood while the copy stands and taken away when it goes
-- (docs/person-nodes.md, 「Shared apps」 and docs/prompt-layers.md, 「The installed pieces」).

CREATE TABLE "catalogue_pieces" (
  "account" text NOT NULL,
  "item" text NOT NULL,
  "kind" text NOT NULL,
  "text" text NOT NULL,
  "version" text NOT NULL,
  "at" bigint NOT NULL,
  PRIMARY KEY ("account", "item")
);
