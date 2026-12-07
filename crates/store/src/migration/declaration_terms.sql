-- A declaration holds fixed the groups of its settings its people may not change on the agents given of it, as a JSON
-- list, none where its editable switch alone says it; and it may lock its role, so no link below it declares the role
-- and its own declarations stand for every person under it (docs/role-agents.md, 「The agents an account is given」).

ALTER TABLE "role_agents" ADD COLUMN "fixed" text;
ALTER TABLE "role_agents" ADD COLUMN "locked" bigint NOT NULL DEFAULT 0;

-- A seat its declaration no longer gave was switched off by the declarations' reach, not by its person, so it is
-- switched on again once that declaration stands for them again.
ALTER TABLE "role_agents" ADD COLUMN "withdrawn" bigint NOT NULL DEFAULT 0;
