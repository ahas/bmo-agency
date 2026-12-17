-- What a review under way waits on before its next send goes out (docs/job-review.md, 「The close's send」 and
-- 「A stage that works on the live system」): `close` where the examination reached the close and the commits the
-- review permitted are yet to be handed their send, `live` where the stage ahead works on the live system and the
-- item's commits are yet to go live; none where the review owes nothing but a send that has gone out or been
-- answered.
ALTER TABLE "jobs" ADD COLUMN "review_waits" text;
