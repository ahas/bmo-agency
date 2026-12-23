-- What a live talk's session is kept by beside what every lane keeps (docs/supervisors.md, 「The live talk's own
-- session」): the road it opened on, the digest of what its cached prefix is composed of and how full its last
-- answer left its window.
ALTER TABLE "own_room_sessions" ADD COLUMN "road" text;
ALTER TABLE "own_room_sessions" ADD COLUMN "launch_key" text;
ALTER TABLE "own_room_sessions" ADD COLUMN "context_share" double precision;
