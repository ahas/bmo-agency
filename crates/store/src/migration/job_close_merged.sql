-- Whether a job's item carries a close that merged its commit and none testing (docs/role-agents.md, 「When an
-- agent is busy」): such a job holds no seat of its agent, while its turns on the model still count against its
-- registration's most runs at once.
ALTER TABLE "jobs" ADD COLUMN "close_merged" boolean DEFAULT false NOT NULL;
