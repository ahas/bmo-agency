-- The supervisor that ordered the job's item, kept on its row from the item's `ordered-by` label as the launch
-- writes it (docs/agent-control.md, 「An item's change is told to its orderer」). A job's `holder_name` names
-- whoever launched its program, the queue's seat for a launch the ordered take carried out, and is not that
-- supervisor; the orderer is the one whose brain the job's run reads, whose reading attaches to its prompt, whose
-- account its program acts as, and whose words the job takes. A row naming no orderer, for want of a label on its
-- item, stands as its holder.

ALTER TABLE "jobs" ADD COLUMN "ordered_by" text;
