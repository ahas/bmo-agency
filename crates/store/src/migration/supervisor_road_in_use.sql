-- The road of its list a supervisor runs on now (docs/provider-order.md, 「A row's roads, in their order」), as
-- {"provider", "model", "account"}: none for the first of the list.
ALTER TABLE "supervisors" ADD COLUMN "road_in_use" text;
