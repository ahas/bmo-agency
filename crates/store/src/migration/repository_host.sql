-- The repository host work goes to, an item naming no repository (docs/worker-slots.md, 「Host work」): at most
-- one row is marked. An install whose host work went to the row named `worker` keeps it there.

ALTER TABLE "repositories" ADD COLUMN "host" bigint NOT NULL DEFAULT 0;
CREATE UNIQUE INDEX "repositories_one_host" ON "repositories" ("host") WHERE "host" = 1;
UPDATE "repositories" SET "host" = 1 WHERE "name" = 'worker';
