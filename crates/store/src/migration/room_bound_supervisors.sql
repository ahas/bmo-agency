-- The one room a supervisor answers (docs/supervisors.md, 「A supervisor of one room」). None answers any it is put in.
ALTER TABLE "supervisors" ADD COLUMN "bound_room_id" bigint;
