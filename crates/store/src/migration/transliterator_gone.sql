-- The transliterator role and its agents are retired: the rows a store held for the role go, and the history
-- of the runs it made stays.

DELETE FROM "role_agents" WHERE "role" = 'transliterator';
DELETE FROM "role_provider_prompts" WHERE "role" = 'transliterator';
DELETE FROM "role_provider_prompt_seeded" WHERE "role" = 'transliterator';
DELETE FROM "role_slot_requests" WHERE "role" = 'transliterator';
DELETE FROM "role_slot_reservations" WHERE "role" = 'transliterator';
DELETE FROM "role_sessions" WHERE "role" = 'transliterator';
DELETE FROM "roles" WHERE "name" = 'transliterator';
DELETE FROM "role_seeded" WHERE "name" = 'transliterator';
