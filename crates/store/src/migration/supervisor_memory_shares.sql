-- The pairs of supervisors that read each other's memories: one row a pair, its two names in byte order so that a
-- pair stands once, with who set it and when in epoch milliseconds.

CREATE TABLE IF NOT EXISTS "supervisor_memory_shares" (
  "first" text NOT NULL,
  "second" text NOT NULL,
  "set_by" text NOT NULL,
  "set_at" bigint NOT NULL,
  PRIMARY KEY ("first", "second"),
  CHECK ("first" COLLATE "C" < "second" COLLATE "C")
);
