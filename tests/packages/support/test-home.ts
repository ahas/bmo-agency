import { afterAll } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

// The home every test file runs in, set up before the file's first line. No test starts the machine's
// harness program or reaches the machine's herdr: the run is moved somewhere those do not exist.

const realHome = homedir();
const homePrefix = "agency-test-home-";

// The file in the test home every refused call is written to, read as each test file ends: a refusal
// a caller swallowed still fails the file.
const REFUSED_LOG = "refused";

// A file killed before its end leaves its home behind; an hour on, it belongs to no run still going.
for (const name of readdirSync(tmpdir())) {
  if (name.startsWith(homePrefix)) {
    try {
      if (statSync(join(tmpdir(), name)).mtimeMs < Date.now() - 60 * 60_000) {
        rmSync(join(tmpdir(), name), { recursive: true, force: true });
      }
    } catch {
      // Taken away by another file's sweep in the same moment.
    }
  }
}

const home = mkdtempSync(join(tmpdir(), homePrefix));
const bin = join(home, "bin");

mkdirSync(bin, { recursive: true });
mkdirSync(join(home, ".claude"), { recursive: true });
mkdirSync(join(home, ".config"), { recursive: true });

// A stand-in under each name that must never reach the real program. It writes down that it was
// called and with what, and ends as a failure; the file it ran in fails when it ends.
for (const name of ["claude", "herdr"]) {
  const path = join(bin, name);

  writeFileSync(
    path,
    [
      "#!/bin/sh",
      `printf '%s\\n' "a test started the stand-in ${name}: $*" >> "${join(home, REFUSED_LOG)}"`,
      `echo "a test started ${name}; tests reach only fakes of their own" >&2`,
      "exit 97",
      "",
    ].join("\n"),
  );
  chmodSync(path, 0o755);
}

// The browser builds and the user cache stay the real home's, where a browser keeps what makes a launch
// take a second rather than several.
if (process.env.XDG_CACHE_HOME === undefined) {
  process.env.XDG_CACHE_HOME = join(realHome, ".cache");
}

const browsers = join(realHome, ".cache", "ms-playwright");

if (process.env.PLAYWRIGHT_BROWSERS_PATH === undefined && existsSync(browsers)) {
  process.env.PLAYWRIGHT_BROWSERS_PATH = browsers;
}

process.env.HOME = home;
process.env.CLAUDE_CONFIG_DIR = join(home, ".claude");
process.env.XDG_CONFIG_HOME = join(home, ".config");
process.env.PATH = `${bin}:${process.env.PATH ?? ""}`;

// A test run from a job's shell or a room's session carries that session's markers and that pane's
// herdr, which are none of the test's.
for (const name of Object.keys(process.env)) {
  if (name === "CLAUDECODE" || name === "CLAUDE_PID" || name === "BMO_AGENT_PLACE" || name.startsWith("CLAUDE_CODE_") || name.startsWith("HERDR_")) {
    delete process.env[name];
  }
}

// The runtime starts a program on the environment the process began with unless it is handed one,
// and looks a program up on the PATH it began with: the moves above would reach nobody a test or the
// code under it starts without naming an environment. So within a test file, starting a program and
// looking one up both default to the environment as it stands now.
type Spawn = typeof Bun.spawn;
type SpawnSync = typeof Bun.spawnSync;
type Which = typeof Bun.which;

const spawn = Bun.spawn;
const spawnSync = Bun.spawnSync;
const which = Bun.which;

function withEnv<T>(first: unknown, options: unknown, run: (first: unknown, options: unknown) => T): T {
  if (Array.isArray(first)) {
    const given = (options ?? {}) as { env?: unknown };

    return run(first, { ...given, env: given.env ?? process.env });
  }

  const given = first as { env?: unknown };

  return run({ ...given, env: given.env ?? process.env }, undefined);
}

const runtime = Bun as unknown as Record<"spawn" | "spawnSync" | "which", unknown>;

runtime.spawn = ((first: unknown, options?: unknown) =>
  withEnv(first, options, (cmd, opts) => (spawn as unknown as (a: unknown, b: unknown) => unknown)(cmd, opts))) as unknown as Spawn;
runtime.spawnSync = ((first: unknown, options?: unknown) =>
  withEnv(first, options, (cmd, opts) => (spawnSync as unknown as (a: unknown, b: unknown) => unknown)(cmd, opts))) as unknown as SpawnSync;
runtime.which = ((command: string, options?: { PATH?: string; cwd?: string }) =>
  which(command, { ...options, PATH: options?.PATH ?? process.env.PATH ?? "" })) as Which;

afterAll(() => {
  const log = join(home, REFUSED_LOG);
  const refused = existsSync(log) ? readFileSync(log, "utf8").trim() : "";

  rmSync(home, { recursive: true, force: true });

  if (refused !== "") {
    throw new Error(`this test file reached what tests must never reach:\n${refused}`);
  }
});
