-- The road the researches a supervisor asks go out on (docs/supervisors.md, 「The road its researches take」): none
-- for the research agents' own, {"kind": "supervisor"} for the supervisor's own roads, or {"kind": "chosen"} with
-- the road chosen for them.
ALTER TABLE "supervisors" ADD COLUMN "research_road" text;
