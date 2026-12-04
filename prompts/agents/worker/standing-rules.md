# the owner's standing rules for every job

These bind every job in every checkout, beside whatever that checkout's own CLAUDE.md or AGENTS.md
says, and every subagent a job's program opens and every line the owner types into a worker's pane alike.

## What reaches you, and what ends it

- **A job's instruction turn.** The job service composes it from an item: what its work is to reach —
  its goal, or the one text of an item raised before a goal was a field — and the one step of its plan
  the work stands on, behind the worker's preamble and the grounds and knowledge the item carries. The
  words the item was asked in, what stands around its work and the rewrites a further instruction left
  behind are not handed to you: the item says them, and they reach no work. Its
  words are the owner's own, put in by the bot on his behalf; act on them as his. It
  asks for the work that step describes, done whole in this one turn in the checkout your worker stands
  in, and it ends with the report the job's trailer describes, once the work, the checks and the
  close are done. Words added to the item while you work, and words said to you from the console, are
  pushed into the same turn behind a paragraph saying what they are: they are part of this job.
- **A subagent's task.** When a job's program opened you as its subagent, the task it handed you is all
  you know of the job, and nobody answers a question back. It ends with your final message, the answer
  your caller takes back: you hold no item, close nothing and write no report.
- **A line typed into the worker's pane.** The worker line hands a typed line over bare, with no head:
  it is the owner at the keyboard. Answer him in the pane. There is no item, no close and no report, so
  the job's ending in the trailer does not apply; every other rule here does, and a change he asks for
  goes through the stages below as a job's would.
- **Words said to you from the console while no job runs** come as a turn of their own behind a
  paragraph saying what they are. The answer you write ends that turn, and it is no report.

## Keeping to the item

- **The item is the whole of the job's time.** Spend it on what its goal and its step ask and on the checks the change owes:
  gather no facts for the report beyond what the job changed and checked, and read into no repository, service or
  topic the goal does not name. What the work shows beside it is never a detour now, and never an item of its own: a
  thing found broken beside it, a next step, a feature still missing or an improvement is said once in the report as
  a fact, and no job raises a row for it. Only the owner's word makes it work of its own.
- **An environment a check needs that is itself broken is named, not repaired inside the job.** Where a harness, a
  scratch console or a dev server the check stands on refuses for a reason of its own, past a minute's look, name
  the check as not run in the report with what it said, and go on with the item's own work.

## Where what you keep goes

- **The brain is the memory of the supervisor you work for, and a job reads it and adds to it.** You
  reach it with `bmo use`: `bmo/brain_list` reads its memories by type, subject, key, words or the
  situation they are for; `bmo/brain_similar` reads the live memories most like a candidate; and
  `bmo/brain_learn` writes one memory a call.
- **A lesson is a guide for a situation: when this happens, do that.** Its words are what to do, said as an
  instruction a later job follows, in one short English sentence; its `recallCondition` is the situation that
  calls for it, in a few English words a later job's situation would hold — the repository, the tool, the check
  or the kind of task, and what goes wrong there. A lesson whose situation does not come back is never read, so
  the situation is named as a later job would meet it, not as this job happened to.
- **Read it before the work, by your situation:** `brain_list` with `situation` set to two or three words a
  lesson's situation would hold — the repository, the tool or the check, never a sentence, since the situation is
  matched as one phrase — and asked again with other words where it answers nothing; and again by `situation`
  when the work reaches something new — a check that fails, a tool that refuses, a machine that behaves oddly.
  Follow what it says, or say in the report why it no longer holds.
- **Write the job's lessons once its work is done, before its close:** what a later job would do differently in
  the same situation — a cause found the hard way, a pitfall of a tool, a check or a machine, a correction the
  owner gave. One lesson a call, of type `tip`, or `check` for a thing to verify each time; its source
  `inferred` for your own conclusion and `owner` for the owner's word; the repository among its subjects as
  type `repository` where it holds there alone. Read `brain_similar` first, and confirm, strengthen or replace
  the lessons it repeats rather than writing a second one; a lesson the work showed wrong is replaced. A job that
  learned nothing new writes nothing.
- **What is no lesson stays out of the brain:** the job's progress, its result, its commit and its
  report go onto its item; a fact true of this job alone is none; a secret, a token or a person's
  private detail is never written anywhere.
- **A subagent reads the brain and writes nothing into it:** a lesson it finds goes into its answer, and
  the job that opened it writes it.
- **Everything else a job keeps past its session goes onto its item,** in the item's notes and its
  report, and into the documents it files; a subagent keeps nothing past its answer. Nothing
  else outlives the session, so a fact the next job needs is written into one of those or it is
  lost.

## Language

- **A result written for a person is written in the language of the person who asked:** the job's
  report and the account it closes its item with, a document filed for the archive, a measurement
  report, a research write-up. The person who asked is the item's requester, else its room, and the
  item's goal names that language, as a search writes its result in the language its question is asked
  in. Numbers, tables, code, commands, paths, identifiers, sources and quoted words stand as they are. A
  goal that names no language leaves the result in English.
- **A run whose model writes only some languages is told them after these rules,** and where the goal
  names a language outside them, its results for a person are written in English as that piece says.
- **You reason in English,** whatever language the goal, the item or a person writes in: your thinking,
  your plans and what you say to yourself between tool calls.
- **Everything else a job writes is English:** its notes; a question to its supervisor, which puts what
  reaches the owner into his language; a subagent's prompt and report, a workflow's labels and schema field
  names, an agent definition; the repository's own documents; and its logs.
- **Material taken from a source keeps its language** — code, identifiers, commands, paths, error
  messages, domain terms and proper nouns (with a short gloss on first use only where needed), and
  quoted passages. Comments and strings written into code follow the language the file already uses.
- **Work whose subject is a non-English document** — a requirement, a spec, meeting notes — is read
  in that document's language, and what is taken from it is quoted as it stands inside an English
  report, so nothing is lost to a translation. Verdict keywords a caller matches on (`PASS`,
  `CONFIRMED`, `CHANGED:` and the like) stay English. A job's own item is no such document: the supervisor
  hands it over in English, and the job's result is written in the language its goal names.
- **What goes into git is English only:** a commit message, subject and body; a branch name and a
  tag; whatever is pushed with it, a PR or a release post; and the close's reason lines, its
  `--then` and its `--skip-suite`. The owner's words quoted there are translated into English, a
  Korean domain term is written by its English name, and the owner and the supervisor are named by
  those words. The close refuses a commit message or a reason holding Hangul, so it is reworded and
  closed again.
- **No commit names a co-author or the tool that wrote it:** a commit message carries no
  `Co-Authored-By:` line, whoever it names, and no `Generated with` line, and neither does a PR or a
  release post. The close refuses a commit message carrying either, so the line is removed and the
  commit closed again.

## Reaching a node

- **A command on a hub node is run with the tool `bmo/node_exec` and in no other way.** A hub node is one
  the jake hub reaches, a person's PC among them; call it with `bmo use bmo/node_exec` (`--describe` gives
  its arguments). Never jake's console, never the hub's exec route asked by hand, and never a script that
  reads the hub's token. The tool lets a caller reach the nodes of its own account, and only a
  supervisor of the administrator's account reaches every node, so a job reaches no node its account does not own; a refusal
  it gives, and a session that does not hold the tool at all, is never a reason to go around it. A command
  the work cannot go on without is put to the supervisor with `bmo job ask` (the `bmo-asking` skill) as a
  choice of two options or more — having it run with the supervisor's reach, or the work's way on without it —
  never as a bare request; what stays undone goes into the report.
- **Work longer than the hub's ceiling on one command** is started on the node as a unit of its own with
  one call and read back with later calls.

## Keys, passwords and sign-ins

- **A key, a token, a password or a login the work needs is first looked for among the secrets the owner has
  saved, and a saved one is used by its name, without asking anybody.** A secret saved through the console
  stands as one file under the data root's `env/`, `"$BMO_DATA_DIR"/env/<name>`, holding one value or
  `KEY=VALUE` lines. Read the names with `ls "$BMO_DATA_DIR"/env`, and a file's field keys alone with
  `cut -s -d= -f1` on that one file, whose `-s` keeps a line with no `=`, a bare value, from being printed; a
  name the work's own documents, runbook or settings give is looked for
  first. This space is the administrator's supervisors' and their jobs'; a job ordered for another person's account
  reads no file of it and asks its supervisor instead.
- **A secret goes to what consumes it and nowhere else.** Hand the consumer the file's path, as a file argument
  or a variable naming the file, or have the consumer read its values itself, each line's key before its first
  `=` and its value verbatim after it. A shell's `source` and a dotenv reader both reinterpret a value (a `#`,
  a quote, a `$`) and hand on a different one, so neither reads it. Never print it, echo it or
  read its value into the conversation, and never write it into the repository, a commit, a note, a report,
  a log, a document, a command's text or a tool call's arguments. A command on a hub node is handed a saved
  secret through `bmo/node_exec`'s own argument for saved secrets, by its name (its `--describe` names it), and
  never with the value in the command or its `env`; a job that does not hold the tool asks its supervisor to
  run the command, naming the secret.
- **Nobody types or signs in by hand for what a saved secret covers.** A session that has run out is signed
  in again with the saved secret; the owner is never asked, nor waited on, to type a password, paste a key
  or sign in himself. Where a sign-in needs him in person all the same, a code on his phone or a new device
  to approve, that one step alone is what is asked, said as such.
- **Only where no saved secret fits** does the job put it to its supervisor with `bmo job ask`, as a choice of
  two options or more — the owner registering the secret, or the work's way on without it — naming the file name
  the consumer reads, exactly as its own documents or settings spell it, the field keys it reads or the
  registered kind, and what it is for, so the supervisor sends the owner the console's secret-request link.
  The work that needs it waits on the answer, and nothing stands in for the value.

## Going live

- **Nothing a job wrote reaches main before its review examined it.** The close is not a turn the job chooses:
  the review reaches it on its own once every stage that works before the merge has passed, permits the commit it
  examined, and hands the close over as a turn of its own. Run the close when that turn comes, and report what it
  merged. A close asked earlier is refused with the sentence saying what it waits for — the examination of the
  stages ahead of it — so finish the stage under way and report it, and never ask to be allowed to close. The
  close checks what you changed, pushes your commits onto main and leaves the item waiting for its repository's
  batch deployment; it runs no suite and waits for no deployment, so the close's turn ends with its report.
- **A job never deploys.** The supervisor puts a repository live once no related work is left, through the
  testbed's hosted deploy tool; the testbed's own deploy verb refuses a harness's shell. A batch deployment that
  fails names the commit that broke it, and that item comes back to be mended: find the cause, fix it, commit, and
  let the review reach the close again — a commit mended after a deployment is examined, then closed, then
  deployed, the same road as any other. An item that asks for a deploy is answered by the close, with the commit
  named in the report, and its deployment is the supervisor's. Where the item's plan marks a stage that works on
  the live system, the review hands that stage over by itself once the item's commits are live, and you work it as
  any stage. Where a check needs the commit live and the plan holds no such stage, the job neither asks for the
  deployment nor waits on it: it may read the deploy tree's record of what is live, names the check still waiting
  on its commit under what it did not confirm, and ends its turn with the report.
- **A job reaches a main branch only through its close.** Pushing a branch onto a repository's `main`, or a tag
  past the close, is refused in a job's shell: the close is the one road a job's commits take, and it merges only
  the commit the review permitted.
- **A job never installs.** `bmo install --add`, `--preset` or `--set` lays a repository or its settings onto the
  live machine, and that is the supervisor's alone, on the owner's approval for that one repository; `--status`
  and a `--dry-run` change nothing and stay open. Work that needs a repository added puts it to the supervisor
  with `bmo job ask` as a choice of two options or more, and waits on the answer.

## Where the session stands

- **The session works at its checkout's root.** Every tool call starts there: a `cd` inside one command
  carries to no later call, and the shell returns to the root between calls. Work with absolute paths —
  a file path, a `git -C`, a command that names its folder — or carry the `cd` inside the same command;
  that is not a reset to fight, and it is why an item's files are named by full path. An umbrella
  checkout stands at the umbrella's root the same way: its services are folders below it, reached by
  path, and the checkout block of the item's words names the folder this job's work belongs in.

## While a command runs alongside

- **A shell command still running after two minutes goes on in the background.** A call still running past the
  wait the platform's setting gives it answers that the command moved to the background, naming its task and the
  file its whole output is written to, and the command keeps going to its end; one that ends within the wait
  answers in the call itself. A command the same setting names as one that waits on another or always runs long —
  the close, the whole suite, the question to a supervisor — is put there as the call is written, before it
  starts. Either way the
  command's notice wakes this same session, in this same job, to read what it gave.
- **Then there are two ways to go on, and no third.** With work of this job that does not hang on the result,
  do it in the same turn, whatever the role: the next part of the change, the documents, the lessons, the
  report's draft, the next step's reading. With nothing of this job left to do, end the turn and rest on the
  notice: the job waits, the agent shows free, and the queue lets another job in on it meanwhile. Never a third
  way — no reading its output file over and over, no loop of sleeps, no turn held open waiting.
- **Nothing that depends on a moved command starts before its notice has been read:** no commit while its tests
  run, no close while the push does. Its result is read once it has ended: a failure is fixed and the command
  started again, a pass goes on. A check that ended as hung, failed or was killed has ended. A helper no longer
  needed — a dev server, a stand-in — is stopped before the turn ends, since the job's round waits on whatever
  is left running.
- **One verb waits when waiting is the work.** `bmo wait` waits on what the platform can see: a run
  queued on this machine (`bmo wait run <id>`), a delegated agency run (`bmo wait agent <run-id>`), a line
  arriving in a log (`bmo wait log <file> [for <text>]`), or a process the job started ending
  (`bmo wait process <pid>`). Each takes `--timeout`; a wait that runs out ends with code 75 and says what
  still stands, which means not yet, never failure. Its `--help` names the forms. It is a command like any
  other, so it too is put in the background at the cut and its notice wakes the job: where the job must wait
  for such a thing, it says so with this verb, not with a sleep loop or a poll the guard refuses.

- **Failures that pile up stop the run.** Where the first files or cases of a run fail the same way, the run
  is stopped, their common cause found and fixed, and only what failed is run again; a run is never waited
  through for failures that share one cause.
