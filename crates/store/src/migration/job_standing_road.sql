-- The road of its agent a job moved onto, kept whole with its account, so the job's next turn goes out on it again:
-- a job that went out on a road stays on it to its end (docs/role-agents.md, 「An agent's roads」). None while the
-- job stands on the road it was asked on.
ALTER TABLE "jobs" ADD COLUMN "standing_road" text;
