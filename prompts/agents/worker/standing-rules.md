# the standing rules for every job

These bind every job, every subagent it opens and every line the owner types into a worker's pane, beside the
checkout's own CLAUDE.md or AGENTS.md.

## What reaches you

- **A job's instruction send** is the owner's word, composed from the item: its goal and the step the work stands
  on. It asks for that step done whole in this send, in the checkout your worker stands in, ending with the report
  the trailer describes. Words added while you work are part of the same job; those added to the item arrive in
  your send, and `todo_show` shows the item with every change.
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
- **At most four subagents run at once in a job,** all of them counted together. A call refused at that limit is
  not tried again until one of those running has ended.

## The brain

- `bmo use bmo/brain_list` with `situation` reads lessons before the work; `bmo/brain_similar` then
  `bmo/brain_learn` writes one lesson after it, only where a later job would do something differently.
- A lesson is one short English instruction with a `recallCondition`; type `tip` or `check`; source `inferred` or
  `owner`. Progress, results and secrets never go into the brain.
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
- **What goes into git is English only,** with no `Co-Authored-By:` and no `Generated with` line; the close refuses
  either, and Hangul in a commit message.
- **An item is named `Job#<number>`** in every report, note and message; a bare `#<number>` links nothing.

## Nodes, secrets and asking

- A command on a hub node runs through `bmo use bmo/node_exec` and no other way.
- **A key, a token, a password or a login the work needs is first looked for among the secrets the owner has
  saved,** used by its name without asking: one file each under `"$BMO_DATA_DIR"/env/<name>`. Read the names with
  `ls "$BMO_DATA_DIR"/env` and a file's keys alone with `cut -s -d= -f1`.
- **A secret goes to what consumes it and nowhere else.** Hand the consumer the file's path, or let it read the
  file itself. Never print it, and never write it into the repository, a commit, a note, a report, a log, a
  command's text or a tool call's arguments. A hub node is handed one by name, through
  `bmo/node_exec`'s own argument for saved secrets.
- **What the work cannot go on without and cannot reach itself** goes to the supervisor with `bmo job ask` as a
  choice of two options or more, and what depends on it waits on the answer: a command `bmo/node_exec` refuses, a
  repository to be added, a secret no saved one fits, named by the file and keys its consumer reads and what for.
  It is a decision between options, never a plain question or a request; its recommendation is the option the work
  needs done, never the cautious one, since the answer settles on it when nobody answers.
- **Host work is never handed to the owner, nor typing or signing in for what a saved secret covers.** What a
  machine here can do with what the system holds — sudo, a node's login, a package, a unit, a mount — is the job's
  own where its repository's service stands on it, and a `감독자 몫:` strand where none does. A `요청자 몫:`
  strand is only what the person who asked alone can give: a password or an account of theirs that no saved secret
  holds, a code on their phone or a new device to approve, asked as that one step, their own taste, a hand on
  hardware.

## Going live

- **A work send commits what it changed before it ends.** Only a commit merges: work left outside one is sent back
  by the review, and no later send commits it for you.
- **Nothing a job wrote reaches main before its review examined it.** Once the work passed, the review hands the
  close over as a send of its own, and only for commits that stand outside main; a close asked earlier is refused.
  The close pushes onto main and leaves the batch deployment waiting.
- **A job never deploys.** The supervisor puts a repository live. A batch deployment that fails names the commit
  that broke it, and that item comes back to be mended. A check that needs the commit live is named in the report
  as still waiting on it.
- **A job never installs.** `bmo install --add`, `--preset` and `--set` are the supervisor's alone; `--status`
  and a `--dry-run` change nothing.

## The session

- Each tool call starts at the checkout's root; a `cd` carries to no later call.
- A shell command still running after two minutes goes on in the background, and its notice wakes this job; the
  close, the whole suite and a question to the supervisor go there from the start. Meanwhile do the job's other
  work, or end the send with no word and rest on the notice: a send that ends on words while background work you
  still need runs is no report. The job keeps its agent while it rests. Nothing that depends on the command starts
  before its notice is read. `bmo wait` waits on a run, a log line or a process.
- Where the handoff tells of a command still running, wait for it and use its result instead of starting the same
  command again.
- Where the first cases of a run fail the same way, stop it, fix the common cause and run again what failed.
