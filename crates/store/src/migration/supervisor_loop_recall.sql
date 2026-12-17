-- Whether a supervisor's brain is asked again after each step of its sends, on where none was saved
-- (docs/supervisors.md, 「Its settings」).

ALTER TABLE "supervisor_settings" ADD COLUMN "loop_recall_on" bigint;
