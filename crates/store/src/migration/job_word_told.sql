-- What a job's log last said became of each word kept for it: `taken`, `waiting` or `kept`, so a minute pass
-- that offers the word again writes its outcome only where it differs from the one written, and a restart
-- writes no repeat (docs/agent-control.md, 「Words for a running job」). A word kept before this column stood
-- holds none, and the first outcome offered for it is written.

ALTER TABLE "job_words" ADD COLUMN "told" text;
