-- The transliterator goes out on its agents' own roads, never on the road of the supervisor whose narration asks
-- it (docs/agent-roles.md, 「The translator and the transliterator roles」); the role row a store was seeded with
-- before followed its asker, and a seed never touches a row the store holds.
UPDATE "roles" SET "follows_asker" = 0 WHERE "name" = 'transliterator';
