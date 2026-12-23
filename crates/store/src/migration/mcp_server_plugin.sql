-- The shared plugin an MCP server's copy came in, by the plugin's app key: none for a person's own server.
ALTER TABLE "mcp_servers" ADD COLUMN "plugin" text;
