-- The built-in MCP tools an agent is held off, by the built-in extension's name, as a JSON list; none where it holds
-- none off (docs/person-nodes.md, 「Built-in skills and MCP tools」). A declaration holds them as its agents do.
ALTER TABLE "role_agents" ADD COLUMN "mcp_off" text;

-- A supervisor holds off built-in skills, agency's own, and built-in MCP tools the same way.
ALTER TABLE "supervisors" ADD COLUMN "skills_off" text;
ALTER TABLE "supervisors" ADD COLUMN "mcp_off" text;

-- A declaration's skills and bundles moved out of its instructions group into the extensions group; one that held its
-- instructions fixed holds its extensions fixed too, so nothing it held becomes free.
UPDATE "role_agents" SET "fixed" = ("fixed"::jsonb || '["extensions"]'::jsonb)::text
  WHERE "fixed" IS NOT NULL AND "fixed"::jsonb ? 'instructions' AND NOT "fixed"::jsonb ? 'extensions';
