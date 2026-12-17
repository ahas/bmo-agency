-- The tables and columns the platform no longer keeps: a room's kept-sends table, a slot request's
-- old number, and the old tables and columns of the runs and jobs that remain.

DROP TABLE "room_session_turns";
ALTER TABLE "role_slot_requests" DROP COLUMN "turn";
ALTER TABLE "turn_liveness" RENAME TO "run_liveness";
ALTER TABLE "run_liveness" RENAME CONSTRAINT "turn_liveness_pkey" TO "run_liveness_pkey";
ALTER INDEX "turn_liveness_open" RENAME TO "run_liveness_open";
ALTER TABLE "supervisors" RENAME COLUMN "turn_shape" TO "prompt_shape";
ALTER TABLE "jobs" RENAME COLUMN "machine_turn" TO "resting";
ALTER TABLE "jobs" RENAME COLUMN "review_turn" TO "review_step";
ALTER TABLE "jobs" RENAME COLUMN "turn_words" TO "owed_words";
