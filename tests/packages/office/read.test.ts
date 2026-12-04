import "@agency/test-support/setup";

import { describe, expect, test } from "bun:test";
import { join } from "node:path";

import { markdown } from "@agency/office/read";

// An office file a person hands a room is read as markdown by the agent it reaches (docs/office-files.md): a
// workbook sheet by sheet and a deck slide by slide, each under its name, a macro-enabled workbook as a plain one.

const fixtures = join(import.meta.dir, "fixtures");
const reader = join(import.meta.dir, "..", "..", "..", "packages", "office", "read.ts");

describe("an office file read as markdown", () => {
  test("a workbook is read sheet by sheet, each sheet's table under its name", async () => {
    const read = await markdown(join(fixtures, "plan.xlsx"));

    expect(read).toStartWith("## Plan\n");
    expect(read).toContain("| Quarter | Revenue |");
    expect(read).toContain("| Q3 | 4210 |");
  });

  test("a macro-enabled workbook reads as its cells, as a plain one does", async () => {
    expect(await markdown(join(fixtures, "plan.xlsm"))).toBe(await markdown(join(fixtures, "plan.xlsx")));
  });

  test("a deck is read slide by slide, each slide's text under its number", async () => {
    const read = await markdown(join(fixtures, "deck.pptx"));

    expect(read).toStartWith("## Slide 1\n");
    expect(read).toContain("Roadmap for the launch");
  });
});

describe("the reader's command", () => {
  // The command an agent's shell runs, waited on no longer than its bound.
  async function run(...words: string[]): Promise<{ status: number; out: string; err: string }> {
    const child = Bun.spawn([process.execPath, reader, ...words], { stdout: "pipe", stderr: "pipe" });
    const bound = setTimeout(() => child.kill(9), 20_000);

    try {
      const [out, err, status] = await Promise.all([
        new Response(child.stdout).text(),
        new Response(child.stderr).text(),
        child.exited,
      ]);

      return { status, out, err };
    } finally {
      clearTimeout(bound);
      child.kill(9);
    }
  }

  test("prints the file's markdown and ends well", async () => {
    const done = await run(join(fixtures, "deck.pptx"));

    expect(done.status).toBe(0);
    expect(done.out).toContain("Roadmap for the launch");
  });

  test("a file that does not read ends with its reason and a failing status", async () => {
    const missing = join(fixtures, "absent.xlsx");
    const done = await run(missing);

    expect(done.status).toBe(1);
    expect(done.out).toBe("");
    expect(done.err).toStartWith(`${missing}: `);
  });
});
