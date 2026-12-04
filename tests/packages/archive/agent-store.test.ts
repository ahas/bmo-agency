import "@agency/test-support/setup";

import { afterAll, expect, test } from "bun:test";

import { Archive } from "@agency/archive/archive";
import { postgresClient } from "@agency/archive/postgres-client";
import { scratchDatabase } from "@agency/test-support/store";

// A support checkout read by its name stands where its record says (docs/worker-slots.md, 「Names and places」):
// the folder under the data root's workbench its slot was made at, or beside its base for one recorded before the
// folders moved.

const store = await scratchDatabase();
const archive = new Archive(store);

afterAll(() => archive.close());

test("a support checkout stands at the folder its record names, else beside its base", async () => {
  const db = postgresClient(store, { connections: 1 });

  try {
    await db.unsafe(`
      INSERT INTO repositories (name, path, created_at, updated_at) VALUES ('repo', '/srv/code/repo', 0, 0);
      INSERT INTO support_checkouts (repository, slot, made_at, path) VALUES
        ('repo', 2, 0, '/srv/data/workbench/repo-w2/tree/repo'),
        ('repo', 3, 0, NULL);
    `).simple();
  } finally {
    await db.close();
  }

  const agents = archive.agents();

  expect((await agents.getAgent("repo-w2"))?.cwd).toBe("/srv/data/workbench/repo-w2/tree/repo");
  expect((await agents.getAgent("repo-w3"))?.cwd).toBe("/srv/code/repo-w3");
  expect(await agents.getAgent("repo-w4")).toBeNull();
});
