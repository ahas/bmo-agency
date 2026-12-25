-- Empty on a row kept before it, whose figure counts as read when the row was seen.

ALTER TABLE "usage_windows" ADD COLUMN "figure_at" bigint;
