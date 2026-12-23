-- The languages a supervisor's messages, voice messages and briefings are held to; null holds them to none
-- (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "message_language" text;
ALTER TABLE "supervisor_settings" ADD COLUMN "voice_language" text;
ALTER TABLE "supervisor_settings" ADD COLUMN "briefing_language" text;
