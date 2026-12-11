import "@agency/test-support/setup";

import { afterAll, afterEach, beforeEach, describe, expect, spyOn, test } from "bun:test";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";

import { agencyEventsRelayed, controlServer, emitAgencyEvent } from "@agency/agent/events";
import { dataPath } from "@agency/support/roots";

// An event a process of agency's publishes is relayed to agency's server under the unit's key, and once more under the
// control token where the server, still on its old release, refuses the key (docs/api.md, 「Events」): one retry,
// never a third try, and neither credential in anything printed.

const key = "key-of-agency-9f3a";
const old = "old-token-of-agency-4c71";
const notice = { account: "second", login: "here", stands: "gone", leftMs: null, notice: "Sign in again." } as const;

const keyFile = dataPath("env", "identity", "agency.token");
const saved = { port: process.env.AGENCY_CONTROL_PORT, token: process.env.AGENCY_CONTROL_TOKEN };

// A stand-in server that takes only the bearers named, refusing any other with the status given, and writes down the
// bearer and the body of every request.
function standIn(accepted: string[], refusal: number) {
  const heard: { bearer: string | null; body: unknown }[] = [];
  const server = Bun.serve({
    port: 0,
    async fetch(request) {
      const bearer = request.headers.get("authorization")?.replace(/^Bearer /, "") ?? null;

      heard.push({ bearer, body: await request.json().catch(() => null) });

      return bearer !== null && accepted.includes(bearer)
        ? Response.json({ ok: true })
        : Response.json({ code: "unauthorized", error: "refused" }, { status: refusal });
    },
  });

  return { server, heard };
}

function keyHeld(held: boolean) {
  if (held) {
    mkdirSync(dataPath("env", "identity"), { recursive: true });
    writeFileSync(keyFile, `${key}\n`);
  } else {
    rmSync(keyFile, { force: true });
  }
}

let said: string[] = [];
let errors: ReturnType<typeof spyOn>;

beforeEach(() => {
  said = [];
  errors = spyOn(console, "error").mockImplementation((...parts: unknown[]) => {
    said.push(parts.join(" "));
  });
  process.env.AGENCY_CONTROL_TOKEN = old;
});

afterEach(() => {
  errors.mockRestore();
  keyHeld(false);
});

afterAll(() => {
  process.env.AGENCY_CONTROL_PORT = saved.port;
  process.env.AGENCY_CONTROL_TOKEN = saved.token ?? "";
});

async function relay(server: { port: number | undefined }) {
  process.env.AGENCY_CONTROL_PORT = String(server.port);
  emitAgencyEvent("account-login-notice", notice);
  await agencyEventsRelayed();
}

describe("the control server a process of agency reaches", () => {
  test("is called under the key with the control token behind it, and under the control token alone where no key is held", () => {
    process.env.AGENCY_CONTROL_PORT = "3999";
    keyHeld(false);

    expect(controlServer()).toEqual({ port: 3999, token: old, oldToken: null });

    keyHeld(true);

    expect(controlServer()).toEqual({ port: 3999, token: key, oldToken: old });

    process.env.AGENCY_CONTROL_TOKEN = key;

    expect(controlServer()).toEqual({ port: 3999, token: key, oldToken: null });
  });
});

describe("an event relayed to agency's server", () => {
  test("reaches a server on its old release under the old token after one refused try of the key", async () => {
    for (const refusal of [401, 403]) {
      const { server, heard } = standIn([old], refusal);

      keyHeld(true);
      await relay(server);
      server.stop(true);

      expect(heard.map((one) => one.bearer)).toEqual([key, old]);
      expect(heard[1]!.body).toEqual(heard[0]!.body);
      expect(said.filter((line) => line.includes("was not told"))).toEqual([]);
    }
  });

  test("is asked once where the server takes the key", async () => {
    const { server, heard } = standIn([key], 401);

    keyHeld(true);
    await relay(server);
    server.stop(true);

    expect(heard.map((one) => one.bearer)).toEqual([key]);
  });

  test("keeps the refusal of a server that refuses both after two tries, and is said once without a credential", async () => {
    const { server, heard } = standIn([], 403);

    keyHeld(true);
    await relay(server);
    await relay(server);
    server.stop(true);

    expect(heard.map((one) => one.bearer)).toEqual([key, old, key, old]);

    const output = said.join("\n");

    expect(output).toContain("the server answered 403");
    expect(output).not.toContain(key);
    expect(output).not.toContain(old);
  });

  test("is asked once where no control token stands behind the key", async () => {
    const { server, heard } = standIn([old], 401);

    keyHeld(true);
    process.env.AGENCY_CONTROL_TOKEN = "";
    await relay(server);
    server.stop(true);

    expect(heard.map((one) => one.bearer)).toEqual([key]);
  });
});
