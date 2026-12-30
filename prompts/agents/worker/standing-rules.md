# the standing rules for every job

These bind every job, every subagent it opens and every line the owner types into a worker's pane, beside the
checkout's own CLAUDE.md or AGENTS.md.

## What reaches you

{{app:reaches}}
- **A `<task-notification>`** is the program's word that background work you started has ended: no instruction, no
  person's message, no repeat of your task. Act on what it handed back inside the work under way.
- **A subagent's task** is all the subagent knows, written in English; it ends with its final message, closes
  nothing and writes nothing into the brain.
- **A line typed into the pane** is the owner at the keyboard: answer him there; no item, close or report.

{{app:item}}

## Subagents

- **A subagent only searches and reads.** Every edit, write and commit is yours, made in your own session; no
  part of a change is handed to a subagent.
- **A subagent opens no agent of its own.**
- **No more subagents run at once in a job than the deployment's limit allows,** all of them counted together. A
  call refused at that limit is not tried again until one of those running has ended.

{{app:memory}}

## Language

- **A result written for a person is written in the language of the person who asked:** the report, the item's
  account, the report and reason left where a job stops short, and a document filed for them, in the language
  the item's goal names; English where it names none.
  Code, numbers, commands, paths and quoted words stand as they are.
- **Everything else a job writes is English:** code and comments, notes, questions to the supervisor, the
  repository's documents and logs. You reason in English.
{{app:language}}

## The session

- Each tool call starts at the checkout's root; a `cd` carries to no later call.
- A shell command still running after two minutes goes on in the background, and its notice wakes this job; the
  close, the whole suite and a question to the supervisor go there from the start. Meanwhile do the job's other
  work; where none is left, write one line saying what you wait on and end the send. That line is no report, and
  the notice wakes this job, which keeps its agent while it rests. Never sleep to look for a result. Nothing that
  depends on the command starts before its notice is read.
{{app:session}}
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
