# A job opening a real Claude session

## What it costs and who may open one

- **The cost:** opening a new Claude session, copying a session record to continue it as a new
  session, or putting something like `/compact` into a CLI in a pane makes that session write its
  uncached prefix and conversation from the start. For a session with a long conversation, one such
  write exceeds a hundred thousand cache-write tokens.
- **The bot's own sessions** — a supervisor's sends and its keepalive, every role's run, session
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
  - The bot's and the console's services, and the runner through which the bot starts a job's send,
    carry no session mark.
- **A job's refusal in the second layer below stands only for a process carrying both marks.** A room's
  tools have nothing to do with this guard.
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
  look at a screen the job's send may not take (「A job looks at a screen once, and once more after a mend」), a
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

- **Whom it holds:** a job's program and a supervisor's.
- **Why:** Claude Code asks a person before some removals even in bypass mode, and neither pane has
  anybody to answer (`docs/agent-control.md`, 「A confirmation in the middle of a send」). A removal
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

## The same hook refuses a supervisor's command the CLI cannot read

- **Why:** Claude Code asks a person before a command it cannot read, even in bypass mode. Behind the hook, a
  supervisor's program refuses whatever it would ask about (`permissions.denyInsteadOfPrompting` in its
  settings), and the program's own reason reaches the model.
- **What it refuses:**
  - `$$(`, `$${` or `$$[` anywhere in the command, quoted text and heredoc bodies included;
  - outside single quotes, `$'…'`, comments and a quoted heredoc: `${` followed by `(`, `$`, `"` or a
    backquote; `${#${`; a subscript opening with a bracket, `${a[(…`; `${x:#…}` and `${x:|…}`; three or more
    colon modifiers that start with a letter, `${P:h:h:h}`.
- **What it does not read:** the script handed to a shell's `-c`.
- **Nothing opens it.** The refusal says how to write the command instead.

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
  with `exec </dev/null` on a line of its own ahead of the command, then, where the call has an id, the line
  that moves the shell into a scope of its own (`docs/agent-control.md`, 「A command stands in a scope of its
  own」), then, for a job's call, `export BMO_TESTBED_CALL=<id>` naming the call to the testbed, the rest of the
  call as it was, and with the call asked to run in the
  background where its command is one that runs alongside the send (below). The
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
  a background task past it (`docs/agent-control.md`, 「A command runs alongside the send」); a call
  naming a shorter wait of its own is cut at that. So closing the input is what ends a reader's wait,
  and where a reader still waits, the call clock stops it (`docs/agent-control.md`, 「A run's tool calls
  are held to a clock」).
- **When the hook cannot run,** the command goes to the tool as written.

## The same hook sends the commands that run alongside into the background

- **Why:** a command that runs for minutes carries nothing an agent can act on while it runs, and a send held
  open on one keeps the job, its agent and its checkout from work the queue could use. Such a command is put in
  the program's own background before it starts, and the send goes on with what does not hang on its result, or
  ends and rests on its notice (`docs/agent-control.md`, 「A command runs alongside the send」).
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
  - **A wait past the limits** (`policy/shell-waits.toml`). What the call waits is read off its text: its
    plain sleeps, added up over loops and nested scripts, may come to 10 s; a wait on a condition (a `while`
    or `until` loop, a `for` loop holding a `break`, `bmo wait`) may hold it 30 s, with 10 s at most between two
    looks. Waits repeated are counted together: what the session's Bash calls of the last 300 s waited, read
    off its record (each no more than its command may wait and no longer than it took to answer), and what
    this call may wait come to 60 s at most. A subagent's call, and one whose record cannot be read, is held to
    the limits of its own alone. A `timeout` bounds what it wraps, and a length or a count the text does not give counts as over the
    limit. A call in the background is refused only where it sleeps past 10 s and then reads a task's output.
    The refusal says what to do instead: end the send and let the run's notice wake the job, or put
    `bmo wait log` or `bmo wait process` in the background. A sleep inside a script file or another
    language's program is out of this reading's sight.
  - **A `timeout` that only asks.** A `timeout` before a program that names no kill after its signal (`-k`
    or `--kill-after`, attached or as the next word) and whose signal is not `KILL`: a program that ignores
    the ask runs on past it, and the call waits on it with no end. The refusal gives
    `timeout -k 10 <secs> <command>`.
- **What it lets through:** the same commands with a path, a file, a redirect, a quoted pattern,
  `pgrep -af`, a wait within the limits, a long wait under `run_in_background`, and a loop that waits on a
  condition only under `timeout -k 10 <secs> zsh -c '…'`.
- **Nothing opens it.** Each refusal names what the command would have done and how to write it.

## The same hook refuses a command that prints a saved value

- **Why:** the data root's `env/` folder and the `secrets/` beside it are where every token and key of this
  deployment stands — the console saves a secret as a file under `env/`, and the runner writes each token it
  hands a program under `secrets/`. A command that prints one of those files writes the value into the
  session's own record: the CLI keeps that record itself, so the reading agency makes before it appends a line
  of its own (docs/agent-control.md, 「A record holds no secret」) never sees it, and the value goes on being
  read by every later send, by a folding, and by whatever the job hands on.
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
  (`-l`, `-c`, `-q` and their long spellings), `bmo saved-keys <name>`, which prints the key names a
  `NAME=VALUE` or TOML file under `env/` holds, of any other file none, and never a value, a write into those
  folders (the in-place edit, the redirect, a copy out of them), and every program that is no reader of text.
- **How a value is reached instead:** a job that must use one hands the consumer the file it stands in, as the
  runner hands a job its own tokens (`docs/agent-control.md`, 「A token is handed as the file it stands in」),
  or reads the file inside a program of its own that prints only what it needs — a key, a port, a path. What a
  script the job wrote does with the file is outside this reading, as it is outside every other here (「What
  the guard is not」); what this rule stops is a command line putting the value where the session reads it.
- **Nothing opens it.** The refusal names the program and the word it was read in, and says how to read the
  file's keys.

## What it refuses of a paid key

A job spends a paid key through a permit alone (`docs/paid-calls.md`). The paid keys are the key files of the
gateway's members that cost something, the `api-key` accounts' secrets and every person's and unit's own key.

- **Refused:** a run that hands one of those files under `env/` to a program that could call with it (`curl` and
  its like, an interpreter, a shell, `claude`, `herdr`, a script run by its path); a run that names the gateway's
  own key or a call key together with a paid model; and Claude Code started with `ANTHROPIC_API_KEY` set, which
  shows the key's end on its screen and keeps it in its settings.
- **What is read:** the command, its inline code, the heredocs fed to a program and the scripts handed to one.
  A searcher, `ls` or `git` naming a key passes, as does a heredoc that only writes a file.
- **Nothing opens it,** the live-Claude opening included. The refusal shows the `bmo paid-calls --ask` to run.
- **What only the rule holds:** a key's name put together by code, a compiled program and a call inside a test
  runner are not read, since a job runs as a user that can read the key files. A custom provider's model and an
  own node's are not counted as paid.

## A search over the whole machine is refused

- **Whom it holds:** a job's program and a supervisor's.
- **The home:** every rule of this hook takes the home the environment's `HOME` names, and where it names none,
  the one the user database holds for the hook's user.
- **Why:** a walk of the home or of the whole machine reads so much from the disk that other sessions' reads,
  the memory recalled before an answer among them, stop finishing in time.
- **What it refuses:** `find`, `fd`, `rg`, a recursive `grep`, `du`, `tree`, and a recursive or tree view of
  `ls` and `eza`, pointed at the home, a folder above it, or a `*` standing directly in one of those. A search
  naming no path is judged by the folder the shell stands in. It follows `cd`, the variables the command
  assigns, substitutions, `bash -c` and `eval`.
- **What it lets through:** a named folder below the home or outside its line, a walk limited to a depth of
  three or less, a path whose value the text does not give, and an `rg` or `grep` that reads its input. A depth
  given to `du` only shortens what it prints, so it lets nothing through.
- **What it does not read:** a script file, and where a subshell's `cd` ends: the folder it went to is taken
  to hold for the rest of the line.
- **Nothing opens it.** The refusal says what to ask instead.

## A supervisor never writes into a deploy tree

- **Why:** a repository goes live through the testbed's deployment, asked with the hosted deploy tool once its
  change has landed on main; the testbed's own deploy verb already refuses a harness's shell. A supervisor that
  copies a build, flips a deploy link or edits a file in a deploy tree by hand puts code live that no check
  passed and no deployment recorded.
- **What it refuses:** on a supervisor's program — the shell hook that refuses Claude Code and judges no job — a
  shell command that writes into a repository's deploy tree, or changes one through git, read as the job guard
  reads a write into another worker's checkout, and a file tool's write of a file inside one. A deploy tree is
  the root the testbed declaration of a repository agency holds a checkout of on this machine names, in any
  spelling of the home.
- **What it lets through:** reading a deploy tree and every write outside the deploy trees, the data root among
  them.
- **What it answers with:** the refusal names the tree and its repository and says a change goes live with its
  repository's batch deployment, through the hosted deploy tool.
- **Nothing opens it.**

## A job looks at a screen once, and once more after a mend

- **The mark:** agency keeps one settings row for a job, `job_browser:<job>`: which part of the job's plan the
  send carries out, of how many, and how often the send has run each browser file and stood each screen up.
  Whoever hands a send writes it anew. A job with no mark is held to nothing here.
- **What a look is,** judged by the program each command runs, so reading, searching or committing a browser
  file is none: a test runner or `bun` run of a file under `tests/browser`, the console script
  `browser-console.ts`, the browser tool `playwright-cli` (its `open` counts, the actions after it do not), and a
  check or suite run that runs the browser files. The testbed's run verb, a shell's `-c` text, a heredoc fed to a shell and
  a script file handed to one are looked through.
- **A part others follow** takes no look: it ends with its fast tests and `bmo check quick`, and a `bmo check` it
  runs leaves the browser files out with `--leave-browser`.
- **Every other send** runs one browser file, or stands one screen up, twice at most. A run naming its files by
  folder, filter word, glob, variable or inside a loop is refused, as is a bare run over a folder that holds
  browser files, since it cannot be counted.
- **Old code is not stood up to compare with:** `git archive`, `git worktree add`, a `git checkout` or
  `git restore` of paths from a commit in a command that also runs a check, and a screen or browser file run
  from outside the job's checkouts.
- **A review job may stand up the code under review.** For a job whose item stands in a review lane
  (`docs/pull-request-reviews.md`, 「The review item」), a `git worktree add` naming that code passes, and so does a
  screen or browser file run from outside the job's checkouts where the `HEAD` there is that code. The code under
  review is a commit that `origin`'s main does not hold and, where the item names a `head`, that is no earlier
  commit of it. What cannot be read (the job, its item, the job service's answer, a commit, `origin`'s main)
  refuses. `git archive` and the restore of older paths stay refused.
- **Only a command let through is counted,** judged and counted under one lock of the row, so commands sent at
  the same moment cannot pass the limit together.
- **A look whose run never started is given back.** The hook hands a job's command the id of its call as
  `BMO_TESTBED_CALL`, the testbed records the runs started under it, and the mark keeps the looks by call. At the
  next look the hook asks the testbed's `call --json` (the testbed's `docs/boundary.md`) about them: a run not
  started whose process is gone, such as one stopped while it waited for its turn, gives its looks back. A run
  started or still waiting keeps them, and so does everything unknown: a command outside the testbed, no record,
  no answer.
- **A refusal** names `bmo job done --blocked` as the way on where the
  work cannot go on without the look. The words and numbers stand in `policy/job-checks.toml`.
- **A reading of text:** a program that stands a screen up by itself is out of its sight.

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
  that takes the lock itself — the close, the suite's script, a cargo wrapper.
- **What it tells beside a command it lets through:** where `classify` answers `stays`, that line, as the
  call's additional context. It says why a Cargo run of the testbed would wait on this machine and, where
  one is taken, the command to run instead, so a job whose command filters the testbed's output learns it
  too. The command runs as it was written.
- **Nothing opens it.**

## Second layer: the guard in agency's code

- **Why it exists:** the shell hook cannot see what a program run from a command goes on to start. So the
  code of agency's server that starts a Claude Code program, or puts words into one in a pane, refuses a
  job's process once more.
- **A run apart** is refused before anything stands where the process carries both marks and the command
  starts `claude` on a line that keeps a session: worker, chat, search, browse, plain or pane.
- **Words into a pane.** A send of agency's resident door is refused in a process carrying both marks, and so
  is a send onto another provider's program standing in a pane, Codex's. A send on a Claude Code program is
  also refused while Claude Code is switched off, unless the program stands on a registration's road or a
  configuration home of its own.
- **In a test** agency reaches only a stand-in: a `claude` or a `herdr` under the test's home or the
  temporary directory, started or reached through its socket.
- **It reads the marks off the ground the send stands on,** from the environment of the ground's machine. A
  service or a verb stands its ground on the process's own environment. A test stands its ground on an
  environment of its own that carries neither of a job's marks and names the test's home in the test mark, so
  a test the testbed runs from inside a job's shell is not a job.
- **No opening lets a job past this layer.**

## A job opens it by saying what for

- **The way in:** when the shell hook blocks one of the four things, the refusal names it. The job runs
  `bmo-agency live-claude --purpose '<what it measures and why>'` and goes on; nobody is asked
  and nothing waits.
- **What it lets through:** the shell commands of the four things above. Print mode stays refused, and its
  refusal names no way in.
- **Scope:** the opening stands for the one job whose run name it was made under, found by that
  name as for everything else here. The stages of a work order are separate jobs, so each stage
  opens it separately. A process outside a job has nothing to open, and the script refuses it.
- **Every command it lets through is recorded** against that opening, in agency's store: the command and
  when. `bmo-agency live-claude --list` prints what this job has opened and run.

## What the guard is not

- It is a wall against spending without knowing, not a sandbox.
- It cannot stop code written to get around it, and getting around it is spending without
  the record the opening keeps.
