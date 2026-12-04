-- A support checkout keeps the folder it is made at, under the data root's workbench (docs/worker-slots.md,
-- 「Names and places」). A record holding none was made beside its base before this, and stands there until
-- its job's end takes it away.

ALTER TABLE "support_checkouts" ADD COLUMN "path" text;
