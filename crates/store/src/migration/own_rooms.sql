-- A room whose turns stand on a program of their own beside the supervisor's other rooms (docs/supervisors.md,
-- 「A room with a program of its own」). A room's own session row says whether its program is one of its own, so
-- a handover agency makes outside a turn stands in the place the room's turns stand in.
ALTER TABLE "room_sessions" ADD COLUMN "own_program" boolean NOT NULL DEFAULT false;

-- The session a supervisor of the agent scope keeps in such a room, by the room's session id: what its one
-- session across rooms keeps on the supervisor's row, kept here for that room alone.
CREATE TABLE "own_room_sessions" (
    "session" text PRIMARY KEY,
    "agent" text NOT NULL,
    "chat_id" bigint NOT NULL,
    "session_id" text,
    "last_mode" text,
    "last_model" text,
    "last_effort" text,
    "last_run_at" bigint,
    "last_keepalive_at" bigint,
    "context_tokens" bigint,
    "prompt_changed_at" bigint,
    "system_hash" text
);

CREATE INDEX "own_room_sessions_agent" ON "own_room_sessions" ("agent");
