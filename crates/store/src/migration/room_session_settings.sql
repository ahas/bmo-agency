-- What a room keeps over its supervisor's settings for the sessions that answer in it (docs/supervisors.md,
-- 「A room's own settings」); an empty column follows the supervisor.
CREATE TABLE "room_session_settings" (
    "agent" text NOT NULL,
    "chat_id" bigint NOT NULL,
    "instructions" text,
    "provider" text,
    "model" text,
    "effort" text,
    "extensions" text,
    "changed_at" bigint NOT NULL,
    PRIMARY KEY ("agent", "chat_id"),
    CHECK (("provider" IS NULL) = ("model" IS NULL))
);
