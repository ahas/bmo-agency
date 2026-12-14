# A job opening a real Claude session

## What it costs and who may open one

- **The cost:** opening a new Claude session, copying a session record to continue it as a new
  session, or putting something like `/compact` into a CLI in a pane makes that session write its
  uncached prefix and conversation from the start. For a session with a long conversation, one such
  write exceeds a hundred thousand cache-write tokens.
- **The bot's own sessions** — a supervisor's turns and its keepalive, every role's run, session
  folding — are opened knowing that cost.
- **A job's sessions** for a measurement or an experiment are opened only once the job has said
  what it is opening them for. The owner is not asked: the job opens the guard itself, and what it ran,
  and how many times, is kept and carried into the item's report.
- **Who holds the line:** code, not a sentence. It stops a job from spending without knowing it,
  not a job that knows.

## Which processes are a job's

- **Two marks, inherited together.** A process a job's CLI starts as a tool inherits both:
  - the session mark (`CLAUDECODE`), which Claude Code puts on what its tools start
  - the runner mark (`BMO_TASK_LOCKED`), which the job runner sets in its own environment and hands
    down to the job's pane along with agency's variables
- **Who carries what:**
  - A shell command, and a `bun` script that shell calls, carry both.
  - A tool a room's session starts carries only the session mark.
  - The bot's and the console's services, and the runner through which the bot starts a job's turn,
    carry no session mark.
- **The second layer below stands only for a process carrying both marks.** A room's tools have
  nothing to do with this guard.
- **Tool runs the bot starts as a unit or a pane** (search, browse, speaking and the like) are not
  a job's processes.
  - They receive only the environment the bot picked by name, and inherit neither mark.
  - This holds even when a job called the tool that started them: a tool run is opened by the bot's
    tool, knowing its cost, and so are its own children, such as a search's branches.
  - So they are not what this guard is about.

## First layer: a hook that reads shell commands before they run

- **Where:** agency's shell hook (「Agency's shell hook closes every command's standard input」) takes every
  Bash command of a program on a line whose declaration says its programs are jobs' (`guards_job_shell` in
  `policy/run-lines.toml`) — the worker line — and judges it before it runs, as the job guard. The place's
  settings start the hook with the word that asks for it, `--guard-job`. On such a line the hook also takes
  every call of the file tools that write — `Edit`, `Write`, `MultiEdit` and `NotebookEdit` — and judges the
  file it names for the places a job does not write into (「The same hook keeps a job to its own
  checkout」); every other judgement here is of a shell
  command alone.
- **Who judges:** agency, in the hook's own process. A refusal comes back as a deny decision carrying the
  reason and the piece of the command the guard read it in — the program word, the redirect's target, the
  text handed to `eval` or a shell, and where a word was read as a command, why it was read that way. So a
  job reads what was blocked and why instead of guessing at the rule and writing around it.
- **In what order:** first what no opening lets through — print mode (below), a removal the CLI would stop
  on, the shell habits that stall a job and a command that would print a saved value (「The same hook
  refuses a removal the CLI would stop on」, 「The same hook refuses the shell habits that stall a job」,
  「The same hook refuses a command that prints a saved value」), a write into another worker's checkout — then a
  heavy command started
  outside the testbed (「The same hook sends a heavy command to the testbed」), then the four things below
  unless the job has opened the guard. A command none of them refuses goes to the tool with its standard
  input closed, and a file tool's call none refuses goes to the tool as it came.

### The four things it refuses

1. **A command that writes into the CLI's record directory.**
   - Every login keeps its own record directory: the `projects` directory under that login's
     configuration directory. The one this machine's own login uses, `~/.claude/projects`, and the
     word `CLAUDE_CONFIG_DIR` are always read as the records; so is the `projects` directory under
     every account's configuration directory, spelled as an absolute path, from `~`, from `$HOME`
     or from `${HOME}`.
   - Which configuration directories there are is agency's store's: the accounts the owner registers through
     agency's account routes (`docs/api.md`, 「accounts, rest and usage」). The hook reads them off the
     store's database where the command's text holds the word `projects`, which every record directory's
     path ends in, and judges against them; an endpoint account keeps its records in its own configuration
     home, which is listed like a directory account's; a token account keeps its records in the machine's
     directory, and the machine's own directory in the hook's environment is added beside them. A store with
     no account, or one the hook cannot read, leaves the guard with the machine's spellings alone, which it
     refuses exactly as before.
   - Among commands that mention the records anywhere: those that copy, move, link, delete or
     create (`cp`, `mv`, `ln`, `rm`, `rsync`, `tee`, `touch` and the like), edit in place
     (`sed -i`), or redirect to anything other than the null device or a literal path outside
     every configuration directory.
   - A target written as a variable the command did not itself assign could be anywhere, so inside
     a command that mentions the record directory it counts as a write.
   - Reads (`grep`, `jq`, `tail`, `ls`) are not refused.
2. **Calling the `claude` executable.**
   - The same whether it stands as one stage of a pipeline; after an assignment or `env`,
     `command`, `exec`, `timeout`, `nohup` or `xargs`; written as a path; or inside the string of
     `bash -c` or `zsh -c`.
   - Also code that writes `"claude"` as one slot of a command line (such as
     `Bun.spawn(["claude", …])`). A name in backquotes counts only inside such a list's brackets;
     standing in prose it is a markdown code span naming the program, not an argument of one.
   - `.claude/` inside a path, or the word standing as an argument, is not a call.
   - A call with `-p` or `--print` among its words is print mode, which no agent of this system runs
     (`docs/agents.md`, 「No print mode」): it is refused whatever the job has opened.
3. **Putting words into a session in a pane.** Code that writes herdr's `agent.prompt` call, and
   driving agent or pane placement with the `herdr` command.
4. **The flag that forks a session:** `--fork-session`.

### How it reads a command

- **As the shell splits it.** A command line is read by brush-parser's tokenizer and word parser,
  which keep each word's quoting as written and give a heredoc's body apart from the commands, as
  the text it carries. A line they cannot read — a quote left open, a construct of zsh's alone —
  reads as no command at all: the shell refuses the first, and the second is out of the hook's sight
  as a script file is.
- **One layer deeper, the way the shell reads it.** A variable the command itself assigned is read as
  its value, so `A=claude; $A`, and a copy with the record directory split across two variables,
  are judged the same.
- **Text run as a command.** Where a command has such a place — a string passed to `eval`, `source`
  or `.`, a shell reading standard input or a process substitution with no script file, a variable
  or command substitution standing in the command position — every word inside is read as a
  command too.
- **A backquote is a command substitution only where the shell opens one.** Inside single or double
  quotes it is a character of the word, so nothing in a quoted report, commit message or judgement
  is read as a program: ``--report 'added the node (`bot/claude`)'`` names a path in a report and starts
  nothing, while ``(`echo claude`)`` outside quotes still does. A `$(` is read the same way.
- **Never caught as a live Claude session:** `bun run test`, `bun test`, the deploy unit's commit,
  and git commands. Some of them still have to ask for a wait that covers
  them (「The same hook refuses the shell habits that stall a job」).

### When a reading cannot be made

- A testbed that does not answer reads the command as light. A store the hook cannot reach leaves the
  records to the machine's spellings, and the job's opening unread, so a command of the four things above is
  refused as it is before an opening, and leaves the checkouts unread, so no write is refused as another
  worker's. A hook that cannot read its input, or fails, lets the command go to the tool as written.
- One hook failing to run must not stop every shell command of every job, and the second layer
  stands behind it.

### The hook moves the worker's prefix

- The hook stands in the place's settings agency writes for the worker line, so starting it with another word
  moves the mark of the worker's prefix.
- A role's kept session stands on the prefix it was opened on, so a run after a deployment that changed
  these settings resumes a session whose prefix moved once, and pays that move once
  (`docs/sessions.md`, 「A role's session」).

## The same hook refuses a removal the CLI would stop on

- **Why:** Claude Code asks a person before some removals even in bypass mode, and a job's pane has
  nobody to answer (`docs/agent-control.md`, 「A confirmation in the middle of a turn」). A removal
  through an empty variable is also a real danger: `rm -f $S/*.md` becomes `rm -f /*.md` and
  `rm -rf $S/` becomes `rm -rf /`.
- **What it refuses:** an `rm` or `rmdir` — behind assignments and runners, inside `bash -c`,
  `zsh -c` and `eval`, and on any line of the command, heredoc lines included — one of whose
  targets
  - holds a command substitution, `$(…)` or a backquote, or
  - holds a parameter expansion that does not stop on an empty value: anything other than
    `${NAME:?…}` or `${NAME?…}`. Text in single quotes is literal and not read.
- **What it lets through:** a literal target, a guarded one (`"${S:?}"/*.md`), and a removal whose
  targets come from elsewhere (`xargs rm`, `find … -delete`).
- **Nothing opens it.** The refusal says how to write the removal instead: guard the
  variable, quote the path, or name the path outright, and leave files under `~/.claude` alone.

## The same hook keeps a job to its own checkout

- **Why:** a job writes only in its own checkout and in one it has borrowed (`docs/worker-slots.md`, 「A job
  writes only in its own checkout」).
- **Whose checkouts these are,** read off agency's store. The job is the latest of agency's jobs working in
  the program's run, `BMO_RUN_NAME`, read only in a process carrying both of a job's marks (「Which processes
  are a job's」). Its own checkout is the one that job runs in, and the ones it borrowed are those the
  assignments held or running under its own holder name, `job:<jobId>`, name. Every other checkout of every
  repository the store holds, on the machine the job's own checkout stands on, is another worker's, unless it
  stands at the job's own path. A checkout's path counts as written as it stands and from the home as `~`,
  `$HOME` or `${HOME}`, and only at a boundary, so a support worktree whose path begins with its base's is
  not read as the base. Where one checkout stands inside another's directory, a path is the deepest
  checkout's that holds it, so a write in the job's own checkout is never read as the enclosing one's. A job's
  own checkout or one it borrowed that stands in a job tree under the data root reaches the other checkouts and
  umbrellas through the tree's links (`docs/worker-slots.md`, 「Names and places」), so each of those is also
  read as spelled through the tree, beside its own path. The main copies the tree's links name are other workers'
  checkouts too, each read by its own path as its repository's (`docs/worker-slots.md`, 「The main copies」). A
  program that is no job's, or a store the hook cannot read, makes no checkout another worker's.
- **What it refuses of a shell command** that names such a checkout, read the way the shell splits it —
  behind assignments and runners, and inside the text handed to a shell's `-c` or to `eval`:
  - a redirect into it;
  - a program that copies, moves, links, creates or removes files (`cp`, `mv`, `ln`, `rm`, `rsync`, `tee`,
    `install`, `truncate`, `dd`, `touch`, `mkdir`, `rmdir`, `unlink`) with a word naming it — of `cp`,
    `rsync`, `install` and `ln` their destination alone, so a copy out of the checkout is no write into it;
  - an in-place edit there: `sed`, `perl` or `ruby` with `-i`;
  - git changing it — `add`, `commit`, `rm`, `mv`, `checkout`, `switch`, `restore`, `reset`, `apply`,
    `stash`, `merge`, `rebase`, `revert`, `cherry-pick` or `pull` — named by a path or after a `cd` into it;
  - a script an interpreter is handed on its command line or by a heredoc (`python3 -c`, `node -e`,
    `perl -e`, `python3 - <<'EOF'` and the like) whose write call names a file there, or that names the
    checkout and makes a write call whose file the reading cannot resolve.
  After a `cd` or `pushd` into the checkout, every relative path counts as being there.
- **A relative path is read from where the shell stands:** the working directory the hook is handed with the
  call, followed through each `cd` and `pushd` the command makes. A relative word that lands inside another
  worker's checkout is that checkout's, by the same deepest-checkout reading, so a job standing in a folder
  that holds other checkouts below it writes into none of them by a relative path either.
- **What it refuses of a file tool:** a file whose path lies inside such a checkout; and, before an
  `Edit` or `MultiEdit` runs, its arguments prechecked — no file named, or none that is there (a fresh
  file is a `Write`'s to make), no passage named to take out or to leave in, the two passages alike, a
  passage the file does not hold as it stands, or a passage the file holds more than once while the call
  names no `replace_all`; a `MultiEdit` is read edit by edit, each passage looked for in the text the
  edits before it leave. The precheck refuses only what it can tell is wrong: a file that exists but
  cannot be read is passed, and the tool's own read answers the rest.
- **Every umbrella's folder is sealed, for every job** (`docs/worker-slots.md`, 「An umbrella repository」). For
  each umbrella on the job's machine, its own job's among them, the files its git tracks are read as the hook
  needs them, and the hook refuses, read the way the checkouts' writes are and from where the shell stands: a
  write naming one of those files however its path is spelled, absolute or relative; and git changing that
  repository itself — one of the git subcommands above naming the folder, or run where the shell stands in the
  folder or in a directory of it holding files it tracks, in no checkout below it. Of a file tool, a file the
  umbrella tracks. An umbrella is no other worker's checkout beyond those files: a write in a checkout below
  the folder is that checkout's, by the deepest-checkout reading, and a place below it that no checkout names,
  or a file its git does not track, is not guarded, and neither is `STRUCTURE.md`, which any job may mend. The
  refusal names the folder and says that a job's work goes in its own checkout and the ones lent
  to it.
- **What it lets through:** a read (`cat`, `grep`, `git diff`, `git log`), any write in the job's own
  checkout or in one it borrowed, and a write where no checkout stands.
- **The refusal** names the checkout, whose it is, and the verb that borrows one, `bmo job borrow
  <repository>`. Nothing opens it.

## Agency's shell hook closes every command's standard input

This is what the hook does on every line, whether or not it judges as the job guard there.

- **Why:** the Bash tool opens a command's standard input on `/dev/null` only while it reads no input
  redirection in the command's text. Where it reads one — a `<`, `<<` or `<<<`, a `<` inside a quoted
  word among them (measured: `'"<tool_call>"|<function='` does it) — the tool hands the whole shell a
  socket instead, which stays open for the whole run and is never written to. A `</dev/null` given to
  one part of a compound then leaves every other part on that socket, and a reader given nothing to read
  — `rg` with no path, a path held in a variable that came back empty — waits on it with no end. The
  program offers no setting that changes this.
- **What it does:** agency's verb `agent-status shell` is a `PreToolUse` hook on the shell of every
  Claude Code program agency starts on the worker or the chat line: a job's, a role's run, a co-work
  branch's and a supervisor's, and the subagents each opens. Every Bash call goes to the tool rewritten
  with `exec </dev/null` on a line of its own ahead of the command, the rest of the call as it was, and with the call asked to run in the
  background where its command is one that runs alongside the turn (below). The
  shell's own standard input is then `/dev/null` for everything the command runs, a part sent to the
  background included, and a reader given nothing ends at once: `cat` or `grep` reads an empty input,
  and `rg` given no path searches the working directory, as it does from a terminal. A pipe, a
  redirect, a heredoc and a here-string still feed the command they stand on.
- **Where it stands.** It is among the hooks of every place's settings: a supervisor's place, a standing
  worker's, a worker session's, and the thrown-away place a run in a pane of its own is given for its hooks
  where its line holds its stops, as the worker line does. On a supervisor's program it also refuses a
  command that starts Claude Code (`docs/agents.md`, 「No print mode」), and on a job's it judges as the job
  guard (「First layer」 above), where the settings name the file tools that write beside the shell among
  the calls it takes. A run in a
  pane of its own on a line that holds no stops, and a runner line's program, which is handed no settings,
  hold no such hook.
- **The tool's wait does not end such a command either.** Every foreground shell call is cut at the
  wait the line's launch carries, two minutes on every line agency starts, and the command goes on in
  a background task past it (`docs/agent-control.md`, 「A command runs alongside the turn」); a call
  naming a shorter wait of its own is cut at that. So closing the input is what ends a reader's wait,
  and where a reader still waits, the call clock stops it (`docs/agent-control.md`, 「A run's tool calls
  are held to a clock」).
- **When the hook cannot run,** the command goes to the tool as written.

## The same hook sends the commands that run alongside into the background

- **Why:** a command that runs for minutes carries nothing an agent can act on while it runs, and a turn held
  open on one keeps the job, its agent and its checkout from work the queue could use. Such a command is put in
  the program's own background before it starts, and the turn goes on with what does not hang on its result, or
  ends and rests on its notice (`docs/agent-control.md`, 「A command runs alongside the turn」).
- **What it sends:** the entries of `policy/alongside-commands.toml`, which the owner edits and the code names
  none of. Each entry is one command's words in the order a line holds them, its program first. The hook reads
  the line the way it reads every command it judges — each program past its runners and assignments, its
  arguments, every option word dropped — and an entry holds where its words stand, in that order, among the
  words of one command of the line, so an entry names a run and takes no account of the arguments after it or of
  the options between its words. An entry of the `at_once` list beside it, naming the verbs that answer at once,
  leaves its command in the foreground.
- **How:** the same rewritten call that closes the standard input carries the ask to run in the background,
  whatever the call named. The command then runs as any background task: its whole output is written to the file
  the answer names, and its notice wakes the program in the same job or round to read what it gave.
- **Every line reads the one list:** a job's, a role's run's and a supervisor's alike, since this hook stands on
  every Claude Code program agency starts. The cut's window belongs to a session's main agent alone; a co-agent
  of the program opens its calls on the window the program fixes for them.

## The same hook refuses the shell habits that stall a job

- **Why:** a job's shell is a fresh `zsh -c` for every call, its command line holds the command's
  own text, its standard input is closed (above), and zsh refuses a glob that matches nothing. Each
  habit below is a command that then runs for ever, runs past the call that started it, answers
  nothing, or never runs at all, and the refusal arrives at the moment the command is written, with
  the way to write it.
- **What it refuses**, read the way the shell splits the command — behind assignments and runners,
  inside `bash -c`, `zsh -c`, `eval` and command substitutions, and never inside a heredoc body,
  which is text:
  - **A reader named nothing to read.** `ls` or `eza` given no path, and `cat`, `head`, `tail`,
    `wc`, `sort`, `grep` (not recursive), `sed`, `jq` (not `-n`), `python3`, `tr` and `xargs` given
    nothing to read, where neither a pipe, a redirect, a heredoc, a here-string nor a `while` loop's
    own input feeds them. On the closed standard input it would answer nothing, and an empty answer
    reads as one that found nothing.
  - **A `-f` match that finds its own shell.** `pkill -f` in any form, and `pgrep -f` other than a
    listing (`-a`, `-l`): the pattern stands in the command line of the shell running the call, so
    the kill takes that shell and a test or a wait built on the match never falls.
  - **A pattern the command expands for itself, left unquoted.** Any `--option=value` word whose
    value holds `*`, `?` or `[` outside quotes, and the value after `-name`, `-iname`, `-path`,
    `-ipath`, `-wholename`, `-lname`, `--glob`, `--iglob`, `--include`, `--exclude`, `--exclude-dir`,
    or `rg -g`.
  - **`git push` onto main, or every branch at once** (`main` or `master` as a refspec's target, `--all`,
    `--mirror`): a job's commits reach main through its close alone, which checks them first, so a step's
    commits stay on the job's own branch.
  - **`rg` given `-r` among other short flags** (`-rn`, `-nr`, `-ri`): grep's way to ask for recursion, where
    `rg`'s `-r` is `--replace` and takes what follows as the replacement, so every match comes back rewritten.
    `rg` searches directories recursively by itself; the refusal gives the command without the `r`.
  - **A sleeping wait with no bound.** A `while` or `until` loop in a command that also sleeps,
    unless the loop runs under `timeout`.
  - **A long wait built out of sleeps.** In a call that does not run in the background, a `for` loop
    over a range whose turns times its longest `sleep` pass two minutes, or a single `sleep` past two
    minutes. Past the cut such a wait goes on in the background, where the job's round stays open over
    it and every look at its output is a turn spent on a wait; the wait on a long run is asked of the
    background directly (`run_in_background`) instead, and the work goes on meanwhile.
  - **A `timeout` that only asks.** A `timeout` before a program that names no kill after its signal (`-k`
    or `--kill-after`, attached or as the next word) and whose signal is not `KILL`: a program that ignores
    the ask runs on past it, and the call waits on it with no end. The refusal gives
    `timeout -k 10 <secs> <command>`.
- **What it lets through:** the same commands with a path, a file, a redirect, a quoted pattern,
  `run_in_background`, `pgrep -af`, a `for` loop of fixed turns waiting two minutes at most, and a loop
  under `timeout -k 10 <secs> zsh -c '…'`.
- **Nothing opens it.** Each refusal names what the command would have done and how to write it.

## The same hook refuses a command that prints a saved value

- **Why:** the data root's `env/` folder and the `secrets/` beside it are where every token and key of this
  deployment stands — the console saves a secret as a file under `env/`, and the runner writes each token it
  hands a program under `secrets/`. A command that prints one of those files writes the value into the
  session's own record: the CLI keeps that record itself, so the reading agency makes before it appends a line
  of its own (docs/agent-control.md, 「A record holds no secret」) never sees it, and the value goes on being
  read by every later turn, by a folding, and by whatever the job hands on.
- **What it refuses:** a command that names a file or a folder under those two folders and runs a program
  whose answer is the text of what it read — `cat`, `bat`, `head`, `tail`, `tac`, `nl`, `less`, `more`,
  `strings`, `od`, `xxd`, `hexdump`, `base64`, `jq`, `yq`, `diff`, `sort`, `uniq`, `rev`, `fold`, `fmt`, `awk`
  and `sed` with no in-place edit, and a searcher (`grep`, `rg`, `ag`, `ack`) that answers with the lines it
  matched. The place is read as another worker's checkout is (「The same hook keeps a job to its own
  checkout」): behind assignments and runners, inside the text handed to a shell's `-c` or to `eval`, in any
  spelling of the home, under the word `BMO_DATA_DIR` wherever the command holds it, and — after a `cd` into
  one of the two folders — by every relative word.
- **What it lets through:** whatever answers with a name, a count or a number instead of the text — `ls`,
  `find`, `stat`, `wc`, `cmp`, a checksum — a searcher told to answer with file names, counts or nothing
  (`-l`, `-c`, `-q` and their long spellings), the field keys of a saved file read alone (`cut` at its first
  field, which is how a saved secret is looked up by name), a write into those folders (the in-place edit, the
  redirect, a copy out of them), and every program that is no reader of text.
- **How a value is reached instead:** a job that must use one hands the consumer the file it stands in, as the
  runner hands a job its own tokens (`docs/agent-control.md`, 「A token is handed as the file it stands in」),
  or reads the file inside a program of its own that prints only what it needs — a key, a port, a path. What a
  script the job wrote does with the file is outside this reading, as it is outside every other here (「What
  the guard is not」); what this rule stops is a command line putting the value where the session reads it.
- **Nothing opens it.** The refusal names the program and the word it was read in, and says how to read the
  file's keys.

## A supervisor's three refusals open in the owner's own turn

- **Which three:** the three sections below, a write into a registered repository, a write into a deploy tree,
  and an install or a stop on the machine. Every other refusal of the hook stands whatever the turn.
- **The owner's own turn** is a room turn agency marked privileged that answers at least one message. The mark
  alone is not enough: a turn no person's message opened is privileged too, and a system line opens nothing.
- **How the hook reads it:** its process holds none of the server's marks, so it asks `GET /turn-marks/{place}`
  (`docs/api.md`, 「turn-marks」) at the control port, with the program's own session token `BMO_MCP_TOKEN` (or the
  control token where it holds one), for the place its `--place` names. It asks only once one of the three has
  decided to refuse a call, so no other call pays for it.
- **Closed where it cannot read:** a place carrying no room turn (a line typed into the pane, a turn carried over
  a restart), no port or token, or a server that does not answer within five seconds leaves the refusal standing.
- **What the hook does not judge:** the turn opens all three at once. Whether the owner's message asked for that
  very step, and telling them what was done, are the supervisor's own (`prompts/rules/self-preservation.md`,
  「When a task would need it」; `prompts/agents/chat/system.md`).

## A supervisor writes in a registered repository only in the owner's turn

- **Why:** a change of a registered repository's code is a job's: it runs in a checkout of its own, is checked,
  and lands through its close. A supervisor that edits a checkout or commits there lands nothing through a check,
  and its edit stands under whatever job holds the checkout.
- **Which repositories:** those agency's store holds, which `GET /repositories` lists. A folder or a repository
  it does not list is not guarded, and a supervisor edits and commits there itself.
- **What it refuses:** on a supervisor's program — the shell hook that refuses Claude Code and judges no job —
  outside the owner's own turn, a shell command that writes into a checkout agency holds on the machine, changes
  one through git or pushes its commits, read as the job guard reads a write into another worker's checkout, and
  a file tool's write of a file inside one. Every checkout of every repository the store holds counts.
- **What it lets through:** reading a checkout, git's reading verbs there, every write outside those checkouts
  (the supervisor's own place, its brain's documents, any other folder), and in the owner's own turn the writes,
  commits and pushes above.
- **What it answers with:** the refusal names the checkout and its repository and says to file the change as an
  item and launch it.

## A supervisor writes into a deploy tree only in the owner's turn

- **Why:** a repository goes live through the testbed's deployment, asked with the hosted deploy tool once its
  change has landed through a job's close; the testbed's own deploy verb already refuses a harness's shell. A
  supervisor that copies a build, flips a deploy link or edits a file in a deploy tree by hand puts code live
  that no check passed and no deployment recorded.
- **What it refuses:** on a supervisor's program, the same hook as above, outside the owner's own turn, a shell
  command that writes into a repository's deploy tree, or changes one through git, read as a write into a code
  checkout is, and a file tool's write of a file inside one. A deploy tree is the root the testbed declaration of
  a repository agency holds a checkout of on this machine names, in any spelling of the home.
- **What it lets through:** reading a deploy tree, every write outside the deploy trees, the data root among
  them, and in the owner's own turn the writes above.
- **What it answers with:** the refusal names the tree and its repository and says a change lands through a job's
  close and goes live with its repository's batch deployment, through the hosted deploy tool.

## A supervisor installs and kills only in the owner's turn

- **Why:** an action that changes the operations machine, an install for the machine or a stop of a process, is
  the owner's to ask for. A supervisor's own shell stands on the operations machine, so it is held to that, and a
  question to the owner is no way around it: a question is a decision between options open to doubt, never an
  approval of a command.
- **What it holds:** on a supervisor's program, the same hook as above, a shell command any of whose simple
  commands, read as the guard reads every command (past `sudo` and the other runners, into a shell's `-c` text
  and a substitution), stops a process (`kill`, `pkill`, `killall`, `fuser -k`, `systemctl stop` or `kill`) or
  installs, removes or upgrades a package for the machine (the system's package managers, `dpkg` and `rpm`,
  `pip`, `pipx`, `cargo`, `gem` and `go install`, `uv tool`, `make install`, and `npm`, `pnpm`, `yarn` or `bun`
  run globally) is refused outside the owner's own turn, saying what it does and that the step opens on the
  owner's message; nobody is asked.
- **An environment of the supervisor's own is not the machine:** a package installed by an environment's own
  installer, a `pip` named by its path in a virtualenv's `bin` (a virtualenv made in the supervisor's scratchpad
  among them), or `python -m pip` and `uv pip`, lands in that environment alone and runs as every other command
  does.
- **What it lets through:** every other command, reading a process or a package among them, and the system's
  own verbs, which stop a job, cut a turn past its bound or deploy through their own code and never through a
  supervisor's shell. A job's shell is not asked about: its work stands in its own checkout and passes its
  close.

## The same hook sends a heavy command to the testbed

- **Why:** one heavy test or build command holds the machine at a time (the testbed unit's `testbed.md`), and a
  job's shell is where another repository's `cargo test` or `npm test` starts. The hook stands on
  every worker's line, whatever checkout the job works in, so it is the one place every such command
  passes.
- **What it refuses:** a command some language of the testbed claims as heavy, read the way the shell
  splits it as the habits are, that is not itself a run of the testbed. The hook asks the testbed's
  `classify --json` verb (the testbed's `docs/boundary.md`), found on the path, with the command's whole
  text.
- **What it answers with:** the whole command written after the testbed's run verb and
  `--`, as the testbed's `classify` verb writes it, to be run with no `timeout` or the largest.
- **What it lets through:** a light command no language claims, the testbed's own run, and a verb of the checkout's own
  that takes the turn itself — the close, the suite's script, a cargo wrapper.
- **Nothing opens it.**

## Second layer: the guard in agency's code

- **Why it exists:** the shell hook cannot see what a script file calls. If a job writes a script
  that uses agency's code to open a session or put words into a pane, the command line shows only
  `bun <file>`. So agency's code blocks it once more.
- **One guard for every launch.** Every place that starts a Claude Code process — directly through a
  pipe or inside a herdr pane — and every place that puts words into a CLI in a pane goes through
  one guard. In a job's process the guard throws with the reason, and the process does not start.
- **The herdr client asks too.**
  - Calls that put words or keys into a pane, and calls that open a pane carrying the CLI as its
    command, are blocked before they reach the socket.
  - The function that opens a pane asks before it creates the workspace.
  - So a script that calls the pane-opening function or the herdr client directly, bypassing the
    function that runs a turn, meets the same guard.
- **What it blocks:** the lines that hold a session or write a prefix the next run will read — job,
  room, a pieces-shaped turn, search, browse, plain, and a session inside a pane.
- **A pane holding another provider's program** — Codex's, standing in a supervisor's or a run's pane — is
  still a pane a job does not put words into, so the job refusal holds there too. No Claude session is
  written by it, so Claude being off does not refuse it and nothing is recorded as a Claude run.
- **Agency's server's resident door asks the same marks.** In a test it reaches only a stand-in herdr under
  the test's home or the temporary directory; in a process carrying both of a job's marks it refuses,
  since the opening a job makes is read by the bun guard alone, except a run its procedure requires
  that the verb declared first (「A run the procedure requires declares itself」); and Claude Code switched off
  closes its turns on a Claude Code program as the bun guard does.
  - **It reads the marks off the ground the turn stands on.** Both of a job's marks and the test mark are
    read from the environment of the ground's machine, never from the process beside it. A service or a
    verb stands its ground on the process's own environment, so a job's process is refused as above. A
    test stands its ground on an environment of its own that carries neither of a job's marks, so a test
    the testbed runs from inside a job's shell is not a job; the shared test ground also names the test's
    home in the test mark, which holds it to the stand-ins under that home.
- **A test holds the list of files that start the CLI.** A file that starts the CLI without going
  through the guard fails that test.
- **Tests:** a process carrying the test mark follows the test rules instead of this one
  (the operations repository's `test-suite.md`).

### A run the procedure requires declares itself

- A verb whose run the procedure requires declares the purpose of its run to the guard in agency's server
  code before it opens anything, and the guard opens for the process that declared it.
- A test holds the list of files allowed to declare. Any other file that declares fails the test.

## A job opens it by saying what for

- **The way in:** when the guard blocks, the refusal names it. The job runs
  `bmo-agency live-claude --purpose '<what it measures and why>'` and goes on; nobody is asked
  and nothing waits.
- **What it lets through:** the interactive program, a fork, a write into the records and words put
  into a pane. Print mode stays refused, and its refusal names no way in.
- **Scope:** the opening stands for the one job whose run name it was made under, found by that
  name as for everything else here. The stages of a work order are separate jobs, so each stage
  opens it separately. A process outside a job has nothing to open, and the script refuses it.
- **Both layers read the same opening.** An opening is kept in agency's store under the run name it
  was made under; the guard looks for an opening of its run's name there. Which job and item a run is,
  agency does not read: a job's rows are the job unit's.
- **A copy is still the same job.** A script a job points at a copy of the store — `BMO_DB_PATH`
  or `BMO_DATA_DIR` naming a workbench copy — reads the store it was named first, and where that
  holds no job of the run's name, agency's own store, which holds the job and its opening. The
  opening is made there too, and every run it lets through is recorded where it was found.
- **Agency's own store is found where agency reads it**, whatever data root the script is
  pointed at: the PostgreSQL database the own data root's store setting names, and that root's
  `bmo.db` file only where the setting names none.
- **Every run it lets through is recorded** against that opening: the line or the command, and
  when. The hook records each shell command it passes because of the opening; agency's code
  records each launch or pane prompt it passes, a launch once however many places on its way ask
  the guard about the same command line.
- **The count reaches the report.** `bmo-agency live-claude --list` prints what this job has
  opened and run, and agency's run routes serve the same to the job unit, whose close adds one line
  to the report
  for each opening made by any of the item's jobs — its purpose and how many runs it let through —
  so the record says what was spent even when the job's own words leave it out.

## What the guard is not

- It is a wall against spending without knowing, not a sandbox.
- It cannot stop code written to get around it, and getting around it is spending without
  the record the opening keeps.
