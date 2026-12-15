-- A declaration a service brings and removes names that service, and belongs to no unit and no link: it supplies
-- no seat to anyone by itself (docs/role-agents.md, 「What an agent row holds」).

ALTER TABLE "role_agents" ADD COLUMN "declared_by" text;
