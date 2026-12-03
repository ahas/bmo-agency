-- What a job under way waits for, as one code beside the sentence its hold has always carried
-- (docs/api.md, 「assignments and jobs」 and 「item states」). Each writer of a hold names its own kind:
-- `seat`, `road`, `card`, `supply`, `work-order` or `checkout`, and the one thing that kind names, where it
-- names one: the agent or role whose seat, the repository whose checkout, the card service. A row with no hold
-- names neither.
ALTER TABLE "jobs" ADD COLUMN "held_kind" text;
ALTER TABLE "jobs" ADD COLUMN "held_of" text;
