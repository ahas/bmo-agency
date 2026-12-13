import { expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { revokeToolToken } from "@agency/agent/tool-host";

test("the host is asked under agency's key, and under the issuer token where it refuses the key", async () => {
  const dir = mkdtempSync(join(tmpdir(), "tool-host-key-"));
  const socket = join(dir, "mcp-host.sock");
  const previous = { data: process.env.BMO_DATA_DIR, issuer: process.env.BMO_MCP_HOST_ISSUER_TOKEN };
  const heard: (string | null)[] = [];
  let taken = "Bearer the-key";
  const server = Bun.serve({
    unix: socket,
    fetch(request) {
      const bearer = request.headers.get("authorization");

      heard.push(bearer);
      return new Response(null, { status: bearer === taken ? 204 : 403 });
    },
  });

  mkdirSync(join(dir, "env", "identity"), { recursive: true });
  writeFileSync(join(dir, "env", "identity", "agency.token"), "the-key\n");
  process.env.BMO_DATA_DIR = dir;
  process.env.BMO_MCP_HOST_ISSUER_TOKEN = "the-issuer";

  try {
    await revokeToolToken("session", { socket });
    taken = "Bearer the-issuer";
    await revokeToolToken("session", { socket });

    expect(heard).toEqual(["Bearer the-key", "Bearer the-key", "Bearer the-issuer"]);
  } finally {
    server.stop(true);
    if (previous.data === undefined) delete process.env.BMO_DATA_DIR; else process.env.BMO_DATA_DIR = previous.data;
    if (previous.issuer === undefined) delete process.env.BMO_MCP_HOST_ISSUER_TOKEN; else process.env.BMO_MCP_HOST_ISSUER_TOKEN = previous.issuer;
    rmSync(dir, { recursive: true, force: true });
  }
});
