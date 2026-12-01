-- A row marked declared is a declaration the agents people are given are made from, never a seat: it names no
-- owner, takes no run and is taken by no launch (docs/role-agents.md, 「What an agent is」). The settling at every
-- start gives each role one and files every other row of no owner under the administrator's account.

ALTER TABLE "role_agents" ADD COLUMN "declared" bigint NOT NULL DEFAULT 0;
