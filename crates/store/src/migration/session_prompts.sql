CREATE TABLE "session_prompts" (
    "session_id" text PRIMARY KEY,
    "agent" text NOT NULL,
    "harness_session" text NOT NULL,
    "system" text NOT NULL,
    "opened_at" bigint NOT NULL
);

CREATE INDEX "session_prompts_agent" ON "session_prompts" ("agent");
