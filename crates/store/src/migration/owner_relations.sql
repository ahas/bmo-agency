-- Each owner relation agency wrote to the account service: the object, `agency/<kind>:<id>`, and the subject,
-- `user:<id>` or `unit:<id>`.
CREATE TABLE IF NOT EXISTS "relation_writes" (
  "object" TEXT NOT NULL,
  "subject" TEXT NOT NULL,
  "written_at" BIGINT NOT NULL,
  PRIMARY KEY ("object", "subject")
);

-- Platform standing is the account service's relation now; no setting names an administrator.
DELETE FROM "settings" WHERE "key" = 'users_administrator';
