-- What a review under way waits on before its next turn goes out (docs/job-review.md, 「The close's turn」 and
-- 「A stage that works on the live system」): `close` where the examination reached the close and the commits the
-- review permitted are yet to be handed their turn, `live` where the stage ahead works on the live system and the
-- item's commits are yet to go live; none where the review owes nothing but a turn that has gone out or been
-- answered.
ALTER TABLE "jobs" ADD COLUMN "review_waits" text;
