-- A repository holds no count of support checkouts: every launch on this machine is held one of its own
-- (docs/worker-slots.md, 「A checkout for every launch」). Each support checkout keeps the last ended job whose
-- leftovers were parked and cleared from it (「A support checkout after its job」).

ALTER TABLE "repositories" DROP COLUMN "support_count";
ALTER TABLE "support_checkouts" ADD COLUMN "cleared_through" bigint NOT NULL DEFAULT 0;
