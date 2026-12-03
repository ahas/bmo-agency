-- Whose text each prompt row holds (docs/store.md, 「Its seeds」): `follows_release` marks a row the release
-- gives, whose text the settling writes again whenever the release's text differs, and leaves a row a person
-- wrote alone. A row stands unmarked until the record of released texts classifies it, so the default is the
-- one that never overwrites what a person wrote; every row written from then on names the mark itself.
ALTER TABLE "roles" ADD COLUMN "follows_release" bigint DEFAULT 0 NOT NULL;
ALTER TABLE "role_provider_prompts" ADD COLUMN "follows_release" bigint DEFAULT 0 NOT NULL;
ALTER TABLE "base_prompts" ADD COLUMN "follows_release" bigint DEFAULT 0 NOT NULL;
