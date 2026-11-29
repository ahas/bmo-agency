ALTER TABLE "person_nodes" RENAME COLUMN "shared" TO "co_owned";
ALTER TABLE "person_nodes" ADD COLUMN "is_default" boolean NOT NULL DEFAULT false;
UPDATE "person_nodes" p SET "is_default" = true
  FROM (
    SELECT DISTINCT ON ("owner_account") "owner_account", "node" FROM "person_nodes"
    ORDER BY "owner_account", "own" DESC, "set_at" DESC, "node"
  ) d
  WHERE p."owner_account" = d."owner_account" AND p."node" = d."node";
CREATE UNIQUE INDEX "person_nodes_one_default" ON "person_nodes" ("owner_account") WHERE "is_default";
CREATE TABLE "unit_nodes" (
  "unit" bigint NOT NULL,
  "node" text NOT NULL,
  "set_at" bigint NOT NULL,
  PRIMARY KEY ("unit", "node")
);
