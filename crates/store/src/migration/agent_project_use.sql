-- Whether the seat is used in projects (docs/role-agents.md, 「A seat copied into a place」): off, it is copied
-- into no project and its copies take no work.

ALTER TABLE "role_agents" ADD COLUMN "project_use" bigint NOT NULL DEFAULT 1;
