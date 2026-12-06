import "@agency/test-support/setup";

import { afterAll, expect, test } from "bun:test";

import { Archive } from "@agency/archive/archive";
import { postgresClient } from "@agency/archive/postgres-client";
import { scratchDatabase } from "@agency/test-support/store";

// A job's log lines are numbered under the job's own lock, the one the server's writers take too
// (docs/run-records.md, 「Agent log」): a line filed while another writer holds it takes the next
// number once that writer is done, instead of the number the other writer is filing.

const store = await scratchDatabase();
const archive = new Archive(store);

afterAll(() => archive.close());

const JOB = 4594;

test("a job's line filed while another writer holds the job's lock takes the number after that writer's", async () => {
  const other = postgresClient(store, { connections: 1 });
  const watch = postgresClient(store, { connections: 1 });

  try {
    let filing: Promise<number> | null = null;

    await other.begin(async (tx) => {
      await tx`SELECT pg_advisory_xact_lock(hashtext('agent_log_job_sequence'), (${JOB} % 2147483647)::int)`;
      await tx`
        INSERT INTO agent_log (agent, run, at, kind, text, job_id, sequence)
        VALUES ('tester', 'job:1', 0, 'text', 'the other writer', ${JOB}, 1)
      `;

      filing = archive.runs().appendAgentLog({
        agent: "tester", run: "job:1", chatId: null, kind: "text", name: null, parent: null, ref: null,
        truncated: false, text: "this writer", jobId: JOB,
      });
      filing.catch(() => undefined);

      // The other writer commits only once this one stands blocked behind it, on the lock or,
      // were the lock missing, on the number it read too early.
      const otherPid = (await tx`SELECT pg_backend_pid() AS pid`)[0].pid as number;
      let blocked = false;

      for (let look = 0; look < 5_000 && !blocked; look++) {
        const rows = await watch`
          SELECT 1 FROM pg_locks waiting
          WHERE NOT waiting.granted AND waiting.pid <> ${otherPid} AND waiting.locktype IN ('advisory', 'transactionid')
        `;

        blocked = rows.length > 0;
      }

      expect(blocked).toBe(true);
    });

    await filing;

    const lines = await watch`SELECT text, sequence FROM agent_log WHERE job_id = ${JOB} ORDER BY sequence`;

    expect(lines.map((line: { text: string; sequence: string | number }) => [line.text, Number(line.sequence)])).toEqual([
      ["the other writer", 1],
      ["this writer", 2],
    ]);
  } finally {
    await other.close();
    await watch.close();
  }
});
