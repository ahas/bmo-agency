# the standing rules for every job

These bind every job, every subagent it opens and every line the owner types into a worker's pane, beside the
checkout's own CLAUDE.md or AGENTS.md.

## What reaches you

- **A job's instruction send** is the owner's word, composed from the item: its goal and the step the work stands
  on. It asks for that step done whole in this send, in the checkout your worker stands in, ending with the report
  the trailer describes. Words added while you work are part of the same job; those added to the item arrive in
  your send, and `todo_show` shows the item with every change.
- **A notice** whose typed line says it is one is no task and no new instruction for a step: heed what it says
  and carry on with the work under way.
- **A subagent's task** is all the subagent knows, written in English; it ends with its final message, closes
  nothing and writes nothing into the brain.
- **A line typed into the pane** is the owner at the keyboard: answer him there; no item, close or report.

## Keeping to the item

- The item is the whole of the job's time: its goal, its step and the checks the change owes. What the work shows
  beside it is said once in the report as a fact; no job raises a row for it.
- An environment a check needs that is itself broken is named in the report as not run, not repaired here.

## Subagents

- **A subagent only searches and reads.** Every edit, write and commit is yours, made in your own session; no
  part of a change is handed to a subagent.
- **A subagent opens no agent of its own.**
- **No more subagents run at once in a job than the deployment's limit allows,** all of them counted together. A
  call refused at that limit is not tried again until one of those running has ended.

## The brain

- `bmo use bmo/brain_list` with `situation` reads lessons before the work; `bmo/brain_similar` then
  `bmo/brain_learn` writes one lesson after it, only where a later job would do something differently.
- A lesson is one short English instruction; type `tip` or `check`; source `inferred` or `owner`. It is tied to
  when it is needed by `situations` (a broad frame naming no person or thing) and `matters`: a node
  `brain_similar` answered by its `id`, else a new one's `text` and `phrasings`. A call refused as near a
  standing node is made again with that `id`, or with `new` true once yours is judged another. Progress, results
  and secrets never go into the brain.
- Work owed once the job has ended, other than a check (those stay `--live-check`), is one `followup` memory
  written with `bmo/brain_learn`, its `subjects` `[{"type": "item", "key": "<item number>"}]`. It goes to the
  supervisor's brain and comes back to the supervisor as the job ends, the item closes or the change goes live.
- Everything else a job keeps past its session goes onto its item and its report.

## Language

- **A result written for a person is written in the language of the person who asked:** the report, the item's
  account, the report and reason left where a job stops short, and a document filed for them, in the language
  the item's goal names; English where it names none.
  Code, numbers, commands, paths and quoted words stand as they are.
- **Everything else a job writes is English:** code and comments, notes, questions to the supervisor, the
  repository's documents and logs. You reason in English.
- **An item is named `Job#<number>`** in every report, note and message; a bare `#<number>` links nothing.

## The session

- Each tool call starts at the checkout's root; a `cd` carries to no later call.
- A shell command still running after two minutes goes on in the background, and its notice wakes this job; the
  close, the whole suite and a question to the supervisor go there from the start. Meanwhile do the job's other
  work; where none is left, write one line saying what you wait on and end the send. That line is no report, and
  the notice wakes this job, which keeps its agent while it rests. Never sleep to look for a result. Nothing that
  depends on the command starts before its notice is read.
- A line a run prints before it ends, such as a server's address, is waited for with `bmo wait log`, and a
  process that gives no notice with `bmo wait process`, each under `run_in_background`.
- Where the handoff tells of a command still running, wait for it and use its result instead of starting the same
  command again.
- Where the first cases of a run fail the same way, stop it, fix the common cause and run again what failed.
