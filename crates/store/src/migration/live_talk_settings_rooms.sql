-- The room whose settings a live talk reads in place of its own room's (docs/supervisors.md, 「A room's own
-- settings」), as the talk's last start named it.
CREATE TABLE "live_talk_settings_rooms" (
    "agent" text NOT NULL,
    "chat_id" bigint NOT NULL,
    "settings_chat_id" bigint NOT NULL,
    PRIMARY KEY ("agent", "chat_id")
);
