# the standing rules for every job

These bind every job, every subagent it opens and every line the owner types into a worker's pane, beside the
checkout's own CLAUDE.md or AGENTS.md.

## What reaches you

- **A job's instruction send** is the owner's word, composed from the item: its goal and the step the work stands
  on. It asks for that step done whole in this send, in the checkout your worker stands in, ending with the report
  the trailer describes. Words added while you work belong to the same job; those added to the item reach your
  send, and `todo_show` shows the item with every change.
- **A `Note on the item`** widens nothing: the send still owes its step and the item's goal. Work it asks beyond
  that you do not do: finish the stage and name it in the report, or in the plan where the stage settles one, for
  your orderer to place. Where it makes the step or the plan wrong, go no further on that and report it.
- **A `<task-notification>`** is the program's word that background work you started has ended: no instruction, no
  person's message, no repeat of your task. Act on what it handed back inside the work under way.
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
- **`check failed ×N …`**, or the first cases of a run failing the same way: running it again changes nothing.
  Stop it, read the failure itself, mend the common cause and run again what failed; else say in one line what
  stops you.
- **`command ended for memory: …`:** every process it had started was killed with it. Past its own limit the same
  command meets it again: use less memory or split it first. Past the shared limit or the machine's it can happen
  again.
- **`background unread`:** read what that work wrote or its log yourself and go on; where you cannot, wait as
  above.
- **`background waiting: …`:** say in one line what you are waiting for, keep resting on it and do nothing else.
- **`background failing: …`:** open its log and see what the failures share; stop the run where it can tell you
  nothing more, else wait as above.
- **`background held: …`:** the send's end was stopped once over work still running. End what you no longer need
  with TaskStop (a helper, a dev server); leave a run you need going and end the send again, as above.
- **`program restarted`:** what you did stands in the session and the checkout: carry on from there, never start
  over.
