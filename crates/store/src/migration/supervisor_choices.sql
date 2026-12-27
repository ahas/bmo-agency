-- What was chosen for a supervisor over its own persona and voice: an installed item, or a voice its owner added.
-- The row holds only while its account is the supervisor's owner and, for an installed item, while the item's piece
-- stands (docs/supervisors.md, 「A chosen persona and voice」).

CREATE TABLE "supervisor_choices" (
  "supervisor" text NOT NULL,
  "kind" text NOT NULL CHECK ("kind" IN ('persona', 'voice')),
  "account" text NOT NULL,
  "item" text NOT NULL,
  "voice_name" text,
  PRIMARY KEY ("supervisor", "kind")
);
