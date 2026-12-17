import "@agency/test-support/setup";

import { readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, test } from "bun:test";

import chatLine from "@agency/policy/chat-line.toml";
import {
  absoluteRules,
  agentFile,
  chatSystem,
  chatSystemStatic,
  deployAgents,
  deployRoot,
  harness,
  platformRulebook,
  rulebook,
} from "@agency/agent/agents";
import { scratchDir } from "@agency/test-support/scratch";

const root = scratchDir("bmo-agents-compose-");
const realAgentsDir = process.env.BMO_AGENTS_DIR;

beforeAll(() => {
  process.env.BMO_AGENTS_DIR = join(root, "agents");
});

afterAll(() => {
  if (realAgentsDir === undefined) {
    delete process.env.BMO_AGENTS_DIR;
  } else {
    process.env.BMO_AGENTS_DIR = realAgentsDir;
  }
  rmSync(root, { recursive: true, force: true });
});

function expectInOrder(text: string, parts: string[]): void {
  let from = 0;

  for (const part of parts) {
    const at = text.indexOf(part, from);

    expect(at).toBeGreaterThanOrEqual(from);
    from = at + part.length;
  }
}

describe("chat system composition", () => {
  const layers = () => [
    harness(),
    ...(chatLine.system.platform as string[]).map((name) => platformRulebook(name)),
    agentFile("chat", chatLine.system.page),
    absoluteRules(),
    ...(chatLine.system.rulebooks as string[]).map((name) => rulebook(name)),
  ];

  test("chatSystemStatic composes the page between platform rulebooks and absolute rules", () => {
    const composed = chatSystemStatic();

    expect(composed).toContain("when you start, say one short line in the room that asked");
    expect(composed).toContain("where the memory attached to the item says to report");
    expectInOrder(composed, layers());
  });

  test("chatSystem composes without a base persona and with one", () => {
    const composed = chatSystem();

    expect(composed).toContain("when you start, say one short line in the room that asked");
    expectInOrder(composed, layers());
    expect(chatSystem("You are a supervisor.")).toBe(`${composed}\n\n${chatLine.persona.header}\nYou are a supervisor.`);
  });

  test("deployAgents writes chat/system.md without faults", async () => {
    const deployment = await deployAgents();

    expect(deployment.faults.filter((fault) => fault.path === "chat/system.md")).toEqual([]);

    const deployed = readFileSync(join(deployRoot(), "chat", "system.md"), "utf8");

    expect(deployed).toContain("when you start, say one short line in the room that asked");
    expect(deployed).toContain("where the memory attached to the item says to report");
    expect(deployed).toContain(absoluteRules());
  });
});
