# Putting words into a running agent

Agency's agents run in panes under herdr. This document says what that channel is, and what works and
what does not. Everything here was actually run on the operations machine.


## Execution transport contract

The owner's words for the scope are:

> So from now on, no more starting agents from the command line or using agents over HTTP: everything goes through herdr, on the harnesses!

> Yes, literally everything. The harness is an adapter, so that can't be helped, but the path by which the bot controls an agent is herdr.

### Ownership and scope

- **Every model invocation runs through herdr, for every provider.** That is every supervisor's sends,
  its compaction and its keepalive, and every run of a role — a job's send, a worker ask, a
  repository-managed co-work branch, a search and a browse — with their fallback attempts and
  their compaction.
- **There is one launch path, and nothing branches on the line.** No line, provider or caller
  keeps a process of its own beside it, and none calls a model over HTTP from the bot.
  - The harness adapters stay what they are: a harness is how a program is spoken to, and a
    bridge or a tap that a harness needs runs where the harness asks for it.
- **Ownership and placement are separate questions.**
  - A supervisor's send stays the bot's own run: the bot waits for it, reads its answer, and a bot
    that stops has it stopped.
  - Where its process runs is the supervisor's pane, as a role's run stands in a pane of its own.
- **Not model invocations.** Utility commands, model discovery and service supervision need no
  agent pane of their own.
- **The `supervisors` and `roles` tables are authoritative** for names (`docs/agents.md`, 「Two
  axes」): a supervisor stands in a standing workspace under its name, and a run of a role in a
  workspace opened for the run. A name a run is launched under that has no row still gets a workspace
  of its own under that name. No roster is kept in the code: a row is written by whoever registers it —
  a supervisor from the seed its deployment hands in, a role the owner adds — and what each is called on
  a screen is the console's own wording.

### A pane carries the real execution

A resident agent's pane runs its provider's interactive program, and its sends are read from the
records that program writes — transcript, hooks, status line, rollout — never from the screen
(「What a resident send reads」). A host agent's pane runs a supervisor which starts the actual
harness as its owned child, shows the execution on its terminal, and captures exact stdout/stderr
separately for the harness reader; its headless commands keep their argv, tools, permissions,
effort, prompt construction and session policy. A pane that only tails an unrelated systemd
process is not execution through herdr. Codex retains its thread ids; a dsh session stands inside
the pane program that keeps it. Do not parse terminal rendering as the answer or infer success from
the disappearance of a pane.

Use a private per-attempt directory (0700, files 0600) for the command envelope, input, raw
outputs and atomically published outcome. Only its opaque path travels to the agent's pane. Do not
put prompts, credentials or complete environments in labels or metadata.
Drain stdout and stderr concurrently; preserve byte boundaries through incremental decoding.
Display provider/model, lifecycle and readable progress without corrupting raw result data.
Existing harness readers remain responsible for reply, usage and session interpretation.

### One standing pane per supervisor

The owner's words:

> For example, if it is a Claude Code session, just show the screen with Claude Code running. Always make it possible to give it instructions directly there too; I asked for this so I can also see what it is doing and what it is thinking.

> Stand every agent provider up interactively. A request with no tools to a registered model can't be, so leave it as the exception. It is abstracted anyway, so it is the same interface.

- **Every supervisor has one pane that stays.** It is the head pane of the supervisor's standing
  workspace (「What goes where」). A room that keeps a program of its own adds a workspace and a head pane of
  its own while that program stands, keyed by that room's place (`docs/supervisors.md`, 「A room with a
  program of its own」). It does not come and go with the work, and the workspace holds
  nothing else of the supervisor's: no shell tab, no drawn status beside it, no pane opened for one send.
- **Every run of a role has a pane of its own,** opened for the run in a workspace of its own and closed
  with it (`docs/agents.md`, 「A run in a pane of its own」). Nothing of a role stands between its runs —
  no head, no program, no place — so the heads, the places and the pass that stands them below are a
  supervisor's alone.
- **What stands in a supervisor's pane is one of two things.**
  - **A resident supervisor's pane is its program.** The provider's own interactive program — Claude
    Code's screen, Codex's screen — stands in the pane between sends and during them. A person
    attached to herdr reads the tool calls and the thinking as the program draws them, and can type
    into it at any time. Every send of that supervisor, keepalive and fold included, goes into that one
    program.
  - **A host agent's pane shows its host's view** of the agent: each structured execution the agent
    host runs for it, as it begins, streams and ends (「The host」 below). No process of the agent's
    own stands in the pane.
- **The launcher says what the program is, the agent host decides, and the head becomes what it is
  told.** Only the line knows the agent's command — its model, its prompt file, its session — so the
  launcher writes the program into the agent's place before a send: the command to start it on, the
  command to start it again on, which resumes the session the first one opened, the record whose
  existence says that session is open, its identity, and the files it needs — every word of either
  command that is the absolute path of a file standing as the program is written.
  - **The head is `pane-head`,** a Rust program of a few megabytes. Each time the pane's loop starts it,
    it asks the agent host of its data root what this pane is to become, handing the agent's name, its
    pane and its own process.
  - **The agent host answers from the place.** Where a program is written and no live head holds it,
    it records the start — the identity, the head's own process, which the program will be, and how
    many times that identity has been started — records the pane as holding the program, and answers
    the command, the environment, the directory and the wait the restart bound asks. That record is
    what the launcher reads to know the program is up.
  - **The head waits the wait, lays the pane's terminal variables over the environment, and replaces
    itself with the program** (`exec`). Nothing of ours stays in the pane beside the program: the
    program is the pane's process, and the loop is its parent.
  - **Where no program is written, or a live head already holds it,** the agent host answers the view:
    the head follows the agent's view file, which the host writes (「The host」), showing it through a
    follower it starts and ends with itself.
  - **A follower lets go once it is no longer the host's.** Every two seconds the head looks that its view
    file and the host's record of its pane still stand; where either is gone — the host's files taken from
    under it, a record dropped — it ends its follower and itself, and the loop starts the head again, which
    asks the host afresh. So no pane follows a view nobody writes, and a program written meanwhile is never
    left waiting on a follower the host cannot see to end.
  - **A program whose files are gone is not started.** The agent host starts a program only while every
    file it needs is there. With one gone — a configuration taken from under it, a file a node's link has
    not brought yet — every head is answered the view, the place does not read as unheld, so no view
    gives way to it, and nothing of the program starts: no loop, and no cost to the machine. Once the
    program has stood written for thirty seconds with a file still gone, the place records a failed start
    naming the file, which the send waiting on it reads, once per program and reason. The program starts
    by itself once the file is back — a send writing its configuration again, the link bringing it — as
    the view then gives way.
  - **A program could not be started** — the executable is not on the path — and the head tells the
    agent host why before it ends, which records it in the place as a failed start the send waiting on
    it reads; the try counts as a start, so the restart bound holds a program that cannot come up.
  - **An agent host that does not answer** leaves the head saying so on the pane and ending; the loop
    asks again a second later.
  - **One program per place.** A second head in the same workspace that finds the program already held
    by a live head is answered the view instead of a second copy.
  - **A head opened for a host lets go.** A head started with the host-head variable — a pane a bun
    launcher opened for a host beside the program — never races the program's own loop: it is answered
    the program only once nothing has held it for ten seconds, the view while no program is written,
    and, where a live head holds the program, told to let go, so the leftover pane ends.
  - **A view gives way to the program.** When a program is written into a place no live head holds, the
    agent host ends the follower in the agent's head pane, and the loop starts the head again, which is
    answered the program. It waits three seconds of the program standing unheld first — longer than a
    program's own loop takes to start it again — and ten for a head opened for a host.
  - **Where the answers are recorded.** Each head pane's record stands under the host's `heads/`, one
    directory per agent, one file per pane: the process, the birth, and whether it holds the program or
    the view.
  - **The prompt goes to the pane holding the program.** The agent host records the pane beside the
    program it started, and a send puts its words there rather than into whichever head the workspace
    lists first.
  - **A head record of a process that is gone stands for nothing.** Each record carries the process and
    its birth, which after `exec` are the program's, so a record whose program has ended is read as
    absent and dropped at the next answer; nothing has to remove it.
  - **The head installs no signal handler.** Before its `exec` a signal that ends it — while it asks
    or while it waits out the restart bound — is an end like any other: the loop asks again a second
    later, and the start the host recorded names the head's own process, now gone, so it reads as
    absent. After its `exec` the program is the pane's process, so a person's Ctrl-C and the
    launcher's SIGTERM reach the program itself, with nothing between. The loop ignores no signal, so
    the program inherits none ignored.
  - **A session is resumed only once it exists.** A program that opens a session under a name it chose
    writes nothing of it until its first prompt: Claude Code started on `--session-id` and given nothing
    leaves no transcript, `--resume` of that name then exits with `No conversation found with session
    ID`, and the same `--session-id` starts again cleanly (measured). So the agent host answers the
    resuming command only once the record the launcher named exists, and the opening command until
    then; a program written with no record named is started again on its resuming command.
  - **Written by the send that needs it.** Nothing writes a program into a place ahead of a send: the send's launcher writes it as the send goes out — a round, a keepalive and a fold among them — and the
    head starts what the place holds, so the program stands on from then and rests at its prompt between
    the sends. Which program a launcher writes, and with what, is each launcher's own; no role's stands
    before the run that opens its pane (「Nothing of a role stands between runs」). The heads are agency's
    server's and the launchers the chat receiver's, and a head stood while its place holds no program is
    answered the view, which gives way once one is written (below).
  - **Handed back.** Where the supervisor's provider declares no program or its line keeps no session, the
    launcher takes the program out of the place and ends it, and the head, starting again, is answered
    the view. The chat does this on every round it runs on the host, so a program written while its
    provider still declared one never keeps the pane.
- **The pane runs a loop, and the program stands inside it.** The pane's command is a shell loop
  that starts `pane-head` with the supervisor's name, under the mark `bmo-head-<agent>` by which a head pane
  is told apart from everything else. Where what the head became ends — the program crashed, a person
  typed its exit, the bot ended it to start a different command, the agent host ended a view — the
  loop starts the head again in the same pane, waiting a second between tries so a head that cannot
  come up does not spin.
  - **One exit is not started again:** the code `HEAD_STOPPED`, which only the head gives, when the
    agent host tells it to let go of the pane. Any other end, a program ended by a signal included, is
    started again; a pane closed from herdr takes its loop down with it by the hangup.
  - **The loop keeps no count of its own.** A program the bot ends to stand another and a view giving
    way end the head as a crash does, so the loop stops on nothing but that exit; how soon a program
    starts again is the agent host's bound below. A loop that stopped would take with it the workspace
    whose one pane it is, under a session still taking sends.
  - **Starting again is bounded.** The agent host keeps the times of the recent starts of the program
    the place holds in the place. The first three within a minute start at once; each start after that
    waits twice as long as the one before, from two seconds up to thirty. The start is recorded before
    the wait, with the time it waits until, so the place reads as held meanwhile.
  - **Only the same program starting again counts.** A start on another program than the one that ran
    last — a command a send wrote in its place — begins the place's start history
    afresh, so a place whose program is replaced from one send to the next is neither held back nor taken
    for a loop.
  - **A program in a loop rests.** Six starts of its program within five minutes is a program in a
    loop, and the agent host starts it no more: the head that asks for the seventh start is answered the
    view, and the place records that its program rests, with the moment and the program's identity.
    While it rests every head is answered the view, the place does not read as unheld, so no view gives
    way to it, and nothing starts the program however long no send comes. A program that can never come
    up — a file its command names gone, a login refused — so costs six starts and then nothing. Every
    start costs more than the pane: Claude Code inside WSL asks Windows for its managed settings through
    interop as it starts, and a few dozen places starting every few seconds starve the whole Windows
    machine, its screen and every command run there.
  - **A rest ends when the place changes:** a program of another identity written into it, or the
    rebuild below, which clears the rest with the start history.
  - **A place that keeps dying is stood up anew.** A program in a loop or at rest is not given the next send's prompt: the place is rebuilt first (「Stopping, falling back and standing up again」).
- **Every supervisor's pane is stood up, not waited for.** The chat receiver stands them all up as it
  attaches to herdr, on every reattachment and every ten minutes (`chat-providers.md`, 「Where the
  receiver runs」), so a supervisor that has not run since the machine came up has its pane and its
  program all the same.
- **A head of another kind is replaced once nothing runs on it.** A head loop that starts anything
  but `pane-head` — a head a herdr kept standing from an earlier deployment — is closed by the
  heads' pass once no open execution names its pane, and `pane-head` is stood in its place. A pane at work keeps its head
  until a later pass finds it idle: closing it would end the program standing in it.
  - **A name with no row is covered too.** Message sending, a voice briefing and a watch launch under
    a name the store keeps no supervisor or role for, and their workspaces carry that name as
    their agent's token. The pass reads every such name off herdr's workspaces of this data root and
    replaces their heads of another kind the same way, so no head of another kind outlives the pass.
  - **A workspace whose token herdr lost still counts.** A restarted herdr revives workspaces with
    their labels and panes but no tokens, so a workspace with no agent token counts under the name
    its head carries in its mark. The workspace is then found by the label this data root gives that
    name, so another root's revived workspace is left alone. A workspace of a person's own, with no
    head in it, counts under no name.
- **The leftovers go with it.** A pane of the agent's workspace with no run in it and no command of
  its own — a shell a rebuilt herdr left, a pane whose loop let go — is closed as the panes are
  stood up. A job's dev server runs its own command and is kept.
- **A workspace gone as it is stood is made again.** Standing a home reads herdr's picture once to find
  its workspace and again to find the head in it; a workspace gone between the two readings is looked for
  again, and made where none stands, once, before a send goes in. A thrown-away session's workspace is
  closed with the session, in the herdr of the node its place stands on, and no send's end closes it.
- **The whole of herdr is swept of what nothing stands for.** As agency's server starts, once the sends the
  last process left in flight are picked up, when a job ends, and on agency's own clock every ten minutes,
  agency reads every workspace and every pane in it, on this machine and on each ready work node whose
  link the node service reports up, with the folder herdr reads each pane's process standing in. Ahead of
  that, each thrown-away session's place whose end did not reach its node is ended again, once the node is
  heard from or keeps no workplace.
  - **What stands.** Every supervisor, every co-work place, every gate place, every thrown-away session's
    place, every agent a consumer claims a pane for (`docs/api.md`, 「hooks」, the pane claims) and every
    checkout a job has asked a dev server of stands.
    A workspace is counted under the agent its token names, or, where herdr lost the token, under the name
    its head carries in its mark. A standing agent's own workspace and a node's are left to the standing
    passes, whatever else is true of them: only a pane carrying nothing beside a head is closed there.
  - **A pane whose run is over is closed.** A pane carrying a run, a head (`bmo-head-*`, the head
    script), a node's pane (`bmo-node-*`) or a dev server is kept, but for a run that is over: its
    execution this store holds has ended, or is open while its collector has published how it ended or
    is gone, the process that carried it ended with a server's restart or a verb's process stopped, and
    no pickup carried it on. Such a pane is closed, its workspace with it where
    nothing else is in it, whatever the workspace is marked with, and an execution its collector left open
    is closed with it, as interrupted, with what its run started (`docs/run-groups.md`). A run this store
    holds no execution of — another data root's, or a consumer's — is never over here. An open execution
    of a run in a pane of its own whose collector is gone and whose pane this machine's herdr no longer
    holds is closed the same way, since a run opens its pane on this machine's herdr alone.
  - **A workspace in a removed folder goes whole.** One with no run at work in it, every pane of which stands
    in a folder that has since been removed — a head an earlier release stood, a run whose folder went — is
    closed whole, marked or not.
  - **A checkout's workspace stands for its dev server.** A workspace counted under a checkout's name, a
    support checkout no longer recorded among them, is closed whole once neither a dev
    server nor a run at work is in it (`docs/worker-bench.md`, 「It stands in that checkout's fixed
    workspace」); while one is, its other panes carrying nothing are closed.
  - **A gone agent's workspace.** In a workspace this system marked, one carrying an agent's or a node's
    token, a pane carrying nothing is closed, and a workspace of a name that no longer stands, left with
    nothing kept in it, is closed whole.
  - **Another root's workspace is judged by this store's runs alone.** A workspace whose data token names
    another root, and for a copy every workspace carrying none, has only its panes of runs over closed.
  - **What the sweep will not close is told, not closed.** A workspace of an agent that no longer
    stands but still carries something, and a workspace no token marks whose panes carry nothing, are
    published as one `herdr-leftovers` event — how many panes, in which workspaces, and whether each is
    marked (`docs/api.md`, 「Events」). An unmarked workspace may be a person's own terminal, so closing it
    is the call of whoever the consumer tells, after asking. The same picture is published once.

### Where a pane stands

- **Every pane agency stands starts in the data root,** never in the code tree: an agent's head, a
  worker's dev server and a node's pane (`docs/work-nodes.md`, 「In herdr」). On a work node a head
  starts in the node's own data root. The program a head becomes starts in the folder its
  place names, and what a pane's loop starts inherits the loop's folder.
- **The reason is the deployment's prune.** A process enters a folder by its real path, so a loop started in
  the deploy tree's link stands in the release that was live at its start for as long as it runs, and the
  prune keeps every release a process stands in (the testbed's `docs/deploy.md`, 「Retention」). The data
  root moves with no deployment.
- **A pane standing elsewhere than its launch names is replaced:** a head as a head of the other kind is,
  once no open execution names its pane. Herdr reads the folder off the pane's process; a pane it reads
  none of stands where it stands.

### Which agents are resident

- **Every agent runs as an interactive program in a pane; none runs in print mode**
  (`docs/agents.md`, 「No print mode」).
- **A supervisor is resident when its current provider declares an interactive surface and its line
  keeps a session.** That is every supervisor (`docs/supervisors.md`, 「One runner」) and
  nothing else. Its sends follow one another on its main program: the rounds of a supervisor of the `agent`
  scope come off one common queue, and the sends of one of the `room` scope in its rooms take the
  main program's lock in turn. A room that keeps a program of its own stands that program in a place of its
  own beside the main one, and its sends follow one another there alone (`docs/supervisors.md`, 「A room with a
  program of its own」).
  - A supervisor of the `room` scope keeps a session in each room it answers, and its main program goes on in the session of
    the room its send is for: a send for another room changes the command, which starts the program
    again on that room's session in the same pane (「The interactive surface a provider declares」).
- **Every run of a role stands apart:** a job's send, a worker ask, a co-work branch, a search, a browse,
  a translation and the news page's writer each stand the interactive program in a
  pane of their own, opened for the run and closed with it, so two runs of one role at once are two
  panes; the session each opens on, a new one or the one its role keeps at that path, is its role's
  setting (`docs/agents.md`, 「A run in a pane of its own」; `docs/sessions.md`, 「A role's session」).
- **The registry's provider stands Claude Code on the gateway.** What stands in the pane of a run or a
  supervisor on a registered model is Claude Code's interactive program pointed at agency's gateway
  under the registration's name: a supervisor's send goes on in its scope's session, and a role's run on
  the session its role's setting gives it at its path (`docs/own-llm.md`, 「Claude Code in the pane」).
  The registry's provider declares this, and nothing outside it names a registration.
- **A provider may declare no surface,** and a supervisor is then a host agent for as long as it runs on
  that provider: its calls run as structured executions of the agent host and its pane shows their
  view.
- **Resident or not is read off the declaration, never off a name.** The launcher asks the supervisor's
  current provider for its surface and the line for whether it keeps a session. The receiver, the
  conversation and the runners never read which provider they are talking to.

### A checkout's lock

- **A checkout's job lock guards the directory** — its files and its git index — and is taken by
  whatever does work there: a job's run, and a worker ask in a repository's checkout. It is held until
  the run is recorded, so one checkout carries one run at a time (`docs/role-slots.md`, 「The line」, a
  place key).
- **No lock guards a role's program.** Each run stands its program in a pane of its own, so no send of
  the bot's waits on another run's pane; two runs that are let into one folder a caller named — a
  scratch folder, which no checkout lock covers — are two programs working there side by side.
- **A supervisor's program is guarded by its own send order** (「Which agents are resident」): one send at
  a time per program of the supervisor's, its keepalive and its fold skipping a round while a send is at work in it.
- **A run reads working while its program carries its send,** and a repository's checkout reads free only
  once no run holds its lock. The queue reads that state, so a second launch is never written into a
  checkout a run already holds.

### A place's key

- **A supervisor and a repository's checkout are two name spaces** (`docs/agents.md`, 「Two axes」), so
  what a place keeps under a name is kept under its key, which tells the two apart. A supervisor's key is its
  name, and the key of a program a room keeps of its own is `own-<room>_<supervisor>`, which no supervisor's name
  can be, since none holds an underscore, and no checkout's key, which begins with its own mark. A checkout's is its name behind the checkout mark, `checkout_`, which no supervisor's name can hold and
  which keeps the key a plain name a folder takes as it is.
- **The key stands wherever a place is keyed:** its workspace's agent token and its head's mark and
  argument, its place's folder under the data root, its agent lock, the folder the files said with words are
  written under, and the head's death told back (`docs/api.md`, 「assignments and jobs」). A head
  that dies under a checkout's key ends that checkout's jobs; a supervisor's head ends none.
- **A lookup takes the kind the work names.** A room's send, a session of the agent or room scope and a
  conversation stand on a supervisor's row; a session of the worker scope, a job and a dev server on a
  checkout's. Neither ever answers for the other, whatever name they share.
- **A checkout's workspace still carrying its bare name is taken over** where no supervisor holds that
  name: its home finds it by that token, gives it the checkout's key, and the head that stood for the bare
  name is replaced once nothing runs on it, as a head of another kind is. A workspace a supervisor's name
  marks is never a checkout's.
- **The workbench is a checkout's alone** (`docs/worker-bench.md`) and stands under its name: no supervisor
  keeps one.

### What an agent provider is made of

- **An `AgentProvider` is one road the owner chooses** — Claude Code, Codex, OpenRouter, the registry's — and it
  answers every question that differs between roads for itself. Nothing outside it keeps a list of
  those answers, and nothing branches on its name to find one.
- **The program it is carried on is its `AgentAdapter`:** how a run is put to that program and how
  its answer is read back. One adapter may carry several providers.
- **The adapter names the tools of its program whose calls wait long** — a shell command, a
  sub-agent, a fetch from the web — or none, which is the default. The list is the program's own:
  nothing outside the adapter holds a tool name. A road that serves the run's model on the node
  pool sends the list with every request, so an engine can hand its cards on while the run waits
  on such a tool (`docs/own-llm.md`, 「How requests go」).
  - Claude Code names `Bash`, `Agent`, `Task`, `WebFetch` and `WebSearch`, in its provider's
    policy file, which both sides read. Codex and dsh name none.
  - A tool the list does not name — a file read, a search, an MCP server's tool — is a short one.
- **It declares its logins, or that it holds none.** A provider whose runs agency puts on a login of
  its choosing says which logins it holds in walk order, which one it walks to now, and which one a
  reading with no login in hand is filed under. A run's login is an `AgentAccount`: the login's id,
  the name the owner gave it, and where its credential is reached. A provider that holds none has one road
  and nothing to name.
- **It picks its own two headline windows** — the session window and the weekly one — out of the
  windows filed under it, in its own vocabulary; a provider that publishes no window answers none.
- These are the pieces the usage path stands on (`docs/cache-fallback.md`): a reading is filed under
  an `AgentSlot`, the provider plus the login where it holds logins, and which slot is serving now
  has one answer, `activeAgent`.
- The chat providers — Telegram, the web console and the rest — are another thing:
  a chat provider supplies rooms, an agent provider supplies answers.

### The interactive surface a provider declares

A provider that can stand as a resident program declares its surface beside its harness; one that
cannot declares that it has none, and a supervisor on it is a host agent. A role's run stands the same
surface in the pane its run opens. The surface answers, in the provider's own terms:

- **How the resident program is started:** the line's command with the print-mode flags taken out, on the
  session the supervisor or the run resumes, with what lets agency read the program while it stays up — for
  Claude Code, a settings file naming agency's status-line command and its `Stop`, `StopFailure`,
  `UserPromptSubmit`, `SessionStart` and `SessionEnd` hooks (a compaction's start is answered with the words to read again
  what was cited), and a `PreToolUse` hook on the shell that closes every
  command's standard input (`docs/live-claude-guard.md`, 「Agency's shell hook closes every command's
  standard input」) and, on a supervisor's program, refuses a command starting Claude Code
  (`docs/agents.md`, 「No print mode」) and, with the file tools' writes given to it too, a write into a deploy tree
  (`docs/live-claude-guard.md`, 「A supervisor never writes into a deploy tree」); on a line that carries its background apart, its stop and submit hooks
  also write the place's background record (「Background work on a line that carries it apart」).
  The settings also name a `PreToolUse` hook on every MCP tool, the tool brief: the first time a session calls a
  tool, it hands the program the brain's lessons whose situation the tool and its arguments meet, that tool's
  manual, as the tool host's toolbook describes it to the session, and its server's skill, beside the call and in
  pieces, so how a tool is used and what went wrong with it before reach the run without riding in every send's
  prompt (「The tool brief」).
- **How one send goes in:** `agent.prompt` for a program herdr recognises as an agent, the pane
  program's own inbox for one it does not.
- **Whether words go into a send that is working.** A surface that takes them says so; one that
  does not keeps them until the send has ended.
- **How a send's end, its answer, its tokens, its money and the account's windows are read** while
  the program keeps running.
- **How a working send is interrupted.**
- **How the session is folded, and how it is cleared.**
- **Which session a standing program is on,** read off its command where the command names one, so
  a ping that warms a session goes into the program only where the program stands on it.
- **Whether it carries its own sends.** Codex's surface and the inbox surface's run one of their sends from start to end themselves — the program stood up, the send put in through the door, the
  record read until it ends — so whatever hands them a send, the fallback walk above all, asks the
  surface for the send rather than naming the program. Claude Code's lines run their own sends and
  its surface carries none.
  - Which door a provider's sends go through, and whether it takes words while a send works, is its
    own file of agency's policy (`policy/providers/`), which agency's server's resident door
    reads: the server puts a send through the door the provider
    names there and never through one chosen by the provider's name.
- **How its program is stood up.** A surface says how the command its program stands on is made, with
  whatever the first send at it needs laid down beside it in the place. The inbox surface's terminal
  client takes a typed line into the same dsh session it keeps, so nothing has to be laid down for the
  first send to reach it; Codex's surface is composed only with a send. What a supervisor's send composes
  is read from this declaration; no role's program stands before its run
  (「Nothing of a role stands between runs」).
- **The command is the program's identity.** Before every send the launcher compares the command the
  surface would build now with the one the standing program was started on.
  - Any difference — provider, model, effort, login, the system-prompt file, the working directory
    — means the program is ended between sends and started again in the same pane on the new
    command. The pane stays.
  - **Between sends is read off the program's own record** where it keeps one, as the terminal client's
    `loop.jsonl` does: while its last send — the bot's or one a person typed — has a start and no end,
    the program is not ended. The send that found the command changed goes into it as it stands, waiting
    in its inbox behind the working one, and the next send's stand, the working send over, replaces it
    (`docs/sessions.md`, 「A restart hands the session over」).
  - The settings file the command hands the program counts by the status command it names now and
    every guard the place's own verb stands before a tool call, not by its path alone: a program
    keeps the status line and hooks it started with, so one whose settings came to call another
    command, or to guard its shell where it did not, is started again on it.
  - The hooks that only write the place's records are not part of the identity. A hook added beside
    them reaches each program the next time it is started for any other reason, and nothing is
    restarted for it.
  - **The MCP servers the command's configuration names are compared apart from the identity, and reach a
    standing program only once its session is cold.** They are the configuration's text and, for each
    server run as a program, where every file its command and arguments name by absolute path now resolves
    to and when it was written, so a deploy that moves a server's release counts. The place's
    `servers.json` says which of them the running program started on. Before a send, a program on this
    machine of the wanted identity that the file does not name with today's servers is ended, and the
    pane starts it again on the same session, where no background task runs and the model last answered
    its record longer ago than the cache lifetime, an hour where none is declared. A warm session is not
    restarted, so a supervisor whose cache pings keep warm gets a new server when its session goes cold or
    is replaced.
  - This is also how the chat's check before every call (`unified-bmo.md`) lands on a resident
    program: a prefix that changed replaces the session and the program with it.
  - **A setting is never changed by typing a command into the program.** Claude Code's `/model`,
    typed through `agent.prompt`, stops on a confirmation of its own and then saves the model as the
    user's default for every new session, whatever setting sources the program was started with
    (measured). That is a write outside the agent.

| Provider | Resident program | A send goes in by | Words mid-send | Send end, answer, tokens | Money and windows | Interrupt | Fold and clear |
|---|---|---|---|---|---|---|---|
| claude-code | Claude Code's interactive screen | `agent.prompt` | Taken, measured | Transcript, and the `Stop` or `StopFailure` hook | Status line | Escape, measured | `/compact` and `/clear`, measured |
| codex | Claude Code's interactive screen on the gateway under the member's name, its records under `claude-roads/codex/<member>` | `agent.prompt` | Taken | Transcript | None | Escape | `/compact` and `/clear`; a conversation is handed over by a send asking for its note |
| openrouter | Claude Code's interactive screen on the gateway under the member's name, its records under `claude-roads/openrouter/<member>` | `agent.prompt` | Taken | Transcript | None | Escape | `/compact` and `/clear`; a conversation is handed over by a send asking for its note |
| deepseek | Claude Code's interactive screen on the gateway under the member's name, its records under `claude-roads/deepseek/<member>` | `agent.prompt` | Taken | Transcript | None | Escape | `/compact` and `/clear`; a conversation is handed over by a send asking for its note |
| registered | Claude Code's interactive screen on the gateway under the registration's name, its records under a home of the registration's own | `agent.prompt`; a supervisor's send on its scope's session, a role's run on the session its role's setting gives it | Taken | Transcript | None | Escape | `/compact` and `/clear`; a conversation is handed over by a send asking for its note rather than folded, the program folds itself before the registration's window, and a send at the limit fails |

### What a resident send reads

- **Claude Code.**
  - **The send's end and answer** come from the transcript in the order 「The order for putting in
    one send and waiting for it to end」 gives. The `Stop` hook fires once per send with the session
    id and the last assistant message (measured), and it is the end signal the reader waits on
    beside the transcript's own end line.
  - **An interrupted send** writes the interrupted marker, and neither the `Stop` hook nor the end
    line (measured). The reader ends the send on that marker.
  - **A send a failed request ended** fires `StopFailure` in place of `Stop`. Claude Code hands it the
    error's kind (`rate_limit`, `overloaded`, `server_error`, `authentication_failed`,
    `max_output_tokens` and the rest of its own list), the details and the error text it wrote in the
    answer's place, and ignores what the hook answers.
    - The place writes it as a failed end. It closes the run as a stop does, counts as a send's end
      wherever the ends are counted, and is never held.
    - The reader ends the send as errored on it, or on the error in the answer's place, whichever
      it reads first, with the error's kind beside the text. The record's own error line carries the
      same kind, so a program started before the hook was added still ends its send the same way.
    - The hook ends the send the moment it is read, whatever herdr reads the pane as: herdr can go on
      reading `working` for a look or two after the program gave the send up, and words pushed into
      the program then would open a send of the program's own that hides the failure. Nothing more is
      pushed into a send its program reported failed.
  - **Tokens** are summed once per `message.id` over the send's lines (「The session record and
    usage」).
  - **Money.** The status line's `cost.total_cost_usd` is the session's running total, and `/clear`
    starts it again from zero (measured). The program hands it over after each model response —
    once per tool step inside a send — and about a second after the send ends, and after an
    interrupted send too; it does not call it at the moment a prompt is submitted, only with that send's first response (measured, a four-tool send: nine calls, the first 2.3 s after the
    submit). The last reading of a session equals the `totalCostUSD` its `cost-state` line settles,
    the title-making Haiku call included (measured).
    - A send's money is the reading after its end minus the reading before its start: the whole send, with no split by model.
    - The reader waits after the send's end for the status-line call that follows it, until it
      comes, the program is no longer alive, a stop stands over the run, or the bound the resident send's policy names has passed since the wait began (`policy/resident-run.toml`,
      `status_after_ms`, ten seconds). Following it means stamped later than the end: a
      reading stamped in the same millisecond as the `Stop` hook may be the program's call at
      startup or one inside the send, and such a reading, with no windows in it or an earlier
      total, is never the one after the send. Where the program is gone before that call comes, where
      the bound passes without it, or where it and the `Stop` hook name different sessions, the
      transcript's tokens stand and the send's money is left empty rather than guessed.
    - The bound cuts no send: the record has already closed the send and its answer is read from the
      transcript, so only the reading of its price is given up. A call can be made and never reach the
      place: a program on a node answers its status line through the home bridge, over the node's link
      (`docs/person-nodes.md`, 「Which node is a person's」), and a call made while that link is down or
      being made again is lost, since the bridge sends nothing again and the program makes its next call
      only with its next send.
    - A stop standing over the run — the interrupt of a run that is no job's at work (`docs/api.md`,
      「sessions」; 「An interrupt ends no job's session」) or `bmo-agency run stop` — ends this wait: the send ends `stopped` and its run is closed as cancelled, so the session takes its
      next send. It is not read as the end of a round still waiting on background work the round left: there a
      job's stop cuts the send at once instead, and the job's handoff is written from its own record. A job's
      stop that lands once the send's answer is finished hands that answer back, without its price
      (「The handoff a job's session leaves」 in `docs/sessions.md`).
    - The split by model is the `cost-state` line, which the program writes when its session
      changes or the program ends — at `/clear`, at `/exit`, on SIGTERM and as a pane closed — and
      never at `/cost`, at `/compact` or on an Escape that interrupts a send (measured). It settles
      everything the session ran.
    - A job's send in a pane of its own that is answered with a shell still running is priced by the status
      line as above, while its program stands: the program is then killed for the shell (`docs/run-groups.md`,
      「A job's background work kept past its end」) and writes no `cost-state` line. An interrupted send,
      which runs no `Stop` hook, ended with its record's last line, and the whole price is the answering
      model's.
  - **Account windows.** The status line carries `rate_limits.five_hour` and `rate_limits.seven_day`,
    each a used percentage and a reset time. They are absent from the call at startup and present
    once a request has been made (measured), so a program that has made no request yet reports no
    windows, and the readers keep the last windows they had. They feed the rest and usage readers.
    - The place is the agent's, not the login's: every program that ever stands in it writes its
      readings into the same file. So the recorder stamps each reading with the login of the program
      that made it — the configuration home its own environment names, or a short fingerprint of the
      token it was handed, never the token — and the reader takes the reading after a send only from
      that send's own session.
    - The windows go to the registered account the stamp names, whichever login the send was meant
      to go out on; a reading whose stamp names no registered account, or that carries none, gives
      the send no windows at all. The login the send's spend is written under is the stamped one too,
      and where there is none, the one the pane's own environment names.
  - **The model a send ran on** is `message.model` on the send's response lines. The downgrade check
    reads it there.
  - **Background work** is read as 「The session record and usage」 reads it: what a send put in the
    background is followed to its finished notice. A `<task-notification>` that arrives after the send ended starts a send of its own, and the submit hook is handed the notice as that send's prompt
    (measured). On a line that does not carry its background apart, that send belongs to the round or job send that launched the work, which waits for it before it ends. A line that carries it apart, the chat
    line, ends its send at its stop with the work still running and carries the notice to the room the work
    was launched in (「Background work on a line that carries it apart」).
    - **A line can hold a send's end while its own background work runs.** The `Stop` hook is handed
      `background_tasks`, every task of the session with its id, type, status and description, a
      shell command left going reading `running` (measured on the worker's own records). A line whose
      place settings ask for the hold has its stop hook answer the first stop of a bot's run with a block
      while any task reads `running`: one line naming each task and which hold of how many it is
      (`policy/background-work.toml`), and the worker's rules say what to do with it. The next stop ends
      the send, and the round waits for the work left running and takes its notice as a send of its own (「Words that arrive while a send is working」), so
      a job never has to stay awake in the foreground to wait. A held stop is written into the place as a
      hold rather than a stop, so it neither closes the run nor counts as a send's end.
    - **A line can also hold a send's end while its final answer uses a banned word.** Where the
      place settings ask for it, a stop of a bot's run whose answer so far — the program's own
      `last_assistant_message` where the hook is handed one, the send's text read off the session
      record otherwise — uses a term `WORDING.md` bans outside its quoted spans is answered with a
      block naming each term beside what to write, and the program writes the answer again in the
      same send. For a job that answer is its report.
    - **A line can hold a send's end while its final answer is a tool call written as text.** Where the
      place settings ask for it, a stop of a bot's run whose answer so far is a tool call written as text
      is answered with a block saying the call was never made and asking for a native tool call, then the
      report as ordinary text. The judgement is broad rather than one shape at a time, since each model
      and template breaks a call its own way:
      - The answer counts as a call written as text where, anywhere in it, it carries an opening or closing
        tag of tool-call markup (`tool_call`, `tool_calls`, `function_calls`, `invoke`, `function` or
        `parameter`, the tag's name ending at `>`, `/`, `=`, a space or the line's end, so a longer word such
        as `<functional>` is not one), or a model's control token written out, `<|…|>` with plain or
        full-width bars, whatever stands around it: a call with no tool named, or a control token where
        the name belongs, counts as much as a whole one.
      - It counts too where the whole answer is one JSON object shaped like a call: a `name` beside its
        `arguments` or `parameters`, or such an object under `function`.
      - What the answer quotes as code is passed over: its fenced code blocks and its inline code spans, as
        a markdown reader reads them, so a report that shows such markup in backticks or in a fence is a
        report. An indented block is not read as a quotation, since a call written as text can come
        indented.

      A job whose send still ends on such text ends failed rather than leaving it as its report
      (docs/api.md, 「A job ends by itself as its send ends」).
    - **A line can hold a turn that moved work and recorded nothing of it.** After every call, the hook of
      every place writes into the place's `work-records.jsonl` what moved work and what recorded it, a time, a
      kind and a tool's name alone, read off an MCP tool, a toolbook proxy or a shell's `bmo use`; which
      calls are which is `policy/work-records.toml`'s. A call that is neither, a subagent's call and a call of
      a person's typed turn write nothing. Where the place settings ask for the hold, a stop of a turn that
      moved work and holds no record is answered with a block naming the tools and saying what to write. The
      turn begins at the bot's run or its latest send's end, or at the background notice the program handed
      itself with no run going. What the program says to a room has gone out by then. The turn ends by any of
      three roads: a record is written; a line of its answer opens with `Nothing to record:` or
      `Could not record:` with a reason behind it; or two record calls fail after the first such hold. After
      ten such holds it is let go all the same, and agency writes one warning line to its journal (`api.md`,
      「Events」, `turn.unrecorded`). A record file that cannot be read or written holds nothing. The program's
      own cap on a hook's blocks in a row is switched off for such a line (`launch-lines.md`).
    - The holds on background work, a tool call written as text and a banned word are bounded together: three
      holds in a row with no send's end between them, whatever each was held for, and the next stop is let
      through by them as it stands, so a program that will not settle its work cannot be kept turning for
      ever; what it left running is then the runner's to judge, as below. A person's send is never held.
    - **Which holds a line asks for is its own declaration's** (`policy/run-lines.toml`): with `holds_stops`
      the worker line asks for those three; with `holds_unrecorded_work` the chat line asks for the hold on an
      unrecorded turn alone, its answer being held to the banned words by the round (`answer-checks.md`,
      「The banned words」).
    - **A line's holds go wherever its run's Claude Code program goes:** a standing place, a place on
      the gateway — a registration's or a member road's — and a pane of the run's own alike, so a job is
      held the same on every road. A run in a pane of its own has no standing place, so where its line
      asks for holds its hooks are given a place of the run's own: its settings written there, the run
      begun there before the prompt goes in, and the place taken down with the run. A server that starts
      keeps such a place while its run is a send it picks up, so the holds stand for the rest of that send,
      and takes it down once that send's end is handed back; one whose run is no send in flight is taken
      down by the sweep of thrown-away places.
  - **Outage retries.** A request that fails is written as the program's own words in the answer's
    place (「The session record and usage」), and the `StopFailure` hook follows it. That ends a
    resident send as failed and starts the fallback walk. The retries the program makes before it gives up are not read while they happen;
    whether they can be is not measured.
  - **Context.** The status line's `context_window` carries the tokens in use and the window's size.
  - **The status-line command is agency's:** the deploy tree's `bmo-agency agent-status`, which the hooks call
    too. It writes what the program hands it into the agent's place under the data root, where the
    readers take the figures from, and it prints the one line the program shows at the foot of its
    screen (「Runs and sessions in one pane」). On a work node it runs on the operations machine, where
    the place stands; the shell guard reads only the command it is handed and runs where it is called.
  - **A record holds no secret.** A hook hands the call whole — a prompt, a background task's command, the
    agent's last answer, a shell command an agent ran with a token in it — and the records are read by more
    than the agent they belong to. So before a line is appended to one of the place's records, its status,
    hooks or background record, every string the line holds, its keys aside, is read for secrets, and each
    one found is written as `[redacted]`. The line stays JSON and nothing but a secret's run changes, so
    every field a reader takes — the session, the transcript's path, a task's id, status and description —
    stands as the program handed it. Three readings run, in this order:
    - **A saved secret's value,** wherever it stands in the words. The values are those of the files
      under the data root's `env/`, its folders included at any depth, a folder's files before its
      folders and each in the order of their names. A folder that is a provider's login home is passed
      over: its files are the program's own, thousands of them, and the login's token is reached through
      the files agency saves beside it. Each provider names the entry its login home holds (Claude Code's
      is its `.claude.json`), and a folder holding one of them is such a home. Links are not followed. In
      each file blank lines and lines opening on `#` are passed over, and:
      - a file of one line is that line as one value, unless the line is a `NAME=VALUE` field as below;
      - a `.toml` or `.json` file holds the strings under its keys at any depth, and a `.json` file that
        is one string holds that string; one that does not read as its format is read as lines;
      - a line `NAME=VALUE` of any other file, also as `export NAME=VALUE`, holds its value verbatim after
        the first `=`, and also without the one pair of quotes it may be wrapped in; a value of `=` alone
        is the padding a base64 value ends on, and such a line is a value, not a field.

      A value counts where a file of one line or one string holds it, or where its key's last part, split
      at `_`, `.` and `-` and where a lowercase letter meets an uppercase one, and read in any case, is a
      word a secret is named by, alone or after `api`. It counts only at twelve or more characters and
      where it is no path, since a shorter run is an ordinary word and a path is what a reader takes. The
      walk is bounded, since a process reads it before the first line it writes and a hook's call is a
      process of its own: a file over 64 KiB is passed over, as no saved secret's, and the walk stops at
      1,000 files and says so on the error stream. The words, the length and both bounds stand in
      `policy/record-secrets.toml`.
    - **The secret shapes** of the base library `bmo-secret-shapes` (bmo-chat's `docs/secret-shapes.md`), the
      ones the receiver reads a message's words for: each shape in the order the library lists it, over
      what the shapes before it left, its `secret` part alone replaced where it names one, and a run lying
      wholly inside a run one of its spared patterns finds left as it stands. Agency keeps no shape of its
      own among them; the records follow the library's list as agency is built on it.
    - **Agency's own token shapes,** a little wider than the library's: sixty-four hexadecimal digits
      standing alone, a key beginning `sk-` with sixteen or more characters after it, and the word after
      `Bearer`, sixteen or more characters, which keeps its `Bearer`.

    The processes that append, the hook command and the server (which writes a stopped task's mark), are
    each told the data root as they start, and read the saved values once, on the first line they write; a
    process never told, a test's own, reads the secret shapes and agency's token shapes alone. The records
    written before are read the same way by `bmo-agency redact-records`, which reads the saved values as it
    starts and goes through every place under the data root. It rewrites a
    record only where one of its lines changed, a line at a time, keeps every line that did not change
    byte for byte along with the record's permissions, and prints how many records and lines it changed
    and how many runs each source took out, so a false find can be judged without the words: a saved
    value by the file under `env/` it stands in, a secret shape by its name, and agency's token shapes
    as one. It prints nothing of what it took out. A line the program appends while its record is rewritten is carried
    into the rewritten record, read through the same readings.
  - **A session record's digests are mended.** A program names lines of the session record it writes itself by
    digests of what they carry (Claude Code's request shapes by `shapeHash`, its messages by `hash`, the SHA-256
    of their compact JSON with keys in order, a message's words standing alone taken as its one text block), and
    reads them back to store each shape and message once. An earlier pass of agency's read those records for
    secrets, wrote such digests as `[redacted]`, and in places computed a message's digest from its words as they
    stand. `bmo-agency repair-record-digests` reads every session record of the machine's login homes, its own
    and each folder under the data root holding a provider's login home entry, as deep as
    `policy/record-digests.toml` names, and counts the digests the line's content gives back; with `--write` it
    sets them back.
    - The provider names where its program keeps the records and computes a line's digest; the verb changes
      only the digest's value in the line's words and keeps every other byte, the record's permissions and the
      moment it last changed. A request's own digests, which nothing the record holds gives back, stand as
      they are.
    - A record changed within the policy's quiet while is passed over, so no session in flight is rewritten
      under its program.
    - It prints its counts by field and nothing of what a record holds; without `--write` it writes and
      removes nothing.
  - **A session's own record is read again.** The program writes its session records itself, so no reading of
    agency's sees a value a shell command printed into one as it is written. The server reads every login home's
    records again on a clock, `policy/record-secrets.toml`'s period, once each has stood unchanged for the
    policy's quiet while.
    - Only the fields the provider names as ones a secret may stand in are read: a message's words, a tool's
      input, a tool's result, what a command printed, what a hook added. The program's digests (`hash`, `tail`,
      `shapeHash`, `requestDigest`), its ids, its signed thinking and its pictures in base64 are never read.
    - They are read for the saved values and for the secret shapes the policy names, each with a fixed
      beginning of its own (`sk-`, `ghp_`, `xox`, `AKIA`, `hf_`, a PEM block, a JWT, a Telegram bot token).
      No shape that judges a run by its look, sixty-four hexadecimal digits among them, reads such a record,
      since the program's digests look as agency's tokens do.
    - A line named by a digest of its content, a request blob, is never rewritten, since its digest would no
      longer be its content's; its runs are counted apart.
    - With the policy's `session_rewrite` off, a reading counts alone, and prints the runs it would take out of
      each field by source and nothing of what it found. On, as it stands, it rewrites a line at a time, every other
      byte and the record's moment kept. A counting reading keeps the moment it read through in its process,
      a rewriting one in the store's settings.
  - **The place's records are read from their end.** Each call is one line appended to the place's
    status record or its hooks record, and neither is cut while what they hold stands, but for a secret's
    run written as `[redacted]` (「A record holds no secret」), so an agent's records
    grow to hundreds of megabytes. A supervisor's are cut where its conversation is taken: its reset empties both,
    and a send the reset overtook takes its session's lines out of them (`docs/supervisors.md`, 「Starting it
    afresh」). Every reader wants only the lines since a moment — a send's start, its end,
    the program's own start — and reads back from the end of the file only as far as that moment, one
    line at a time, never the whole file into memory.
    - A line is stamped as its call arrives, so the lines stand in their stamps' order but for two
      calls landing together; a reader goes on a minute past its moment before it stops.
    - The reading before a send is the one exception: it is the session's last reading at or before
      the send's start, however far back that lies, and a session's first send has none, so that one
      reading goes back to the file's head, still one line at a time. Waiting for the reading after
      the send reads back no further than a minute before the send's end.
- **Codex.**
  - The rollout file the program writes under its sessions directory carries `task_started`,
    `task_complete` — with the error, when a send failed — and `token_count` with the send's usage
    and the `rate_limits` windows, written by the running process (measured on this machine's
    rollouts).
  - **The rollout is the send's record as it goes.** Its response items carry the model's messages,
    its reasoning, each tool call — `function_call` and `custom_tool_call` — and what each handed
    back, matched to its call by `call_id`, and a `token_count` follows each request with that
    request's input, the cached share of it, output and reasoning (measured). The door hands every
    whole line the rollout gains after the prompt to whoever follows the send, and the send's log
    and its picture read those lines as they read Claude Code's record.
  - herdr recognises the program as an agent, and the program resumes a thread by its id (measured).
  - The interactive program has no `--ignore-user-config`; it refuses the flag as an unexpected
    argument (measured), so it reads a Codex home's `config.toml`. It runs under a Codex home of
    agency's own under the data root, named by `CODEX_HOME` on its command. The home's `config.toml` is
    agency's alone, so the user's configuration never rides along and nothing the program writes into
    its configuration lands in the user's. The login file and the sessions directory are links into
    the user's own Codex home: the program goes out on the login `exec` goes out on, resumes the
    threads `exec` opened, and writes its rollouts where every reader of a rollout looks.
  - Of the screens it raises before its input box, two are switched off by configuration:
    `check_for_update_on_startup=false` takes the update offer away and `features.hooks=false` the
    hooks review (measured). The folder trust stands even with a trust entry given as a `--config`
    override, and answering it writes a trust entry into the Codex home's `config.toml` (measured),
    so the launcher writes that same entry into agency's home for the directory before the program
    starts there, and the screen does not come up, with the sandbox and with the sandbox bypassed
    alike (measured). A prompt put in while a screen stands lands in that screen (measured), so a
    program still showing one when its send is due is a send left for a person, never a prompt
    typed into it. herdr reads the trust question as `idle` (measured), so its status does not
    say the question stands: the send reads the screen for the question before the prompt goes in.
  - The program is spawned as itself rather than through a shell, so the shell function this
    machine defines under the same name, which adds sandbox and approval flags of its own, never
    stands in front of it.
  - A thread the program opens for itself has no id until its rollout names one. The program is
    started with no thread, and once the first send's rollout names the thread, the program standing
    is relabelled as the program on that thread rather than started again. A program that falls
    over afterwards comes back resuming it, and the next send resuming it finds it standing.
  - The account's windows a send's last `token_count` carries are the same windows the account
    reading returns, named the same way. The bot's minute-by-minute reading of them takes them from
    the newest rollout where a send wrote them within that minute, and asks the account otherwise,
    since an idle machine's rollouts say what the windows were rather than what they are.
  - A supervisor's send that goes out on Codex is a send of this program in the supervisor's pane, on
    the thread the walk resumes, and a role's run on Codex is this program in the run's own pane. An
    ephemeral send's stays in the host.
  - Words put in with `agent.prompt` while a send works are held on the screen and taken inside
    the same task: after the send's next tool call, or, where the response ends with no tool call,
    as the task's next request (measured). Nothing is lost and no task of their own is opened, so
    the rollout carries them as a user message before the one `task_complete`, and that task's last
    message is the answer. The rollout records nothing of a word while it is held, and a task never
    completes with one still held, so an ended task has nothing left queued.
  - Escape interrupts a working send (measured). The rollout writes `turn_aborted` with the reason
    `interrupted`, herdr reads the pane as `done`, the program stays up on the same thread, and the
    next prompt is answered on it. A command the send started is not stopped: it runs on to its own
    end in one of the program's background terminals, and adds nothing to the thread when it does.
    Escape pressed while words are held aborts the task and opens a new one on those words at once
    (measured), so an interrupt ends the work only where nothing is held.
- **The registered models through Claude Code on the gateway.**
  - The program is Claude Code's own, pointed at agency's gateway under the registration's name — with
    its node, where the registration has several — with the gateway's key read by the program from
    its file on each request and its records under a configuration home of the registration's own
    that holds no login (`docs/own-llm.md`, 「How requests go」). So a program standing in a pane is
    the registration's where its records home is that registration's or it is pointed at agency's
    gateway, and the Claude Code road's otherwise — a program on an endpoint account, pointed at
    another provider's endpoint under that account's own home, included (`docs/cache-fallback.md`,
    「The Claude Code provider's accounts」). An endpoint of its own does not take a program off
    the Claude Code road: it is closed when Claude Code is off, like any of that road's.
  - It is read the way Claude Code's program is: the send goes in with `agent.prompt` and its answer
    is read out of the transcript. A supervisor's send goes on in its scope's session, and a role's run
    on the session its role's setting gives it at its path (`docs/sessions.md`, 「A role's session」),
    under the registration's window as its last answered send left it. A person's lines typed after a send go on in its session.
  - The home's first-run questions — the colour theme a home with no login asks for, and the folder
    trust — are answered in its configuration file before the program comes up, and the warning the
    worker line's bypass mode stands on is passed over by the settings it is handed, as every login's own
    settings pass it.
  - A run of the worker line on a registered model is the worker line a Claude run takes, the model
    and endpoint aside (`docs/own-llm.md`, 「A run on the worker line is composed as on Claude」).
- **dsh's providers are kept for a rollback; no provider of this build names dsh.** The statements below
  hold for the dsh harness a deployment may return to.
  - Both providers' programs were dsh, and everything below holds for either; they differed in dsh's one
    route alone — OpenRouter's gateway, or DeepSeek's own OpenAI-compatible API.
  - dsh has no terminal conversation of its own. Its `headless` profile answers one task and exits,
    its `web` profile serves a browser, and its `acp` profile speaks the Agent Client Protocol. The
    `tui` profile its help names in an example ships in no release: booting it ends with
    `dsh: profile "tui" does not exist` on the pinned version and on the newest (measured).
  - **The resident program is the terminal client.** It stands in the pane, starts the harness the provider
    declares at `--profile acp` with an overlay agency composed, opens one persistent session and
    keeps its screen open for the session's life. dsh owns the agent loop, the tools, the model
    calls, compaction and the session; the terminal client sends prompts and shows what comes back, and keeps no
    agent loop of its own.
  - **One session across sends.** A send the bot puts in and a line a person types go into the same
    ACP session, so the conversation carries across them. The model and effort are chosen on the
    session as it opens, from the command's model choice `[provider, model]` and its `--effort` where
    the run names one. A program started again on the same place and folder takes up the session it
    stood in before and then sets the model and effort the new command names, so a changed model
    carries the conversation over rather than opening an empty session beside it.
  - **dsh's own prompt is the harness, and agency's follows it.** The overlay sets dsh's `system-prompt`
    persona suffix to the run's role and persona — the chat's the one the Claude Code line is handed,
    but for the chat's tools paragraph, which names dsh's own tools in place of Claude Code's
    (`docs/agent-documents.md`, 「A supervisor of the window shape」); a worker's its rules — so dsh's identity line, its
    profile's opening line and its guidance stand whole before it. Each `{{` in agency's text is broken
    by a word joiner, since dsh refuses a prompt naming a variable it does not hold. The overlay switches
    off dsh's instruction-file reader and its title call; a worker keeps the instruction-file reader,
    since the checkout's documents are its work's.
  - **The web is agency's, and the rest of the tools are dsh's.** A line that grants tools keeps the
    rows dsh ships — the shell, the files, the search, jobs, sub-agents, workflows, todo, the editor, the
    working-directory tool, plan mode and the user question — and switches off the web row, since the web
    the model reaches is the deployment's own, handed in through its MCP configuration. A standing session goes without the
    goal row too: it keeps a session working past the send that was put in, and a chat's send ends with its answer. A line shown no tools has every tool row off. A
    worker takes the whole working set but the web, as a job always has.
  - **The MCP servers are agency's.** They are read from the same configuration file the Claude Code
    line is handed and mounted in the overlay as dsh's own MCP clients. The profile holds no row of
    those ids, so the clients stand in one `insert` entry of the overlay: an entry naming an id the
    profile does not hold is read by dsh as a change to a row that is not there, and mounts nothing. A
    standing session's client that cannot open fails its own activation, which dsh writes to its error
    stream with the cause and goes on without it. Either way the session
    stands: dsh ends a session whole on a server handed to it over the protocol that does not
    open, and a tool host namespace with nothing placed for the session answers not found. The terminal client hands
    the session none of its own, so no server stands twice. A server's bearer and every variable it is
    given are read from dsh's own environment as the overlay loads, never written into the overlay's
    file: under the variable's own name where the program's environment holds the same value, and
    otherwise — the job plugin started on the chat's own caller token, beside the deployment's shared one
    the program carries — under a name of the server's own, `BMO_MCP_<SERVER>_<NAME>`, which the
    program's environment is given with the value the configuration names.
  - **The shell guard stands in dsh's shell start-up.** dsh offers no hook before its shell runs a
    command, and runs each as `bash -c` with the start-up file the program names. On a conversational
    agent's program that file hands the command about to run, bash's own execution string, to the deploy
    tree's `bmo-agency guard-shell`, the same guard the Claude Code hook asks; a command it refuses never
    runs, and its refusal stands as the command's error with the exit code 126. A worker's dsh program names
    no guard.
  - **The shell keeps the variables dsh drops.** dsh starts every child, its shell among them, on an
    environment scrubbed of each variable whose name holds `KEY`, `PASSWORD`, `SECRET` or `TOKEN`, and
    names no exception to that rule. So the program's command opts into carrying: as its program is
    written into the place, every `BMO_` variable of its environment — the tool session token `bmo use`
    reads among them, issued after the command is composed — gains a copy under a carrier name the rule
    keeps, `BMO_CARRIED_` and the variable's name in upper-case hexadecimal, and the command names the
    shell start-up file agency writes under the data root's `shell` in `BASH_ENV`, which puts each carried
    variable the shell lacks back under its own name in every shell dsh starts.
  - **What dsh says on its error stream is kept.** The program's command names a file in its place,
    `stderr.log`, in the variable the pane head reads, and the head points the program's error stream
    there as it starts it, so neither the terminal client's own last words nor what dsh says of a client that did not
    activate draws over the screen or is lost. After each send the lines the file gained since the last
    look are written into that send's run log, a few hundred at most (`policy/resident-run.toml`).
  - **A chat session hears which of its servers is absent.** After the first send a chat program stands
    on, agency reads which of the line's servers did not attach: a tool host namespace of the line
    (`policy/run-lines.toml`) the tool host saw no client of this session's token reach, where it saw some
    other one reach it (the host's `connected` on `GET /tool-sessions/{token}`; a host that saw none since
    it started says nothing), and every server whose client dsh's error stream says did not activate. Each
    absent server is one fact owed in agency's outbox (「An item's change is told to its orderer」), keyed by
    its kind, the agent and the room, and queued for the session in the send's room through the receiver's
    `POST /instructions`, of the kind `session-tools:<server>`, saying the server is absent from this
    session and why, with no instruction; the tools paragraph says how a hosted tool is reached, and the
    session's own rules say nothing of it is spoken in a room. The fact costs one line of the send's run
    log. The session goes on; nothing fails for it. One look is taken per program started.
  - **The overlay is the route.** Before the program is stood, agency composes a dsh overlay: the prompt,
    the tool rows and sandbox above, and the provider's API
    as dsh's one route with the model and, where the agent chose one, its reasoning level. The key is
    named in the overlay as the environment variable it is read from and travels in the program's
    environment — OpenRouter's from the process's own, DeepSeek's read from the road's key file as the
    program is stood; the overlay holds no secret. The permission mode the overlay's sandbox row states
    travels in the program's environment as well, the one name dsh resolves both its sandbox and its
    asking from: a session given the row alone would compose a pair dsh names no preset for, and its
    permission service would not stand. It is written under dsh's home — the data
    root's `dsh`, which a deployment lays nothing over — and named by its own text, so the program's
    command — and its identity — stays the same while nothing it reads has changed.
  - **What the bot puts in.** A send in the inbox is one file: the send's id, the run's name and what
    it is, the send's own wait, and the run with its prompt and only the variables that belong to that send. No key, no token and none of the rest of the bot's environment go into it. The program's own
    command carries none of those send variables, so its identity is the same from one send to the
    next and it is started again only when the agent's command really changes.
  - **What a person types.** A line typed at the terminal client's screen and ended with Enter is a prompt into
    the same session. The record marks it as typed, under the name the terminal client gives a typed line.
  - **The record.** The terminal client appends to `loop.jsonl` in the agent's place as a send starts and ends:
    the start with the send's id, name and title, its moment and whether a person typed it, then the
    answer with its model, or an interruption, or a failure with its sentence, and the end. The bot
    reads its send out of the record by the id it put it in under, from its start line to the next send's. The record carries no tokens, and nothing on this road reports them into it.
  - **One send at a time.** One prompt stands in the session at a time, and a line typed while a send
    works is not taken into that send; the bot's next run waits in the inbox until the working send
    ends.
  - **The interrupt.** Escape at the terminal client's screen cancels the session's working send; the send is
    recorded as interrupted. A key's own escape sequence — an arrow, a function key — is no
    interrupt.
  - **On the screen** a send opens with a line naming it and when it started, dsh's words and
    thoughts follow as it streams them, then the answer.
  - A supervisor's send that goes out on OpenRouter or DeepSeek is a send of this program in the
    supervisor's pane, and a role's run on either is this program in the run's own pane.

### Runs and sessions in one pane

- **A run** in a supervisor's resident pane is one send the bot put in — a round, a keepalive, a
  fold — and a run of a role is the send its own pane carries. **A session** is the program's own
  conversation, which runs across many of them.
- **Where a run starts.** The first line of every prompt the bot puts in a resident program for a job, an
  upkeep send or a run apart names the run: its run name, what it is — the job and its item, a keepalive — and
  the time it went in. On a Claude Code program that line is typed with `pane.send_text`, and the send's words
  are pasted after it (「The order for putting in one send and waiting for it to end」). Those words are pasted
  behind a typed lead that vouches for them. A room's round has neither line nor lead: nothing is typed before
  it, and each of its lines opens with its own tag, which the chat's page reads (`prompts/agents/chat/system.md`).
  The transcript holds the prompt at the head of the send, and the screen draws the whole prompt rather than a
  paste marker (measured, a 42-line prompt).
- **Where a run ends** is the program's own end of the send on its screen, and the status line
  turning to rest. A run that spans more than one send of the program — a word handed over after
  the model's last tool call opens a send of its own — ends with the last of them: the end of a send
  leaves the bot's run open while a word is still queued or a later send is owed, counted by the ends
  the program reported, or, read with notices joined, while work it put in the background still goes and
  its notice is still to open a send (「What a round owes, read off the record」), so the status line goes on
  naming the run through the send that follows. Nor does an end close a run while a word typed into it is not
  yet in the program's record (「Words that arrive while a send is working」).
- **The status line is the state that is always shown.**
  - While a run is going it names the run and the time it started.
  - At rest it says the agent is resting and since when — the end of the last run — with that run
    named.
  - A person's send is named as a person's.
  - The program calls it at startup, after each model response and after each send, and never while
    idle or at the moment a prompt is submitted (measured). The line shows what the agent's place
    said at the program's last call, so it names a new run from that run's first response and turns
    to rest with the call after the send.
- **A send a person types** is a send of the program like any other, since the pane is the
  program. A prompt submitted while the agent's place names no run of the bot's, and no word the bot
  handed its last run is still to arrive (「Words that arrive while a send is working」), is a person's send:
  - it is recorded under the agent as a send of its own — the place's run names it a person's, the
    place's hook records hold its submit and its end, and the session's own record holds its words and
    its answer — and belongs to no round and no job;
  - its answer goes to no room;
  - on a line that declares it — the supervisor's line alone — the submit hook hands the line the composition a
    round of the owner's private chat would carry, as context beside it (`bmo-window.md`, 「A
    line typed into the supervisor's program」);
  - the bot's own send does not touch the program while it works: while the place names a person's send still open and the pane reads working or waiting on a question, the send that arrives — a
    round, a keepalive — neither stands, replaces nor resets the program nor puts words
    in, and waits for that send to end. A person's send whose end was never recorded — an Escape
    fires no hook — is over once the pane reads neither working nor waiting on a question, so the
    wait ends on what the pane shows as well as on the place's record.
  - A person typing into a send the bot put in is a word into that send, and the program takes it as
    it takes a pushed word; the round or job send that is working reads the answer as it stands.
- **A person's typed send, read.** `GET /supervisors/{supervisorName}/typed-line` (`docs/api.md`,
  「supervisors」) answers the person's send a supervisor's program is on now, read afresh on every call:
  - the place names a person's send with no end, and the submit that opened it hands over a typed line: not a
    slash command, a background task's notice, nor a word of the bot's taken after its send ended;
  - the program the place recorded is alive and still the one recorded;
  - one look at its pane reads it working or waiting on a question.

  A send ended, interrupted, whose program ended, or whose pane rests, is gone, or does not answer, is none, so
  nothing the read answers outlasts the send. Beside the send it names the account that alone reaches the pane:
  the account the supervisor is filed under on this machine, none for one of no account; none on a node.
- **Where a session starts and ends** is drawn by the program itself: a program's opening screen,
  `/clear`'s empty screen, `/compact`'s compacted marker. A session the fresh-start path replaces
  is opened under a new name the round chose, which is a new command, so the program is started
  again in the same pane on it and its first send carries the handover prompt; the program's opening
  screen is where the new session begins.
- **A host pane** follows the agent's view file, which shows each execution's readable progress as it
  streams — the thinking, the tool calls, the answer — headed by the run's name and closed by how it
  ended, and between executions a resting line saying since when the last one ended; a keepalive is an
  execution like any other. A view with no execution in it yet says only that the agent is resting.
  Raw output is the harness's data and stays in the envelope (「The host」).
  - The collector reads the running execution's output as it streams and writes what it has not
    written yet, each piece once, through its provider's own reader. It reads the output once more
    after the supervisor has closed it, and writes the end line only after that, so whatever that read
    finds — the unended last line included — stands above the end line.
  - So a program that prints its whole answer at once and ends inside a second — a request with no tools on
    a registration — still shows that answer. The registry's reader reads a typed event as Claude Code's and
    shows every other line as it stands.
  - Every line goes through the same flattening and width as a streamed one, whether the answer
    came as one line or many.

### Nothing of a role stands between runs

- **No role's program stands with nothing put in.** A run's pane is opened when its slot is let in
  (`docs/role-slots.md`, 「Who takes a slot」) and closed when the run ends, so between runs no pane, no
  program and no session of a role stands to be shown or typed into.
- **A person speaks to a run while its pane stands.** A line typed into a run's program is a person's send
  of that program (「Runs and sessions in one pane」), answered in the run's folder under its line and
  tools, recorded in the session's own record, and sent to no room. Between runs a word said to the
  worker stands a send of its own on the session the worker role keeps there (`docs/repositories.md`, 「The
  words said to a repository」; 「Words said to a worker」).
- **A run's folder is trusted before its program comes up,** on the login the run goes out on
  (「A first interactive run stops at the trust-this-folder check」).
- **What a later run reads of an earlier one is the session its role keeps,** resumed at the same path on
  the same provider and model while it is valid (`docs/sessions.md`, 「A role's session」); nothing keeps
  it warm in between (`docs/keepalive-schedule.md`).

### A pane nobody uses

- **No automatic close stands.** A pane with no send or job is left as it stands: no criteria for
  judging a pane idle were ever settled, so the closing pass and its `GET /panes` listing were removed
  rather than corrected. A pane is closed only by a person's own action.

### The chat line's main tools

- **The artifact and explorer services are servers of the chat line itself,** started beside the job
  and agency plugins as `bmo-artifact mcp` and `bmo-explorer mcp`. They are not reached through the tool
  host's pocket entries; where the tool host carries an entry of the same tool name, the main server's
  tool is the one the chat sees and calls, and the pocket copy is reached with `bmo use` alone. The artifact
  server's configuration names, beside its token, the account its program holds in `BMO_OWNER_ACCOUNT`, so it acts
  for that account (`docs/agent-ownership.md`, 「What the supervisor's row carries」).
- **The agency plugin is named through the deploy link.** Its command is the deploy tree's `bin/bmo-agency`
  under the link wherever the link holds code, and the binary beside the server only where it holds none,
  never a release by its real path: the configuration outlives a deployment, and a session started on it
  would otherwise run, and stand in, the release that was live when it was written, which the deployment's
  prune then keeps (「Where a pane stands」).
- **A newly named server becomes reachable when the chat program is stood again,** which a Claude Code
  program is once its session is cold (「The command is the program's identity」). A console session
  reset closes the conversation but the running dsh program keeps its MCP list; the program must be
  replaced for the new server to appear. Where the deployment names no artifact address or token, or no
  explorer program or data root, that server is left out.
- **A supervisor whose program stands on a node is handed neither,** nor the job and agency plugins: the tool
  host's `artifact`, `web` and `agency` namespaces carry their work there (`docs/person-nodes.md`, 「A supervisor's
  tools on a node」).

### A pane that dies

- **A run whose program dies in its send ends failed.** The send ends as a lost transport (「Stopping,
  falling back and standing up again」): a job's run ends failed with what the pane said as it went in
  its report, its slot is freed and the ordinary end releases the lease and leaves the report on the
  item.
- **A job is not silently reborn.** Nothing starts a run again in a pane that died; the job it was
  running stays failed and its item stays open.
- **A supervisor's program that dies is started again by its head pane's loop** (「One standing pane per
  supervisor」), bounded as that section says, and the send it was carrying ends as a lost transport.

### Asking a worker directly

- **A supervisor may hand a small coding task to a run of the `worker` role, with no item.**
  `worker_ask` names the words and an optional folder (`docs/tools.md`, 「The worker ask」); agency runs
  one `worker` run on the words in that folder, the ask waits for the run's end however long it takes,
  and it answers with the run's answer and the files it changed in the folder.
- **The run goes out on the worker role's active provider** (`docs/provider-order.md`, 「Whether a road can answer」), on the session kept for the worker role at that folder on that provider and model where
  one is valid (`docs/sessions.md`, 「A role's session」).
- **The folder** is the asking supervisor's scratch workspace under the data root where none is named,
  made on first use. A run in a repository's checkout is handed that repository's own
  (`docs/repositories.md`, 「What a run in a repository is handed」).
- **A busy role or checkout is waited for.** The ask takes a slot of the worker role, as the source `ask`,
  and a repository's checkout where it names one, and waits for both however long it takes; it is never
  refused for either being taken (`docs/role-slots.md`, 「The line」).
- **A folder on no machine the worker role can run on** is refused.
- **The exchange is a run of the worker role,** written to its run log like any other, so the console
  shows it. No item, lease or report is written. A task worth keeping and reviewing is filed as an item.

### Words that arrive while a send is working

The owner's words:

> After five seconds, just send it without waiting. It's per provider anyway: if it is Claude Code, doesn't Claude Code take the message at its next tool call and stack it in its own queue?

- **The room queue does not wait for the round.** When `roomQueueMs` fires for the room whose round
  is working, and the surface takes words mid-send, the batch goes into the running send at the send's next look, a second at most, rather than waiting for the round to end. A quiet instruction
  for that chat goes the same road.
- **A send put to a standing program at work goes in at once.** Where the program takes words mid-send, its
  prompt waits for no rest: it is typed into whatever the program is at, work of its own on a background
  task's notice included. Until the record shows the prompt taken, as a send's first line or inside the work
  ahead of it (a `queued_command` attachment), nothing the program writes is this send's answer or end, and the
  run is marked as pushing, so that work's end closes no run. A prompt gone from the queue of a resting program
  untaken ends the send with no answer. A command of the program's own waits for rest.
- **Words go in while the send works and while it rests.** A word put into a program whose round is over opens
  a send of its own, and herdr's word that the pane is working can trail the send's real end by a look, while
  making the push — selecting for it, composing it — takes seconds more. So the push is decided twice:
  - on the look: while herdr reads the pane working or at rest;
  - again just before the words are typed, off the place and the record: a run the place says has
    ended, or a record whose round has nothing queued and every owed send ended, refuses the push,
    and its words go back to the buffer for the next round.
- **The consumer pushes; agency puts the words in.** The consumer holding the room decides what goes
  and when, and hands the paragraph to the session's push (`docs/api.md`, 「sessions」). Agency offers
  it to the run the session's send is carrying; the door takes it at its next look at the program, working or
  resting, only where the send's provider declares that it takes words mid-send, and answers what became of it.
  - **A live talk's session takes offers while its send is prepared,** before any door listens, where every road
    the send may take reads words mid-send. An offer made before the send's prompt has gone in is answered
    delivered at once, and the door puts its words behind the prompt, so they are read in the send's first turn;
    a send that fails leaves them to the consumer, as every word it put into that send.
  - **A look that cannot put an offer in answers it as it reads the program:** waiting where the send stands
    on a person's answer, refused where it does not. What is not taken stays where it belongs — a room's batch
    back in its buffer, a job's word kept on the job — and is offered again to the next look that can take it,
    so whoever said it is answered at once and never waits on the send's end for the answer.
  - An offer no look answered — one the run's watch stopped listening over, or a send that ended — is answered
    refused then, since its words belong to the next send.
  - An offer to a run that neither listens nor holds offers is answered refused at once.
- **A word can be asked to be read at once.** A push naming `now` cuts short the wait between the door's
  looks, as any offer does, and once the record holds the word queued the door types the keys the provider
  declares (`send_now`) into the program, which reads it then: text being written is dropped and written
  again after the answer, and a tool that is running goes on in the background. The keys go only on a line
  that reads its background work apart, and only while herdr reads the program working. Each such word is
  logged once: `offeredMs` from the offer to the keys, `queuedMs` to the record holding it, `takenMs` from
  there to the program reading it.
  A live talk's own prompt put behind the program's work is pressed on the same way, where its words are said to
  their end and wait for an answer, and the program's latest message only waits on a tool other than `speak`: while
  the program writes, or a `speak` call of its is open, no key goes; a line a `speak` already handed to the room
  is the room's to sound, which the key does not reach.
- **A word that lands after the end anyway is still the round's.** The end can come between that
  last reading and the keys reaching the program, which then submits the word as a prompt of its
  own. The bot marks the run in the place as handed a word just before typing it, and takes the mark
  back where it does not type it:
  - the submit that follows a mark is the bot's word, never a person's line: the submit hook leaves
    it uncomposed, and where a send's end had closed the run it opens the run again, so the send the
    word opens carries the run's own variables and its end closes the run as any of the run's sends
    does;
  - any submit takes the mark away, so the next prompt is judged afresh;
  - the round reads that send as one it owes (below), and its answer goes to the round's room as the
    paragraph pushed with the word says;
  - the program can run its end hook before it has written the word down, so the bot also marks the run as
    pushing the word from before the keys go until the record holds it, and while that mark is no older than
    the submit pace (`submit_ms`) a stop or a failure closes no run of the bot's;
  - a push that went in is waited on until the record holds it — queued, or submitted as a prompt —
    whatever the record says of the round meanwhile, so the program writing it down a moment late does not
    end the round without it, and the next push goes in at once. The wait lasts the submit pace at most and
    ends on an interrupt; a word the record does not hold by then has its handed mark taken back;
  - a send picked up after a restart marks its push as pushing and waits on it the same way;
  - the numbers of the room messages a push carries are noted in the place's `pushed.json`, under the run's
    name, before the keys go: a note under another run's name is started over, so a new send begins empty and
    a later run of the same send finds the earlier notes.
- **A later run of the round reads the push too.** Every paragraph a push put in is carried behind
  the round's own prompt by any run of that round after the one that took it — a login moved to, a
  lost session opened again — so a run that starts the answer again answers the pushed words as
  well.
- **One paragraph wraps it:** these are new messages from the same room — or a quiet instruction
  from the bot — that arrived while the answer was being made, and this same answer takes them in;
  its lines are the chat round policy's `push` table.
  It also says that what is written after it replaces the answer written before it: the reply is
  written whole, the new words taken in, however much of it was already written.
- **A push brings only its words.** No gate picks for it: the round's agent reads the brain's index for
  what the pushed words call for, as for any words in its draft step (`reference-selection.md`, 「Words
  pushed into a working round」).
- **The round's answer is judged once.** The output gates read the one answer
  the round sends, at its end; nothing a send wrote before a push is judged on its own.
- **A push brings any words the room has.** Whatever the room sends while the round works goes into
  its working send. The round's prompt still declares whether tools are enabled in the room, and the send acts under that declaration from its first step.
- **Only the round's own room.** A batch for another room waits for that room's own round. A round's
  prompt carries its room's switch block and its answer goes to that room alone
  (`unified-bmo.md`), so another room's words pushed into it would be answered in the wrong
  room.
- **What Claude Code does with them, measured.** A word put into a working send is queued at once and
  handed to the model at the next tool result, inside the same send, as a queued command. Two pushes
  a second apart stay two and neither is lost, and the prompt hook fires once for each.
- **Counted exactly once.**
  - A batch joins the round when the push is accepted, and not before: its messages move from the
    conversation's buffer into the round's carried set and into its seen set. A push that is refused
    — a program that is blocked, a send that has ended — leaves them in the buffer, unmarked, for the
    next round.
  - Everything the round decides from its carried set is decided at its end over the grown set: the
    read position and the last consumed message, the output gates' judgement of the answer, and the
    reply target.
  - The reply target is the room's newest carried message, with the exceptions it has on every
    round: none where that message came through the reader, and none on a road that cannot pin an
    answer to a message.
  - The answer owed in the owner's private chat is derived again at the round's end from the grown
    set, since a pushed message of the owner's is one the round owes an answer to.
  - A quiet instruction that went in joins the round's instruction ids and is settled with the round.
  - The live picture and the run-started screen count the round's messages and instructions again
    each time a push is accepted, so they show what the round carries, not what it froze.
- **A round that does not end in an answer keeps what it carried.** Pushed messages are the round's
  as much as the ones it froze.
  - A retry, a lost session opened again and a move to another provider all carry the whole grown
    set, pushed messages included.
  - A round that ends without an answer — failed or stopped — ends with what it carried the way any
    round does: the read position is left at the newest message it carried, pushed or frozen alike,
    and the instructions it took are settled however it ended. So a pushed word is counted once
    whichever way the round ends: the next round starts after it, as it starts after the frozen
    ones, and a retry inside the round is what carries it again.
- **A word that lands after the model's last tool call** is not lost and not taken into that send:
  it is queued, and once the send has ended it is taken off the queue and becomes a user line that
  opens a send of its own, with its own `Stop` hook and its own end line (measured). The prompt hook
  fires when the word is pushed, not when its send starts.
- **The round's answer.** Each send the round spanned is read for its answer, the last response of
  that send, and what the send was opened by decides what its answer does to the round's:
  - A send handed words — opened by them, as the round's own prompt or a push taken after the last tool
    call, or taking them inside it — replaces it. The model sees its own finished answer followed by the paragraph that says
    this same answer takes the new words in, and writes the reply again whole, so keeping the earlier
    answer beside it would send it twice. The paragraph tells the model that what it writes after
    it replaces the answer before it.
  - A send the program opened on its own — a background task's notice — adds to it, joined after a
    blank line. Such a send answers the notice, and the answer it came after stands. A round read with
    notices apart, as a line that carries its background apart reads every round (「Background work on a
    line that carries it apart」), takes nothing from such a send: it is no round's.
  - A send a notice of agency's own opened, with no other word handed over in it, adds to the answer before it
    and never takes its place: the answer is joined to that one after a blank line, or, read with notices apart,
    passed over. With no answer before it, it stands as the send's own. A notice taken inside the send of a
    background task's notice leaves that send the program's own.
  - A send that wrote no answer leaves it as it was.
  - Each send's answer is handed on beside the one built from them, in order, with what opened the send
    and when it ended (`docs/api.md`, a send's end, `answers`). Agency reads no words of an answer, so whether a later answer
    that says nothing a consumer counts as an answer leaves an earlier one standing is the consumer's to
    judge, and it judges from these.
- **What a round owes, read off the record.** A round ends only when the program is at rest with
  nothing it was handed still queued, and the transcript holds one end line for every send the round
  owes.
  - The record is read from the round's own prompt: the first words the run's first submit handed over, found
    among the record's lines, else the run's start. What the program took before that prompt, as a notice of
    background work an earlier life of the session left, handed over as the program came up, belongs to no send of the round, and the prompt typed into the send that notice opened joins that send, so it owes the
    round nothing. Read from the run's start, such a notice would leave every end the round writes one short,
    and the run would stay open after its program had answered, across a restart of agency's as well, since a send picked up then ends only on the run its hooks closed.
  - What is still queued is every entry enqueued less every one removed inside a send and every one
    taken off the queue. A person pulling the queued words back into the input empties the queue at
    once, and the record says so in one line. The two kinds of entry go off the queue in two different
    lines: words handed over are taken off, or removed where a person pulled them back, while a background
    task's notice is only ever removed (measured: across the records of this machine's programs, no notice
    line carries a taking off). A notice's own line stands where it went into the record, and the line that
    took it off the queue stands a moment behind it.
  - The round owes the send it opened, one more for every taking off of the queue that opened a send, and one
    more for every send whose first words handed over came straight in as a prompt rather than off the queue: a
    push that landed after the send had ended. A send a taking off opened and that began before an end line is
    over at that line, so words coming straight in after it, as a note typed at rest after a notice's send, open a
    send of their own. Words that waited together are taken off together, before the
    end line of the send they follow, and go into one send as several user lines (measured: two pushes
    taken off in one stretch, one end line after them), so a taking off owes a send and not every entry gone
    off with it. A taking off owes a send of its own once the send the one before it opened has begun, which
    the record marks with that send's own first line: the words handed over, or the notice, that went in as its
    prompt. The program takes the next entries off its queue while the send before them still works and answers
    them in the send after it, so one stretch between two end lines can hold two takings off and owe two sends,
    the earlier send's end line covering the earlier one alone (measured: a second notice gone off the queue
    before the end line of the send the first notice's taking off opened). Every send that is not interrupted
    writes its one end line, so the end lines are counted rather than matched to the takings off.
  - A notice the program took off its queue while it rested opens the send that notice woke, and the round owes
    it as it owes a taking off: the notice went in as that send's first line, its going off written a moment
    behind it (measured, over the records of this machine's programs: of 893 removals of a notice, 513 stand
    after a send's end line with no taking off of words between them, 278 before any end line, inside the
    round's own send, and 102 after an end line a taking off of words followed). The round would be read as
    over within a second of that send beginning were the going off counted for nothing. A notice gone off while a send the round already owes still works is answered inside that send and opens none, as above.
  - A removal at rest opens that send only where the notice's own line went into the main conversation since the
    last end line. A notice of a subagent's own background work goes onto the main queue and off it again with no
    line there and no send (measured: every such removal in a sample of this machine's records was followed by
    no line of its task, the next send opening on another entry's taking off). Counted, it would leave the round
    owing a send that never comes, and a job whose last send had ended would be woken and ended for silence.
  - A background task's notice queued twice under one task id is kept once: the later notice
    replaces the earlier, and the record has two entries enqueued, one taken off and no removal
    (measured). The queue holds one entry of that notice, so the one take-off leaves nothing standing
    queued; the task's id is what tells two entries apart, and a reader keeps it in the mark it leaves where
    it lets the notice's words go (「A session record is read within a bound」).
  - Read with notices joined, the round also owes the send each subagent or workflow it launched in the
    background opens on its notice, and the send each shell it put in the background opens on its own: while
    one such launch has no notice naming it, and a shell no stop of the program's (`TaskStop`) has ended, the
    round is not over, and a program resting over an unchanged record is not read as done, since the work
    writes nothing into the record while it goes. So a job's program that starts a long run in the background
    ends its send and is woken by the notice in the same job; it never has to stay awake to wait. The send it
    ended on is no end of the round: nothing is answered to the caller, and the run is neither closed nor taken
    down, until the round ends on a send with no background work of its left going. This holds for a program
    in a pane of its own as for a standing one: handed nothing past its prompt, it owes no send on words, but
    its pane is not closed while background work it left still goes, and the notice's send is read into the
    round like a standing program's. A notice is matched to its launch by its task, which the launch's answer
    names, and by the call it names where the record holds no launch of that task: a resumed subagent's notice
    names the call that resumed it, and one stopped with work of its own may name no call. A subagent's notice
    saying it waits on its own background work leaves it going until a later notice of its task says it
    finished. A helper it no
    longer needs — a dev server, a stand-in — is stopped before the send ends, since the round waits on a shell
    for as long as it runs.
  - **A stop is no end of the send while a send the round owes is still coming**, read with notices joined: a
    background task's notice stands in the program's queue and has not gone off it, or an entry gone off the
    queue opened a send — of a notice, or of words handed over — and none of the end lines the record holds
    covers the sends opened so far. Entries that waited together are taken off together and answered in one send, so it is the taking off that owes a send, not every entry taken off with it; and a taking off that comes after the send the one before it opened has begun — its own first line written — owes a further send, though no end
    line stands between the two takings off.
    The program takes a queued notice up no sooner than its own send has ended, and a notice stands queued
    across that end (measured), so the words the send wrote before it are no answer to the caller: the door
    waits this stop out, the notice opens a send of the program's own, and that send's answer joins the round's
    as above. What is handed over is the words of the first stop with nothing left coming. What the wait turns
    on is the record's own standing — the queue holds the notice, or a notice has gone off it and the send it
    woke has written no end line — with the wake and the bound of the last two bullets under it and nothing
    else.
  - Read with notices apart, a queued notice is no word handed over and one taken off the queue owes the
    round nothing, so the round is over once every word it handed over is taken and the send the last of
    them went into has written its end; the sends the program opens on notices are not counted. A word taken off
    the queue is not answered until the turn it opens has a line, which the program writes after the end line
    of the send before it; a second end line gives that turn up. Until then it is a send coming, whatever the end
    lines count.
  - So the wait for the owed end lines has a floor under it: where the program reads at rest on two
    looks in a row, its record unchanged between them and its last line of the conversation the end
    line of a send the round is done with — no notice standing queued, and no entry gone off its queue left
    uncovered — the round is read as over, and the run log says what the count still expected. A program with
    words still queued takes them the moment a send ends, so a record ending on a send's end beside a program
    at rest has nothing still to come. A send a failed request ended writes no
    end line: the failure hook the program reported since the words went in stands in that line's place,
    both here and where a send come back to rest is waited on for its end line, so neither wait outlasts
    it.
  - **A node's record is read in the copy its link brings back, which may be behind the program.** A send's end
    there closes the run only once the copy holds the answer the program reported that end with; a copy that
    cannot be read, or holds no such answer, keeps the run open, since what the round owes cannot be read off it.
    A send picked up after a restart still comes to an end where the copy never does: the program reporting a
    send's end, at rest over a copy unchanged for `hooks_end_wait_ms` (`policy/resident-run.toml`), with no
    word queued, no background work going and no send coming, ends the round.
  - **A notice that never goes into a send is woken through, and a session that stays silent is ended.** The
    floor above cannot speak while a send is still coming, since the record then ends on no send's end the
    round is done with. So a second rule holds where the program reads at rest, its record stands unchanged
    between looks and a send is still coming — a notice standing queued, or gone off the queue with the send it
    woke writing no end line. Once that rest has stood for `wake_after_seconds` of looks, agency puts its own
    words into the session to take that notice up as a send of its own, and the item's orderer is told that this
    happened, under `job-woken` (below, 「An item's change is told to its orderer」). Those words are written into
    the record, so what is counted from them is the silence that follows them: a session that writes nothing for
    `kill_after_seconds` of looks past its wake is told to its orderer again, its program is ended, and its send
    is handed back as one that did not end (`policy/tool-clock.toml`, `[round]`). Neither moment is one a
    program normally reaches: measured over the rests of this machine's programs, a notice queued while the
    program rests is carried in in milliseconds — nine in ten within 100 ms, of 136 such rests two past a second
    and none past 6.3 s — and a notice's whole life from being queued to being carried in runs past half an hour
    only across a send
    the program is still working, which this rest is not. Where the wait holds no road to the program — a send
    picked up off its place's hooks after a restart — nothing is put into it, and the silence bound alone ends
    the round and the session.
- **A surface that takes no words mid-send** keeps the buffer: the batch waits there and the next
  round carries it.
- **A run's send takes them by the same door.** A job's run, a co-work branch and every other role's run
  stand as a session, and words said to one go through the session push the room's do
  (`POST /sessions/{sessionId}/words`, `docs/api.md`, 「sessions」). The owner, and the supervisor that asked
  for the run, may say them; nobody else. A role's send hears them unless its caller said otherwise. A
  subagent a job's own program opens stands inside that program and is no session of agency's, so no word reaches it: the job's send it stands in takes one.
- **A job's run is the one run whose words are kept** (「Words for a running job」 below): every other rule here
  is for a run that is no job's.
- **A run that has ended takes none.** Its session goes with its run, so a word said to it is answered
  refused as ended and nothing stands to receive it. A run whose session still stands but carries no send
  refuses them as no send: its next send is its caller's to send, and agency holds nothing for it.
- **A provider that takes no words mid-send refuses them.** Agency keeps no buffer of a run's beyond its
  answer, so the words belong to whoever said them, which may say them again as a send of the run's own. An
  offer the send ends before taking is answered refused the same way.
- **A word put in is not yet a word read.** A working program queues what is typed and takes it at its next
  step. The door notes, for each word typed, the room messages it carries, the program's record and how long that
  stood before the keys went; the word's own `enqueue` line is the first written past that length and before the
  next word's. A word is unread while that line's entry still stands in the queue, replayed from there by the
  rules a round's owed sends are counted by, except that a removal of a notice never seen queued takes no word
  off. A word with no such line, and one taken off the queue, is read (`GET /sessions/{sessionId}/words`). The
  notes stand in the process alone and go as a run of the send is started again.
- **What was said and what became of it stand in the run's record:** a `prompt` line named `word` under the
  run holding the words as said, and a `note` line under it saying whether the send took them, whether it
  waited on a person, or why they did not go in. A job's report ends with the same, read off its log, so a
  person reading what the job came to also reads what it was told while it ran. Each word is told in the first
  report after it was said and in no later one: the last line a report told is kept on the job, under
  `job_words_told:<job>` among the settings rows, and let go with the job.

### A command runs alongside the send

- **A shell command that outlives the short wait the line's program gives it is moved into that program's own
  background and runs on.** Claude Code cuts every foreground shell call of a session's main agent at the wait
  its launch carries, which is two minutes for every line agency starts, so a command that ends within it answers
  in the call that ran it
  (`policy/providers/claude-code.toml`, `launch.variables`); the call is answered as moved, naming its task and
  the file its whole output is written to, and the command is left to its end. A call naming a shorter wait of
  its own is cut at that wait, and the program holds no cut shorter than two seconds. The window reaches a
  session's main agent's calls alone: the calls a co-agent of the program opens keep the window the program
  gives them, which it fixes itself.
- **The commands known to run past any such wait are sent there before they start.**
  `policy/alongside-commands.toml` names them by their words and, beside them, the verbs of those same programs
  that answer at once and are left in the foreground; the shell hook of every line rewrites a matching call as
  one asked to run in the background, whatever the call named (`docs/live-claude-guard.md`, 「The same hook
  sends the commands that run alongside into the background」). No command stands in the code, and no role picks
  its own list: every line's hook reads the one list.
- **Then the send has two ways to go on, and no third.** It does the work that does not hang on the result, or
  it writes one line saying what it waits on, ends, and rests on the command's notice, which wakes the same
  program in the same job or round; that line is no report, and a job resting so still holds its agent
  (`docs/role-agents.md`, 「When an agent is busy」). Reading a
  running command's output file again and again, sleeping between looks, and holding a send open to wait are
  the third ways, and the shell guard refuses a wait past its limits, each call's own and what the calls of the
  last minutes waited together
  (`docs/live-claude-guard.md`, 「The same hook refuses the shell habits that stall a job」).
- **What depends on a moved command waits for its notice.** A job that moved its check or its tests commits
  nothing until the notice has been read. The resting is a wait the round's watch reads, not an end: a round is
  not over while a shell it moved is still going (「Words that arrive while a send is working」), the shell is
  held to the same clock as a call the send works (「A command the round rests on is held to the same clock」),
  and a word for the job goes into the resting program while it runs (「Words for a running job」).

### Background work on a line that carries it apart

A line declares in `policy/run-lines.toml` whether its program's own background work is carried apart
(`background_apart`). The chat line does, so a supervisor's background work is read as this section says
(`docs/supervisors.md`, 「A supervisor's long work」); every other line's sends read it as 「What a resident send reads」 says, the job's send among them, unchanged.

- **The send ends at its stop, the work still running.** A send's foreground is over once the place's last
  hook that bounds a send — a stop, a failure or a submit — is a stop or a failure stamped after the send's
  prompt went in, and the record's last line of the conversation is a send's end, a notice queued or taken up
  inside a send passed over, with no word handed over still queued. While Claude Code runs a shell command or
  a subagent in its own background, herdr can read its pane as working with nothing in the foreground; where
  the foreground is over, that reading is the background's, and the door reads the pane as at rest. So the
  round takes the send's answer as its draft at once, and the receiver's draft process runs on it as on any
  draft (the receiver's `docs/drafting.md`).
- **What is read as the answer written** is that stop. The `Stop` hook is handed `background_tasks`, every task
  of the session with its id, type, status and description (measured), and a stop naming tasks still running
  ends the send as any stop does: no line that carries its background apart holds a stop on it. Such a stop
  can still be held for a turn that moved work and recorded nothing (「What a resident send reads」).
- **The draft process's later sends go into the same session while the work runs.** Before a send goes in,
  the door waits for the foreground to rest as above rather than for the pane's working to clear: a send the
  program opened on a notice is waited out, since its stop comes in moments, and a background task is never
  waited on. With the main conversation selected, Claude Code takes a prompt typed while its background
  subagent works and answers it in the main conversation (measured).
- **The screen addresses the main conversation before anything is typed.** Claude Code lists its background
  agents under its input, and an agent opened from that list takes the input: the box reads
  `Message @<agent>…`, and a prompt typed there goes to the agent as the user's message resuming it, never to
  the conversation (measured, and seen live). An Escape there stops the agent rather than leaving it
  (measured). So before a send's prompt and before words pushed into a send, the door reads the screen; where
  the input addresses an agent it opens the list and takes its main row, reading the screen after each key —
  `Down` from an agent's view lands the list's cursor on the main row (measured), `Up` moves it there from
  lower, and `Enter` takes it. Where the screen still addresses an agent after its steps, the send ends
  blocked with the screen kept, and nothing is typed. The screen's words and the keys are Claude Code's, kept
  in `policy/door-words.toml`.
- **A send of the process and a notice landing in it are kept apart.** A background task's finished notice
  opens a send of the program's own once the send going has ended (measured), or is taken up inside a send
  still working. Every round of such a line is read with notices apart (「Words that arrive while a send is
  working」): a send the program opened on a notice is no round's — the round owes it nothing, waits for none
  and takes no answer from it — and a notice still queued is no word the round handed over. A notice taken up
  inside a round's send is read by the model there; the chat manual tells the supervisor to answer in a round
  only what that round asks, since the notice reaches its own room as below.
- **A notice's submit is no person's line.** A submit whose prompt opens on `<task-notification>` opens no
  person's send in the place, and on a line that composes typed lines it is handed no composition.
- **A notice's submit is handed no word on what the notice is,** on any line: the system prompt of each line that
  receives one says it once (the worker's rules, the chat's page).
- **The launch is written down with its room.** On a line that carries its background apart, the stop hook
  appends to the place's background record, `background.jsonl`, each task its stop names running that the
  record does not hold yet, under the run standing in the place: the task's id, kind and description, its
  command where it is a shell, the room and agent of the run (`BMO_RUN_CHAT`, `BMO_RUN_AGENT`), the run, the
  session and its record, and when. A task first named at the stop of a person's send, or of a run that names
  no room, is written with no room. The submit hook appends each notice it is handed beside them: the task,
  the status, the summary, the result and the output file.
- **A notice the program takes up without a submit is read off its session record.** Claude Code queues a
  finished task's notice and may take it off the queue into a send still working, so no submit hands it over
  and the background record never holds it (measured: the queue's enqueue and remove stand in the session record
  within a moment of each other, and no submit follows). So the watch also reads each running task's session
  record, the one its launch names, as it grows, and a notice there naming the task with the status it ended on
  ends the task as one the submit hook wrote.
- **Work its program drops without any notice ends all the same.** A task the program kills on its own word ends
  with no notice anywhere (measured). Every stop names the session's tasks still running, so a task a later stop
  of its own session leaves out has ended; a notice can still come a moment after that stop, so the task is
  taken as ended only once `gone_seconds` (`policy/background-work.toml`) passed since the first stop that left it
  out and no notice came. Such work wakes no room: the program ended it itself, and the send that did so is where
  it was said.
- **The notice is carried to its room as a wake.** Agency's server reads every supervisor's background record
  every `look_seconds` (`policy/background-work.toml`). A task launched under a room whose notice ended it —
  `completed`, `failed`, `killed` or `stopped` — is told once to that room: the receiver's `POST /instructions`
  is handed, through agency's outbox, an order for the supervisor in the room under the sort `background` and
  the kind `background-ended:<task>`, with cause `reply`, carrying the work's kind, description and launch
  time, the status, the result cut to `result_chars` and the output file. The receiver opens the supervisor's send in that room on it (the receiver's `docs/api.md`, 「Instructions」), and what the supervisor answers goes
  out there through the draft process. A notice that ends nothing, such as one saying a task was resumed,
  tells nothing, and a task told is told once whatever later notice comes for it. A task with no room keeps
  the rule every notice had: it opens a send no round carries.
- **While it runs, it is read as room state.** `GET /background-work` answers every task with its room that no
  notice, stop, loss or drop has ended and the watch has not settled, and each look that first reads a task
  running, or finds it over, publishes
  `background-work.created` or `background-work.ended` (`docs/api.md`, 「background-work」), so a screen of the
  room stands the work from the send's end until its wake.
- **Work lost with its program is told once.** The work lives only inside the program. A task with a room
  whose notice never came while its program is gone — the place names no program alive, or one started after
  the task was launched, which is a program ended, stood afresh or stood again on another command — is told
  to its room once as lost, under the kind `background-lost:<task>`, and never told again.
- **A stop ends it.** A stop of a send on such a line (「Stopping, falling back and standing up again」) ends
  the send as a chat round's stop does, and then, within `stop_bound_seconds`, the background work its
  program still runs, as the last stop the place recorded names it. Where a subagent is among it, the program
  itself is ended, which ends its subagents and its shells with it (measured for shells), and the next send
  stands it again on the same session; where it is shells alone, their processes are ended and the program
  stays. Either way every process of the program's tree that began with a task and still stands is signalled,
  SIGTERM and then SIGKILL past `stop_grace_ms`. The stop's note names each task it ended, and each with a
  room is told to its room once as lost, a stop's reason given. On a place standing on a node, the program's
  end through the node's link is what reaches the work.
- **One task is stopped from outside a send, and its output read.** A screen of the room stops one task of the
  list on its own (`docs/api.md`, 「background-work」) through the same ending a send's stop uses: the task is
  written down as stopped first, so its room is told of the stop once. A shell on a place standing on this
  machine is ended alone, its own processes and those they began, and the program stays. Any other task, and any
  task on a place standing on a node, is reached only by ending the program, which takes every task of the place
  with it: each of them is written down as stopped, the program is ended and the processes of its tree still
  standing after it are ended, and its loop stands it again on the same session. Such a stop is refused while
  agency carries a send in the program, so it never cuts a round. What a task wrote is read from the end of its
  own file: a shell's output file, under the program's temporary folder and the task's session, or a subagent's
  own record beside the session's, rendered as the text its model wrote and a line for each call.
- **Its calls are held to the call clock.** A background shell of the program, and a shell call or a
  background shell of a background subagent, read off the subagent's own record beside the session's, is a
  call as 「A run's tool calls are held to a clock」 reads one: its processes are those of the program's tree
  that began with it and that its command names. Agency's server reads them every look and, as a supervisor's
  call opens no ask, cuts one by signalling its processes where it is past the clock's minimum and for the
  stall its processes have burned no processor time, begun no process and written no output, or where it has
  written no output and stood idle across the silent window, under the idle share, the time its processes waited for a
  processor counted with the time they ran, as a command silent and idle is judged below: a wait that only polls.
  The task's notice then ends it, and the wake carried to its room names each cut and why. A call that keeps
  burning processor time, a long search among them, or whose output keeps growing, a check that says once a
  minute that a step placed on another machine still runs, is never cut. On a place standing on a node no
  process is read here, and the clock reaches nothing there.
- **The session is free for the next round.** A round ends at its own send's stop and a notice's send is no
  round's, so a supervisor takes its next round as soon as its answer is handed over, whatever its program's
  background still runs.

### Words for a running job

A job is the owner's work in progress, and what he or its orderer says of it while it runs, by a word or by a
note on its item, belongs to that work until the job ends. So a job's words are kept until a send of the job
takes them, however the job stands when they arrive.

- **Its orderer says them, whoever launched the job.** A job keeps the supervisor that ordered its item on its row
  as its launch writes the row: the one the item's `ordered-by` label names, else the supervisor of the item's
  account, the item's `requesterName` where that names a supervisor of the account, of one room or not, else the
  first by name of the account's supervisors that answer any room. Its `holderName` names whoever started
  its program, which is the seat itself for a launch the ordered take carried out (`「A free seat asks for the top
  item of its place」`). The orderer is the one whose words the job takes, whose brain its run reads
  (`docs/agent-roles.md`, 「The bundles」), whose reading attaches to its first prompt and whose account its
  program acts as (`docs/agent-ownership.md`, 「What the supervisor's row carries」); the holder is the one whose
  seat, road and supply carry the run. A job for which neither yields a supervisor stands as its holder,
  whose account counts only where the holder is itself a supervisor.
- **A job is addressed by itself or by any of its sends' sessions.** Its sends each start and end a session of
  their own, and a send may be picked up by the next server across agency's restart, so a session id names the
  job it ran a send of rather than a session this process must hold: words to it while the job is `starting`,
  `running` or `reviewing` take the job's road, and only a job that has ended refuses them as ended
  (`docs/api.md`, 「assignments and jobs」, 「Words and notes for a running job」). Each session a send of the job
  starts is recorded against the job as it starts, and a session id names one session across agency's restarts
  (`docs/sessions.md`, 「A restart hands the session over」), so a word reaches the job it was said to; where an
  id was given twice by processes before that, a job that runs is the one it names.
- **A note added to the job's item is a word of its orderer's.** The minute pass that reads the job service's
  events (「An item's change is told to its orderer」 below) reads `note.created` too, and a note on the item of a
  job that runs is handed to that job behind a line naming it a note of the item, with who added it
  (`policy/worker-words.toml`, `[job]`). The line says whether it came while a stage is under way or, a stage that
  is not examined, while the job's send settles the plan; what a note does not widen stands in the worker's rules.
  A note the job's own send wrote — its worker's or its agent's
  name as the note's actor — and the job service's own record are not handed back to it, nor is a note the item
  held before the job launched: a job is launched on its item's goal, and words written on
  the item earlier are its orderer's record, not a word for that work; and nor is a handoff note,
  which the send that goes on opens with already (`docs/sessions.md`, 「The handoff a job's session leaves」). The note is kept before
  the pass moves its cursor past the event, so a restart between the two hands it again, and it is kept once.
- **Kept first, offered after.** Every word for a job, said or noted, is written to the store's `job_words`
  before anything is tried, and marked handed only once a send of the job took it; a send that did not take it
  leaves it unmarked. So no word is lost to a send ending, a review between stages, a seat or a road waited
  for, or a restart.
- **The send working now takes them at its next look,** in the order they were kept, by the same door a room's
  batch goes through (「Words that arrive while a send is working」 above), where its provider takes words
  mid-send. A program at rest takes them too: the word reaches a job resting on background work while that
  work still runs, which is the whole point of a word that asks the job to stop it, and the round goes on
  counting that work as before. A send picked up across a restart
  listens the same way: each word offered is typed into it as the live door would type it.
- **A word a look cannot put in is answered by that look,** and stays kept: waiting where the send stands on a
  person's answer, kept where it does not, either way saying when the word will be taken. The minute pass
  offers what stayed kept to the next look that can take it, so it reaches the send rather than waiting for
  the next.
- **Any later send of the job carries what is still kept,** behind its own prompt and one paragraph saying these
  are the job's words that arrived while no send of it took them: its first send after a wait, the next stage
  handed over, a question of its review or a rework (`docs/job-review.md`, 「The sends the review asks for」). A send that goes out again on another road because its own stopped answering carries them again; a send that
  went out and ended marks them handed.
- **A word goes into the send in English.** It is kept as said, and translated into the worker's language
  each time it is offered or carried, or goes in as said under a mark where no translation came back in time
  (`docs/worker-language.md`, 「What agency translates on the way in」).
- **A note of the verification reaches the close as well.** A note on the job's item that a send of the
  verification took is carried again behind the close's instruction (`docs/job-review.md`, 「The close's send」).
- **The record and the report.** Each word stands in the job's log as said, a `prompt` line named `word`, with a
  `note` line saying whether a send took it, it waits on a person's answer or it was kept, and a line as a later send takes what was kept; the job's report ends with them (「Words that arrive while a send is working」
  above).
- **A word's outcome is written once while it stands.** The minute pass offers what stayed kept again and again,
  so a `note` line is written for a word only where its outcome — taken, waiting or kept — differs from the one
  last written for it. The last one is kept on the word's row (`job_words.told`), so a restart writes no repeat,
  and the same rule holds for the word said now and for each earlier word the same offer reached.

### Words said to a worker

- **A word to a worker is said by its repository,** `POST /repositories/{repositoryName}/words`
  (`docs/api.md`, 「repositories, prefix-checks and room-holdings」). It is the owner's alone.
- **Where a job runs in one of the repository's checkouts,** the word is the job's (「Words for a running
  job」 above): into its send at its next look, as a room's batch does, or kept for its next send, and the
  job's log and report keep it.
- **Where no job runs there, the word is carried in a send of its own** on the session the worker role
  keeps at the checkout: the worker line's program, on the model the worker role's order names on Claude Code
  (the repository's pin where it pins one), on a session its role keeps there resumed while valid and opened
  afresh otherwise, one send at a time with a job's, under the checkout's agent lock. Its clock is
  `policy/worker-words.toml`'s, and a send that passes it is cut.
- **The words are written into the worker's log the moment they are said,** under a run of their own, so they
  stand on the screen whether or not a send has reached them yet. The answer, or what ended the send, stands
  under them, and what held them is written once for each reason the policy names. The route answers
  `started` before that send ends.
- **A worker pinned to another provider keeps them unsaid:** no send on that pin carries words from this
  machine, and the line written under them says the pin. A worker whose checkout is on a work node is refused,
  since no send of its own stands here.
- **Words said while the word's own send works go into it** at its next look, as any working send's do.
- **The command:** `bmo-agency run say <target> --words <text> [--file <path>]…`, its target
  `session:<sessionId>`, `job:<jobId>`, `repository:<name>` or `worker:<checkout>` (`docs/api.md`, the same
  section).

### Stopping, falling back and standing up again

- **Stop.** The one stop verb (「Stopping」) keeps its targets. A resident run is named by its
  execution id, and the reach is the surface's interrupt.
  - Claude Code's is Escape: the send stops within seconds and the session stays usable (measured),
    and the reader closes the row as a stop.
  - A job's stop, and its item moved to another coder, cut its send at once with the surface's interrupt,
    working or resting: Escape goes into the program and the send ends stopped, with no stop's words put in;
    a send whose answer was already finished is handed back with it instead. A stopped job's handoff is that
    answer, and otherwise written from its own record (`docs/sessions.md`, 「The handoff a job's session
    leaves」). A tool call that has stopped making progress is stopped on the stop; a send that has not ended
    within its stop bound is likewise cut. A chat round has no work of its own to wind down and is interrupted
    at once.
  - A surface with no measured interrupt ends the program, and the loop starts it again on the same
    session.
  - A stop never closes a supervisor's resident pane; a run's own pane closes once its run has ended.
- **A send that ends its program** — the interrupt of a surface with none measured, a reset, words
  left unsent in the box — sends its process a SIGTERM, here or through its node's link, and waits
  until the process is gone. Until then the place still names it and reads it
  alive, so whatever reads the place next — the next send, a reset watching for the program its loop
  starts after it — would take the program on its way out for the one standing.
- **Fallback.** A supervisor's send that moves to another provider moves the pane's program with it.
  The command changes, so the program is ended between sends and the next provider's program starts in
  the same pane, on that provider's session for the supervisor's scope (`docs/supervisors.md`, 「Where a
  supervisor's send runs」). While the supervisor runs on a provider with no surface, the pane stands as a
  host; coming back stands the resident program again. A role's run that moves goes out again on the next
  provider of its order, in a pane of its own (`docs/provider-order.md`, 「A road that fails」).
- **A supervisor's keepalive** is a send put into its resident program, and it is skipped while a send is
  working.
- **Fold** is the surface's fold typed into the program — `/compact` in Claude Code, which keeps the
  session id (measured), so its fold and its sends stand on one prefix.
- **A login change** is a command change: the program is started again on the new login between
  sends.
- **Standing up again.**
  - A supervisor's program that ends is started again by its loop in the same pane, resuming its
    session. A send it was running ends as a lost transport, never as an answer.
  - A pane that is gone — closed by a person, or taken by a herdr that died — is stood up again by the
    bot's heads' pass on attach and every ten minutes, and a send that finds it missing waits for
    that rather than opening a pane of its own.
  - **A place that will not stand is rebuilt, once per send.** A run waits for its program to come up
    however long that takes, and ends early only on what the place says. A program in a start loop or
    at rest has its pane closed and its start history and its rest cleared, and the workspace is stood
    again and waited on once more. A place is rebuilt at most once a minute, a loop met inside that minute waited out until it
    may be; a send whose program loops again after the rebuild ends as a transport failure naming why.
  - **A program that cannot be started at all is not waited for.** Where the head cannot start the
    program — its executable is not on the `PATH` it was handed, or is not runnable — the agent host
    writes into the place which program failed, when and why, naming the executable and that `PATH`,
    and counts the try as a start so the loop does not spin. A send waiting on that program reads the failure as soon
    as it is written for the program it asked for, and ends at once as `program_not_started` with that
    reason, rather than waiting on a program that will not come and a rebuild that would fail the same
    way.
- **A deployment** does not end a resident program by itself, since the program is not agency's code.
  Where a deployment changed the program's command — a prompt file composed into the chat's system
  prompt, a flag — the comparison before the next send finds it.

### A clock asks, it never cuts

```mermaid
flowchart TD
  A[run passes its clock] --> D[ask the supervisor: order in the owner's chat]
  D --> E{the supervisor answers}
  E -- keep --> F[watch on, ask again when the keep runs out]
  E -- cut --> G[stopped, the supervisor's call]
  E -- no answer yet --> H[the run goes on, the ask stands]
  D --> I[run ends on its own: ask withdrawn]
```

- **No run is cut on a clock.** A run ends when it finishes, when it fails on its own or when somebody
  stops it. A clock on a run only says when to ask about it. Two sends carry a hard bound of their own
  instead: a job's send, below, which holds an item and the queue behind it, and a supervisor's send, which
  holds every room it answers (`docs/supervisors.md`, 「A send's time bound」); a send the tool clock cannot
  reach must still not hold them for ever.
- **Which runs carry a clock.** A role's run, a chat round, a keepalive ping and a fold carry none. A
  voice run carries ten minutes for the speaking of its line, on this machine's card or a node; past it
  the clock asks. A job's tool call that has gone silent and idle is asked about the same way, its clock
  the call clock's silent window (「A run's tool calls are held to a clock」, below). A role's run and a
  chat round carry no clock of their own, but their tool calls are held to the call clock as a job's are, so
  a call that makes no progress is cut and the run goes on.
- **The mechanism is the run's, the policy its caller's.** A pane send, and a run that is one
  process or one call, may each be handed an overtime policy, asked each time the clock passes with
  the facts the run can say of itself — when it started, the clock, and its last sign of work: when
  it was and what it was. The policy answers either cut or the next moment to ask again, and the run
  goes on in between, so a run that ends on its own ends as it always does. A run handed no policy
  carries no clock. A policy that cannot answer leaves the run going, asked again once the clock's
  own length has passed.
- **The ask goes to the supervisor:**
  1. The ask is an order queued for the supervisor's session in the owner's private chat, carrying the facts:
     which agent and run it is and what it is doing, how long it has run, when it last did anything
     and what that was, and the clock with its length, and the steps of how it is judged and answered. Agency
     opens the ask on a run it carries and publishes it as `overtime-request.created` (`docs/api.md`,
     「Events」); the
     consumer holding the owner's chat queues the order, since agency sends nothing to a room.
  2. The supervisor decides alone — keep or cut — and never asks the owner. It answers an ask of agency's
     with `bmo-agency overtime`, which the event names, or `PATCH /overtime-requests/{requestId}`; a keep names how long,
     the clock's own length where it names none and two hours at most, and the run is asked about again
     when that runs out. A cut is the supervisor stopping the run. The run's door looks for the verdict
     every five seconds while the ask stands.
  3. A fault the supervisor sees in the run is filed as a TODO item and fixed by a job, as every change to the
     system is.
  4. Nothing is cut without a verdict. An ask with no answer — the supervisor resting, its session down,
     the order never delivered — stands for as long as the run goes, and the run goes on under it.
  5. A run that ends on its own while asked closes its ask as ended, published as
     `overtime-request.changed` so an order not yet delivered is withdrawn; a verdict given afterwards is
     refused as too late.
- **Every ask is a record.** A clocked run of agency's is a row of the store's `run_clocks` — its name,
  the name it runs under, its clock and when it started and ended — and each ask on it a row of
  `clock_asks`: the facts the order carried, the verdict, who gave it, why, and when (`docs/store.md`).
  A consumer reads a run's clock through `GET /runs/{runId}`: when its clock passes, and until when a
  keep on it stands. A run cut on one gives the clock and the supervisor's call as its failure's cause,
  which is what its room or the owner hears.
- **What waits behind a clocked run waits for its end.** A run is never cut for its clock, so whatever
  waits behind one — a voice node's asker — waits until the run ends, however long that is.

### A run's tool calls are held to a clock

A job's send, a send of every role's run the door carries on Claude Code's record — a worker ask, a co-work
branch and every other role session's send — and a supervisor's send run a program whose tool calls the send's collector reads off the record. A tool that blocks on a read or a write nothing will answer would
otherwise hold the send for ever, and with it the slot and the line behind a role's run, or every room a
supervisor answers, and no stop reaches a send held inside a call, so the call is held to a clock of its own
(`policy/tool-clock.toml`). It is one clock for all three: what follows holds for each alike, except where
it names a job.

- **What a role's run and a supervisor's send are held to.** The first rule below, the cut of a call with
  no process of its own and the stop's cut hold for them as they do for a job's send, and a role's run's
  program is given the same MCP idle window. The second rule's ask is a job's alone: its facts are the
  worker, the job and the item, and the supervisor judges it as a job's call. A role's run and a
  supervisor's send hold no job, so no ask is opened on their calls and nobody judges one: a call that
  goes silent and idle while it still begins processes runs on until it ends, or until whoever asked for
  the run, or the owner, stops it. The hard bound below is a job's; a supervisor's send is held to a bound of
  its own, which cuts it and leaves its words waiting for the room's next round (`docs/supervisors.md`, 「A send's time bound」).
- **Which roads it reads.** The clock reads the record of a Claude Code program the door carries. A run that
  goes out on another provider's road, in a place of its own, carries no call clock.

- **What a call owns.** A call's own processes are the part of the send program's process tree that began
  with the call, less the processes that stood before it: a shell the program started for the call and
  everything under it. A call's output is what its own processes write to the files their standard output
  and standard error stand on: the file the program hands a shell call, and a log a command sends its own
  output to. A call's progress is the processor time its tree has burned since it was last read, a process
  newly begun under it, and its output grown since it was last read.
- **A wait for a processor is time spent.** The time a tree waited to run is what its processes' counted waits
  grew by between two reads, or the whole span between them where one of its threads was ready to run at both.
  The kernel counts a wait only once it is over, and a process that ended between the reads takes its own with
  it, so a command starved on a busy machine is not read as idle. The first rule below counts neither.
- **Two rules hold a call that owns processes, read in this order:**
  1. **A call that has stopped making progress is stopped.** Past the call's minimum, a tree that burns no
     processor time, begins no process and writes no output for its stall is signalled: its processes get
     a polite end and then the kill. The program's tool then answers the model with a failed result, and
     the send goes on — the call is cut, not the send. A call that keeps burning processor time, a build or
     a test among them, is never touched by this rule however long it runs; neither is a call whose output
     keeps growing, such as a check that waits on a step run on another machine or on a line for a seat and
     says so in a waiting line every so often while its own processes here burn next to nothing; and
     neither is a call while the job's own work it waits on still moves (below): a wait on the job's own
     question sits in a read its answer ends, burning nothing until it comes.
  2. **A call that has gone silent and idle is asked about, not cut.** A wait that polls — a loop that
     sleeps and then runs a search or a process listing — begins a process on every pass, so the first
     rule reads it as work. Past the call's minimum, a call whose output has not grown for the silent
     window, and whose tree ran, or waited to run, under the idle share of one processor across that window, the time of
     the processes it has already reaped counted, has an overtime ask opened on it (「A clock asks, it
     never cuts」, above). The call runs on under the ask, and nothing cuts it but the supervisor's verdict.
     A call whose output keeps growing, or that keeps burning processor time, is never asked about, and
     neither is a call that waits on the job's own work while that work still moves (below).
- **A call that waits on the job's own work is neither asked about nor stopped while that work moves.** The
  work a job started stands outside the call that waits on it: a check or a close put in the background by
  an earlier call, polled by a loop that reads its log, or the job's own question to its supervisor. The
  silent window and the stall are then counted from the last moment the awaited work was seen moving, never
  from earlier, so the ask comes as it does for any silent call once that work has itself stood still for
  the window:
  - **Its own work in the background.** On every read of the tree, a call waits on such work where its
    command names, by its whole path, a regular file that a living process of the send program's tree, not
    one of the call's own, holds open for writing. Such work moves while that process lives, however
    quiet it is: a check whose steps run on another machine writes its log only as each step ends, and
    burns next to no processor time here meanwhile.
  - **Its own question.** A call that has gone silent and idle is not asked about while the job's item holds
    a question still waiting for its answer, `open` or `paused` in the job service: the job's ask wakes the
    supervisor on that question itself, and the supervisor is never asked whether to wait on its own
    answer. Once a call is found waiting on it, the question is read again on every read of the tree until
    the call has stood silent for the window since the question was last seen waiting; the call is then
    asked about as any silent call. A question that cannot be read holds nothing: the call is asked about
    as it would be with none.
  - **The question is read before any stall cut.** A wait on an answer burns nothing from its first
    moment, so its stall can fall due before it has been silent for the window, and a call under a keep is
    not handed over until the keep runs out. So before the first rule stops a call that owns processes,
    the send's caller is asked whether the job's item holds such a question; where it does, the call is
    found waiting on it then, as a silent call handed over would be, and is not stopped. The cut would end
    the job's `bmo job ask`, which reads any signal that ends it as the run told to stop and withdraws its
    question unanswered. A question's wait therefore ends only by its answer or by a real stop of the job:
    a stop, which cuts a blocked call as below, the supervisor's cut on an ask about the call, and the send's bound.
  - **What it leaves to the ask.** A wait whose command names its log only through a variable built in
    pieces, a relative path or a script file, and a wait on work outside the program's tree, are asked
    about as any silent call. A process that never ends holds a call that names its file until the send's
    hard bound (below).
- **The ask on a silent call.** It is a clocked run of its own, named for the call and standing under the send's run, so the send's run reads the clock and the keep on it; its clock is the silent window. The
  facts it carries are those the supervisor judges it by:
  - the worker, the job and the item the job works;
  - the call's tool and its command, flattened and cut to the ask's length, which says what it waits on;
  - when the call began, so how long it has run;
  - how long it has stood silent and idle, counted from the same moment the clock opened the ask by: its
    output's last growth, the call's start where it never did, or the last moment the job's own work it
    waited on was seen moving, whichever is later;
  - its last sign of work at that moment: where the job's own work it waited on is the later, what that
    work was — the file the job's own process wrote, or the item's question by its number — and when it
    was last seen moving or waiting; else the last line it wrote, or that it has written nothing;
  - the processor share its tree burned across the window.
- **What a verdict does to the call.** A keep holds it until the keep runs out; it is asked about again
  then only if it is still silent and idle, its window counted from its output's last growth or from the
  last moment the work it waits on was seen moving, whichever is later. A cut
  stops its processes as a stalled call's are, the program hands the model a failed result, and words
  are put into the working send saying the supervisor cut the call and why, so the model does not start
  the same wait again. An ask with no verdict stands while the call goes. A call that ends, and a send
  that ends, close the asks on its calls as ended. The first rule still holds a kept call: one that then
  burns no processor time and begins no process for its stall is stopped.
- **How the supervisor judges a silent call.** A wait the work genuinely hangs on — a testbed line, a
  deployment the run must wait on — is kept, with a length that names when to look again. A wait on
  another job's work, such as its close or its commit, or on an outside call that has stopped answering,
  is cut: what it waits on does not come while the call holds the send.
- **A call with no process of its own is cut too.** A call that waits inside the program — an HTTP call
  to an MCP server, a read or a write on a pipe — leaves nothing in the program's tree to read, so
  nothing says whether it works. A job's send and a role's run give the program the call clock's own bound
  as its MCP idle window (`CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT`, named by the provider's policy): a call
  that sends no response and no progress notification for it is aborted inside the program, which hands
  the model a failed result and goes on. A call the program's own idle window does not cover is cut by
  the door past the same bound: a line is put into the working send saying the call was cut, and the program
  ends the waiting call and hands the model a failed result.
  A program that does not take the words within the cut's grace is ended at a bound of its own: a job is
  marked stopped there as it is at its send's bound, so its item is released for a rerun, and a role's run
  ends stopped.
- **The lines are kept.** Each call's start is written with its pid and a one-line summary, a
  still-running line past its threshold and every interval after it, and its end with its duration and
  outcome. A cut is written as it happens, and so are an ask on a silent call and its verdict. The lines
  go to the run's log and the unit's own log, so a hang is readable while it is happening and after it.
- **A clock line carries its facts as fields.** In the run's log each such line is a `note` whose words
  are the sentence the unit's log keeps, and whose metadata holds `toolClock`, the facts the sentence was
  made of, so a reader draws the call rather than reading the sentence (`docs/api.md`, 「log-lines」):
  - `event`: `started`, `running` (a still-running line), `asked` (an ask opened on a silent call),
    `kept` (the supervisor kept it), `ask-failed` (the ask could not be put), `awaiting` (due for its stall
    but not stopped, since the job's own question still waits), `cut` or `ended`;
  - `call`, the call's id in the record, the same id its `tool` line carries as its `ref`; `tool`, the
    tool's name; `command`, the one-line summary; `pid`, the call's first process, null before it has one;
  - `elapsedMs`, how long the call had run when the line was written;
  - by event: `silentMs`, how long an asked call had been silent and idle, counted as its ask was; `keptMs`, how much longer a
    kept call is kept; `why`, why an ask failed or why the supervisor cut; `cut`, what cut the call —
    `no-progress`, `no-process`, `supervisor` or `stop`; `outcome`, how an ended call ended — `completed`,
    `failed` or `ended-with-send`.
- **A clock line written before the fields were kept is read into them.** The sentence is the unit's
  own, so the log's reads hand such a line the same `toolClock` read back out of its words, with no
  `call`, and with `pid` and `elapsedMs` null where its sentence never said them.
- **A stop cuts a blocked call.** A call that has burned no processor time for the stop's stall is
  stopped when the stop is read, so the stop reaches the send without waiting on the call; a send asked to
  end reads the stop words — commit, write the handoff, exit — at the next boundary, and a job's send is cut at
  once. A send that has not ended within the stop's bound is likewise ended by the surface's interrupt as a
  stop, so the item and the queue behind it are not held by a send that will not end.
- **A job's send has a hard bound until it answers.** A job's send past its bound that has not answered is
  cut and its item released: the job's stop mark is written with the bound's reason and the send interrupted,
  the send ends stopped, and the job's end reads the mark — written `stopped` with outcome `stopped`, its
  lease given back so the item is open for a rerun. The bound is generous, since the call clock is what
  catches a hang; it is a backstop for a send the call clock cannot see. Once the send has answered the bound
  holds it no more, however long its round rests on background work of its own: that rest is held by the
  asks about its commands, the stall notice and the round's wake and kill. A live send and a send picked up
  across a restart are held to the bound alike; a picked-up send read off its pane of its own, where no place
  holds its run, has the asks over its rest but no wake or kill.
- **A job's send that makes no progress is told to its orderer.** The call clock's rules judge one call at a
  time, and a call that waits on the job's own work in the background is held for as long as the writing
  process lives, however still it stands. So the same reads also keep one moment for the whole send, its last
  progress, and a job's send that has stood past it for the stall span (`policy/tool-clock.toml`, `[stall]`)
  while it still works is told to its item's orderer once, as `job-stalled` (「An item's change is told to its
  orderer」). It is a notice, never a cut: the send runs on as it would.
  - **What counts as progress.** Each read takes the record's new lines and the send's running calls as the
    clock reads them. Any of these moves the moment to the read: a line of the record the model wrote, a text,
    a tool call or a tool's result, unlike every one of the last few the send wrote; a subagent's own record
    grown; a running call's output grown with a last line unlike every one of the last few it wrote; a running
    call's tree running, or waiting to run, more than the idle share of one processor (the silent window's `idle_cpu_percent`)
    since the read before; and, for a call that waits on the job's own work in the background, the file that
    work writes grown with a last line unlike the last few, or the writing process's tree burning more than
    that share. Two lines are alike where they read the same once every run of digits is taken as one, so a
    wait that says it still waits every minute with a new count, and a poll the model makes again and again
    with the same answer, are no progress. A tool call is read by its tool and its input less the words it
    says of itself, its `description`, so the same command made again under new words is no progress. A process that merely lives, and one newly begun, are no progress:
    a poll begins one on every pass.
  - **A call made again and again is told in the send.** A job's send that makes the same tool call several
    times (`policy/tool-clock.toml`, `repeat_say`, five), each answered alike, in a row or among the job's latest
    sixty calls, so a loop cycling through several calls counts as one repeating a single call, is told so in the send
    itself, once a run, where its provider takes words while a send works: that the answer will not change, to
    read it and do something else or say what blocks it. A call is keyed by its tool and its input less its
    description, an answer as the stall reads lines, and each answer is tied to its own call, so calls made
    side by side count as themselves. A run that goes on to the stop count (`repeat_stop`, twenty) ends the
    job's send and stops the job, its reason the loop, so its end tells the orderer why: a loop the words did
    not break is no work going on. The count is the job's, not the send's: where its caller keeps one, the run
    of alike calls is kept between the job's sends and taken up again across a restart, so work spread over
    sends reaches the counts the same way one long send does, and it is let go when the job ends. The live send and a send picked up across a restart are held to this alike.
  - **Words put into a working send are kept in the record.** Every word the platform puts into a send from
    outside it — the alike-call telling, a cut call's words, and, on a send with no hook place, the
    reading-again words put in when the program compacted its session — is written to the run's record beside the fact that it went in, or beside the
    refusal that kept it out, so what a job was told stands in its record beside what it did. A word goes in
    behind a typed lead that says what it is (`policy/resident-run.toml`): `notice_lead` for a notice of agency's
    own, which asks for no work of its own (the reading-again words, a cut call's, the alike-call telling, a
    failing or looping background run), and `joined_lead` for words that add to the work under way. A chat's word
    takes no lead. The record tells a notice by that text alone: the lead, or a chat's line standing on a
    notice's words. The reading-again words are the `SessionStart` hook's to give: the hook of a compaction of
    the main conversation answers with them as added context, a chat line's as its one tagged line
    (`--chat-line`), so they stand ahead of the program's next request and open no send.
  - **When nothing is told.** While a call of the send stands under an overtime ask, a keep, or a wait on the
    job's own question, the supervisor already holds that wait, so no stall is told; one that outlasts them is
    told at the next read. While a picked-up send's program rests on work of its own that still goes, the send's
    clock tells no stall: the round is judged at rest (「A command the round rests on is held to the same clock」),
    and the send's span counts again once the program leaves that rest. A send picked up across a restart counts
    its last progress from the time of the record's last such line.
  - **What it carries.** The job, the item, the worker, how long the send has made no progress and since
    when, and what it waits on: each running call's tool and command, with the last lines (`[stall]`
    `lines`) of the file the job's own work writes where it waits on one, else of its own output; where no
    call runs, that the model's own send is what stands.
  - **Told once a stall.** The notice is kept while the stall lasts and withdrawn once the send makes progress
    again or ends, the lines that end the send counted as progress; a send that then stalls again is told again. A notice already owed for the item when a
    stall begins, as after a restart in the middle of one, is not told twice.
  - **Where it holds.** The sends the call clock reads, a live one and one picked up across a restart. A job
    whose send goes out on another provider's road is not watched for it. Where a program compacts its own
    session mid-send, its start hook hands it the words to read cited results again, and the send's record
    notes each compact boundary; only a send with no hook place has the words typed into it, once a boundary,
    and a line of the record says so where such a send takes no words mid-send.
- **A new job of an item ends the item's earlier live jobs.** A launch of an item stops every job of it
  still `starting`, `running` or `reviewing` (docs/api.md, 「assignments and jobs」): one job of an item
  works at a time, so a loop or a stalled job is never left running beside the job launched over it, and
  the stopped one ends told why it was stopped.
- **A send picked up across a restart is held to the same clock.** The send `run_pickup` attaches to
  reads its calls from the record its program writes and holds them to the same call clock, stop and
  bound. A blocked call is cut there as it is in the door, a silent and idle call is asked about and
  its verdict carried out the same way, a call with no process of its own is cut by the same words put
  into the send, and a send past its bound that has not answered is marked stopped and cut, so its item and
  assignment are released and the queue behind it moves. A picked-up job's send is cut at once when its job
  is stopped or moved, with the surface's interrupt, and handed back without waiting on what its
  program writes down, with the answer it had finished where there is one and stopped otherwise, its place and
  pane ended then; a picked-up send of no job still waits on the record.
  A role session's send and a supervisor's send picked up are held to the call clock and the stop the same
  way, with no ask, as their live sends are (the bound of an adopted send is `docs/sessions.md`, 「A restart
  hands the session over」). The words put into a room's send picked up — a cut
  call's, an alike call's, a resting command's cut or failing — are the same one lines on every line, a chat's
  tagged as its page reads them (「The order for putting in one send and waiting for it to end」, a chat's words
  are lines).
- **The clock's words name the fact alone,** one line each in `policy/tool-clock.toml`; what each calls for
  stands once in the reader's system prompt.

### A send no job holds that stands still is ended

A role session's send that no job holds has nobody to tell, so one that makes no progress is ended. A job's
send is only told, and a chat's and a conversation's are left alone.

- **Progress is what a job's stall reads** (above): a new record line not alike the last few, a subagent's
  record or an output grown, processor time, run or waited for, over the idle share.
- **Two spans** (`policy/tool-clock.toml`, `[stall]`): a shorter one while the program rests or stands on a
  question, counted from the later of its last progress and its coming to rest, and a longer one from the
  last progress while it works or waits on its own background work, since one long answer writes no line
  until it is whole. A program herdr gives no answer for is judged by the longer one. No send that moves is
  ended, however long it runs.
- **The end** is the program interrupted and the send ended `stalled`; it goes down no other road. An answer
  the record holds finished, with nothing of the round still going or coming, is handed back instead. While the
  send is still watched at work, whatever state the pane reads, finished means a closing line, or a last line of
  words whose `stop_reason` reads `end_turn` with no call or background work open; words of any other or no
  `stop_reason` end `stalled`. Once the program has come to rest, words with no call open are enough.
- **A send picked up across a restart** is judged the same. Calls it had in hand as it was taken up are
  counted from then, so their processes are sampled before they are judged. One whose program went away, or
  that no record names, ends `program-lost`. A stop's bound that cuts it hands back a finished answer too.
- **Where it holds.** The sends through a program's pane that the door and the pickup watch; a send on a
  provider read off its own inbox or rollout has no such clock.

### A command the round rests on is held to the same clock

A send that ends its answer while a shell of its own still runs leaves its round waiting: the program rests, the
record writes nothing, and the reads above stand idle, since they hold the calls a record leaves open and a
background command's call was answered the moment it moved. What the round waits on is therefore read on its own
terms, by the same numbers (`policy/tool-clock.toml`), on both roads that wait out a rest: the live round's watch
and a send picked up across a restart.

- **Which commands are read.** Each shell the round's record left running in its program's background that no
  notice has ended, found in the program's tree by the output file the program writes for the task. A subagent or
  a workflow the round launched is no command of this reading: each writes into a record of its own while it
  goes, and that record, read beside the send's on the same looks, is what says the round has moved. A place
  standing on a node runs its commands there, out of this machine's process tree: nothing of them is read here,
  and nothing is asked about.
- **What a person is told the round rests on.** Each look keeps the commands as the record names them — task,
  command line, the words its program gave it and the moment it moved into the background — beside the moment the
  round began to rest, whether or not the look reads a log yet; the job's `jobWaiting` of kind `background-work`
  is made of these (`docs/api.md`, 「assignments and jobs」), for any job whatever its item.
- **Which log it is told by.** The file a program keeps for a background task is rarely what its run writes: a
  runner put under the testbed writes a log of its own and leaves the task's file with the few bytes its wrapper
  echoed. So the reading takes the file the command's own tree holds open for writing that holds the most, which is
  the log a person has to open to judge the run, and falls back to the task's file where the tree writes no regular
  file. Of that log it keeps the moment it was last seen growing, its last lines and what the runner counted;
  the moments and the counts of that reading are kept again for the answer that tells what a job under way waits
  on (`docs/api.md`, 「assignments and jobs」), and the log's own path stands on this machine and is told to no
  reader elsewhere. The counts are read off the summary lines the lab's own runners print: Cargo's `test
  result:` line of a test target, Bun's and Node's `N pass` and `N fail`, and the testbed's suite line `N files:
  N ok, N failed`. A log holds the
  lines of the runners it wrapped beside its own, so the counts are summed over one shape alone, the one whose last
  line stands furthest down, which is the runner the log ends under. Where a log holds no line of any of these
  shapes nothing is said of counts: a run that prints none is no run with nothing failing.
- **A command gone silent and idle is asked about as a call is.** Past the call's minimum, a command whose output
  has not grown for the silent window and whose tree ran, or waited to run, under the idle share of one processor across it opens
  the same overtime ask on its orderer, kept, answered and re-asked the same way (「A clock asks, it never
  cuts」). The ask names it as the background command its resting run waits on, and carries the same facts: the
  command, how long it has run, how long it has stood silent and idle, what its last lines say, the share of one
  processor it burned, and the job's own work it waits on where it waits on any. Where the command's output reaches
  a log of its own, the ask names that log, the moment it last grew and what the runner counted: whether the run is
  answering anything is what the supervisor weighs, and silence alone says nothing of it. The ask closes with the
  step to take on it, in the same words as the notices below: read that log, then keep the run, cut it or tell the
  job what is wrong, and never the run's being alive by itself.
- **A round standing `blocked` is judged for stall by the same span,** so whoever ordered the work hears of a
  program waiting at a question of its own. Nothing the clock would put into the program is read there.
- **A command at rest is never cut by the clock.** A call the send works is stopped when its tree burns no
  processor time, begins no process and writes no output for its stall; nothing at rest is stopped so. Only a cut
  on its ask reaches a resting command: its processes are signalled, and words go into the resting program — which
  takes words while its round waits — saying the supervisor cut the command, that its notice will come or has
  come, and to read what it wrote rather than start the same wait again.
- **A wait whose own work still moves is left alone,** as in the foreground: where the command's line names, by
  its whole path, a file a living process of the program's tree writes, its window counts from the last read that
  saw that work alive. A command that names no such file, and a wait on work outside the program's tree, are asked
  about as any silent command.
- **A server the job merely keeps up is asked about by nobody.** A command whose processes hold a socket listened
  on — a dev server, a stand-in bot, a watcher the job leaves up — writes nothing and burns next to nothing once
  it is up, and its stillness is what keeping it up looks like. It opens no ask, however long it stands so; what
  the orderer is told of such a rest is the stall below. The reading that finds a listened socket is `lsof`'s own
  field output over that command's processes, which this repository already reads the same way for a checkout's
  dev server, and a reading that fails holds nothing: the command is asked about as any silent one.
- **A round that makes no progress is told as stalled,** the way a working send is (`[stall]` above): the same
  reads keep the round's last progress as one moment — a line of the record the model wrote, the command's own
  output grown with a new last line, its tree running or waiting to run over the idle share, and the file of the job's own work it
  waits on grown or the process writing it burning. A run that takes a turn at the machine (`[stall] turn_runs`,
  a check, a test or a close) standing under a command is progress for as long as it lives, unless the program
  stands `blocked`: it repeats one waiting line while it queues. A round standing past the span is told once to its
  item's orderer as `job-stalled`, carrying each command it waits on with how long it has run and what its own log
  holds, or with its last output lines where none of it could be read. It is a notice, never a cut. A stall the send's own clock told before the rest began is not told twice: the rest takes up that telling, and the first
  progress after it lets the notice go. Where a command of the round stands under an ask, a keep or
  a wait on the job's own question, the supervisor already holds that wait, so no stall is told.
- **A resting program's cache is kept while its command runs.** Where the model's last answer is within the pool's
  margin (`policy/pool-warm.toml`) of the cache lifetime its provider declares and not yet past it, the program is
  put one line (`[round]` `keep_warm_words`) to say what it waits for and go on resting, so the command's notice
  does not come to a conversation that must be written to the cache again. One rest is put it at most
  `keep_warm_times`, and a rest on none of the commands counted over counts anew. No chat send is put it, and
  nothing is put to a provider that declares no lifetime or to one that takes no words mid-send.
- **A run whose own log keeps failing is told before it ends.** A job resting on a run that counts failures is no
  stalled round and never looks one: its log grows, its tree burns processor time, and every reading above calls
  such a round healthy while it prints nothing but failures. So what the log counts is weighed as a fact of its own.
  Once a command's log reports failures its orderer is told so as `job-run-failing`, kept while that send stands and
  let go as it ends: the job, its item and its worker, the command and how long it has run, which log says so and
  when it last grew, its last lines and how many passed and failed. The resting program is put one line with the
  command, how long it has run, the counts and the log, and its rules say to open that log, judge whether the run
  can still tell it anything, and stop it where it cannot. Neither
  the notice nor the words ends the run: the orderer's word, or the program's own, does. The notice says that step
  too, so its reader is not left to guess what the counts are for. One command is told once
  over a send however far its failures go on growing, and two commands of one job are told apart because the
  notice's kind carries the task beside its item.
- **Its ask is closed as ended** once the command's notice comes, once the round is over, or once the send ends,
  so no orderer is left holding a question about work that finished.
- **The lines are kept.** A command first read at rest writes its start line with its pid, its age as the record
  named it and its command, and every ask, keep, cut and verdict line follows as the call clock writes them; the
  command's end is its notice's own line of the record, not a line of this clock.

### A check run again over a checkout that did not change

A send can hold its seat for hours over one check failing the same way: the call clock reads output that grows, a
resting run that burns processor time and a record that moves, and none of them asks whether the files the check
reads have changed. So each finished check of a job is kept (bmo-pipeline, `crates/jobs`).

- **What is kept.** Every shell command of a job's send that ends — one run in the send, whose record answers it, or
  one the round rested on, whose call retires — and that is a check: its runner counted cases in its output, or its
  command line holds a word `policy/job-checks.toml` names. Kept are its command, what it came to — the runner's
  counts, else whether its program counted it an error — and the state of every checkout the job holds, its own and
  those lent to it: the head, the time of the head's commit, and the files that differ from it or stand untracked
  with their sizes and times. A checkout git cannot answer about leaves the run uncounted, never counted as
  unchanged. A resting command carries no exit status the clock reads, so its outcome is what its log counted, read
  once more as the command retires: a runner prints its summary as it ends, after the last look found its
  processes standing, which is why a rested run's failures went unread while it ran. A command sent to the
  background is answered at once with its launch, which ends nothing: that answer is no run and no pass, and the run
  is kept once, when the round no longer rests on it. The round hands its finished commands over at every look —
  also where the program has woken on the command's notice or nothing of the round is going — and once more as the
  round ends, so a run is kept when it ends, not at some later rest.
- **The same check** is the command line before its first pipe, read the way the shell splits it, so a tail or a
  filter put behind a run is no other check, while another test file or another flag is.
- **When a job is marked.** Failed runs of one check count while the checkouts stay as they were; a checkout that
  changed begins every count again. At `looping_runs` failed runs spread over at least `looping_minutes` minutes the
  job is marked once: its item's orderer is told the standing notice `job-looping` with the command, how many runs,
  how many cases the last one failed, when the first began, when a checkout last changed and the checkouts as they
  stood; the send is put the same facts where its provider takes words mid-send; and the job's log keeps a line. The
  job is never stopped for it.
- **What clears it.** A checkout that changed, the marked check passing, or the send ending. The notice is
  withdrawn with the mark. What the job kept of its checks stands in its settings row, so a restart of agency does
  not lose the count, and goes with the send.
- **Where it is answered.** `jobLooping` (the command, `runs`, `failed`, `since` and `changedAt`) and `jobStalled`
  (`since`, the moment the send's progress stopped, which is the `job-stalled` notice's mark) stand beside
  `jobWaiting` on every read of a live job and on the item's state, each null where none stands.

### A stage that runs long is told while it runs

A stage that has worked past `first_minutes` is told to its orderer, a warning apart from the stage's target. Its
time is counted while it runs, so its orderer mends the cause then rather than auditing it afterwards (bmo-pipeline,
`crates/jobs`); the numbers, words and sentence are `policy/stage-time.toml`. Each stage of a job's pipeline has a
target of its own beside that, a `target` kind of `overrunLimits` that warns nobody: the job's report names it,
and past `far_over` times it names where most of the time went (`docs/job-review.md`, 「The record」).

- **What a stage is.** One ledger stage number; rework sent back to it adds to it. A run of the `close` or `final`
  step is counted apart, as `<stage>:<step>`.
- **What is counted.** Every `read_seconds` the pipeline reads the job's run waits (`docs/api.md`, 「run waits」)
  and adds the time passed to the first of these that fits: nothing, where no run is open or the job is held; the
  model, where it neither stands in a command nor rests, a check running in the background or not; the line,
  where a standing command is a check or a merge and everything of the checkout in the testbed's line waits; a
  check, where a standing command is one; nothing, where a standing command asks or borrows; the model, where the
  program rests with no background command, waiting on a subagent; else other commands. The standing commands
  are those the send stands in, or at rest every background command; a `wait` command is read as the background
  commands it waits for, and as itself where there is none. The four sum to the worked time, so time held for
  earlier work, a deployment or a seat is not in it. One reading counts at most `read_cap_seconds`, so a stretch
  the pipeline was not running is counted to that alone.
- **The steps' waits.** Apart from the four, every reading adds the time passed once for each step of the job's
  checks and merges that waits in the testbed's line, a check or merge running in the background while the model
  works among them; a step moved to another machine waits until its run starts there, and a held job adds
  nothing. Where steps wait side by side, this sum can exceed the worked time.
- **When it is told.** Once as the worked time passes `first_minutes`, once at `second_minutes`, then every
  `every_minutes`; a reading that passed several tells the largest alone. A run whose log still grows is told
  like any other.
- **What is told.** The notice `job-stage-long:<item>` with the event `job-stage-long:#<item>`, to the job's
  orderer: the job, the stage, the worked minutes, the four parts of them, the sum of the steps' waits, the
  longest runs and what runs now.
  Nothing is stopped or sent back for time alone. While overruns are watched this notice is not sent, and each
  threshold still passes, so none is owed late once the switch is off.

### A job or a deployment past its target time is warned of

While overruns are watched (`docs/api.md`, 「settings」), a job or a running deployment past the target time of a
kind of its work is warned of to its supervisors. Nothing is stopped or sent back for it.

- **What is measured.** A job's stage is its worked time on one stage; a command is the time since it began,
  its wait in the testbed's line included, under the job's first checkout's repository. A held job measures
  nothing. While a question about a run past its time is open for one of the job's runs, no command kind opens.
  A deployment is the time since its first stage, and its `check` or `build` stage under way the time since that
  stage began.
- **One open row a job and a deployment.** A kind newly past its time joins the open row and is told at once;
  once somebody has closed a row, each of its kinds opens again only after its limit has passed from the
  closing.
- **What is told.** A warning under `job-overrun:<row>`: the times past their limits, what runs with its time run
  and waited, where the time went, the tests that ran long, what failed and came back, the runs ahead in the
  testbed's lines with their long tests, the fixes already filed for the same kind and repository, and the
  records to read. A part the testbed does not tell is left out.
- **Told again until closed,** every `retell_minutes` with what stands then, the job or the deployment ended or
  not.
- **The switch off closes every open row** and drops the warnings not yet taken; one the receiver already took
  stays.

### What standing costs

Measured on this machine: two resident programs stood up in throwaway workspaces, a chat line's and a
worker line's, both on Sonnet 5 at low effort, with the machine read before they stood and while both did.
A worker line's program stands in a pane only while a send of its own is being put there; only a
supervisor's stands for good (「What stands」 below).

- **What stands.** One resident program per supervisor stands for good; every run of a role adds one
  pane and one workspace while it goes, and takes them away as it ends.
- **Panes.** One pane and one workspace per resident program, and nothing more: standing the two added
  two workspaces and two panes to the machine (29 → 31 workspaces, 33 → 35 panes), and the job sends,
  the keepalives, the fold and the stop that followed opened no pane and closed none. There is no
  shell tab. Taking the two away brought the machine back to 29 and 33.
- **Processes.** A supervisor's pane holds two processes: the pane's loop and the program, which
  the head became. Its tools are served by the one tool host (`mcp-host.md`) and its head's
  decisions made by the one agent host, so neither adds a process per pane.
- **Memory, per program, measured as each pane's process tree:**

  | Process | Chat (after one round) | Worker line (after five sends) |
  |---|---|---|
  | The pane's loop | 1,896 kB | 1,892 kB |
  | The Claude Code program | 273,620 kB | 343,388 kB |

  - An idle Claude Code program held 377,224 kB when measured alone, and the eight standing on the
    machine at the time held 319–387 MB each. An idle Codex program holds 116–200 MB.
  - What the agent host and the tool host hold together for every pane is read by
    `bmo-agency machine memory` (「What each program holds」, `rust-migration.md`
    「The target」).
  - So each resident supervisor on Claude Code holds about 270 MB at the chat's footprint, and each
    run of the worker line about 340 MB while it goes, against 33 GB available of 49 GB; how many runs
    go at once is bounded by the roles' caps (`docs/role-slots.md`, 「The cap」) and the machine's room
    (「Room on the machine」).
- **Standing up again, measured.**
  - A program killed outright was started again by its pane's loop in 1.5 seconds, in the same pane, on
    `--resume` of the session it had, and it answered its next send.
  - A pane closed from herdr takes its workspace with it when it is the only pane, and the hangup
    ends the program and its loop. The standing workspace was stood up again and the program was
    back in under a second, on `--resume` of the same session. Its next keepalive read 31,675 of its
    35,721 prompt tokens from cache.
- **Cache.** Moving a line to the interactive program moves its prefix once (「The cache prefix」): the
  chat's session is written again in full on its first resident send. After that the sends read it:
  the second and third sends into the measured worker line's program read 34,476 tokens from cache and
  wrote 60.

### The host

The agent host, `agent-host`, is one Rust process per data root that runs every structured execution
of every agent — a runner's coordinator, a stand-in's run on Codex or OpenRouter, a call on a provider
with no surface — and answers every head pane (「One standing pane per supervisor」).

```mermaid
flowchart TD
  Launcher[Launcher in the bot] -->|envelope + inbox pointer| Host[agent-host]
  Head[pane-head] -->|what do I become| Host
  Host -->|spawns, then forgets| Sup[supervisor per execution]
  Sup --> Child[the execution's program]
  Collector[Collector in the launcher] -->|reads stdout, outcome| Env[(envelope)]
  Sup --> Env
  Host -->|began, ended, resting| View[(agent's view file)]
  Collector -->|progress lines| View
```

- **Where it runs.** The bot's own data root has its agent host under a user unit of its own,
  `bmo-agent-host.service`, restarted always, killing only its main process when it stops
  (`KillMode=process`), and leaving the unit standing when one of its processes is killed for memory
  (`OOMPolicy=continue`).
  - **The code it runs** is the deploy tree's binary. A script a room's session runs out of the
    source checkout reaches the same host through its socket rather than starting a second one.
  - **The claim.** The host takes its data root by creating a claim file exclusively, holding its
    process identity and the code revision it started on. A second host that finds a live claim ends
    at once. Launchers read the claim to know the host is up.
  - **Its socket** is under the data root's executions directory, and a head and a launcher speak to
    it there. The host binds it only once the claim is its own, and it is the last thing a starting
    host writes: a host that answers on it writes nothing more under the root until something is
    put in or asked.
- **A copy's host.** A run against a copy of the data root finds no live claim there, and its
  launcher starts that copy's agent host as a transient user unit with the same properties. Nothing
  stands a copy's agents up again and no pass tidies them (「What goes where」). A copy's host stands
  until its root is taken away (below), its claim is taken from it or its unit is stopped; how long it
  has had nothing to do ends nothing. The next run on a root whose host has ended starts a fresh one.
  The bot's own host stands for good.
- **Where it keeps its own.** Everything the host writes for itself stands in one directory,
  `agent-host/` under the data root's executions directory: the claim, the inbox, its record of what
  it took, and the agents' view files. The envelopes stand beside that directory, never inside it.
- **A data root taken away.** The host makes the executions directory and its own as it starts and
  never again: a view line or a head's record written later is made only below the executions
  directory still standing, so a root taken away while the host runs stays away. Every few seconds the host
  looks for the executions directory and its claim, and ends once either is gone.
- **The inbox.** A launcher puts an execution in by writing a pointer into the host's inbox, after the
  envelope is complete. The pointer is a small JSON object naming the agent the execution belongs
  to and the envelope's directory, written beside its final name and renamed into place. The host
  takes each pointer and removes it, and it accepts only:
  - a pointer that names an agent and an envelope;
  - an envelope standing directly in the data root's executions directory, under a plain name of
    letters, digits, `-` and `_`, that is not the host's own directory;
  - a name it is not already running. Any other pointer is dropped and nothing starts.
- **What it took is written down.** Before starting an envelope's supervisor the host records the
  envelope, its agent, its title and since when, and then the supervisor's identity. A host that
  starts on a data root reads that record first:
  - an envelope whose supervisor is still alive is watched as if this host had started it;
  - one taken but never handed to a supervisor is handed to one now, unless a supervisor already
    holds the envelope — one started by a host gone before it could write the supervisor down — which
    is then watched as above;
  - one whose outcome is published, whose envelope is gone or whose supervisor died is let go;
  - anything else in the record, such as a record left half written, is removed.
- **One supervisor per execution.** For each envelope the host starts a supervisor — the same binary
  under its `supervise` verb, a few megabytes — in a process group of its own, and forgets it. The
  supervisor does what one execution needs and nothing else:
  1. holds the envelope by creating its `supervisor` file exclusively, with its own identity, and ends
     at once, touching nothing, where another supervisor already holds it, so an envelope is never
     run twice;
  2. waits for the grant until it is written, and ends with no child where the cancel file, a signal
     to the supervisor or its collector's disappearance says not to start first;
  3. reads the store at the PostgreSQL address the envelope's policy names, read-only, for the
     provider order and the cancellation markers over the execution's ids, the same reading the
     launcher made, and refuses the child where either forbids it — a provider the stored order does
     not name counts as switched on;
     - the envelope's policy may carry the providers the bot's build knows, and the supervisor then
       reads the stored order exactly as the bot does: an order naming a provider outside them,
       naming one twice or leaving none on reads as every provider on;
  4. starts the child in a process group of its own and its guardian beside it, then writes its
     acknowledgement with the child and its own identity, and copies the child's output byte for byte into the envelope's output files;
  5. asks the child's group to stop — a SIGTERM, once — on the cancel file, a signal to the supervisor
     or its collector's disappearance, and waits for the leader to end however long its own ending
     takes; nothing forces it. Once the leader has ended the run is over, so whatever of its group is
     still standing is an orphan of it and is killed at once, and no descendant outlives it;
  6. publishes the outcome atomically once the output files are closed and no member of the child's
     group is left running: a kill lands when the kernel next runs its target, which on a busy machine
     is later than the signal, so the supervisor waits for the group to be gone rather than taking the
     signal for the death.
  - A guardian process holding a pipe from the supervisor kills the child's group if the supervisor
    itself is killed outright. It stands before the acknowledgement does, so a child anyone has been
    told of never outlives its supervisor.
- **A deployment kills no execution.** The unit restarts the host alone; every running supervisor and
  its child stand where they are and publish their own outcomes, and the new host reads the envelopes
  still running from its record of what it took. A host gone between a placement and its
  acknowledgement is noticed by the collector through the claim, and the launcher places the pointer
  again for the host now standing.
- **The view.** Each agent has a view file the head pane follows.
  - The host writes the lines it knows from the envelopes: an execution beginning, headed by the run's
    name, and between executions a resting line saying since when.
  - The collector, which reads the execution's output as it streams with the provider's own reader,
    writes the readable progress — the thinking, the tool calls, the answer — and, after its last read
    of the closed output, the end line. So a program that printed its whole answer and ended inside a
    second still shows it above its end, and the host never reads a provider's output format.
  - A detached execution has no collector, and its pane shows its beginning and its end, written by
    the host from the outcome; the model runs it starts are executions of their own and show their
    progress.
  - A detached execution that ends badly has the last few lines of its error stream written under its
    end line, each cut to a line's length. Its execution directory, where that stream is kept, is
    taken away once its row is closed, so the view is where the reason it gave stays readable.
  - The host keeps each view file to its last few hundred kilobytes, replacing it whole with its
    newest part so a follower reading it by name carries on.
  - An agent's view file is named for the agent under the host's `views/`, a name that is not a
    plain word hashed rather than trusted as a path.
- **Starting a host never touches herdr.** A launcher that finds no live claim on the bot's own root
  waits for the unit's host to come up and take the claim, however long the unit's restart takes; on a
  copy's root it starts the copy's host first, and fails the launch as a transport failure naming the
  agent host where that copy's unit could not be started or has ended without taking the claim. A
  launch whose run is cancelled while it waits stops waiting. Structured
  executions run with herdr down: only the panes that show them, and the resident programs, need it.
- **Liveness.** A collector asks whether the supervisor named by the start acknowledgement is alive,
  and before that whether the claim holder is. A supervisor gone before the outcome is published is a
  transport failure, never an answer.
- **Detached executions.** A runner's coordinator — a search, a browse, a briefing — is
  launched and left, and reports on its own. It is an execution with no owner: the launcher grants
  it before putting it in, nothing collects it, and a bot restart does not stop it. It carries an
  execution record whose root is the run's name, which is how the run reads as alive and how a
  stop reaches it; asked to stop, it is given whatever time its own salvage of what it has takes, and
  nothing forces it.
- **Herdr down costs the supervisors' programs and the roles' runs, not the host's executions.** With
  herdr unreachable no pane can be stood and no resident send put in, so a supervisor's send on a
  resident program and every role's run fail as transport failures; structured executions go on
  through the agent host. herdr runs as a `Restart=always` unit for
  the rest.
- **One process out of memory costs its own execution or pane.** The kernel's OOM killer takes one
  process at a time, and when the machine as a whole runs out it takes the largest. herdr's unit and
  the agent host's are both `OOMPolicy=continue`, so systemd leaves the rest of the unit standing
  where one of its processes was killed: the execution or the pane that process ran in loses it, and
  every other one goes on. The suite, the heaviest thing a pane starts, leaves herdr's unit for a
  scope of its own with a memory ceiling before it runs a file (`test-suite.md`, 「A fence of
  its own」).
- **herdr's unit holds what its panes start under a ceiling of the machine's memory.** Every program a
  pane runs, and every development server, browser or tool its run stands up, stays in herdr's unit, save
  what a shell command starts (「A command stands in a scope of its own」) and a live talk's program with what
  it starts (「A live talk's program stands in a scope of its own」), and
  the unit is held to 65% of the machine's memory, past which the kernel takes the largest process inside
  it at once, with at most 12 GB of swap. So however many servers the panes leave standing, they cost the
  largest of them, never the machine and the services beside them: a unit swapping without bound fills
  the machine's swap and stalls it whole, a unit with too little swap evicts its own running code near its
  ceiling until every pane stalls, and a unit held at a soft ceiling with its swap spent is throttled
  likewise, so the unit file sets no fixed soft ceiling: the memory pass sets one only while memory is short and
  raises it where it presses (「The background work's memory」).
- **Tests.** The agent host's own tests start its binary on a scratch data root and keep what the bun
  host's tests held: exact output bytes, executions side by side, a duplicate refused, a descendant
  left standing after its leader ended on a stop still killed, a leader that takes its time over a stop
  waited for, a collector gone before the grant starting nothing, cancellation and eligibility refusals, the
  policy re-read at the child's start, a collector that dies, the detached lifecycle, a supervisor
  killed outright and inbox pointer validation. Beside them, **a running
  execution survives a restart of the host:** the host is killed while a supervised child streams,
  the child's output and outcome arrive whole, and the new host adopts the envelope.

### Identity and launch handshake

Allocate a durable execution row before launch: unique execution ID, parent/root ID, attempt, the supervisor
or role it runs for, purpose, provider/model, optional session ID, timestamps, pane ID and terminal outcome.
Existing job/run rows remain business records; executions link to them rather than pretending each retry is
a separate job. Use a unique run token per physical execution; root identity and parent identity are
separate metadata, not duplicate run tokens. Running views join children to roots and show the current
attempt; stopping a root addresses its owned execution tree. Claim the launch identity atomically so
concurrent launches cannot create two executions for the same claim.

The row also names the supervisor it is for, among the keys that never change once written: the
supervisor whose program a resident send goes into, the supervisor whose host a run is left in, or,
where a host carries a run on a supervisor's behalf, that supervisor. A native child's row carries its
parent's. A role's run in a pane of its own names none. This is what a supervisor's removal finds its rows
by (`docs/supervisors.md`, 「Adding and removing a supervisor」); neither a root nor a place's
path says it.

The supervisor waits for the start grant until it is written. The launcher puts the execution into
its agent's host, records the host's pane as the execution's pane and then grants execution. A failed
placement, a cancellation before the grant or lost ownership — the collector's process gone — means no
model starts. The interactive path keeps
the equivalent handshake — the pane's metadata before the prompt — without altering Claude's
launch specification. Recheck #378 provider
eligibility at the actual child launch and prompt-delivery boundary after asynchronous waits
and lock acquisition. A denied launch records its reason and cleans private resources.

### Nested work

Repository-managed branches receive their own execution records, linked to the co-work task and
parent execution, take a slot of the task's role before launch, and run as runs of that role in a
pane of their own at the place they work in (`docs/role-slots.md`, 「A co-work branch」). New
search/browse side work enters through the same agency-owned dispatcher with the role it names;
it is not a native provider child and never inherits the parent model. Native Claude Code subagents
remain descendants of their actual herdr-hosted parent. On the worker line a native `Agent` call
starts its child inside the run's own program and takes no slot (`docs/agent-roles.md`, 「Subagents」);
on every other line a native creation request is refused. Represent each reported native child as
a child execution with its provider-native ID, parent, shared owning pane, purpose and lifecycle,
and render it in that pane's activity display and running state. A shared pane must be explicitly
identified as shared; do not claim a separate pane or session when the provider supplies neither.

Use provider lifecycle events/transcripts, not guessed process names. Capacity is granted before a
child starts — to the agency-owned dispatcher, or to the worker line's pre-call hook — and a native
request anywhere else is refused rather than counted. Parent completion cannot silently declare reported live
children successful: wait for terminal child evidence or end the parent as incomplete and
clean its owned descendants. If a provider lacks child observability, record that limitation
explicitly in the implementation verification matrix; missing evidence is not a passing
claim. Any native path found to escape the owning process tree must be repaired before
this work order can claim complete coverage.

### Web acquisition owned by a run

The run's session record in the tool host is the lifetime boundary for one run's direct cookie
jar and its isolated standard-Chrome fallback (`mcp-host.md`, 「What a record's tools keep」). The
Chrome process is not a model child and holds no role's slot. It is nevertheless owned
work: the web tools start it only after a classified direct refusal or JavaScript shell, keep its
temporary profile inside that run, and terminate and reap it when the record is revoked as its run
ends, on cancellation, signal, startup failure, and the host's own exit. An
execution is not cleanly finished while its owned Chrome or temporary profile remains.

The browser fallback uses a loopback DevTools endpoint and a fresh agency-owned profile. It never
attaches to a person's browser, transfers direct-request credentials, patches automation
fingerprints, solves a CAPTCHA, or treats a challenge screen as a result. Host admission happens
before both direct requests and browser navigation and refuses work only where the run's record has
been revoked. The detailed transport, refusal, and privacy contract is in
`web-access.md`.

### Completion, cancellation and loss

The supervisor publishes exit code, cancellation cause and output locations atomically before it exits. A
successful transport result still requires successful harness parsing. Collect a resident Claude send's
money from the status line and the session's `cost-state` when the session changes, a host child's from its
own output, and deduplicate usage once. Keep business completion and transport completion separate and
idempotent. An execution record that ended more than seven days ago is removed: every supervisor's send and
every role's run leaves one, and the job, run, usage and road rows are the business record that stays.
Reconciliation reads the open records and the envelopes still on disk, never the whole table. A resident
program on a work node is gone only on its node's word: a link that has told nothing lately, or a record
naming no pid, leaves it standing. A picked-up send whose program is gone after it wrote its answer's end is
handed back with that answer, wherever its place stands. Fallback
creates a new attempt only after the prior execution has terminated and released its resources. Herdr
transport failure is infrastructure failure, not a provider quota failure; never route around it by
launching an invisible process.

Cancellation uses the interactive adapter only where conversational stop is supported.
Structured children receive a termination signal and are waited on until their leader ends; what
of their owned process group is still standing then is killed at once. Pane closure, parent cancellation and supervisor
loss must not leave descendants or loopback bridges alive. A run in a pane of its own meets that through its run
group: whatever it started, in the group or escaped from it, is taken down the moment its program ends, by
the run's reaper, by the door at the run's end, and by the sweep (`docs/run-groups.md`). Retain output/outcome until the
collector acknowledges it; clean private envelopes afterwards and reconcile abandoned
attempts on startup. Do not delete completed business records.

### What a cancellation reaches, and how long it stands

A cancellation is one settings row per name it covers: the name it was asked for and every
execution that name owns. While a row stands, every launch under that name is refused.

- **A cancellation stands until it is taken back.** A stop of several runs at once takes its own back
  once the runs are gone; any other is taken back by whoever asked for the stop, through the control
  port, before a run of that name starts again (`docs/api.md`, 「executions」). An execution reads as
  cancelled while a row stands over its own name or over the name of an execution owning it.

- **A stop belongs to the run it was asked of, never to the place that run stands in.** A root is
  shared by every run of the same place — a work task's retries, which differ only in their closing
  number, and a task's own send — so it is never one of the names a
  cancellation covers. Every launch asks under its own execution id, its unit and the execution
  that owns it, which is what a cancellation does cover, and the next run of the same place
  launches as if no stop had been asked.

- **Each kind of run is reached by what can reach it.** A supervised child reads the cancel file
  its supervisor watches for. A send that is its own pane's process reads no such file at all, so
  it is asked over the channel like any run in a pane — by the execution's own id, which is the
  name that pane carries, and never by the unit whoever asked for the stop named.
- **A run already under way ends itself on meeting the marker.** The marker alone only refuses the
  next launch, so a send that kept working would be alive and unable to take any step that needs
  one. A supervised child is ended by its supervisor, which signals the child's group and publishes
  the ending into the envelope; the collector reads that ending, closes the row as a stop and
  raises the stop to whoever was waiting on the run, while the host the child stood in keeps its
  own pane standing and lists the run among the ones it has finished, said to have been stopped. A
  resident send is ended by the surface's interrupt, and the program and its pane stay standing
  for the next send (「Stopping, falling back and standing up again」). Either way the ending is a
  stop, which is not a failure and is not carried to another provider.
- **The marker is taken back.** It is the signal that ends one run, never a verdict about a name,
  and a marker left standing refuses its name for ever. Whoever asked for the stop drops every
  marker it wrote once the run it stopped is confirmed gone; every name it covers is its own, so no other
  run's row keeps one of them standing. A session's interrupt is such an asker too where it stands a stop, the one
  an owner's release of a slot puts to the send of the role session bound to it among them: the backend
  takes back the stop it put to a send once that send's end has been handed back, so a later send
  sent under the same name is never refused for it. The queue's reconciliation, each minute, sweeps
  what is left: a marker raised more than an hour before goes whether or not anybody was there to drop
  it.
- **A row under a standing marker is not evidence of life.** The marker is the statement that the
  run must not be running; a row still open beneath one is reconciliation not having caught up, and
  a row whose process died without closing it would otherwise hold its marker for good. So neither
  the take-back nor the sweep waits on such a row.
- **A launch clears the names only it can be refused under.** A work task's next attempt runs under
  a unit name no run has carried before, so a marker standing on that name, or on the root its
  retries share, is left over from a stop nothing took back. The work order drops those before it
  launches the attempt, and a marker raised over a run still being wound down is never among them.

Herdr unreachability is unknown liveness, not an empty successful snapshot. Do not finish jobs
or release their checkout locks merely because a probe failed. A confirmed herdr restart or
missing execution after authoritative reconciliation records interruption; it does not
silently resume a model or replay side effects. Existing recovery policy decides subsequent
work from that terminal record. Running views expose unavailable/unknown status distinctly.

A resident send is one send of a program that outlives it, so neither the pane nor the program
going on says the send is going on. The send has ended when the program's own record says so — its
end line, the `Stop` or `StopFailure` hook, the interrupted marker, the program's error in the answer's place — and
its collector closes the row on that ending and leaves the pane and the program standing. The
program going away in the middle of a send ends the send as a lost transport: once herdr answers
that the pane is no longer there, or the program is gone from its place, the send has ended with no
answer. Herdr not answering at all is no evidence of anything, and the row stays open on that. The
three are kept apart wherever the question is asked: a record that ended the send, a program that
is gone, and a question nobody could answer.

- **A pane is gone only on herdr's own word, said several times.** A look that finds the pane
  missing from an agent list herdr answered asks again, a short gap apart, and the pane is gone
  only when three looks in a row are herdr answering a pane list without it. One answered look that
  still lists it, or one look herdr does not answer, is not gone.
- **Herdr not answering is waited out.** A call to herdr waits for its answer however long herdr
  takes; its end is the answer, a refused connection or one that closes. Herdr can stall for seconds
  under a burst of calls — dozens of workspaces moving at once — and every send on the machine asks it
  at the same moment, so a stall read as a gone pane would end them all together. A send whose look
  meets a socket that refuses or closes goes on reading its record and looks again.
- **A silence is written down where it begins and where it ends.** The send notes in the run's log
  the first look herdr does not answer, with why, and notes again at the first look it answers after
  that, with how long it was silent and what it answered about the pane. The newest line of a job
  therefore never stands on a silence that has already ended: the console's log and the quiet
  job's tell both read the newest line, and a recovered herdr is that line until the job writes
  another.
- **A silence ends nothing.** However long herdr answers none of a send's looks, the run waits:
  it ends when herdr answers again — the pane gone, the send's own end — or when it is stopped. A
  silence is never recorded as a pane gone, and the pane is left to the reconciliation's own three
  answers below. A send still waiting for its program to come to rest waits the same way, rather
  than resetting a program nobody has seen.
- **Every place that asks whether a pane is there asks it this way**: the send in a pane, the wait
  for a program to come to rest, the wait on a person's send, and the Codex resident send. The
  inbox send asks the process itself rather than herdr, so a stall of herdr never
  reaches it.

The collector cannot write anything at the moment it is killed, so what a killed collector leaves
must have been written in advance. A pane-path send therefore keeps an envelope of its own beside
the supervised path's, holding the identity — process id and start time — of the collector that
owns it, and publishes its outcome into that envelope when the send ends. This is what makes an
abnormal death legible afterwards: an envelope whose owner is gone with no outcome published is a
collector that died holding the row, and nothing inside that run will ever close it.

Reconciliation is what closes a row whose own collector did not. It closes one on evidence and
never on absence alone, and the evidence differs by what kind of run the row belongs to, which the
row itself says rather than being guessed from what happens to be on disk. A published outcome
closes the row whose envelope it was published into, on either of the two paths that keep one. A
supervised row closes as interrupted when its supervisor and its acknowledged process group are
both gone. A resident row whose envelope names an owner that is gone — a send whose collector
went down with agency's server restarting, among them — closes on the program's own word: as ended
where the program's hooks wrote a send's end in its place since the send began, a stop or the
failure a failed request ended it with, or as interrupted where the program the row names is gone
and its hooks wrote no end; while the program stands and has written no end, the send may still be
going and the row stays open. A row whose collector is gone closes as well when it never recorded a
pane at all: a collector killed in its launch window. A native child shares its parent's pane and has no pane, no
unit and no envelope of its own — it runs inside its parent's CLI and cannot outlive it — so what
ends it is its parent ending: once the parent row has closed, a child still open has ended too,
with its state left unknown because how it went is exactly what was never observed. A row that
a day after it began still has no start acknowledged in an envelope, no pane and no resident record
was never placed anywhere a run could stand: every launch has one of them within its launch window,
so such a row closes as interrupted. Where herdr does not answer, none of these fire and every row
stays open, since an unanswered question is not an absent pane.

### An interrupt ends no job's session

A job's session at rest is not a finished job: its round may be waiting on the notice of a check the job left
running in its own background, and a session ended there leaves that notice nowhere to go and the item held by
nobody. So a session's interrupt (`docs/api.md`, 「sessions」) never ends the session of a job that is still at
work.

- **Two things end a job's session: the job's stop and its item moved to another coder.** Both cut the job's send at once with the surface's interrupt, working or resting; a stopped job's handoff is the answer
  its send had already finished, and otherwise written from its own record (「The handoff a job's session leaves」
  in `docs/sessions.md`). Both write the job's stop mark before its
  run is cancelled.
- **The interrupt reads the job before it reaches the send.** The send of a run that is no job's, of a job that has
  ended, or of a job whose stop mark stands gets a stop over its run, as before. The send of a job still at work with
  no stop marked gets a cut in its place, and no cancellation is written for it.
- **A cut ends no session.** The door carrying the send reads it once and takes it back: a working send is cut by the
  surface's interrupt, as a person's escape cuts it, and the door reads the send on from there with no stop's words
  put in; a program resting on its round is left resting, the interrupt told to the job's run log, and the round goes
  on waiting on its notices. A cut no door read is dropped as the send's end is handed back. A send picked up after a
  restart is carried by no session's send, so no interrupt reaches it.
- **An owner's release of a slot is the end of the role session bound to it**, so its sends get a stop, never a cut;
  no job's session is bound to a slot that way.
- **The round's own end of a silent session is no interrupt.** A round resting past its bound puts a waking word into
  the program and ends the session only where the program still writes nothing after it (「Words that arrive while
  a send is working」, a notice that never goes into a send); the interrupt leaves that road as it is.

### No invisible fallback and compatibility

Agent launchRunUnit calls fail visibly when no host can take them, including thrown launch
errors. They close the run record and remove scratch files without consulting systemd.
Non-model utility callers (message delivery, audio conversion, briefing coordination and
watches) explicitly opt into legacy unit fallback; this permission is not inferred from an
agent name. The task launcher supervises only its coordinator; model work enters a host.
Failure settles the opened job/run and scratch files;
co-work launch failure also releases only the branch resources it actually acquired.
Pure coordinators may retain service supervision, but they may not invoke included models
outside herdr. Preserve legacy unit reads/stops for old executions during transition and
legitimate non-agent services. Do not remove systemd infrastructure indiscriminately.

### Structured transport implementation boundary

The `agent-host` crate is the host and the supervisor it starts for each execution, and the `pane-head`
crate is the head. The caller provides the private storage root, unique execution name and the agent it
belongs to. Directory creation claims the name exclusively. Placement in the host precedes the grant. Raw
output files and an atomic outcome carry results; an abort or timeout terminates the child process group.
Uncollected attempts retain private evidence for reconciliation rather than discarding it.

Transport tests start the real agent host binary on a scratch data root; they do not contact a live model
provider.

Structured and interactive attempts save archive execution records. Interactive records precede
CLI placement; metadata acknowledgement and the existing provider guard precede prompt delivery.
The CLI argv and environment remain unchanged. Reported native Claude tasks have child records
with `sharedPane: true`; these refer to their actual parent's pane, not fabricated new panes.
Unfinished native tasks retain unknown outcomes when their parent ends.

The structured supervisor independently reads the store's provider switch before
spawning, and the cancellation markers standing over the execution's own id and the names it runs
under, so a stop that lands before the execution's envelope exists still refuses the child as a stop. A launch handed no store address carries no policy, so only the launcher's check runs for it; the
independent check has a regression of its own against a scratch store. A private child-start acknowledgement tells a started child from
an empty wrapper that never started one. The supervisor stops its process group when its collecting process disappears, and a
pipe-owned guardian kills that group if the supervisor is abruptly killed. Root stop writes
cancellation markers for recorded descendants. Herdr attachment reconciles durable outcomes and
keeps missing terminal evidence unknown. Transport errors stop provider recovery; they are not
provider outages.

Task/co-work systemd units remain pure coordinators. Their included model invocations use the
pane adapters; the unit itself is not a model invocation. Utility fallback remains restricted to
explicit non-model callers. These are supervision choices, not exemptions for worker models.

### Provider and execution-family verification matrix

`fixture` means controlled commands or harness stand-ins, not a live provider call. The adapter's
four-provider byte test does not establish provider support for an otherwise unsupported line.

| Execution family | Claude Code | Codex | OpenRouter | Registry, no tools |
| --- | --- | --- | --- | --- |
| Supervisor sends: chat, keepalive, fold | Transcript, hook and status-line fixture | Rollout fixture; words mid-send and interrupt unmeasured | Terminal client fixture over a dsh ACP session; the session stands, no tokens recorded | Claude Code's transcript on a registered model, on the supervisor's scope's session |
| A role's run and co-work task | Pane fixture | Pane fixture; thread semantics retained | Pane fixture; the session stands in the terminal client's pane | Pane fixture; stateless |
| Search/browse | Pane fixture | Unsupported by harness | Unsupported by harness | Unsupported by harness |
| A role's session compaction | Pane fixture | Existing provider-specific compaction only | Existing provider-specific compaction only | Existing provider-specific compaction only |
| Native children | Request/start/notification reducer fixtures; external format and Claude Workflow branch coverage incomplete | Receiver-state reducer fixtures; installed CLI format coverage incomplete | Native tools disabled by the supervisor overlay; inapplicable | Native tools disabled by the supervisor overlay; inapplicable |

Original Stage 7 suite evidence was 3,899 passes and 13 skips. Stage 10's corrected suite
reported 3,904 passes and 13 skips, followed by additional targeted checks recorded under
the worker workbench's `379-repair-*` files. Each result supports its tested revision and
does not establish the broader native-child or coordinator lifecycle claims. Live publication checks have not run.
Native records represent emitted lifecycle evidence; they do not invent states for unreported provider work. A cancellation holds for the names it covers while it stands and prevents the stopped run's later fallback launches; 「What a cancellation reaches, and how long it stands」 above is what ends it. A stopped coordinator is waited on until it has collected what it can and ended; complete shutdown/resource-retention coverage remains unverified (build-4).

### Repairs and acceptance evidence

The implementation stages must cover the start-before-metadata race, duplicate run identity,
worker compaction and provider warming bypasses, included fallback transport, truthful
liveness on failed probes, owned descendant cleanup and final result collection. Tests use
controlled commands/fake sockets for short exits, large simultaneous stdout/stderr, metadata
failure, concurrent claims, cancellation, timeout, restart and fallback. Verify sessions,
usage and provider switches independently of transport success. Browser checks use the
standing isolated dev console; live publication checks verify actual panes and run records.

The search and browse runners put their runs in their agent's host first; a role's session compaction is the
fold typed into a run's program between its sends. Stateless dsh and the lack of automatic relaunch after
herdr restart are intentional semantics, not defects to repair by invention. The native Claude Workflow
gate-bypass claim is not established by fixture notifications alone.


## Why this channel exists

- **The old shape:** an agent's run took the prompt as one block, and input closed at that moment.
  So there was nothing to put into a running run from outside, and there was one means of control —
  stopping the unit, that is, killing it.
  - The unit is collected and gone, the job row it opened is closed by nobody, and the work is cut
    where it stood.
- **The trigger:** a running job that "stop and report on what you have so far" could not reach, so
  the unit had to be force-stopped — that is what made this channel.
- **The receiving side was always live.** The runner reads a run's output as it comes and streams it
  into the execution log and events, so the console follows what a running run does. The only thing
  missing was the putting-in side.

## herdr

herdr is a JSON-RPC server over a Unix domain socket. One request is one line, and a response is one
line too.

- **The socket** is `$XDG_CONFIG_HOME/herdr/herdr.sock`, defaulting to `~/.config/herdr/herdr.sock`.
  - A client socket (`herdr-client.sock`) stands beside it.
  - The only way to move the socket is `XDG_CONFIG_HOME` — there is no flag for the socket path alone,
    and `HERDR_CONFIG_PATH` moves the config file only, not the socket.
- **An agent on a work node stands in that node's herdr,** its session `bmo` forwarded here by the
  node's link to `nodes/<node>/herdr.sock` under the data root. The agent's home names that socket, so
  every call about the home and every send in it goes there, and pane and agent ids are always that
  herdr's (`docs/work-nodes.md`, 「The bot's side of a remote agent」). A node's herdr that does not
  answer is its link, never written down as this machine short of room, and a send there waits for it
  as a send here waits for its own herdr.
- **One request per connection.** Writing a second request on the same connection is cut with EPIPE.
  The exception is the one connection that sent `events.subscribe`, which the server keeps open and
  streams events on.
- **A request that never reached herdr is sent again**, three times at most over about two seconds.
  That is a connection refused or failing, or closed before the request line was written
  whole. herdr waits a few seconds for the line and drops a connection whose line never came, so a
  caller whose thread was held for that long finds its connection gone though herdr is well; one
  held moment does not fail a send. A request written whole is never sent twice, since herdr may
  have acted on it, and opening a pane twice opens two. Nor is one whose socket is not there at all:
  no herdr is there to take it, and a caller that falls back on a missing herdr does so at once.
- **A request line is at most 1 MiB** (1,048,576 bytes, measured on herdr 0.9.3 on 2026-10-13 on
  the operations machine): herdr drops a connection whose line runs past that, with nothing answered. The client
  refuses such a request itself as `too_large`, naming its size, and never sends it, since sending
  it again could not change the answer.
  - A send whose words are refused so ends at once as unsubmitted, the refusal its reason, rather than
    standing its program up again to be refused the same way.
  - Keeping a prompt under the cap is its writer's concern: a writer that hands a run documents
    bounds them by its own ceiling.
- **The server lives** even after the shell that started it ends.
- **Not every workspace is an agent's.** Each node of the node list has a workspace of its own, carrying
  the `node` token rather than the `agent` one and standing after every agent's; the bot stands those
  after every node check (`docs/work-nodes.md`, 「In herdr」).

### When herdr dies, what ran in front in that pane dies too

- A task writing a display every second was launched in a pane, and killing the server ran it about 7
  more seconds, then it stopped and the process was gone.
- So herdr itself is in a `Restart=always` unit. A revived herdr cannot revive a dead job, so this is
  a choice to bet a job's life on herdr, one the owner made knowing its price.

### herdr's own log is a file, and the unit carries it into the journal

- The server writes its log — every API request, every pane spawned, exited and closed — to
  `herdr-server.log` beside its socket, and nothing to its standard output or error. A unit that only
  ran the server would leave the journal with systemd's own lines.
- So the unit starts a follower of that file beside the server, in the same unit: the server's lines
  land in `journalctl --user -u herdr`, and the follower goes with the unit when it stops.
- Which request closed a pane, and which pane a launcher opened just before, are read there.

### A revived herdr revives the place but not the work

- **A first-starting server** answers with an empty `session.snapshot`, but restarting a standing
  service brings **workspaces, tabs and panes back with their ids and labels** — because the layout is
  recorded and rebuilt.
- **But inside that pane** there is only a freshly started shell and an empty screen; the original
  running process is gone (measured: the pre-restart pid was gone).
- **What does not come back is the token reported to the pane** — the `tokens` attached with
  `pane.report_metadata` were empty in the snapshot after a restart (measured). So the snapshot's label
  is trusted only as a human-readable name, and a run's name is not put in the label.

- **What tells the two apart is what herdr launched that pane with.**
  - `layout.export` returns the `command` for a pane launched by command, and answers with an empty
    `command` slot for a shell-only pane.
  - A rebuilt pane has its label back but no `command` — measured so.
  - Unlike guessing from the process, this is what the structure answers, so this is used.
  - Looking at the process actually gets it wrong: a pane launched by command has that command as its
    first process, so `pane.process_info`'s `foreground_process_group_id` **equals** `shell_pid` — no
    different from a shell-only pane.

## The channel

Three things are used.

- **Putting words in.** `agent.prompt` takes a target and text.
  - A `wait` object (`until`, `timeout_ms`) makes the RPC response itself block until it reaches that
    state — measured once at 2.1 seconds — so **it is not attached on the launch road**.
  - Launching and returning at once is this repository's principle, and the result is reported by the
    run itself.
- **Stopping.** A stop instruction is put in as words. The job takes it, commits, reports and reaches
  its own end. That is what differs from killing the unit. Only when words do not end it does
  `pane.close` stand behind them.
- **Watching.** The order to attach without missing an event is fixed.
  - Open `events.subscribe` on a separate connection, read the ack, buffer that stream while calling
    `session.snapshot` to install it, then apply the buffered events in order.
  - Measured: an event that slipped between the subscribe ack and the snapshot is not in the snapshot
    and comes into the buffered stream **exactly once**. Reversing the order loses what appeared in that
    window.

### Launching

Two calls do it. What launches into which workspace is set by "What goes where" below.

1. **`workspace.create`** — takes `cwd`, `env`, `label`, `focus`. There is no place to take a command
   here. Calling it makes one workspace, one tab and one pane running a shell together, and returns the
   workspace and tab ids.
2. **`layout.apply`** — giving `root` a `{type:"pane", command, cwd, env}` launches that argv **directly
   without a shell**.
   - Giving `tab_id` replaces that tab's content with it, so the shell pane from step 1 disappears and
     the workspace is left with one pane running the command.
   - Giving both `tab_id` and `workspace_id` is refused with `use either tab_id or workspace_id, not
     both`, and giving only `workspace_id` makes one more tab instead of replacing — then a shell pane
     remains and the workspace does not disappear even when the run ends.

- **Why giving argv directly beats typing into a shell** is more than no quoting needed.
  - When the command ends, that pane ends, and a workspace with only that pane **disappears with it** —
    measured: after the command ended, the `session.snapshot` workspace list was empty.
  - With another pane beside it, only the ended pane drops and the remaining pane fills the space.
  - Either way, the run's end is reflected in the picture with nothing to announce separately.
- `env` really reaches that process (measured: two `BMO_*` were in that process's environment), and
  `cwd` too. Measured: one `layout.apply` was 9.0ms.
- **A run in a pane of its own is launched through agency's run-group launcher:** the argv is the
  launcher, the run's name and record, and the program's own argv after it. The launcher puts itself into
  a control group of the run's own, records the run and starts its reaper, then replaces itself with the
  program, which keeps the pid and runs the line's argv and environment unchanged
  (`docs/run-groups.md`). A standing program's pane is launched with no launcher.

### A run's name is the pane's token

- Giving `pane.report_metadata` a `source` and `tokens` (`run` being the run's name) puts it in that
  pane's `PaneInfo.tokens`, and the `pane_updated` event carries the token too.
- **The label is for the human-readable name** — the workspace label in the sidebar, the pane label on
  the pane border in a tab with more than one pane, the tab label in the tab row (confirmed on screen by
  attaching the herdr TUI). With no pane label, the border shows `report_metadata`'s `title` instead.
- **Why the name is taken off the label into the token, three reasons:**
  1. A human-readable name cannot be the same as a systemd unit name.
  2. A revived herdr returns the label but not the token.
  3. **`pane.rename` and `workspace.report_metadata` emit no event** (measured — reflected in the
     snapshot but nothing comes to the subscription).
- The token is attached right after the `layout.apply` that puts the command in, so a run in those few
  milliseconds has no name. A pane that could not get its token is a run running nameless, so it is
  closed, and the launch returns as a failure.

### A label is not a mutex

- Making a workspace twice with the same label makes both. systemd refused a unit of the same name, so
  the name was the mutex, but a pane has none.
- So whatever must run only one per name asks first, before launching, whether something is already
  holding that name.

- **The name pointing at a pane is `pane_id`** (not `target`), and if missing or wrong is refused with
  `invalid request: missing field 'pane_id'`.

### Stopping

- **The bot stops one run at a time by naming it, never by finding its process.** Its one stop verb takes
  a stop target: a kind, and the id that kind is named by. The kind is what decides the reach, there is
  exactly one reach per kind, and nothing in the bot kills a pane's process or stops a unit with
  `systemctl` in its place.
  - **A chat send** is the bot's own run. It stands in no unit of its own, so the id is the
    execution's own, and the reach is the cancellation walked from that record. It stands in its
    supervisor's resident program and is interrupted by the surface's interrupt, and its collector
    closes the row as a stop on the interrupted marker.
  - **A runner and a job** each stand in a unit of their own, and the id is that unit's name. A
    run in a host is ended through the cancellation markers its execution records lead to, and its host
    signals its group and waits for its leader to end; a unit whose run is a send of a resident program
    is asked over the channel to stop and left to end its send (a job's send cut at once with the surface's
    interrupt, a role session's ended on the stop words), the program and its pane staying; a run in a
    pane of its own is asked the same way and waited on until it has ended, its pane never closed under it;
    a unit still standing once its run has ended is stopped as its own unit.
  - **A resident send is wound down by its own collector.** The collector reads the cancellation and
    interrupts a job's or chat send's program at once, or puts the stop words in for a role session's send and
    waits for it to end on them, so the unit whose coordinator holds that collector is not stopped under it: the
    coordinator ends on its own once the send has. Behind the collector the stop keeps a reach of its own for one
    event: where the collector is gone while the send's row is still open, the stop interrupts a chat send's
    program itself by its surface's interrupt, and leaves a job's send to the reconciliation closing its row on
    the program's record. The row a resident send opens says it is one, and names the program's record and the
    process the program was, which is what its collector and the reconciliation both close it on.
  - **A job stopped through agency's routes** — `PATCH /jobs/{jobId}`, and the supervisor's `stop_job`
    as its own call (`docs/api.md`, 「assignments and jobs」) — is the same cancellation of the job's
    run, read by the door carrying its send or by the pass that picked the send up across a restart: both cut
    the send at once with the surface's interrupt, working or resting, a blocked call cut, with no stop's
    words put in. A job whose program has come to rest while its round waits on background work of its own is
    not woken: the door ends the send stopped there at once. Shells the job left running are kept past the send,
    and its program killed (`docs/run-groups.md`, 「A job's background work kept past its end」). The route
    answers once the send has ended, so the
    job's checkout reads free, and takes the next launch, only when its run's program no longer carries the send.
  - **A work order** is named by its item, and the item's stop is its stop (the job unit's
    `work-orders.md`, 「The owner stops an item now」): it reaches every run the order holds, each by the reach that run's own kind
    has. A skipped or folded branch is stopped the same way.
  - **A subagent has no reach of its own.** It shares its parent's pane and has no unit, no envelope and
    no cancel file of its own, and it cannot outlive the parent — so a stop aimed at one is refused, and
    the refusal names the parent as the target to aim at instead.
- **Every row of the picture names its own stop.** The bot says per row what a stop on it is aimed at — a
  runner and a job by their unit, a chat send by the execution it opened, a subagent tile by the run it
  works inside — so no screen and no script works a target out of a row's shape, and the one place that
  decides which kind is reached by what stays the verb's. A row with nothing to aim at says so, and wears no
  stop.
- **Everything running stops on one call.** The owner's "stop every agent's running work" is the same verb asked
  of every target the picture names at that moment, walked in the order the picture stands them in — what
  stands apart first, the bot's own runs last, so the send that may be doing the asking is asked last of
  all. A subagent is never among them, since the run it lives in is, and a job's item is not either, since
  the job's own unit is. One target that cannot be stopped does not keep the rest going: a run that ended
  between the reading and the asking is the ordinary way that happens, so each refusal comes back beside
  what was stopped rather than ending the walk.
- **A refusal says what was refused.** A subagent's names the run to aim at instead and hands that target
  back, so a screen can offer it rather than only printing a sentence; a row already ended says so; a target
  naming nothing says that. No refusal is written in terms of which screen asked — what may be stopped is
  the run's own business, not the screen's.
- **A stop is asked before it is confirmed, and the answer says which of the two it got to.** Asking is the
  cancellation written and the pane told; confirming is the rows closed and the units gone, which happens
  after the asker has already answered. So a stop answers that it was asked, never that the run is already
  gone, and everything reading that answer says stopping until the run has ended.
- **Taking the marker back is the stop verb's own work, on every road.** 「What a cancellation reaches, and
  how long it stands」 above puts the take-back on whoever asked for the stop, and the asker is the verb —
  whichever kind it reached, and whether the word came from the console, from the shell or from the bot
  itself. It drops the markers it wrote once the run it stopped is confirmed gone. The reconciliation's sweep is the floor under
  that, not the road.
- **What a stopped run leaves.** Nothing a stop ends is a failure: the row closes as a stop, the road
  records a stop, the ending is not carried to another provider, and nothing is announced afterwards as a
  breakdown. A job holds its item, and a stopped work order's interrupted task returns to waiting
  (the job unit's `work-orders.md`, 「The owner stops an item now」). A runner salvages what its run wrote and returns that
  to the room it was working for; with nothing to salvage, the room gets one line saying the work was cut
  off with no result. A chat send stopped while it is answering leaves that same one line in the room it
  was answering, in the supervisor's own voice — the room watched it typing, so the room is what is told, and the
  owner hears nothing about a breakdown, because there was none. A watch is a promise as well as a run,
  so stopping its runner ends the watch itself: the record is ended before the unit goes, since a
  standing watch nobody holds is what the sweeper puts back in a run, and the chat that set it hears
  that the watch was stopped with nothing more coming.
- **A job reached by its unit is marked stopped before its unit is asked.** The mark carries the stop's
  reason — the `--why` a shell gave, or a line saying the run was stopped through the control API where
  none was given — and it is the same mark the owner's stop of an item writes (the job unit's
  `work-orders.md`, 「The owner stops an item now」). It stands in the store, so it holds across a restart of the bot: whoever closes
  the row reads it — the runner's own ending, or the dead-job sweep where the runner was taken down
  before it could write one — and the row closes as `stopped` with the reason in its report. The supervisor is told
  that ending once, as a stop; the chat gets no breakdown notice, no failure order is raised, and nothing
  is counted against the item's launches or attempts.
- **A job of an item stopped by its unit keeps counting as work until its run is gone.** Its item has not
  left the line, unlike an item's stop, so the job still holds its checkout, its slot and its item while the
  run winds down: a second run of the same item is never launched in another checkout beside the one going
  down.
- **A unit is more than one name.** What a unit collects can be standing in a pane under a name of its
  own — a job's own send stands in its run's pane, under its execution's id — so the
  program is reached through the cancellation's own walk of the execution records rather than by
  asking herdr for the unit's name. A stop that reached only the unit would take the collector away
  and leave the send in the program running with nobody reading it.
- **The asking outlives the coordinator, and nothing waits on it.** The words to commit, write the handoff
  and exit go into the pane from the bot rather than from whatever collects the send, and the pane is
  herdr's — so a coordinator stopped a moment later does not cut the run's own ending short, and the send ends on those words whether or not anything is left reading it; the pane and the program
  stay. What such a run loses is only the collecting of its report, which under a stop is not
  a report about work.
- **`pane.close`** sends SIGHUP to the process running in that pane and removes the pane — measured: a
  process that logs on HUP logged and ended. The hangup reaches only the pane's own session, so what the
  run started in a session of its own — a server put in the background, a browser's daemon — is ended by
  the run's group once the program has gone (`docs/run-groups.md`). A workspace with only that pane disappears with it, and in a
  fixed workspace only that pane drops. No stop uses it on a supervisor's pane, which the heads' pass
  would only stand up again.
- **`workspace.close`** also kills the processes in it but takes the head pane of a fixed workspace with
  it, so it is not used to end one run. It is the same place as `systemctl stop`ing a unit, and differs
  from a clean stop.

### agent_blocked is not a failure

When a target is already blocked, `agent.prompt` refuses without sending the input.

```
{"error":{"code":"agent_blocked","message":"agent w3:p1 is blocked and requires interactive input"}}
```

- The pane content before and after the refusal was identical to the character, so truly nothing goes in.
- This means a place a person must answer, and is not counted as a failure. Pushing it again returns the
  same refusal.
- A first interactive CLI in a new checkout stands up a "do you trust this folder" check and sits in that
  state, so this place **comes first at the launch moment, not while running**. The worker line answers
  that one check itself (below).

### Reading is done only over the socket

- Claude Code draws in the alternate screen, so no transcript stays in the host's scrollback —
  `pane.scroll` answers `max_offset_from_bottom: 0` even with plenty on screen.
- `pane.read`, whatever `source` is given, puts the whole transcript in `.result.read.text`.
- **Reading is always `.result.read.text`, and `pane.scroll` is not used.**

### The session record and usage are not squeezed out of the screen

An interactive run has no print-mode `result` frame, yet there is no scraping of screen text.

- **The session id is given in advance** with `--session-id <uuid>`. It is set, not recovered, so the
  location of that run's transcript file is known from the start. Measured: it really appears there, and
  the record's `sessionId` is the given uuid.
- **The transcript's folder is named after the working directory's real path.** Claude Code names its
  project folder after the directory it runs in as the system resolves it, every link followed, so a run
  started in a folder that is a link — the deployment's `deploy`, which points at the release it runs —
  writes under the release's own name; agency reads the record in the folder the real path names, and
  the folder a link's own name would give is none Claude Code writes. A program that must resume its
  session across releases therefore stands in a real folder of its own, the chat's agent home among them
  (`docs/sessions.md`, 「A restart hands the session over」).
- **Usage is read from that transcript.** Each assistant line of the record carries `message.usage`, with
  `cache_read_input_tokens`, `cache_creation_input_tokens`, `input_tokens` and `output_tokens` — the
  very values the print-mode `result` frame carried. The model name is in `message.model`, the effort in
  the record's `effort`.
- **One send is not one request.** Using a tool once sends two model requests in that send. So that send's
  usage is **the sum of every request in that send**, and the answer is **the last request's text**. A
  Claude Code subagent's lines come mixed into the same file with `isSidechain: true`, and what it wrote
  is that run's too, so it counts toward usage but is not read as the answer.
- **One request is not one line.** The CLI writes one response as one line per content block — a thinking
  line, a text line, a tool-call line — and attaches to each **the same `message.id` and the same
  `message.usage` for the whole response**. Measured: one ping's response was written as a thinking line
  and a text line, both with `cache_creation_input_tokens` 53544. Summing per line would count that
  request twice (107088). So usage is counted **once per `message.id`**, and the answer is the text blocks
  of the last response gathered.
- `--resume <session-id>` works interactively too, so continuing a worker session is unchanged.

- **Money by model is written when the session changes.** Response lines have no value. The split by
  model is in the `type: "cost-state"` line: `totalCostUSD` and per-model `modelUsage` (the four tokens
  and `costUSD`, including the title-making Haiku call) — the same thing the print-mode `result` frame's
  `modelUsage` was.
  - This line is written when the session changes. Measured: it was not in the record while sends ran
    in a live pane, `/cost` and `/compact` did not write it, and it appeared at `/clear` and as a pane
    closed, at `/exit` and on SIGTERM; an Escape that interrupts a send does not write it.
  - The value is **the whole session's cumulative total**, so a program started anew with `--resume`
    carries the earlier program's share too (measured: a job launched after a ping carried the ping's
    tokens).
  - **A send's money comes from the status line** (「What a resident send reads」): its running total
    after the send minus the total before it. The `cost-state` line settles the session's split by
    model when the session changes. Where the status line gave no reading, the send writes the tokens
    the response lines say, with no money.
- **The account windows are in the status line, not the transcript.** The `rate_limit` frame's figures
  are nowhere in the transcript, but the status line hands over `rate_limits.five_hour` and
  `rate_limits.seven_day`, each a used percentage and a reset time, once a request has been made; the
  call at startup has none (measured).
- **Agency keeps the windows a send reads.** The windows a send read — Claude Code's from the status
  line, Codex's from its rollout's `rate_limits` — are kept, each with its name, the fraction used, its
  reset and, where the provider says them, its length and the limit it belongs to, under the send's
  mode and the login that answered and the moment they were seen, replacing that slot's last reading.
  What any later decision reads of an account's windows it reads from that keeping
  (`docs/usage-windows.md`). A send that read no windows leaves the slot as it was.

- **The CLI's own error is written in the answer's place too.** When a request fails, the CLI writes its
  own words as an assistant line instead of the model's answer, with `isApiErrorMessage: true` (`model` is
  `<synthetic>`). Seen in this machine's records:
  - `You've hit your session limit · resets 8pm (Asia/Seoul)` — a limit (`error: rate_limit`)
  - `API Error: 529 Overloaded` (`server_error`)
  - a safeguard refusal (`invalid_request`)
  - a dropped login (`authentication_failed`)
  - So a last line like this means the send did not answer — reading a limit as a job's report would have
    the job produce the limit text as its report and end. This send ends `errored` carrying that text, and
    a limit is recognised by that text.

- **Backgrounded work is read by the launched answer and the finished notice.** The record has no frame
  announcing the start and end of background tasks and Claude workflows, and instead writes:
  - A backgrounding call **gets an answer at once**, and that answer says it went to the background: a
    Claude workflow `Workflow launched in background. Task ID: …`, a separately launched Claude Code
    subagent `Async agent launched successfully.`, a shell command `Command running in background with
    ID: …`, a long-running tool pushed back `moved to the background`. So whether a call has an answer does
    not tell whether it finished.
  - **The launch is the program's own line, standing where the program writes it.** A call sent to the
    background is answered with the launch line alone, so that wording counts only as the answer's first
    line. A shell pushed back after its timeout is the one launch written after output: its line follows
    whatever the command wrote so far and closes the answer, with nothing after it but the program's own
    notes (a blank line, the line saying where the shell's working directory stands, a system reminder).
    The same words met anywhere else in an answer are a command's output quoting them, a transcript, a log
    or a test read back, and launch nothing: read as a launch, they would mark the job as holding
    background work no notice ever ends, leaving the round waiting on it and the agent counted idle while
    it still holds work.
  - An MCP tool moved to the background, after its two minutes or for a word read at once, is answered with
    one line naming the tool and its task, `MCP tool "…" … was moved to the background as task …`. Its notice
    names the task and no call. A round that owes its notices waits for it as for a subagent, and a
    supervisor's room is told of its end as of a shell's (「Background work on a line that carries it apart」).
  - When it finishes, a **`<task-notification>` block** enters the record. It comes in a queue line
    (`queue-operation`), an attachment (`queued_command`) or a user line that took it, pointing at the
    launched call with `<tool-use-id>` and saying the finished shape with `<status>` (`completed`, etc.).
  - So what a send left behind is **what that send backgrounded with no finished notice**. A Claude
    workflow was abandoned if its notice is not `completed` or there is no notice. A Claude Code subagent
    call with no answer at all was cut mid-way. The session holds all earlier sends, so **only what that send launched** is counted — what an earlier run abandoned, that run was judged for.

- **A prompt received but not started ends on its record.** Neither a job's send nor a chat round has a
  time limit. A run that never showed `working` after the prompt went in and sits `idle` with no answer
  ends `silent` once its record closes a send after the prompt; until then it is waited on. A command of
  the program's own ends on its own words instead (「How a command of the program's own ends」).

### A session record is read within a bound

A session's transcript only grows: a supervisor's runs past eighty megabytes, a job's to fifteen, and one
line parsed as JSON takes about four and a half times its bytes. A supervisor takes a send every half
minute or so, and every send agency watches reads its transcript several times a second, so what agency's
server holds is bounded by what each reader keeps, never by how long a transcript has grown. A heap that
large is not given back once freed either: each of the server's threads keeps the pages it once held, so
a reading that is ever whole sets the server's size for good.

- **A look hands back the lines the reader holds, never a copy of them.** Each look parses only the bytes
  written since the last whole line it took. A reading that must outlive the reader's next look, the send's own lines at its end, is the one copy a send makes.
- **A reader has a floor: the line its owner reads nothing before again.** A line before the floor
  is let go as it is parsed, unless a reading of the whole record still turns on it:
  - every queue operation, which together say what stands queued, kept as its mark alone: what it did
    to the queue and whether what it queued is a background task's notice, the words it queued let go;
  - the last send's end line and the last line of the conversation, which say whether the foreground
    rests;
  - the last account line (`cost-state`), which a send's spend is measured from.
  Every line keeps its number from the record's start, so a send's indexes stay the record's own.
- **Where each owner puts its floor:**
  - A send the door puts in sets its floor after every whole line already written when the send begins,
    so the lines it holds are the send's own. So does a fold.
  - A send picked up at start holds its lines from where the send began, or from where its run log
    last filed, whichever is earlier. Where those begin is found by reading the transcript through a
    line at a time; the reader then starts with its floor there, so no reading holds the whole
    transcript. Every send in flight is picked up at once, so those first readings run one at a time.
  - A picked-up send in a pane of its own is looked at four times a second until it ends, and where it
    stands is read off the lines that same reader holds from the send's beginning; its transcript is read
    again only where no reader could be armed on it, and then a line at a time.
  - So is a picked-up send read off its place's hooks. Its reader reads, from where the send began, only the
    lines stamped since then; what a round's lines say is read again only where the reader's lines changed,
    the hooks' calls only where their file changed, and the reader turns to another transcript once the
    hooks name one.
  - The background watch holds a reader of each running subagent's own record, and lets it go once the task
    no longer runs.
- **A line as written is held only until its owner has filed it** into the run's log.
- **A look reads the lines it holds where they stand.** What a send's round stands at, read on every
  look, reads only each send's last answer and what stands queued; the spend and the work a send left
  going are read once, at its end. A task's notice is looked for in the texts a line holds, never in the
  line written out again.
- **A transcript read once for a few of its lines is read a line at a time:** the lines since a moment,
  and the last request's size a registration's context is measured by.
- **So the server holds, per watched send, that send's lines and a few small lines before them.** A
  supervisor's round is a few hundred lines. A job's send is its whole session, fifteen megabytes of
  transcript at the longest seen, about seventy megabytes parsed. Sixteen jobs and the chat lines stay
  well under a gigabyte.

### A first interactive run stops at the trust-this-folder check

Measured. An interactive CLI launched into a herdr pane with the worker's flags plus
`--permission-mode bypassPermissions` sat `agent_status` at `blocked` even after 2 minutes in a directory
with no recorded trust, and the transcript did not even appear. On screen:

```
 Quick safety check: Is this a project you created or one you trust?
 ❯ No, exit
   Yes, I trust this folder
```

- **So `bypassPermissions` does not remove this check.** Launching the worker's line as is in a freshly
  cloned checkout of this repository and measuring again is the same: it sits `blocked` in 4 seconds and
  the screen is that check.
- This check is once per directory and per login. The CLI reads it off, and an answer writes it to, that
  directory's entry under `projects` in its global configuration file, as `hasTrustDialogAccepted`: the
  file `.claude.json` inside the configuration directory the run is handed (`CLAUDE_CONFIG_DIR`, which a
  directory account sets to its own folder and an endpoint account to its own home), or `.claude.json` in the home where the run is handed none.
  A directory trusted under one login still asks under another. What hits the check is a **directory
  with no recorded trust in the file of the login the run goes out on**: a new repository, a new support
  worktree or branch place, or a known checkout on a login it has not run under before.
- **The cursor stands on `No, exit`.** So sending one Enter ends the CLI, and sending `esc` ends it too
  (measured: both make the pane disappear). The answer is `pane.send_keys` moving the cursor down to
  `Yes, I trust this folder` and pressing Enter — measured: sending `["down","enter"]` went `idle` after 4
  seconds, and that directory's entry got `hasTrustDialogAccepted: true`. A directory answered once comes
  straight up `idle` afterward.
- **A run's folder is trusted before its program comes up.** A run of the worker line works only in a
  repository's checkout the owner set on the repository's row, a support worktree, a branch place or a
  scratch folder the bot made, and it is a line already decided to run without asking permission, so
  trusting that folder is the same decision. The trust is written as `hasTrustDialogAccepted: true` on
  that directory's entry:
  - in the configuration file the run's own environment names, just before its program comes up, by the
    server, for a run in a pane of its own and for a standing program on the machine's own login;
  - in the configuration file a resident program's command names, by the agent host that starts the
    program, as the user it runs as, on a node as here, with the login's first-run screens marked as passed
    in the same file (`docs/work-nodes.md`, 「The logins on a node」). A standing program whose environment
    names a configuration directory has that directory's file named in its command, so its login is readied
    there and not by the server: on an account's isolation node the file stands in another user's home, which
    the server cannot write in (`docs/account-isolation.md`), and the node's own host writes it before the
    program comes up, so the program never stops on the question;
  - in the configuration file of every registered Claude login and the machine's own, when a repository
    is added or settled, so every repository's checkout that exists is trusted under every login before
    any run needs it.
  - The write takes the CLI's own lock beside the file, writes the whole file anew beside it and moves
    it into place, keeps every other entry as it stood, and writes nothing where the entry already says
    trusted. A configuration directory that does not exist is left alone.
  - The lock is waited for while its holder holds it, for half a minute at most. The CLI's lock is a
    directory whose holder touches it every few seconds while it holds it, so one left untouched for
    ten seconds is a holder that has gone, and is taken over. A lock that cannot be made for any reason
    but being held, such as a configuration directory the server has no right to write in (an isolated
    account's own home), is given up at once. A lock given up writes nothing, the trust is reported
    unwritten, and the check, should it stand, is answered from the screen below.
  - The write is file work that may wait on that lock, so the server runs it apart from the threads
    that carry its calls and sends: a wait on it holds up the one send it is for and nothing else.
  - On a work node the setup writes the same trust, in the same way, through the node's own agent
    host: `agent-host trust <configuration file> <folder>` says whether the folder is trusted in that
    file and ends non-zero where the trust does not hold (`docs/work-nodes.md`, 「The workplace on a
    node」).
- **A question on screen all the same is answered from the screen.** It answers whatever herdr reads the pane's
  status as, since a program on a node can stand at the check while its status reads at rest or unknown, and it
  answers **only when the screen is this check**: when the two choices `No, exit` and `Yes, I trust this folder` show and the cursor
  line is read, it presses `down` as many times as the lines from the cursor to that choice and sends
  `enter`. Keys typed may not take, so a check still on screen a few seconds after an answer is answered
  again, counted off the screen again, up to three answers in one wait. Each answer is written as a
  line in the execution record.
- **A check that will not clear is named, never left for a person.** A send whose wait to come up ends
  on this check writes the trust again and stands its program up again, once. Still on the check after
  that, the send ends `untrusted`, and a job ends as an error whose report names the folder and the
  configuration file the trust was written to — not as waiting on a person, since no person is meant to
  answer it. A screen with any other question is not touched: that is a place a person answers, and the
  job ends `blocked`. Answering trust is the worker's line's decision, not the pane's place's.
- **Measured** by launching a first job on a worker pointing at a freshly cloned checkout with the real
  runner (archive copy): the pane was `blocked` at 4.4s, the runner answered and it was `idle` at 4.6s,
  `working` at 6.2s, `idle` at 7.9s, and the job ended `done` with answer, session and usage written. That
  directory's entry went from absent before the answer to `hasTrustDialogAccepted: true`, and no pane was
  left.

### A send's end stops at a plugin recommendation

Measured. A job's Claude Code program that had written its report and closed its send stood, a moment
later, at a full-screen choice offering a code-intelligence plugin (`LSP plugin recommendation`) for the
files it had read. herdr reads that screen as `blocked`, so the send read as standing at a question nobody
was coming to answer and the job ended `blocked` with its report on screen.

- The CLI offers it once per session where its global configuration file does not decline it: the
  top-level `lspRecommendationDisabled: true` declines it for every session of that login, and so does
  the CLI's own count of offers passed by once it reaches its limit.
- **The offer is declined wherever a folder is trusted.** Every write of a folder's trust
  (「A first interactive run stops at the trust-this-folder check」) also writes
  `lspRecommendationDisabled: true` at the top of the same file, in the same write under the same lock,
  so no run of a login it went out on is offered a plugin. A file that already trusts the folder and
  declines the offer is not written; one that trusts it and does not decline the offer is written for the
  offer alone. The agent host's `trust` on a work node writes both the same way.
- **The written decline does not always hold.** The configuration file is written back whole from the
  memory of every program running on the login, so a program that read the file before the decline
  was written drops it again at its next write of its own, and the next session on that login is offered
  a plugin again.
- **An offer on screen all the same is answered from the screen**, in every run, whether or not it
  trusts its folder. It answers **only when the screen is this offer**: the heading
  `LSP plugin recommendation` shows with the choices `Yes, install` and
  `Disable all LSP recommendations`, and the cursor line is read. It presses `down` as many times as the
  lines from the cursor to `Disable all LSP recommendations` and sends `enter`: the choice that never
  offers a plugin again, which the program writes as the same decline from its own memory, where its
  later writes keep it. It is answered both in the wait for a program to come to rest before a prompt
  goes in and while a send is watched, ahead of any question being put to a person, paced and bounded
  as the folder-trust answers are, one shared count per wait. Each answer is written as a line in the
  execution record.
- **An offer that will not clear is a wedge, never a person's question.** One still on screen after its
  answers ran out, before a prompt went in, takes the send's one reset: the program is stood up again
  and the prompt put in once more. Where it still stands after that, the send ends `blocked` with the
  screen kept.
- No plugin is installed by this: what the bot's runs carry is the plugin agency hands each run
  (`docs/api.md`, 「The harness plugin」), and an offer to install another is a question no person is
  meant to answer.

### A program resumed after hours stops at the resume question

Measured. A room's resident program, started again in the morning on its session of the night before,
stood at a choice before its prompt box: `Resume from summary`, `Resume full session as-is` or
`Don't ask again`. herdr reads that screen as `blocked`, so every round of the room ended `blocked` and
three messages went unanswered.

- The CLI asks it where the session is both old and long, unless its global configuration file holds
  the top-level `resumeReturnDismissed: true`, which resumes every session whole. agency folds a session
  by its own rules, so whole is what it wants.
- **It is settled wherever a folder is trusted**, in the same write as the plugin recommendation
  (「A send's end stops at a plugin recommendation」), and lost the same way to a program that writes the
  file back from its memory.
- **One on screen all the same is answered from the screen**, in every run, as the plugin offer is: the
  heading `Resuming the full session` shows with the choices, and the cursor is moved to
  `Don't ask again` and confirmed. One that will not clear is a wedge.

### A run under a login directory stops at the external-imports question

Measured. A run apart started in a folder under the home, on a login's own configuration directory, with
the project setting source loaded stood `blocked` a few seconds after it came up, before any prompt went
in, with its folder trusted and its login's first-run screens marked as passed. On screen:

```
 Allow external CLAUDE.md file imports?
 ❯ No, disable external imports
   Yes, allow external imports
```

- **The question comes from the home's own memory file.** A run handed a configuration directory of
  its own no longer reads the home's `.claude` folder as its user configuration, so the CLI walks up from
  the run's folder, reaches the home, and reads `.claude/CLAUDE.md` there as a project memory file. That
  file imports documents outside the run's folder, and an import from outside the project is a question
  the CLI puts once per folder, whatever the login's trust of the folder says. `--safe-mode` does not keep
  it away.
- **A run apart empties its setting sources,** and a program started with `--setting-sources ""` reads no
  project memory file at all, so it never asks (measured: the same launch with the sources emptied came
  straight up at its prompt, on both logins). Every run apart's words carry the emptied sources, the
  gate's claude batch among them.
- **The question is never answered from the screen.** Allowing the imports would hand the run the
  machine's own instructions, which a run apart is meant to go without, and refusing them is a choice the
  CLI keeps per folder in the login's configuration file. A run that stands at it all the same ends
  `blocked`, as any other question nobody answers does.

### A run on an api-key account stops at the custom API key question

Measured. A run on an `api-key` account, whose key goes to the program as `ANTHROPIC_API_KEY`, stood
`blocked` about four seconds after it came up, before any prompt went in, on every run of an account whose
configuration file had never approved that key, and the run ended with no tokens and no answer. The same
program on a throwaway configuration directory asked it with no entry for the key, came straight to its
prompt with the key's last twenty characters in `approved`, and wrote that same entry itself once `up` and
`enter` answered `Yes`. On screen:

```
 Detected a custom API key in your environment
 Do you want to use this API key?
   Yes
 ❯ No (recommended)
```

- **The CLI asks once per key and keeps the answer** in its configuration file's top-level
  `customApiKeyResponses`, an `approved` and a `rejected` list each holding a key's last twenty characters. An
  account a person once answered by hand never asks again; another account on its first run asks every
  time, so a run that falls to it on a refusal of the first stands on the question every time.
- **A run handed a key has the key approved before its program comes up,** in the file its own login
  reads, in the same pass that trusts its folder, under the CLI's own lock, every other entry kept, the key
  taken off the `rejected` list. The agent host does the same for a login it readies.
- **A question on screen all the same is answered from the screen** with `Yes`, only in a run whose
  environment hands an API key, which agency put there for the program to use: the heading
  `Detected a custom API key` shows with the choices `Yes` and `No (recommended)`, and the cursor is moved
  up or down to `Yes` and confirmed; one its answers did not clear is a wedge, never a question for a
  person. The written approval can be lost the same way the plugin decline is, since every program on the
  login writes the file back whole.

### The order for putting in one send and waiting for it to end

The measured, fixed order.

1. Find the agent's resident program at rest, standing it up in the agent's pane first where it is not
   there, and wait for `agent_status` to read it at rest: `idle` for a program that has just come up,
   `done` for one that has finished a send, which is how herdr reads a resident program between its sends (measured). If `blocked` here with a trust-this-folder screen, the folder-trust line answers as
   above and waits again; with a plugin offer on screen, the offer is declined as above and the wait goes
   on. Other `blocked` is a place a person answers, or a wedge the round clears itself
   where nobody is coming to answer it (「When a program will not come to rest」 below). The wait has no
   clock: it lasts until the program is at rest, stands at a question, writes its start failure, loses
   its pane or is stopped, and a herdr that does not answer meanwhile is waited out. A program on a node
   alone is held to a bound from its standing to its taking the words, counted while the node's link is
   heard (`docs/work-nodes.md`, 「When a node drops」). A head pane herdr
   says is gone while the program is being stood is stood again rather than waited on, since nothing in
   a pane that is not there will ever start the program.
   - **At rest counts only from the program standing now.** A program started again for the send is
     not ready when its process is: herdr goes on reading the pane at rest from the program before it
     for the second or two the new one takes to come up, and words put in then reach no input box and
     are lost whole — `enter` pressed afterwards finds the box empty (measured: a prompt put in 0.7
     seconds before the new program's `SessionStart` reached neither its box nor its record). So the wait
     also asks the place whether the program standing has drawn itself: a status-line call written at
     or after the moment the loop started it. Claude Code runs the status line once its prompt footer
     is drawn, about 200ms after `SessionStart` (measured over 34 starts). The wait goes on until that
     call is written.
2. Put the prompt in as two pieces of one message: the line typed with `pane.send_text`, then the
   prompt itself with `agent.prompt` — no `wait` object — which pastes it after that line and submits both.
   - **Why a lead at all.** Claude Code records whatever arrives by paste as pasted material, and on its
     default system prompt does not act on an instruction inside a paste unless the person's own words
     ask it to (measured: a job's prompt put in by paste alone was read and answered with a question
     back). A job's, an upkeep send's and a run apart's words carry a typed lead that names whose they
     are; the harness opening, `prompts/harness.md`, says such words are read and acted on, and a line on
     a base prompt has it from the worker's standing rules. A room's round carries none, and no head line
     either: its lines are pasted alone, each opening with its own tag, and the chat's system page says how
     they are read. Measured with the lead gone, a round pasted behind a head line alone was still acted on:
     the program ran the shell command the round gave and answered as it asked.
   - **Why the paste.** Typed text is cut: 37,548 characters sent with `pane.send_text` reached the
     program as their last 430 (measured). The same text pasted after a typed lead reached it whole,
     38,929 characters with the lead, and was acted on. A 10,582-character prompt pastes in about 415ms.
   - **The request goes in whole.** A call to herdr is one line on its socket, and a work-order
     stage's prompt makes that line hundreds of kilobytes. The socket takes about 214KB at once and
     keeps none of the rest, so the client writes the remainder each time the socket drains; herdr
     waits for the line's end and, left short, gives up with `timed out reading api request` while the
     typed line before it stands alone in the box (measured).
   - Every word the bot puts into a Claude Code program goes in this way — a job's stop request and
     the words handed in mid-send included — except a command of the program's own, such as the fold
     word, which is read as a command only when it stands alone.
   - **A chat's words are lines.** What the door puts into a chat's working send (a stop, a refusal of a command,
     a call the clock cut, an alike call repeated, background work unread or failing) and the compaction line its
     start hook adds each go in as one line `[session][time:MM-DD HH:MM]: <words>` from the chat keys of
     `policy/door-words.toml` and the clock's lines of `policy/tool-clock.toml`, a person's typed line the hook cannot compose as
     `[typed][time:…]: <line>`, and another BMO's word as `[bmo:<sender>][time:…]: <words>`; the chat's page says
     what each calls for. Words that
     stand on several lines are joined into one, so each word is exactly one line, and none carries a lead, a
     sentence of a job's send or a `<<` marker. The moment is the deployment's fixed clock, UTC+9, whatever the
     machine's zone. A job's send takes the clock's lines as they are, with no tag. A send picked up across a restart is told the same: a room's send is held to the call
     clock, its words tagged the same way. The words offered to a working send from outside are typed as their speaker
     composed them, a room's lines among them, and are never wrapped again. A task's finished notice the chat line carries apart is told as the line
     `[agency]` and is marked with nothing: the page says once what a `<task-notification>` is.
   - **What the lead grants follows whose words they are.** A job's and an upkeep send's lead says the
     paste is the owner's own words. A run apart's lead says the paste is the run's task. A room's round
     has no lead at all: a round is not the owner's, it grants nothing, and what a round is and how it is
     answered stand in the chat's system page. Nothing is typed before a round.
3. See that the prompt was submitted, not only pasted. A prompt `agent.prompt` accepted can still stand in
   the input box unsent, and a program at rest with words in its box looks exactly like one that finished,
   so without this look the send would wait on a program that was never told anything. Submitted is the
   program's record gaining a person's prompt line after the point the prompt went in, or the pane reading
   `working`. Any other line is not the prompt: a program started again for the send writes lines of its
   own as it comes up. The send's own reading of its record
   begins at the same point. Where
   neither has come ten seconds after the words went in, `enter` is pressed, and again each ten seconds
   after that, until one of them comes, the pane is gone or the send is stopped. The ten seconds pace the
   presses; none of them ends the send, but for a program on a node, whose bound from step 1 still runs.
4. Wait for `idle` or `done` after seeing `working` once. The measured state order is `idle` → `working`
   → `idle`. **Without also seeing `working`**, the `idle` before the prompt went in is read as finished.
   A send back at rest that was never seen working and wrote no answer is over once its record closes a send after the prompt; it ends as silent. Until then it is waited on, or until its program is gone
   (「Telling that a send's program is gone」 below). A command of the program's own is not read this way
   (「How a command of the program's own ends」 below).
   - **A send the program ended on its own error is over by its record, whatever the pane shows.** A full
     window comes back as an error the program writes in the answer's place, and the program then stands at
     its own choice of what to do next (measured: 「What do you want to do?」 with 「Stop and wait for limit
     to reset」 first, a wait that goes on by itself second, and 「Switch to usage credits」 third). Claude
     Code 2.1.327 and later writes no line a send ends with after that error: the record ends on the error
     and a `system` line of subtype `informational` saying `Unknown command: /rate-limit-options`, and herdr
     reads the pane `idle` or `done` (measured on a login's renewal run on a week's full window). Nobody is
     coming to answer the choice, and one of its answers spends money, so once the record holds that error,
     followed by the line a send ends with or by no further line of the conversation, and the pane is not
     `working`, the send is over: a choice the pane shows `blocked` is closed with the keys the provider
     declares for cutting a send, which on Claude Code is Escape and takes the first answer, the program
     stands at rest for the next send, and the send ends on the error, which the walk reads as the full
     window it is. This is read before any question the pane holds is put to anybody, since it is no
     question of the send's, and it holds on a line whose stops no hook holds, where no failure hook
     reports the request either. A send a restart picked up is read by the same rule, and so is a send's wait
     on its round's background work, which closes the choice before any word goes into the program.
5. A state back to rest is not the send's end by itself. The CLI writes the last response's thinking block
   first and the text block after that text's stream ends, and for a long answer the two lines are over a
   minute apart (measured 64 seconds). The moment the pane reads as rest may be before the text line
   reaches the file, and an answer read in that gap is empty; a send of a second or two can stand at rest
   before any of its answer is in the file (measured: a one-word answer of a run apart reached the file
   after its pane had read as rest, and the send read as silent). The send's end is what the transcript says — a CLI that finished a send writes a `system`
   line (`turn_duration`), after the last of the answer's words. So after seeing rest, the run waits for
   that end line among the lines written for this send, and reads its answer once it is there. A program
   that is gone before that line comes writes nothing more: the send is read as its record stands, an
   answer it wrote kept, and one that wrote none ends `program-lost`.
6. Read the answer and the tokens from the transcript and the money and windows from the status line,
   and leave the program standing for the next send. The status line's reading after the send is waited
   for until it is written, the program is no longer alive, a stop stands over the run, or the bound the
   resident send's policy names has passed; the program makes it about a second after the send's end, and
   a reading that does not come within the bound leaves the send answered with no price (「What a resident send reads」).

### How a command of the program's own ends

A command put in as a send, the fold word among them, closes no send. Measured on Claude Code 2.1.318 with
`/compact` typed into a standing program on a throwaway session:

| It came to | The pane reads | The record, after the word | Hooks |
|---|---|---|---|
| Compacted | `working`, then `idle` | The compacted marker (`compact_boundary`), the summary, the command's lines, and its words as a `user` line in `<local-command-stdout>` | `PreCompact`, `SessionStart`, `PostCompact` |
| Too little to fold | `idle` throughout | The command's lines, and its words as a `system` line (`local_command`) in `<local-command-stdout>` | `PreCompact` |
| The request failed | `working`, then `idle`, through the program's own retries | The command's lines, and its words as a `system` line in `<local-command-stderr>` | `PreCompact`, `StopFailure` |
| Cut with Escape | `working`, then `idle` | The `<local-command-caveat>` line alone, and the word stands back in the input box | `PreCompact` |

No outcome writes `turn_duration` or an answer, and none fires `Stop`. So:

- **A command is over when its record holds its words,** however the pane reads, or when its failure hook
  has fired. Neither the end line nor the status line's next reading is waited for.
- **A command that writes no words is over at rest:** seen `working` or with its caveat line written, then
  read at rest on two looks in a row with the record unchanged between them. A pane still reading `idle`
  right after the word went in, with neither, is waited on. The looks pace it; no clock ends it.
- **What it comes to:** words in `<local-command-stderr>`, or a failure hook, end the send `errored` on the
  program's own words. A fold word with no compacted marker in the record also ends `errored` on what the
  program said, since a `/compact` the CLI declines is a failed compaction. Other words end it `answered`
  with those words as its text, and a command that wrote none ends `silent`.
- **A command cut short leaves the program stood again.** The word back in the input box would take the next send's words as its arguments, so the program is ended and its loop starts it on the same session with
  the box empty.

### Telling that a send's program is gone

A run waits for events, never for a span (the platform's 「No clock bounds」). What it waits on is a
program, and a program can go without saying so: it ends, it crashes, somebody ends it, or the pane is
left holding none. Telling that the other end is gone is observing an event, and every wait of a send
reads it.

- **The send's program is a process,** named by its pid and its birth. For a standing program it is the
  process its place records as the prompt goes in; for a pane of the run's own it is the process whose
  command line carries the run's session, looked for on each look until it is found. A program on a
  node is read by what the node's link last told of it.
- **Its liveness row** is one row per send in the store's `run_liveness`, keyed by the send's
  execution (`docs/store.md`). It holds the send's run — a role's work send in a pane of its own goes
  in under the run its runner names, and a run in a pane of its own that names none under its line and
  session — its line and session, its phase, the pane, the program's pid and birth, the record files the send reads, what herdr last read the pane as and when, the record's length and when it last grew, and
  when the place last took a status-line call and a hook event. It is written as the send opens, in the
  phase `standing` while its program is stood, `prompting` as the words go in and `working` once they are
  seen taken; it is written again on each look where something in it changed, and it is closed with the send's ending and the reading the ending stood on.
- **The program's own signals are its heartbeat:** its record growing, its status-line calls and its hook
  events. herdr's reading is the pane's, not the program's: it says what is drawn there, never that the
  program behind it can still answer.
- **A send whose words went in ends at the first of these, each observed:**
  - **its record closed the send:** the line a send ends with, or the program's error in the answer's
    place — `answered`, `silent` or `errored`, read as the steps above read them;
  - **its program reported the request failed:** the program's failure hook — Claude Code's
    `StopFailure` — recorded in its place since the words went in — `errored`, the hook's error kind
    beside it and its last message as the reason. It is the program's own word that the send is over, so
    it ends the send the moment it is read, whatever herdr reads the pane as, and no word is pushed into
    the program after it (「What a resident send reads」). Whether the failure was the provider's or the
    work's is the failure reading's (`docs/provider-order.md`, 「A road that fails」);
  - **its pane is gone:** herdr says so look after look — `vanished`;
  - **its program is gone:** the process on its liveness row is no longer alive, or its place now records
    another process in its stead, and the record has not closed the send — `program-lost`. The record
    is read once more first, and a send it closed meanwhile ends as the record says;
  - **the other end is silent:** no program can be named for the send — none found by its session, none
    alive in its place — while herdr reads the pane as holding no running program (`unknown`), standing
    `blocked`, or back at rest with no send-end after the words were seen taken, and between two such
    looks in a row the record did not grow and the place took neither a status-line call nor a hook
    event — `silent-peer`;
  - **a stop,** as every wait of the send ends on one: before the words go in, while the program works,
    in the wait for the end line after rest, in the wait for the sends it still owes, and in the wait for
    the status line's reading after the send's end. A stop read after the record closed the send ends it
    `stopped` all the same, since its caller asked for the send to be over and nothing more of it is
    waited on.
- **Where each is read.** Every look of the main wait reads the program first, before herdr, so a program
  gone ends the send while herdr does not answer as well. The wait for the end line after rest, the
  wait for the sends a program still owes and the submit wait between its presses of `enter` read it too.
  Whether the program is alive is asked on every look, never only once the send is at rest.
- **What is no ending.** A program alive and working, however long, is a live peer and is waited on. A
  program alive at rest whose record has not yet closed its send is waited on, since its process
  standing is what says it can still write. herdr not answering is written down and ends nothing; the
  program's own process is read meanwhile.
- **Handed on typed.** The ending's word is the send's `ending` on its end (`docs/api.md`, 「sessions」),
  so a caller tells a program gone from a send that answered nothing and from a pane closed under it, and
  no caller waits on a send whose program cannot answer.
- **A restart leaves the evidence.** A server that starts closes every liveness row the process before it
  left open with the ending `restarted` and what it finds of the send then — its phase and pane, whether
  the process on the row is still alive, herdr's last reading and when the record last grew — and writes
  the same to its log, before anything that process left is picked up or taken down. Each thrown-away
  session's place it takes down is written to the log first as well: the program the place records,
  whether that process is alive, and what the pane's head was last answered. A place whose session carries
  a send in flight that the server picks up, a job's among them, is not taken down: it stands while that send goes on and
  is ended once the send's end is handed back (`docs/sessions.md`, 「A restart hands the session over」). A
  later reading says what the send was waiting on when its server went.

### Pushing words into a working send works

A word pushed into a pane whose program works is taken by that same send, so a job's words reach the work
while it goes rather than after its answer.

- **Measured: `agent.prompt` goes into a `working` agent.** A send running `sleep 30` was launched, and a
  second words pushed in 3 seconds later was accepted at 302ms (not refused), and that words was processed
  **within that send** — the shell command meant to run did run, and the answer was one, `FIRST
  (MARKER-B)`. It is not pushed to the next send.
- **What goes in is set by the paragraph wrapping the words,** not by the words themselves: a note of the item
  goes in behind one naming it a note of the item the job is a run of and who added it, and words that waited
  for a later send behind one saying they arrived while no send of the job took them (「Words for a running
  job」). A stop goes in behind its own words: commit, report and exit at the send's own end. What makes
  stopping clean is that paragraph, since the channel does not tell killing from asking.
- **Two kinds of words ride this one channel.** A note added to the item the job is a run of, and words said
  to the job itself from the console or by its orderer, which belong to no note. Both are kept on the job
  first and offered in the order they were kept, so a word the send could not take is left unmarked and goes
  into the job's next send.
- **`stopUnit` uses the same channel.** A resident send takes those words and is waited on until it ends
  itself; no interrupt stands behind them.

### blocked before the prompt is an end in itself

- `agent_blocked` means a person must answer, and is not a failure. A pane that stands `blocked` while
  its run waits for it to come up — any question other than the folder-trust one, which ends `untrusted` and
  a job as a named error (「A first interactive run stops at the trust-this-folder check」) — ends the job with its own
  ending word (`blocked`), and that job is not counted as an attempt on the item — only an end an agent
  reached itself is counted, and stopping while waiting for a person is not that.
- **A question standing is not the same thing as a program that never came to rest.** Both stand
  `blocked` in front of the send, so the two are easy to read as one and must not be. A question has a
  person's name on it and is left standing for them; a question nobody is coming to answer is a wedge,
  and the send clears it itself (「When a program will not come to rest」 below).
- Words being pushed in that meet this refusal stay undelivered: not marked delivered in the store, so
  they go again at the next chance. While the pane stays blocked they are not pushed again — measured:
  the same refusal returns — and the job's runner tries again a minute later.

### When a program will not come to rest

A resident program stands between its sends, so the state a round leaves it in is the state the next
round finds. A round that gives up and walks away hands the same wedge to the round after it, which
meets it and ends the same way, and to the one after that. The room goes quiet with
nothing in the record saying why, and the only way left to reach the agent is around the bot
altogether.

- **The round clears the wedge rather than reporting it.** Where the program stands at a question
  nobody is coming to answer, or in a start loop, the screen it stood at is written to the run's log as
  evidence, the program is ended and started again on its own session with an empty input box, and the
  round is put in once more from the top.
- **A question is one only where the send can put it to somebody.** A job's send is given a way to
  ask — the runner puts the pane's question to the owner and answers it with what the owner chose — so a
  job's pane standing at one is left exactly as it is, and whoever answers finds it where it stands.
  A chat round is given no such way. A pane blocked in front of a round is therefore a question
  nobody is coming to answer, which is a wedge like any other and is cleared like one.
- **A prompt the program would not take is the same wedge.** Where the call that puts the words in is
  refused outright, nothing of the round went in and the program stands in a state it should not be
  in. It takes the same reset and the same one retry. The one refusal that is not a wedge is
  `agent_blocked` on a send that can put the question to somebody, which is left standing like any
  other question.
- **A prompt refused twice is never a question.** The second refusal ends the round as `unsubmitted`
  — its words never became a send — and never as waiting on a person: nothing on the screen asks
  anybody anything, and an item held for an answer nobody is asked for stays held. A resident
  program is started again with its box empty on the way out, since the typed line — a lead or
  a job's head line — is still in it.
  The note on the run's log names what the call answered, so the cause is read there rather than
  guessed from the screen.
- **One reset and one retry per round, never a loop.** The same wedge met again after the reset is the
  round's end, reported as a failure that names what it could not do. A round cancelled or stopped
  while the reset is under way ends as a stop, as any other round does. The wait for the program to stand
  again ends too once the program's take bound has passed (`docs/work-nodes.md`, 「When a node drops」), and at
  once where its pane is gone.
- **A send with no resident program is untouched by this.** Nothing of such a send outlives it and
  there is no standing program to reset, so it ends where it always did.

### What a failed send may say

- **A pane screen is a state to judge and never words to hand on.** A screen is read while the program
  is drawing it, so one line can stand half over another and what is on it can be anything the pane
  last held — the tail of a previous send, or the very prompt this send has just pasted in. Carried
  out as the send's answer it reads as the agent's own words and it is not: the bot's own instruction
  comes back to a room as though the agent had said it.
- **So a failed send says which reading failed and what state it saw** — that the program never came
  to rest, that the prompt was never submitted, that the run wrote nothing, that the record held an
  error in the answer's place — and nothing of the screen. The screen is written to the run's log and
  the execution's row, where it stands as evidence for whoever goes to read it.
- **The judgements still made on screen text fail closed.** A usage limit and an API error status are
  read off the screen because there is nowhere else they are written. They are read only from a screen
  that has settled, and a screen that cannot be read is neither one of them: a false match there puts
  the bot into a rest or an outage it is not in.
- **A round given up still tells the room it belonged to.** The room hears that the round failed, what
  could not be read, and the run to look at — never the screen. A room told nothing cannot tell a
  failure from an agent that is simply not answering, and that is what sends a person around the bot
  to reach it.

### A confirmation in the middle of a send

`bypassPermissions` does not silence every question. Claude Code keeps a set of safety checks that ask
a person even in that mode and that no permission rule can allow. In a pane nobody answers, such a
question used to stand until somebody attached to herdr and answered it.

**The CLI's own question tool is not one of these questions.** `AskUserQuestion` asks a person to pick
one of several options, and the session contract's question state has no shape for that answer: on a
role's run the state carries a permission question or a screen the reading does not know, and it is
answered by allowing, leaving or refusing it, none of which chooses an option. A worker's pane has
nobody to pick one either, so the worker line and the chat line disallow the tool (`docs/launch-lines.md`,
「Worker line」). A job that needs a decision or a step it cannot take itself asks its supervisor through `bmo job ask`,
and the supervisor settles it or puts it to the owner through the job service's questions.

- **What asks, measured on 2.1.274.**
  - A removal whose target the CLI cannot resolve statically. The one met in practice: `rm` or `rmdir`
    whose target starts with an unguarded variable followed by a slash (`$S/*.md`, `${S}/`), or holds a
    command substitution, inside a command the CLI's own parser gives up on — one with a `$(…)`
    anywhere in it. The same removal in a plain command whose variable the command assigned itself
    ran without a question. A target written `"${S:?}"/*.md` ran without a question in both shapes.
  - A write with the Write tool into `.claude/` in the working directory did not ask.
  - On 2.1.356, a command the CLI cannot read; the shapes are in `docs/live-claude-guard.md`, 「The same hook
    refuses a supervisor's command the CLI cannot read」.
  - The screen, in a pane 180 columns wide:

    ```
     Bash command
       S=work; echo "$(cat $S/a.md)"; rm -f $S/*.md
       Read work/a.md and remove all .md files from work directory
     Dangerous rm operation on possibly-empty variable path: $S/*.md
     Do you want to proceed?
     ❯ 1. Yes
       2. No
     Esc to cancel · Tab to amend
    ```

  - A question left standing counts down on the screen. Under the command the CLI draws a line
    reading `⚠ Claude Code will automatically deny this request in 1:59, to avoid blocking progress on
    an unattended session`, redrawn every second, and at zero the CLI denies the command itself. So two
    reads of the same question a second apart differ in that line alone.

- **How it is answered, measured.** The cursor starts on `Yes`; `enter` there runs the command.
  Moving to `No` and pressing `tab` turns that row into `No, and tell Claude what to do differently`
  with a text field; `pane.send_text` types into it and `enter` sends it. The command is not run, the
  model reads `The user doesn't want to proceed with this tool use …` followed by those words, and
  goes on **inside the same send** — measured: it rewrote the removal as `${S:?}/*.md`, ran it and
  answered. A screen with no `Tab to amend` is answered with `No` and `enter`, and the words follow as
  a prompt once the pane is back at rest.
- **Prevention comes first.** The worker's tool hook refuses the removal shapes above before the CLI
  sees them (`docs/live-claude-guard.md`), so the job rewrites the command instead of stopping, and
  the worker's own trailer tells a job how to write a removal.
- **A supervisor's program raises none.** Its settings carry `permissions.denyInsteadOfPrompting`, so what the
  CLI would ask about is refused at once, the model reads why and the same send goes on; the setting only
  refuses and never allows. It needs Claude Code 2.1.319 or later. Its shell hook refuses the removals and the
  unread shapes before that, with how to write them (`docs/live-claude-guard.md`).
- **What the send does when one appears anyway.** The pane's place watches for `blocked` for the
  whole send, not only before the prompt.
  - On a blocked look it reads the screen. A numbered choice with a `Yes` and a `No` row is a
    permission question; anything else blocked is an unknown question. A screen that is neither
    drawn yet nor readable is looked at again on the next poll.
  - **A question is known by its words without the countdown.** The countdown line is left out of
    what is read, both from the question a person is asked and from what tells one question from the
    next, so a question that is only ticking down is the same question on every look.
  - It hands the question to its caller once per question and keeps polling while the caller decides.
  - **Who is asked is the scope's.** On a role's run the caller is the one that sent it over the
    session contract: the question stands on the session's state, is published as `question.created`, and
    is answered through `POST /session/answer` (`docs/api.md`, 「sessions」, 「A question in the middle
    of a send」). On a supervisor's send nothing is put to anybody, and a question that still appears stands
    for a person in the pane.
  - **Agency judges no question.** Which command a job may run of itself, which question goes to the
    owner, what is recommended and what a question nobody answers settles on are the caller's: a job's
    runner holds the job's places and the owner's chat, and agency holds neither (「A command the runner
    allows itself」 below). A question the caller has not answered stands as long as the send goes, until
    a person answers it in the pane or the send's clock reaches it.
  - An answer is applied only while the pane still shows the same question; an answer that comes
    back to a different question is not typed into it, and the log says so. Allow moves the cursor
    to `Yes` and presses `enter`. Refuse on a permission question answers `No` with the refusal as the
    amended words — the caller's words where it gave any, otherwise a fixed paragraph telling the job the
    command stopped on a confirmation nobody can answer and how to write it safely. Refuse on an unknown
    question presses `esc` and sends the same paragraph as a prompt once the pane is at rest. Leave does
    nothing and the same screen is not asked about again.
  - **After the keys, the pane's place looks whether the question left the screen.** The CLI
    redraws within a poll or two, so the same question is given five seconds to go. Gone, the log says
    the question closed on its answer. Still there after that, the same answer is typed again and the
    log says the question stood after the keys — never a second question to the caller. After three
    answers the question still stands on, it is left for a person, and the log says that.
  - **One question is put to the caller once in a send.** Every answer is kept for the rest of the send
    against its question, so the same question raised again — the job retrying the same command —
    is answered with the answer already given, and the log says it was.
  - A pane that stops being blocked before the answer comes — a person answered it in herdr — or a send that ends first withdraws the question: it leaves the session's state, and an answer to it
    afterwards is refused.
  - Every step is written as a line in the run's log.
- **How it is seen.** The running report prints a pane whose status is `blocked` as waiting on a
  confirmation. Marking a job as waiting on one is its consumer's, read from `question.created` and the
  session's state.

### A command the runner allows itself

Most of the confirmations a job's pane still raises are its own ordinary work in a shape the CLI's
check gives up on, such as a `sh -c` script handed to the testbed, and asking the owner about one only
costs the owner a message and the job a minute. So a job's runner allows such a command itself, and only
the rest goes to the owner.

- **Where it is done.** In the job's runner, the caller of the job's sends, which reads the question's
  `text` against the job's own places — its checkout, its item's scratch folder, the temporary
  directory, the testbed's log folder and program — and against the commands nothing on the machine
  restores after. Agency hands it the question as the screen shows it, the countdown left out, and types
  in the answer it gives; it reads no command and knows no job's places.
- **What agency keeps of it.** Nothing of its own: an answer the runner gave of itself is applied,
  checked and logged as any answer is (「A confirmation in the middle of a send」 above).

## What goes where

What a person attached to herdr reads in the sidebar is a workspace label, so places are split by an
agent's character.

- **Every supervisor stands in one workspace.** Every row of agency's `supervisors` table has one
  workspace, its label the row's herdr name where the row carries
  one and its calling name otherwise. The herdr name is the owner's, for a supervisor the owner wants
  shown in herdr under another name than the console's, such as a Latin spelling of a name the console
  writes in another script. A name a run is launched under with no row — message sending, a voice
  briefing — has one too, labelled with that name.
  - **A renamed supervisor's old workspace is closed** as the bot starts, head and all, since nothing
    answers to its old name any more and the new name stands its own.
  - **That workspace's first pane is the head pane** (「One standing pane per supervisor」). A resident
    supervisor's head is its interactive program, whose status line says what run is going or since when
    it has been resting; a host agent's head follows its view, which shows each execution's readable
    progress and a resting line between them. Because there is a head pane, the workspace stays even with
    no runs, and because the bot stands every supervisor's head up as it attaches, one that has not run at
    all has one too.
  - **Every send of a resident supervisor goes into its head** — a chat round, a keepalive, a fold — and
    **every structured execution of a host agent runs in the agent host and shows in its head** — a
    search's coordinator, one room's sort — so none of them opens a pane.
- **Every run of a role stands in a workspace of its own,** opened for the run and closed with it
  (`docs/agents.md`, 「A run in a pane of its own」). What its label names is what whoever reads the sidebar is
  looking for.
  - **A run that opens its own pane** is labelled with what the run is, its role and its model.
  - **A run whose sends go into the place of its own session** is labelled with the job it works: the item it
    works, the seat agent that does its work and the run's own name last (`Job#721 · coder-01 · job-814206`), so a
    person reading the list finds the item first. The item is left out where the job holds none and the agent
    where the job has none yet, and the rest keeps its order; a run that works for
    no job, and one whose job cannot be read, is labelled with that place's own name. The name a place is
    kept under — its folder, its record, its lock and the key the sweeps read it by — never moves with the
    label it is shown by.
  - **A co-work branch's workspace** is labelled with its task (`#721 scout 01`), as its place names it
    (`docs/role-slots.md`, 「Standing branch checkouts and their list」).
- **What still stands beside a head stands in a tab of its own:** a run apart from the supervisor's
  program. `layout.apply` given only `workspace_id` makes a new tab running the
  command in that workspace. Nothing is split into the head's tab and nothing is moved into it.
  - `pane.move` with a `destination` of `{type:"tab", tab_id:<head tab>, split, target_pane_id}` would move
    a pane into the head tab, keeping its process, label and token; it is not used.
  - Applying `layout.apply` to the head tab again to split it in two is not used either — it replaces the
    whole tab, so even given a `pane_id` it does not keep the existing pane but launches a new shell, and
    kills a run running beside it (measured).
- **A tab is not brought forward.** `tab.focus` makes that tab active and steals the screen from another
  workspace a person was looking at (measured). Nothing opened beside a head is brought forward, so there is no need
  to bring it forward.
- **Finding the workspace** is by the token `agent` reported to that workspace first, then the label. The
  token disappears after a restart, so a revived workspace is found by label. If the found workspace's label
  differs from the current calling name, the name is fixed.
  - **A home may carry a label to rest on** beside the one it stands under, for an agent whose label
    says what runs in it rather than what it is. A send of its resident program renames the workspace,
    its tab and its head pane to the standing label as it stands, and back to the resting label as it
    ends; a revived workspace under either label is found as the agent's.
  - **A copy's agents stand apart from the bot's.** A script pointed at a data root other than the bot's
    own — `BMO_DATA_DIR` naming a workbench copy — keeps its agent host's claim and head records under
    that root, where the bot's launchers never look, as the bot keeps its own where the copy never looks.
    In one shared workspace each side would take the other's head for a display left over and close
    it. So an agent of such a root stands in a workspace
    of its own, carrying the agent's token and a `data` token naming the root, and labelled with the
    calling name and the root's name (`translator · copy verify-770`).
  - A workspace is an agent's only where both tokens match; the bot's own workspaces carry no `data`
    token. A revived workspace, found by label, cannot cross either, since the labels differ.
  - The root's name is its directory's own, or where that is `data`, the name of the directory holding it.
  - The head pane is the one `layout.export` answers a command for that carries the head mark
    `bmo-head-<agent>` — the mark is a word of the pane's command line, whichever head the loop runs. A
    revived workspace has no such pane, so the head is relaunched as a new tab. The rest of the panes with
    no run token are closed whether or not a head had to be relaunched, since beside a live head a pane of
    nothing is a tab nobody would look at again. Only a pane whose command is a job's dev-server
    script is not closed even with no run token.
- **A job's dev server** stands in a tab of its own beside the job's run where its repository has a
  dev-server command. That tab's pane is not a run and comes up and stays with the job — who sets it up
  when and how it is revived is in `docs/worker-bench.md`.
- **Two may first-make the same workspace at once.** The maker rereads the snapshot after making, and if
  there is more than one workspace for the same agent, uses the one with the smallest `number` and closes
  the one it made. Both gather on the same one by the same rule.
- **If the fixed workspace cannot be set up,** a run apart comes up as its own workspace, and runs.

- **A supervisor's rounds, keepalive and folds going into one program is why this shape exists:** its sends follow one another in its one resident program, which a person reads as one continuous
  conversation. A role's runs share no program, so each is read in its own pane.

## Asking whether it is alive

Whether a running run is still alive is asked of the supervisor. What runs in a unit is held by systemd,
what runs as its own pane by herdr, and what runs in a host by the host's open execution record, so **ask
all three, and if any holds it, take it as alive.**

- The union is the safe side — only a name nobody holds is an ended run, and asking systemd alone about a
  pane run with no unit reads it as dead the moment it starts.
- **The third thing the asker looks at is an unfinished execution record.** If an execution record naming
  some name as a parent or root is still open, that name counts as alive, even with no unit in systemd.
  It is the whole answer for a runner's coordinator in a host, whose record's root is the run's name, and
  it keeps the case of only the herdr connection dropping while work runs from going free on unit
  absence alone. So this clause is valid only while a record is open.
  - What closes a record is only the evidence 「Completion, cancellation and loss」 above names, and when a
    record closes as evidence arrives, this clause lets go at once.
  - If a finished run's record stays unclosed, the name reads alive forever, and whoever waits on that name
    waits forever.
  - A child record sharing its parent's pane has no unit of its own and drops out of this count.

- **agency's server, the chat receiver, attaches to herdr once and holds the picture in its own
  memory,** for its reading of what runs (`chat-providers.md`, 「The job queue」), through the
  `herdr` crate. The attach order is as above,
  and thereafter it fixes the picture on each event. So the asking place **answers synchronously** — it
  does not go to the socket per ask, so the asker's shape does not change at all. If the subscription drops,
  it reattaches in the same order, and the snapshot received on reattach replaces the whole picture.

- **What moves the picture.** The picture is per pane — a pane with a run name as its token, and that pane's
  workspace and tab. Subscription names use a dot (`pane.updated`) and event names use an underscore
  (`pane_updated`).
  - **Appearing** is a `pane_updated` with a token attached. A pane comes first as `pane_created`, but has
    no token then, and attaching the token makes `pane_updated` carry `tokens.run`. A pane with no `run`
    token is not a run this repository launched, so it does not enter the picture — not the head pane, not
    a job's dev-server pane, not a shell a person opened.
  - **Moving** is `pane_moved`. It carries the whole moved pane (`pane`), `previous_pane_id`,
    `previous_tab_id`, and the emptied closed tab (`closed_tab_id`). Order matters: measured, the emptied
    tab's `tab_closed` comes **before** `pane_moved`. So a pane dropped from the picture by a closed tab
    re-enters a new tab with `pane_moved`.
  - **Disappearing** is `pane_closed` and `pane_exited`, and `tab_closed` and `workspace_closed` that take
    panes wholesale. Measured: closing with `workspace.close` brings `workspace_closed`, but **when the
    pane's process ends itself and the workspace disappears, no `workspace_closed` comes**. Only
    `pane_exited` comes, and the workspace quietly drops from `session.snapshot`. Since the picture is per
    pane, a pane dropping is enough either way.

- **After herdr died and revived.** The snapshot received on reattach is not trusted as is. A pane a
  revived herdr rebuilt has its label back but nothing running in it and no token. With no token it does
  not enter the picture, and even a pane with a token enters only if `layout.export` answers a `command`
  for it — because even a handoff like herdr taking over a process may carry a token, a pane with no
  command is not a run. The runs that were in that pane are all read as ended — that is the fact. It never
  leans toward assuming alive on no answer. While the subscription is cut and herdr's socket still takes
  a connection, the last picture stands; once the socket refuses one, no herdr is there and the picture
  answers as holding nothing, since what ran in herdr's panes went with it. A ghost living forever is
  the one dangerous direction in the union.
- Confirmation is only against the snapshot. The stream tells what herdr just did, so if it says a token
  was attached, that named run really is in that pane.
- **A script not holding a subscription** has no picture, so it waits once for `session.snapshot` and reads
  the pane's token. A script has its own end, so it can wait.

### Agent status is subscribed by pointing at one pane at a time

- **`pane.agent_status_changed` requires `pane_id` in the subscription.** The whole set of panes cannot be
  subscribed at once, and omitting it is refused with `invalid request: missing field 'pane_id'`. So the
  liveness picture does not use it.
- **What is subscribed without a filter is `pane.agent_detected`,** and the PaneInfo `pane_updated` carries
  has `agent` and `agent_status` in it. A side needing to follow one pane's status subscribes that pane
  pointedly and separately.

### What the sweep tells about work that is open

The dead-job sweep, once a minute, tells the supervisor two things about the work it walks, each as a fact and
none of them as an order. What to do about any of them is the supervisor's. The chat receiver's clock runs it,
agency's server's.

- **A job circling.** An open job re-invoked past the runaway ceiling inside a process that never exits.
  It is held to the count and to no clock, and told once per job.
- **A repository standing idle.** A repository none of whose checkouts holds a job while its own queue holds
  work, for five minutes. It is told once for the stretch; the record goes when a job takes one of its
  checkouts or its queue empties, and a later stretch is told again. The owner's pause is not a stall and is
  never counted as one, and neither is a machine short of room (「Room on the machine」 below).
- A stage of a managed co-work is left to the co-work runner, which watches its own stages.

## What works and what does not per harness

herdr gives a place and a pty. It does not make a program that reads no input read it because it entered a
pane. So the earlier investigation's conclusion holds under herdr too.

| Provider | The road to put words into a running run |
|---|---|
| claude-code | **Works** — the resident program takes them with `agent.prompt` at the next tool result (measured) |
| codex | **Works** — Claude Code's resident program takes them with `agent.prompt` at the next tool result |
| openrouter | **Works** — Claude Code's resident program takes them with `agent.prompt` at the next tool result |
| deepseek | **Works** — Claude Code's resident program takes them with `agent.prompt` at the next tool result |
| registered | **Works** — Claude Code's resident program on the gateway takes them with `agent.prompt` at the next tool result |

- **Headless (`-p`) cannot use this channel.** Two things both block it. herdr does not see it as an agent,
  so `agent.list` answers with an empty array, and `-p` does not read input in a pty at all —
  `Error: Input must be provided either through stdin or as a prompt argument when using --print`. In a pty,
  stdin is a terminal, so print mode judges it has nothing to read.
- **Words for a surface that takes none mid-send** stay in the store or the conversation's buffer and are
  delivered after the send ends.

## Folding travels with the resident program

- **A supervisor folds inside its own resident program.** The fold is the surface's fold put in as a send — `/compact` in Claude Code, which writes its compacted marker and keeps the session id
  (measured) — so the fold stands on the same prefix as every other send of that supervisor.
- **A role's session folds inside a run's program,** between sends, once it is past its role's compaction
  threshold (`docs/sessions.md`, 「Session compaction」), so the fold stands on the prefix its runs stand
  on.
- **No agent on Claude Code folds outside its program:** the supervisor's fold with no pane to stand in fails
  as its send does, and a host agent on another harness folds as that harness does.

## The cache prefix

The prefix comes from the command line and the files it points at. Neither a parent process nor the cgroup
enters the prefix.

- **Putting into a pane alone does not move the prefix.** The same argv run once directly and once in a pane
  had `cache_read_input_tokens` of 9836 the same.
- **Going interactive moves it.** `-p`, `--output-format stream-json` and `--verbose` drop, so the argv
  changes, and a warm worker session dies whole once. Measuring side by side in the worker cwd with the same
  prompt: print mode `cache_read_input_tokens` 12518 with `cache_creation_input_tokens` 19793; interactive
  **read 0, create 54741**. Read being 0 is what says the prefix moved, and the interactive prefix being
  larger is because the CLI lays more of its own on interactive.
- **The move is paid once per session.** A supervisor's sends, pings and folds all stand on the
  interactive prefix. The chat's session moves once, on its first resident send, which the fresh-start path
  treats like any other prefix that changed (`unified-bmo.md`).
- **The settings file and the slash commands do not move it.** On the chat line's argv, a run with the
  settings file carrying the status line and the hooks read every one of the 14,498 prefix tokens a run
  without it wrote, and the other way round; a run with `--disable-slash-commands` read them all too
  (measured). So the resident chat line drops that flag, which it must to take `/compact` and `/clear`,
  and keeps its prefix.
- **The chat line comes up interactive on its own flags.** Its argv without the print-mode flags — the
  system-prompt file, the emptied setting sources, the strict MCP configuration, no Chrome, the
  permission mode and its tool lists — with `--settings` added comes up, stops at the
  folder trust like the worker's line, and runs the status line and every hook the settings file names
  (measured). The worker's line already runs interactive with its MCP configuration, plugin directory,
  and denied tools. A flag that takes a list — the tools shown, allowed or denied, the
  MCP configuration — reads every word after it as another item, so it never ends the line (measured: a
  prompt placed after the allowed tools was read as a tool).

### The keepalive ping goes into the same program as the sends

- The ping exists to warm a supervisor's prefix, so it must stand on the supervisor's line. A
  supervisor's sends go into its resident program, so the ping does too: wait for the program to sit
  `idle`, put one `«keepalive»` in with the same `agent.prompt` a send takes its work with, and read the
  answer from the record. A ping that finds a send working is skipped: that send is keeping the prefix
  warm itself.
  - A ping is known by the mark its run carries, never by its words. agency's own touch is composed by
    the one window like every send of the supervisor's, so it carries the room's memories and reference ahead
    of the `«keepalive»` line (`bmo-window.md`).
  - A person attached to herdr sees the ping in the same program as the sends.
  - The cache the ping reads and writes is the cache the next send reads. Pinging on another line warms a
    prefix no send uses.
- **A supervisor is pinged in its resident program,** on the providers its row switches warming on for
  (`docs/keepalive-schedule.md`, 「Whose prefix is warmed」). A role's run keeps no program — its pane closes
  with the run — so the kept session of an agent that keeps its cache warm is pinged by one more send into
  that session on its run's own command, in a pane of its own (`docs/keepalive-schedule.md`, 「An agent's
  kept session」); every other kept session is resumed while its cache is still warm and opened afresh once
  it has gone (`docs/sessions.md`, 「A role's session」).
- **A ping goes out on the login the supervisor's session was opened under,** so the send after it finds
  the program the ping left standing on the same command (`docs/keepalive-schedule.md`, 「Whether a ping
  goes」).
- **The `PATH` a run apart is handed is the bot service's, whoever launched it.** It is the launcher's own
  `PATH` with every directory of the bot's service unit that it lacks added after it, read from that
  unit's file in the code root. A launcher on a narrow shell — a scheduled unit, a job's shell — would
  otherwise hand its runner, the head it stands up and the program in that head a `PATH` without the
  CLI on it, and the program could never be started. The launcher's own directories stay first, so a
  stand-in it put ahead of the real one is still what the run finds.
- **A run apart is handed the launcher's `HOME` by name.** The host starts every run on an emptied
  environment, and a runner of the `bmo` binary finds its data root, its trees and its Claude logins
  under the home it is handed; one started without it reads them under the filesystem root and fails
  at its first read. Nothing else of the launcher's own environment is handed beyond `PATH` and the
  `BMO_` variables, and the store's address is never among them: it names agency's own store, not the
  archive the program reads (`docs/store.md`, 「Connecting」). No `AGENCY_` variable is among them either, so
  a run holds neither the control token nor the control port: a verb of agency's it runs reads the port from
  the deployment's `env/agency.env` under `BMO_DATA_DIR`, and asks with the run's session token where a route
  takes one (`docs/api.md`, 「The control port」). A resident program is not handed it:
  the program's identity stays the same whichever side composed it, and the head clears its environment before
  it starts the program, so one may run without `HOME`. Every `bmo-agency agent-status` call
  finds the home in the user database then.
- **The environment passed to the resident program is only what is given by name** — `PATH`, `BMO_*` but
  the store's address (`docs/store.md`, 「Connecting」), the agent's name, the runtime directory and the
  session bus of the user's service manager (a `disabled:` bus left out), and the variables the line sets
  for its part (the variable removing git status from the prompt is one), with the agent's place named
  beside them. A program's environment is fixed when it starts, so what belongs to one run is not in it — the run's name, the job runner's marker, whether
  the run is a middle step of a work order, and every variable under the send prefix `BMO_RUN_`, where
  a launch names what else its run is about (the chat names its room and road there,
  `chat-mcp.md`). Every resident surface — Claude's, Codex's and the terminal client's — writes those into the
  agent's place as it puts the send in; a surface that runs a fresh program a send hands them on with
  the send as well, while the program that keeps one dsh session across sends reads them from the
  place. Everything the program runs — its hooks, its status line, the guards in front of a job's
  shell, the scripts a job calls — reads them there; a person's send carries none of them. A program
  started for one run is therefore the same program every run after it finds. The
  launcher's whole environment is not passed, because if the launcher is inside a Claude session, that
  session's mark variable follows and the CLI turns off record saving. With no record there is nowhere to
  read the send. The rest herdr's service lays on from its own environment.
- **The release a program reads is among them.** `BMO_DEPLOY_DIR` names it, and it is part of the
  program's identity like every `BMO_` variable (「The job's release」), `BMO_CLAUDE_ACCOUNT` alone aside, which
  names the account a program runs on (`docs/usage-windows.md`, 「Where readings come from」).
- **A program that outlived its replacement is ended.** Where the place already holds the program written and
  another is still standing, that one is asked to end, killed past the grace, and waited on until it is gone; a
  program on a node is only asked.
- **A token is handed as the file it stands in.** The tokens of agency's own deployment —
  `AGENCY_CONTROL_TOKEN`, `AGENCY_BRAIN_TOKEN`, `BMO_JOB_TOKEN` and
  `BMO_JOB_CHAT_TOKEN` — are never handed by value: not in a resident program's environment, so not in the
  program a place holds, not in a run's, and not in an MCP configuration agency writes. Each goes as its
  name with `_FILE` after it: where agency's own environment holds the value, naming a file agency writes
  from it under the data root's `secrets/`, readable by its owner alone and written again only where the
  value changed; where that environment names only the file, naming that file. Every reader of
  them in what agency starts — its verbs and its MCP server, its tools, the event relay, its brain and node
  clients — reads the variable and then the file. Where the file cannot be written the value is handed as
  it stands, and agency's log says which and why.
  - **What still goes by value, and why.** The place's session token, `BMO_MCP_TOKEN`: the harnesses read a
    server's bearer from their environment alone (Claude Code's `${BMO_MCP_TOKEN}` in the configuration,
    dsh's `process.env`), and the token is the place's own, issued for one program with the line's
    capabilities and taken back once no written program carries it. A provider's key the harness calls with
    (the route's `key_env`, DeepSeek's and OpenRouter's), which dsh reads from its environment alone.
  - **A place written before takes the files at its next composition.** The token variables are part of
    the program's identity, so the first launch that composes an agent's program again writes the new one
    into its place and ends the one standing, which the head starts again on the same session
    (「One standing pane per supervisor」). A place no launch composes again keeps what it holds until
    `bmo-agency hand-tokens` rewrites it, which a deployment runs once its new server stands: every place's program has each token it holds by value replaced
    by its file, its identity made afresh, and a program standing on it goes on as it is until it next
    starts; on a machine whose agents have stood no place yet, one just installed, it rewrites nothing and says so.
- **The pane's terminal is the head's to hand on.** The program draws on the terminal of the pane it
  stands in, and nothing the launcher holds says what that terminal is — a job's runner is a unit with no
  terminal at all. So the head, as it starts the program, lays the pane's own `TERM`, `COLORTERM`,
  `TERM_PROGRAM` and `TERM_PROGRAM_VERSION` over the program's environment, where the pane has them. A
  program started without them reads as a terminal with no colour. They are not part of the program's
  identity: the same program in another terminal is the same program.
- **The pane's herdr variables are the head's to hand on too.** herdr sets every `HERDR_` variable per
  pane — the pane, its tab and workspace, herdr's socket, its binary and the mark that the program runs
  inside herdr — and a program reports its own state to herdr by them, so it shows in herdr's agent list
  as idle or working. The head lays every `HERDR_` variable of its own environment over the program's, as
  it does the terminal's. They carry no secret, and they are not part of the program's identity either:
  the same program in another pane is the same program.

- **Measured side by side** (worker cwd, Opus 5, pinging on a store copy then launching a job continuing
  that session at once):
  - **argv.** Reading both panes' processes from `/proc/<pid>/cmdline` and comparing, the rest, minus the
    session tail (the ping `--session-id <uuid>`, the job the same uuid with `--resume`), is identical to the
    byte. `worker_prefix_digest` is `fcd06b63b1186bf602a9bd1fc768ee96` for both.
  - **environment.** From `/proc/<pid>/environ`, the only differences are per-run values — `BMO_RUN_NAME` and
    herdr's `HERDR_PANE_ID`, `HERDR_TAB_ID`, `HERDR_WORKSPACE_ID`. The git-status-removing variable is in
    both, and the Claude session mark variable is in neither.
  - **cache.** Measured twice. In a new session with a cold cache, the ping was read 0 create 53544, and the
    job launched at once was **read 53544, create 3856**. With only the system prefix warm, the ping was read
    32178 create 21523, and the job launched at once **read 53701 create 3948** — 53701 is exactly the ping's
    read plus create. Both times the job read every token of the prefix the ping stood on with none missed,
    and wrote only the job's prompt anew.
  - The two ran as two programs one after the other on the same session, which is how a role's run
    resumes a kept session: the next run on the same command reads the prefix the last one left while
    its cache is warm.

### The job's release

- **A job is launched on the release the deploy tree's link names at its launch, and keeps it to
  its end** (`deploy.md`, 「Jobs at work across the restart」).
- **The launch resolves the link** and starts the runner's unit with `BMO_DEPLOY_DIR` naming that
  release by its real path, the runner's executable and working directory taken from the same
  release.
- **The runner's code tree is that release,** so the worker line it composes names the release's
  settings, plugin and rules, and its launches start the release's verbs.
- **The pane carries it.** `BMO_DEPLOY_DIR` is a `BMO_` variable, so the pane's program is handed it
  by name with the rest, and the worker's own hooks and the scripts the job calls read the same
  release.
  - The place's status line and its send hooks are the exception: they report to the running bot,
    so they run the verbs' binary under the link.
- **The bot hands on the release it runs on** to what it stands up itself, a supervisor's program among
  them. A job's run stands its own program on the job's release in a pane of its own.
- **Agency's deploy tree is its own:** its link is `deploy` under `$HOME/.local/share/bmo-agency`,
  with the releases it names beside it, and it holds agency's binaries, its prompts, its tools and its
  units and nothing of another service's. The data root is not agency's alone:
  `$HOME/.local/share/bmo/data` is the one agency shares with the services that read its files — its
  environment file, the agent places, the store's address — and the agents' directory beside it is
  shared the same way. Another service's program agency hands a run or a node, the CLI's `bin/bmo`
  among them, is found in that service's own tree, never in agency's.
- **The server knows its release from its configuration.** `AGENCY_CODE_DIR` names the tree the
  deployment started it on, a release by its real path; `AGENCY_DEPLOY_DIR` names the deploy tree's
  link, agency's own where unset; `AGENCY_SOURCE_DIR` names the base checkout, the working directory
  where unset. The code tree is the named one where it holds code, else the link's, else the working
  directory, and it is what a child is handed in `BMO_DEPLOY_DIR` where the launcher names none. Text
  a person reads names the link wherever the link holds code.
- **No release path enters the text a job reads.** The job's prompt names the deploy tree's link
  wherever it names a path of the tree, and the worker prefix's word is read with the release taken
  out of the line's paths (`deploy.md`, 「What the prefix is made of」).
  - A command the prompt hands the job — landing its branch, its dev server — names the verbs'
    binary through `BMO_DEPLOY_DIR` with the link standing in where it is unset, as the worker's
    hooks do, so it runs the job's own release.
  - A document the prompt points at is read through the link, out of the live release.

## What a person launched

When the owner attaches to herdr, all panes show — a fixed agent's workspace and its runs, transient runs,
and what the person launched.

- **Typing an interactive agent into a shell inside a pane herdr already has** is recognised by herdr.
  Measured: it was caught as `"agent":"claude"` and even the blocked→idle state change was followed. It finds
  it by scanning output and title, without a structured launch.
- One server is shared by several clients. The official CLI and a raw socket client attached to the same
  server saw each other's workspaces.
- **No: a process herdr did not launch cannot be grabbed.** Of the 102 methods none attaches to an
  already-running pty, and herdr launches its own child per pane. So a shell started inside herdr is caught,
  and a shell already running in another terminal is not. To have your work caught, the way is opening the
  shell inside herdr; there is no way to pull an already-running one from behind.

## Room on the machine

Jobs, their closes, their browsers and model training share one machine, and nothing about a free
checkout says the machine has room for another job. So the machine itself is read before a job is
launched, and watched while jobs run. The node service reads the machine and reports its standing (the
node service's `docs/machine.md`); agency judges the limits below, which jobs are open, which of
them run a browser, and whose a place is.

### What is read

- **The machine, by the node service:** the kernel's pressure, load, memory, swap and the data root's
  disk, every browser main process and every process worth naming, each with the agent its environment
  names. That is `BMO_RUN_AGENT`, the agent a send is, which a job's program carries as its worker's name
  and every process under it inherits, a dev server and a typecheck it starts among them; the node
  service reads it as its `scope_variable`, set in its configuration, and with none set no place holds
  anything. Agency asks it for this machine
  through its published client and reads the standing: the reading, what each place holds, how many
  browsers run and the largest processes.
- **The jobs, by agency:** every job at work on this machine — a job's run open in the executions, and a job
  whose own row stands starting, running or under a review that keeps its checkout, each checkout counted once,
  whose repository's row names no work node. Only a run whose agent names a checkout of this machine is such a
  run: a run that names its own place — a job's thrown-away send and its native child, a room's daemon, a role's
  agent's run — counts nothing, and the job such a send belongs to is counted once by its own row. A job the
  queue launched runs as an execution that names no agent, so its own row is what counts it. A job of a
  repository placed on a work node is that node's and is not counted here.
- **The jobs in progress, by agency:** of the jobs at work, those going on now. A checkout whose open jobs all rest
  is left out: a job held waiting for a road (its hold of kind `road`, as a provider answering 502 leaves it),
  one held waiting for a seat of its stage's role before that send goes out (its hold of kind `seat`), one
  standing under review, one whose send is its close, and one whose item's close merged its commit. A wait of any
  other kind still counts the job. The job-count limit is judged on this count alone.
- **The jobs with a browser:** those whose place holds a browser in the node service's standing.
- **Whose a place is:** a place a job's run stands in is that run's, and its job and item are the ones
  the run's send named (`docs/api.md`, 「sessions」, a send's context); any other place is that agent's
  own.
- **A reading that cannot be had holds nothing.** A node service that cannot be asked holds nothing of
  its part and a standing that cannot be read counts no browser; the job count still holds.

### The limits

- **The limits are rows of agency's settings table**, keyed `machine_limit:<name>`; for the four judged
  over the machine's reading a missing row, or one that is not a positive number, reads as the default, and
  the two job counts have none: no fixed number of jobs holds a launch, so a count holds only where the
  owner wrote one, and otherwise how many jobs run is bounded by the roles' caps (`docs/role-slots.md`, 「The
  cap」), the agents free to carry them and the machine's own room; a repository's checkouts never bound it
  (`docs/worker-slots.md`, 「A checkout for every launch」). The four judged over the machine's
  reading are agency's: the node service reports the standing and judges only the alerts it tells.
- **What holds a launch,** any one of them met:

  | Name | Default | Met when |
  |---|---|---|
  | `launch_memory_full_pct` | 5 | memory `full` over the last minute is at or above it, in percent |
  | `launch_memory_available_gb` | 4 | `MemAvailable` is under it |
  | `launch_load_per_thread` | 2 | the one-minute load divided by the thread count is at or above it |
  | `launch_disk_free_gb` | 20 | the free space of the data root's disk is under it, in gigabytes |
  | `launch_jobs` | none | the jobs in progress number at least the owner's count |
  | `launch_browser_jobs` | none | the jobs with a browser running number at least the owner's count |
  | `launch_line_per_running` | 1 | the runs waiting in the testbed's line number at least this many for each run going, one counted where none goes |
  | `launch_line_gap_seconds` | 120 | a run waits in the line and a job started fewer seconds ago than this |

- **The two limits over the testbed's line are the launcher's to judge,** since it starts the jobs: agency holds
  their numbers and words, and `GET /launch-room` answers without them. A row holding 0 reads as the default.
- **An item labelled `start-now=true` starts past every limit but memory and disk** (`urgent_room`): running short
  of either fails the jobs going on with it.

- **`launch_jobs` holds new work alone.** A stage of a job already under way is asked about and goes out while the
  count is met. A stage coming back can therefore take the jobs in progress past the count, and new work stays held
  meanwhile.
- **A launch waits only on memory the machine lacks now:** nothing is reckoned ahead for what the jobs at work
  may still grow into, so a launch is held only while the machine is truly short, and its reason says so with the
  figure read. A `machine_limit:launch_job_memory_gb` row an older deployment may hold is read by nothing.
- **The reasons are written with each figure whole:** `memory pressure <value>% >= <limit>%`,
  `available memory <value>GB < <limit>GB`, `load <value> >= <threads> threads x <limit>`,
  `disk free <value>GB < <limit>GB`, `jobs in progress <jobs> >= <limit>` and
  `browser jobs <jobs> >= <limit>`.
- **What is told as pressure** is the node service's to judge, by its `alert_memory_full_pct` (10)
  standing for `alert_minutes` (2) and its `alert_disk_free_gb` (20).
- **Measured basis,** on the 24-thread, 32 GB machine the jobs run on:
  - seven jobs at once, six of them opening browsers and then closing with a whole run of the suite
    each, beside a model's training: load 74, memory `full` 25% over a minute, about 30 GB of 32 in use,
    all 16 GB of swap taken, and herdr no longer answering `agent.list` within its five seconds;
  - an ordinary working day: about 16 GB in use, memory `full` under 1%, load between 20 and 35;
  - the disk line is about what a job's first minutes write — a build, a suite round, a store
    copy — beside the hourly snapshot's pack of about 8 GB; at a few gigabytes free, a job launched
    dies at its first write with `ENOSPC`;

### The background work's processors

- **The work running in the background shares one set of processors,** so it cannot take the machine from the
  other services. The set is whole physical cores, the share `backgroundProcessorPercent` (`docs/api.md`,
  「settings」) of them, taken from the highest-numbered L3 cache down, at least one taken and at least one left.
- **Bound are** the sessions' units, every top-level slice of the user manager but those the policy leaves,
  every transient service and scope of the user manager and every transient service of the system manager, save
  the units the policy and `backgroundSparedUnits` spare. The policy spares a person's own programs: the
  desktop's app and snap scopes and the panes of tmux; and the scopes of live talks' programs (「A live talk's
  program stands in a scope of its own」). A command's scope is not bound by itself, since it takes
  the processors of the slice it stands in; its memory is counted and capped like any other transient unit's.
- **A pass every five seconds** sets `AllowedCPUs` for the run of the machine on each unit that holds another
  value, so work detached from its session is bound too. It stops and restarts nothing.
- **The user manager's units need `cpuset` delegated to it,** which the deployment's `processor-delegation`
  step turns on; the system manager's need `sudo` with no password. Where either is missing, that manager's
  units are left as they are and the server's log says so once.

### A command stands in a scope of its own

- **Every shell command of a program that carries the shell hook runs in a transient scope of its own** in
  `bmo-command.slice`, so what it holds is told apart from its session's, and a command that grows without end
  is ended alone.
- **The hook's line** `bmo-agency command-scope <tool use id>` stands ahead of the command
  (`docs/live-claude-guard.md`, 「Agency's shell hook closes every command's standard input」). The verb asks the
  user manager for the scope around the command's shell, waits for the move a bounded time, prints nothing and
  always ends with 0: where no scope can be had, or the binary is gone, the command runs where it stands.
- **The scope is named** `bmo-command-<execution>-<tool use id>.scope`, the execution that of the run's own
  control group where the shell stood in one, and is described by the run's name and the folder's.
- **Its limits** are `policy/background-memory.toml`'s: `MemoryMax`, `MemorySwapMax` and `OOMPolicy=kill`, so
  passing them ends the whole command and nothing else. The shell offers itself first to the kernel's OOM
  killer, and what it starts inherits that.
- **The slice holds every command together** to the ceilings of herdr's unit, which the commands leave.

### A session is told of a command ended for memory

- **A session hears which command of its own was ended for memory and why,** one line a command in words of
  `policy/background-memory.toml`: the limit met, the program the kernel chose and the command as written, its
  line breaks and runs of spaces one space. What to do about it stands in the reader's system prompt.
- **It is looked for where a shell ended with 1 or 137,** the two a shell killed whole or one that saw its
  program killed comes to: after a call in the foreground, at a background task's notice as it is submitted, and
  after a call for a notice the program took in mid-turn.
- **The manager's word decides it:** the command's scope answers `Result=oom-kill`, looked for up to two
  seconds. The kernel's `oom-kill:` line then names the program and whether the command's own limit, the
  commands' shared one or the machine's memory was met; where the account cannot read it, the session is told
  only that the command was ended for memory.
- **A failed scope is cleared as it is told,** and the memory pass clears one nobody read after the time a
  shell left running is kept (`policy/run-groups.toml`).

### The background work's memory

- **The work running in the background is capped in memory only while the machine is short of it,** so it slows
  before the other services do and is never stopped or restarted. The numbers are
  `policy/background-memory.toml`'s and `backgroundMemoryPercent` (`docs/api.md`, 「settings」); a pass of its
  own runs every five seconds.
- **Counted are** the services and scopes that are background work as for the processors, each by itself: the
  sessions' units, the transient ones and those under a top-level slice the policy does not leave, and the
  system manager's transient services. A unit is spared where its name, or a part of its control group's path
  below the manager, matches a spared pattern; a unit holding a `MemoryHigh` of its own is left as it is. The
  cap is on their sum.
- **A cap is set** as a unit's `MemoryHigh`, at what the unit holds, once available memory is short and the sum
  is over the cap. Units are capped from the largest down, the sessions' own units last, until those capped and
  never raised hold what the sum is over by; a unit too small to matter is left uncapped. It is lifted from every unit once enough
  memory is available, the sum falls well under the cap or the share is 100 or more, and from a unit since
  spared at once.
- **While memory stays short and the sum over the cap,** one unit a pass gives memory back: the largest user
  unit never raised. The kernel takes it back first (`memory.reclaim`) and the cap then follows what the unit
  holds. The system manager's units are capped, raised and lifted alone.
- **A capped unit that is pressed,** its anonymous pages read back or its memory pressure over the policy's
  marks, is raised to twice the larger of its cap and what it holds, until the cap reaches the machine's memory,
  and gives nothing back until its cap is lifted. So the work's real use may pass the cap rather than crawl or die.
  A command's scope is raised only once it has held its cap for the policy's `hold_seconds`, so the heaviest
  command stands still first.
  A pass that cannot read one of the managers changes no cap.
- **A cap of the pass's is told by its run-time drop-in** (`set-property --runtime`), so a server started again
  lifts what the one before it set. While no server runs, the caps stay as they stand.
- **Never swapped out,** whatever the memory, are the services the policy and `unswappedUnits` name, held at
  `MemorySwapMax=0`; one no longer named is let go where that value was set at run time.

### The background work's disk

- **The work running in the background writes under one cap only while others' reads are slow,** so a memory
  recalled before an answer is not left waiting on the disk, and nothing is held while the machine is quiet.
  The numbers are `policy/background-disk.toml`'s; a pass of its own runs every five seconds.
- **The disk is the one the data folder stands on,** looked past a partition and a mapped device to the whole
  disk. A rotating disk, one that cannot be read and a folder over more than one disk are said once and left.
- **Capped is** the same work the processor bound holds, spared by the same patterns, each unit once: one below
  another such unit is held by that one's cap, so a spared unit inside a bound slice is held with it. A unit
  holding an `IOWriteBandwidthMax` of its own is left as it is.
- **The cap comes on** where a read takes a millisecond or more on average and work outside the background reads
  twenty times a second or more: 100 MB/s together, and 50 where it is still slow. Each thirty seconds without
  a slow reading raise it by half, and past 600 MB/s it is lifted.
- **The units that write share it equally,** those writing 5 MB/s or more, or half of a smaller share they are
  already held to; the rest are let go. What a unit swaps out is not counted as its writing.
- **The kernel counts a unit's disk use once asked,** so a unit not yet counted gets `IOAccounting=yes` and is
  judged from the next pass; until then nothing about the total changes, since its reads cannot be told from
  the others'.
- **A cap of the pass's is told by its run-time drop-in,** so a server started again takes the caps the one
  before left as the total and raises and lifts them as its own. While no server runs, the caps stay.
- **It is at work only once the user managers are delegated `io`,** which the machine's administrator does;
  without it the pass says so once, caps nothing and lifts what it holds. This has not been tried on a machine:

  ```sh
  sudo sh -c 'printf "[Service]\nDelegate=io\n" > /etc/systemd/system/user@.service.d/40-bmo-io.conf && systemctl daemon-reload' && systemctl --user daemon-reexec
  ```

  Taken back by removing that file and reloading both managers the same way.

### A launch waits for room

- **The launcher is the job unit.** Before it launches a job on this machine, after every refusal an
  item is owed and before any row is opened, it asks agency for the room (`docs/api.md`, 「road-blocks
  and launch-room」), and agency asks the node service for the standing and judges its limits.
  Where anything is held nothing is launched, and the launcher's answer names each reason with its
  figure.
- **A held launch is no refusal of the item:** it keeps its place, its approval and its launch wait
  untouched, and no run is counted against it.
- **While the room holds an item, no seat asks about it.** The ordered take reads the machine's room by this same
  reading — the machine's own reasons beside any notice a launcher left (`launch_room`) — and a seat puts no item's
  ask while it is held, so no supervisor's answer is spent on a launch that could not start. A stage of a job already
  under way launches nothing, and is asked about all the same. Each waiting item's reason in the
  queue's standing then says the machine has no room, with each reason and its figure, under the code
  `machine-room-held` (「A free seat asks for the top item of its place」).
- **A launcher's hold is kept, and its end published.** A launcher may tell agency the launches it held and
  why (`PATCH /launch-room`); agency keeps the notice and reads the room while it stands. Once nothing is held
  it lets the notice go and publishes `launch-room.changed` on its event stream. A notice the launcher
  withdraws is let go without a word. The launcher's read — the machine's own reasons beside the notice it left —
  is the one the queue stands by: while it is held a checkout asked for is refused `machine-room-held` and no seat
  puts an item's ask save for an item labelled to start now that memory and disk let through, and this is the
  queue's one reason of the machine's room; a repository's checkouts never stand in for it,
  since each launch is given a checkout of its own (`docs/worker-slots.md`, 「A checkout for every launch」).
- **The machine's room is told to the owner only when a shortage lasts.** The same watch reads the room every
  `held_watch_seconds` whether or not a launcher held anything. A machine whose limits stay unmet for
  `held_long_seconds` (900) is told once to the owner's private room as `machine-room-held`, with each reason and
  its figure; a shortage that ends before that is told to no one. Once a shortage was told, the limits being all
  clear again is told once as `machine-room-returned`; it asks nothing of the owner, so it rides with the next
  round. Neither carries the queue's standing: the room's own change
  is the whole of what they tell, and nothing is launched by hand once the room returns — each free seat asks for
  the top item of its place again on its own, and the items that waited say themselves on the next ask (「A free
  seat asks for the top item of its place」). The state is kept as the settings row `machine_room_told`: `free`,
  `held` once told, or `short:<epoch ms>` while a shortage has lasted since then and not yet been told, so a
  restart tells neither again, and the first read after none was kept tells nothing.
- **The start of a work order is held the same way;** the stages its runner launches after it are
  the runner's own.

### A launch waits for the test line

- **A new job waits while the testbed's line is long** (`launch_line_per_running`), and while a run waits there,
  until `launch_line_gap_seconds` have passed since a job last started. The launcher reads this machine's lines
  alone (`bmo-testbed status`, asking no placed machine; a run placed elsewhere stands in them), and a line it
  cannot read holds nothing.
- **It holds as the machine's room does,** under the code `test-line-held`: no seat asks about the item, a kept
  answer waits and goes out by itself, and a checkout asked for is refused. A stage of a job under way and a loan
  to one are never held by it.
- **An item labelled `start-now=true` passes it** and every limit of the machine's but memory and disk. A kept
  answer of such an item stands through the item's changes, the labelling among them, and goes out at once. It is
  still asked about, and a `wait` answer still holds it.
- **The label is a supervisor's, or a person's who may change the item** (the job service judges a person's
  change); a job holds no tool that writes labels, and `POST /item-filings` refuses it from a non-supervisor.

### A free seat asks for the top item of its place

- **The queue's order is its priority.** A seat of a place takes the top open item its place serves that it
  could take, the order being the job service's own: the lowest priority (a negative one first of all), then the
  earliest place, then the lowest number. Nothing is launched because a seat is free: the seat asks first, and the
  supervisor answers.
- **A seat asks where all of these hold.** It is switched on, and for an item it would ask about it is a seat of the
  account that item is for, which the item's launch, made for that account, may take, and its road names a provider
  and a model; it can be used now (「An agent that cannot be used now」 below) and is not held back by its engine
  serving all of its runs at once (「A seat whose engine is full asks for nothing」); it is free, carrying no run at
  work, read as the launch reads it (`docs/role-agents.md`, 「When an agent is busy」); it belongs to a place and is not
  at rest (`docs/role-agents.md`, 「The place a seat belongs to」 and 「A seat at rest」); and it holds no ask already,
  save that a seat whose `start` answer is kept (「A kept answer is carried out when the block has passed」) may put a
  stage's ask beside it. To ask about an item, nothing holds that item's launch either (「A launch waits for room」
  and 「A launch waits for the test line」 above: an item labelled `start-now=true` is held by memory and disk alone);
  a stage of a job under way is asked about whether or not anything does. An item it could take stands open (approved, or
  raised with an unattended label), its queue is open and holds nothing, and it is the seat's: the seat's place serves
  the item (below), and its `agent`, `role` and `model` labels admit the seat (`docs/repositories.md`, 「An agent an
  item names」). What a job of agency's is at work on, what its close merged and only waits to go live, unless a run
  that carried it ended without going live (`docs/api.md`, 「assignments and jobs」), and what has its notices switched
  off are no items to ask for.
- **A seat's place serves its own items alone.** An item is served by its queue's seats
  (`docs/role-agents.md`, 「The place a seat belongs to」), so a global seat never asks over a project's item, and
  the queue's standing, its reasons and the items no agent runs are read by the same rule. An ask is taken back,
  and a `start` answer not carried out, where the seat serves the item no longer, as once the item has moved to
  another queue.
- **A stage waiting for a seat is asked about before the top item.** A job's stage that names no agent waits
  with a `stage_seat_wait:<job>:<key>` settings row naming its item, stage key, role, model, place, account and
  checkout node (`docs/job-review.md`, 「Stages」). A free seat that may take it — of the same place and role, on
  the model the stage names where it names one, a seat the wait's account may take, and standing where the job's
  checkout stands — asks the supervisor about that stage before asking about any item: the oldest wait it can
  take first. The wait's account offers the account's seats whether or not any open item is for that account, so
  a seat asks about the waiting stage even when no open item stands. The question names the item's number, the
  stage key and the role, and carries the two answers
  `start` and `wait` as an item's ask does. `start` gives the stage that seat's agent through the move a
  supervisor makes, records the ask as `seated`, and forgets the wait; a move refused is refused as any answer
  that could not be taken is. `wait` is read by the rule an item's `wait` answer is (below): the first line is the reason, the second what it
  waits for, split by commas or spaces. The ask closes `waiting`, and the stage's wait row keeps when it was given, the
  reason, the conditions as written and the seat that was asked, with no label written on the item. The stage is asked
  about again only once every named condition has come, or at once where one can never come, by the same rule as
  an item's; a wait naming nothing ends when another job of the job's repository ends, and is refused where none
  stands. The job the stage belongs to is not counted. A wait that names the job itself, no reason, a thing that
  has come, or an item that does not exist is refused, and a refused stage is asked about again only once
  `ask_again_seconds` has passed since. A wait naming the asking seat holds that seat off while a job of another item
  stands on it. The reason and conditions are shown on the job in the item's states (`docs/api.md`, 「item states」),
  and the answer publishes `job.changed`.
  A stage ask whose wait is gone or whose seat no longer serves it is taken back. Waits of ended jobs are
  forgotten. A stage ask whose question was taken back unanswered ends as an item's does, and its stage rests
  `ask_again_seconds` before it is asked about again. One seat holds one open ask and one item stands one ask, so a job's stage and its item never hold two
  open asks at once. A wait row that names a busy agent is a stage still in that agent's line: the question says it
  goes out there if that agent frees first, and `start` moves it as a stage under way is moved (`docs/job-review.md`,
  「A stage moved to another seat」).
- **A seat promised to a moved stage asks for nothing.** A live job whose current stage names an agent that holds
  no active slot request of the job's own promises that seat; until the job is let in on it the queue's take asks
  no item and no other job's stage of that seat, whatever its place or role. A job whose review is
  parked, and a job held waiting for a road or a supply, is promised no seat. The promise is read from what the job
  keeps, so it holds across a restart of agency (`docs/job-review.md`, 「A stage moved to another seat」).
- **The ask is a question of the job service, put in the seat's name.** `askerName` is the seat, `itemId` the
  item, `addressee` the supervisor and `supervisorOnly` true, so it never stands before a person; it carries
  the two choices `start` and `wait`, and no recommendation, because whether the work may start is the
  supervisor's judgement and not a default. `toldByAsker` is true: the notice is agency's to put, so it can see
  the failure and close the question `unsent`. One seat holds one open ask and one item stands one ask, so an item is
  asked about once however many seats could take it; the seat asks nothing else while its ask stands open, and
  the next seat asks when that one closes.
- **The ask goes out under the supervisors' own caller, and nothing else of the take does.** The caller is one
  the service marks as supervising the work: agency's key, whose unit the service's relations make a member of its
  supervisors, with the token `BMO_JOB_CHAT_TOKEN`, or the file `BMO_JOB_CHAT_TOKEN_FILE` names, behind it. The
  service takes a question the supervisor alone answers from that caller alone and answers any
  other 403 `not-the-addressee`. Every other road the take works goes under agency's key with the deployment's own
  token behind it, which the service answers alike on them: the question's withdrawal and its `unsent` close, which move its state and name no
  addressee; the readings the ask is worded from, of items, queues, notes and work orders; the two roads that write
  an item's labels; and the lease, whose holder it reads only for an item a caller raises from another. The answer
  is not read at all, but comes on the service's event, and neither the reminder nor the refusal told back is a
  call on the service: both are notices of the receiver. A deployment naming no supervisors' token is the take's own
  failure, with what to set (「A take that cannot work an item says so」).
- **What an ask carries.** The supervisor judges what may run alongside what, by repository and by the nature of
  the work, from the ask's own words: the seat, its role, provider and model and the place it belongs to; the
  item, its number, title, priority, place and who asked for it; its repository, and the jobs of that repository
  running now with the seat each runs on; the item's `role`, `model` and `agent` labels; how many runs at once its engine's registration serves and how
  many are at work; the road the seat's run would go out on now — the first of the seat's own roads, walked from the road its agent
  runs on now, that answers, with its login, or the refusal of the first where none does — so a wait for a closed road is never
  answered of a seat whose next road stands open; and what the item already waits for. An ask told again from an
  event says no road. Nothing of it is a list of every item the seat could
  take: the seat asks about one. Where the ask is not the seat's first of its run, its words say whose answer the
  orderer already gave that seat and what it was (below), so the run is read from one notice.
- **The ask is told once and replaced, never added to.** Its notice stands in the orderer's room under a kind of the seat's own, naming the
  seat and that room and not the item, and is kept while the ask is open; agency keeps one row of its outbox per ask,
  under the item and the seat, so an ask taken back lets go its own row and no other notice. The asks a seat puts
  one after another are thus one notice of the room, and the room is woken once for each ask the orderer must answer and
  no more: where the notice of the seat's earlier ask has still to reach a send there, the next ask takes that
  notice's place in it, and where the earlier one was carried, the next ask says only the item now asked for and
  what has moved in the standing since it (「The queue's standing, and why each item waits」).
- **A seat's run of asks stands under the answer already given it.** While the seat works down the queue it holds no
  job of its own, and each ask it puts is told with the `wait` answer the orderer gave the ask before it, whatever
  queue its item waits in — the item waited and the reason it gave — which holds for the whole run, so the orderer
  reads one continuing stretch of work down the queue rather than a fresh question out of nowhere per item. A `start` that put a job on the seat, or a job
  of it started by hand, ends the run, and an ask taken back with no answer carries nothing onward. So does time: an
  answer older than `run_answer_seconds` (`policy/queue-idle.toml`, thirty minutes) is carried no further, and the
  seat's next ask is a fresh question, since a wait given for what stood then — a login at its limit, a job running
  — is not read as standing for ever by a run that puts no job on the seat.
- **An unanswered ask is told again on its own span, and taken back when its item moved.** Where the supervisor has
  not answered, the job service's question wait returns the question to the same supervisor and tells
  `question.due`; the notice is put again only past `ask_again_seconds` (`policy/queue-idle.toml`, ten minutes), in
  place of the one not yet read, so a supervisor inside one long send is told once and not every minute. An ask whose
  item was taken, changed state or was put on hold, or whose seat serves it no longer, is taken back: its
  question is withdrawn, its seat's notice with it, and the seat asks the next item. An ask whose question somebody
  else withdrew or closed `unsent`, or the job service holds no longer, ends on the take's next look: it is told no
  more, its notice is let go, its seat may ask about other work, and its item rests `ask_again_seconds`.
- **`start` is carried out by the agency's queue, on the same pass that reads the job service's events.** The
  event of an answer reaches that pass within its `check_seconds`, so an answered ask is worked out by the next
  pass and not by a wait of its own. It reads the item, its notes and its labels from the
  job service itself, so a job the queue took starts on the same thing a job handed over by hand
  starts on, and takes the three steps a launch has always taken in that order: the item's lease in the job
  service, held on the seat's own name and naming the item's `assigneeName` where it has one, since an item
  with an assignee is taken only by a lease naming that assignee; then `POST /assignments`, which lends the
  lowest-numbered support checkout of that repository that nothing holds, its repository read against the
  seat's own side (`docs/worker-slots.md`, 「A checkout for every launch」); then `POST /jobs`, with the item's
  `agent` label set to the seat, so the run goes out on that seat alone. These three calls are the agency's own
  boundary calls, made on its control token, so a launch the queue took is judged and written exactly as one a
  person handed over. Where any of them refuses, what the launch had already taken is let go before the sentence
  is given back: a checkout lent is lent no longer and the item's lease is given back, so a launch that never
  started leaves neither behind.

- **`wait` needs a reason and names what it waits for, as data.** The reason goes on the item as its
  `waiting-why` label and what it waits for as its `waiting-for` label, a list of parts: `#<number>` for that
  item's end, `#<number>:deploy` for its going live, `@<seat>` for that seat freeing, and epoch milliseconds for
  a moment. Several named means all of them. Where nothing is named, the wait ends when a job of the item's
  repository, or of the seat its `agent` label names, ends. An item's end is its standing `done`, `dropped` or
  `merged`, or its work being over the other way: no job of it stands open and one of them ended at or after the
  moment the wait was given, whichever of the two comes first. A job of it that ended before the wait was given is
  no end of work nobody had yet asked anybody to wait for, and a job of it still open is no end at all however many
  of its earlier runs closed — a job handed to another session or relaunched is that work going on, and the wait
  waits with it. The moment the answer is given reads the same way, from itself: what has come already, and is
  refused so an answer never loops, is the named item standing at its own end, a seat free then, a moment past
  then — never a job of it that closed earlier, for an item sent back, stopped or relaunched stands open with a
  closed job behind it and its work is still to come. One part reads otherwise where the ask carries it: a
  `@<seat>` naming the seat of the ask that carries it is not read as that seat's freeness, since a seat naming
  itself asks to finish the job it holds first — for that ask the wait has come when the seat holds no standing
  job any more (a job carries its seat under its own name, which is not the checkout it runs in), and not before.
  The answer's moment, every later look that lets waits go, and the answer of where an item stands, which tells
  each part of the label as that item's own wait has come (`docs/api.md`, 「item states」), all read this one rule,
  asked-seat rule included, so a kept wait is never let go by one road and held by the other and no screen works
  the rule out again. An item's going live is its standing `done` or `dropped`, or its standing `merged` with its commit no longer waiting for its repository's batch deployment; an item open again with its close still waiting for the batch has not gone live.
  Until every part has come no seat asks about the item, so one answer spares
  the same question from every seat; the moment they have come the agency takes both labels off and the item is
  asked about again in its place in the order. A `waiting-why` written by hand with no `waiting-for` is read as a
  wait that names nothing. A `wait` naming a thing that has already come, or an item the job service does not
  hold, is refused with the sentence that says so and the item is asked about again, so an answer never loops. A
  wait whose named thing can never come any more, its item dropped or its seat removed, has come.
- **`wait` never takes the item off the queue, and answers never move to a person.** A supervisor who wants the
  item on another seat answers `wait` and launches it there by name himself: a launch naming its agent is the old
  road and stands. `wait` asks nothing to be held; putting an item on hold stays the owner's act.
- **The agency starts a job on an answer, or on a name, and on nothing else.** It never launches an item because
  a seat is free: the ask is the gate and the supervisor's `start` is the leave (`docs/role-agents.md`, 「Which
  agent a run takes」).
- **The take runs on a clock of its own** (`policy/queue-idle.toml`, `take_seconds`) and on the job service's
  events, so a seat that freed and the top item of its place come together in seconds; an answer launches in the
  seconds the answer takes. The minute pass reads the queue whole and catches what no event reached.
- **An answered ask is carried out by the shorter road.** The take reads the answer of every open ask of its own at
  each look, and the event of the reply carries the same answer on the pass that reads the job service's events.
  Whichever comes first writes the answer to the ask and carries it out; the other finds it written and does
  nothing, so one answer is never taken up twice. A writing that stands on an ask still open past
  `ask_again_seconds` is taken up again, so an answer written by a road that ended before carrying it out is not
  lost.
- **An ask is put on the item as it stands at the moment it is put.** The look reads the queue whole, and an answer
  carried out between that reading and the ask — by the take's own reading of it, or by the event of its reply —
  has already moved the item. The item is read again before its question is asked, and one no longer open, no
  longer in that place, or set to wait is asked about no more; the next look reads the order afresh. One answer
  never meets two questions.
- **Two looks that ask at once put one ask.** The take's own clock and the minute pass each run a look, so two may
  ask for one item, or on one seat, at the same moment. The store's write decides: the ask written first stands,
  and the other look closes its own question `unsent`, keeps no failure, and holds the item as asked for by the ask
  that stands.
- **Judgement is not in the code.** Which seat may take which item, how the seats of an engine that serves two at
  once are shared, and what work is never given to which seat are the supervisor's, applied in the answer. The
  code knows the order, the conditions above, and nothing else.

### A seat a wait names itself asks for nothing

- **A `wait` naming the seat that asked holds that seat off.** Where a seat with a standing job of its own asks
  for another item and the answer names `@<seat>` itself, the seat takes no second job until the job it holds
  ends: it asks for no further item, and no other seat is asked in its place while the job stands. The items
  behind keep their place in the order with no wait written on them — the queue simply has no seat free to ask
  for them — and nothing is refused or held.
- **What ends it is the end of the job,** not the answer: the seat asks again once its job has ended, failed or
  been stopped, and a restart of agency changes nothing, because it is read off rows kept past a restart: the
  standing job in the jobs store, the ask carried out with that `wait`, and the `waiting-for` label the asked
  item still carries. An answer naming some other seat holds nothing off: that wait belongs to the item, and any
  seat free of its place may ask for the items behind it. A wait naming the seat that no ask of that seat's own
  was answered with holds nothing off either: a seat is held off only by a wait it was answered with itself.
- **A stage's wait answered so holds the seat off the same way,** the seat it names being the one that was asked.
- **The ask says so in its own words,** and the seat's row of the item says the whole reason at once: what the
  `waiting-for` label waits for, in the form `@<seat>` the answer gave, and the `waiting-why` reason written under
  it. One reading words both the ask and the row, so a supervisor is never told two different things about one
  wait.

### A kept answer is carried out when the block has passed

- **A `start` stopped only by the machine's room or a work node's checkout still at work is kept, not refused.**
  A repository on this machine is given a checkout of its own for every launch, so only a work node's one checkout
  can be at work. Those two
  blocks pass by themselves, and neither is the supervisor's to answer twice. The answer stands kept, with the
  sentence of what stopped it and the moment the item last changed, and nothing is held meanwhile: no lease, no
  checkout, no seat taken up, so the seat may still be asked about a stage. The take carries it out on its own next
  look, once the room has returned and, for a repository whose base stands on a work node, its one checkout there
  stands free, and puts no question again. It does not carry it out while the seat holds an open ask about a stage.
  Any other refusal — a road or a login missing, an answer that was not read, the item gone — is refused as an answer
  that could not be taken: the ask records the sentence, tells it once to the orderer, and the item is asked about
  again once `ask_again_seconds` has passed since the answer, so a launch that keeps failing does not put a fresh
  question to the supervisor every look.
- **Kept answers go out in the queue's order,** the most urgent item first. A try the machine has no room for ends
  that look's tries, so room freed meanwhile does not go to a less urgent item; a try stopped by a checkout at work
  passes on to the next answer. A new `start` that comes while an answer stands kept is kept with it, taking no
  lease, and they go out together in that order.
- **What the try itself changes on the item lapses nothing.** The lease a try takes and gives back moves the item,
  and the kept answer follows that moment; a change of anything else meanwhile lapses it.
- **A kept answer lapses, and then the item is asked about again,** where the item changed, was taken or was put on
  hold, or where its seat rests, is switched off, has gone, has moved to another place, or carries or is promised
  other work. A lapse takes the ask back without touching the question the supervisor already answered; the seat asks
  on its next look, in the queue's order.

### A take that cannot work an item says so

- **One look works each item on its own.** A look that cannot work one item — the job service would not answer for
  it, an ask would not be put or taken back, a kept answer would not go out — leaves that item as it stands and
  goes on with every other item and seat. Nothing waits behind a failure, and no seat is held from asking because
  another item is stuck.
- **The failure is the item's reason until the road that failed it is worked.** A look keeps what it could not work
  as the settings row `queue_take_failed:<item>` (`docs/store.md`), which holds the road of the take that failed —
  the ask, the withdrawal, the kept answer, the wait or an answer come on an event — the sentence said of it and the
  moment it was kept; the minute pass reads those rows back into the queue's standing, and an item standing so says
  so on its row under the code `take-failed` (`docs/api.md`, 「queue」), before any other reason of its own.
- **Only the work that failed lets a failure go.** The row is let go when that same road is brought off for that
  item — its ask put and told, its question no longer standing to be taken back, its kept answer no longer kept, its
  wait come off the item, an answer no longer lying untouched — or when the item leaves the queue, where there is
  nothing left to work. A look that never came to the item mends nothing: no seat stood free to ask with, the item
  waited behind others in the order, another seat holds its ask. Nothing of the failure changed between one such
  look and the next, so the row stands and the owner is told no second time. An item whose wait could not be taken
  off keeps its wait and its reason, so the queue is never silent about work it has stopped launching.
- **A take that cannot work its items is never only a line in a log.** While any item stands so, each receiver of
  such an item (「Whom a notice is for」) is told one instruction of its own items, `queue-take-failed:<key>`, naming
  each with the sentence and the next step, kept while any stands so, owed again when its set of items changes, and
  withdrawn once none does. An item the service no longer holds is told to nobody, and while one cannot be read the
  item notices stand as they are.
- **Labels are merged on one road.** Every part of an item's labels agency writes — the `waiting-why` and
  `waiting-for` a `wait` answer leaves on an item, and those two taken off again once the wait fills — goes through
  one function, the job service's `PATCH /items`, which takes `ids` and a merge of `labels`: a key given a
  value is set, a key given null comes off, every other label stands, and the 200 answer carries each item it would
  not change under `refused`, which is read as the failure it is. `PATCH /items/{itemId}` is never that road: it
  takes `labels` as the whole set of them and their values as text, so a merge sent there is answered 400 where it
  names a null and wipes every label it does not name where it does not (bmo-job's `docs/api.md`, 「items」). Both
  bodies, and the answer's `refused`, are the job service's own client types, so the merge that only the list route
  reads cannot be shaped for the member route at all and a change of one item cannot carry a label value the route
  has no place for.
- **A deployment that cannot ask at all says so, and never asks under the wrong caller.** The ask is a question the
  supervisor alone answers, which the job service takes from a caller its settings mark as supervising the work
  alone: a deployment naming a job service but no supervisors' token cannot ask for anything, so its whole look is
  refused with the sentence naming what to set, and told as any other stopped look. Putting the ask under the
  deployment's shared caller instead is never the way on: the service answers it 403, and a queue that only logs
  that looks, from outside, exactly like a queue with nothing to take.
- **A look that cannot read the queue at all is told as the items are.** Where the queue itself cannot be read, a
  job service mid-restart, a store that will not answer, a row of the take's own that will not be written, nothing
  was worked, so there is no item to hang the sentence on. The whole look's failure is kept by the process that ran
  it, beside the front (the store being what such a look often could not reach), and told to the platform owner's
  private room in an instruction of its own, `queue-take-failed:look`, once it has stood stopped for
  `take_stall_seconds` (`policy/queue-idle.toml`): one restart of what the queue reads stops a look or two and tells
  nobody. It is told again where its cause changed and let go, the instruction with it, by the first look that runs.
  That pass stops there rather than telling an empty reading, for an empty standing is nobody's queue and telling
  one would take back the notices that still hold and say the queue is clear when nothing was read.
- **The failure of one item is never the reason the queue stops looking.** A look that worked some items and not
  others says each of the failed ones and goes on with every item and seat it can reach.

### An agent that cannot be used now

- **The minute pass reads why each free agent's run could not go out now,** and an agent with such a reason
  is neither idle nor offered to an item, however free it is. The reasons are the system's own, read in this
  order, the first that holds being the one kept and told:
  1. its home node, where it names one, is not heard: no launch goes to a node whose link is down
     (`docs/work-nodes.md`), and a link not heard in the last twenty seconds is down;
  2. its road's provider is switched off by the owner;
  3. a block stands on its road: a send's answer said the provider cannot serve the model now, a limit met (a
     429 among them), a credential or a balance refused, or an outage, until the moment the block opens
     (`docs/provider-order.md`, 「A road that fails」);
  4. on the registry's road (`registered`, `docs/own-llm.md`), its registration is gone, switched off, or holds no
     address and names no card service;
  5. on a registration the card master stands, the card master answers that every node its card service is
     placed on is held by a claim or a lower tier, so no card can be loaded for it now;
  6. the registration's engine answers that it stands aside, with its reason;
  7. the registration's most runs at once (its `mostRuns`, or its addresses' mosts added up where every address
     names one, `docs/own-llm.md`, 「What a registration holds」) are met: as many jobs at work stand on agents
     whose road is that registration.
  A registration's health is asked once a pass for every registration an agent's road names; a master or an
  engine that does not answer gives no reason, so nothing unknown holds an agent back.
- **The reasons are said with their figures:** the node's name, the provider's name, the road, when the block
  opens and why, the registration's name, the master's or the engine's reason, and the runs at work against the
  most. Their words stand in `policy/job-notices.toml`, `[catalogue.unusable]`.
- **A seat at rest is held back the same way and for another reason.** These seven are read off the machine; rest is
  the owner's own switch, so it is never what lists a seat among the idle agents or what tells the owner a seat has
  nothing to take, and a resting seat keeps a reason row of its own, `at-rest`, whichever of these reasons it may
  also carry (`docs/role-agents.md`, 「A seat at rest」).

### When an agent is idle with a job of its own resting

A seat freed by a job of its own that waits is free for one more job and is no idle agent (`docs/role-agents.md`,
「When an agent is busy」). What its own job waits on is said with it, wherever the queue tells the seat, so
nothing recommends a launch on a seat by leaving out the work that seat holds.

- **What is read.** The job's own row carries the resting mark, and which part of that
  reading holds it is read off this server's watches: its program resting on its own background work, its send
  waiting on shell commands alone, or, where no watch of this process names it (a mark written before this server
  stood), marked resting simply.
- **The queue's standing names it under its own heading.** A free agent holding such a job is not listed among
  the idle agents: it stands under its own heading with the job, its item and the words for what it waits on. Its
  row of `queue_reasons` carries that same reason under the code `job-resting` rather than an idle one, so
  `GET /queue/standing` answers the same telling a notice carries. The seat is still counted among those an item
  could start on, and nothing about a launch changes: this is a telling, not a holding back.
- **A seat's ask says it too.** The ask a free seat files names the jobs of the same repository already running;
  one of them that stands resting is named with what it waits on, so the supervisor answers the ask
  knowing the seat holds a job resting on a run of its own rather than a seat with nothing going on.
- **What it does not change.** A seat holding a resting job is read as any other free seat by what the owner is told
  of idle agents (below). The console's face of the same fact, a job shown as at work when it waits on its own test,
  is the item that carries the job's waiting state into its answer and the screens.

### An idle agent with nothing to take is told to those it works for

- **A seat is kept from work** where its agent is free and can be used, could take no open item, and at least one
  item keeps it: an open or paused item of its place, its role and its receiver (「Whom a notice is for」) that its
  orderer has not made wait and that either is a project's item for no account or has a launch that may take the
  seat. A free seat with no such item, one copied to a project with nothing to do among them, has nothing anyone
  must decide and is told to nobody. A seat at rest is not free here.
- **The time and the telling are kept by pair,** an item with the role and model of a seat it keeps. Once a pair has
  stood for `unused_seconds` (`policy/queue-idle.toml`, fifteen minutes) the receiver of those seats
  (「Whom a notice is for」) is told one instruction of them, `agents-unused:<key>`, and each pair is what makes it
  told once: a seat taking or ending a job tells nothing again, while an item newly keeping seats is told after its
  own `unused_seconds`.
- **Each receiver is told of its own.** Seats and items are grouped by whom they are for, and a notice counts that
  group's seats and names that group's waiting items alone, so a change in one group tells the others nothing. A
  group with nobody to tell has its notice withdrawn, and one whose receiver cannot be read keeps it as it stands.
- **The line counts seats and names items.** It carries every pair of the group past its span at that moment: the
  number of distinct seats of each role and model, and each item once with the longest time it has kept one. No seat
  is named; why an item does not start is read by its number from `GET /queue/standing`.
- **A told pair is let go only once its item no longer waits** (it starts, leaves the queue or its orderer makes it
  wait), and the notice is withdrawn once no told pair is left. That no seat is kept from work for a while, its one
  seat being at work, lets go of neither.

### A waiting item whose reason someone must mend is told to its orderer

- **Only a reason the queue cannot clear itself is told.** An item that has stood for `room_wait_seconds`
  (`policy/queue-idle.toml`, ten minutes) under one reason is told to its orderer once for that reason as
  `item-waits-for-room`, with its sentence and the queue's standing under it, where the reason is one nobody
  outside can leave unmended and no other
  notice has named: no work node checkout it must go to can come, no seat takes it at all, every seat that
  could take it cannot be used now, or its launch waits for an earlier job to merge the same files. The mark
  is the reason's kind, kept as the settings row `queue_room_told:<item>`, and let go once the item starts or stands
  under another reason.
- **An item no seat takes at all is told from here, unless the notice of its own label has told it.** An item of
  no account, or one whose place holds no seat that could take it, is told as above. Where no seat runs the model
  it names, or its role is none agency holds, the minute pass has already told it once as `item-no-candidate`,
  `item-role-unknown` or the like, with the step that mends the label (「A label agency does not hold is refused as
  it is set」), and it is not told again from here.
- **What passes by itself is told to nobody.** Every seat at work, every seat at rest, an engine serving all of its
  runs at once, the machine holding no room for a launch, and an item standing behind others in the queue's order ask
  nothing of a supervisor and are not told to one: a free seat asks for the top item of its place on its own, and the
  item's row on the screen says which of these it waits on. Only an ask left unanswered is told of, on its own span
  (`ask_again_seconds`).

### A seat whose engine is full asks for nothing

- **An engine's own ceiling is one shared cause, named as itself.** A registered model holds how many runs its
  engine serves at once (`docs/own-llm.md`, 「What a registration holds」), counted over the global place and every
  project together, since one engine is one thing whatever seat reaches it. A seat whose road runs a model with
  all of those runs at work asks for nothing of its own: asking would spend the supervisor's answer on a launch
  that cannot go out, and would hold an engine slot reserved for a seat with no room on it. The queue's standing
  names the reason as `server-concurrency`, and a screen has fixed words of its own for that code (the console's
  `WORDING.md`).
- **A job already going that meets the ceiling waits, and keeps everything.** It is not failed, not sent back and
  not moved to another model: no wait of its own changes the road it was launched on. Only the owner's word does,
  a supervisor's `move_job` (`docs/api.md`, 「assignments and jobs」), which changes the seat of a stage that is
  still to run or under way, never the road a send already went out on. It holds its lease, its
  checkout, its assignment and its session, and its `heldFor` carries the server's concurrency as its reason; the
  one that has waited longest goes first when a slot frees, and the gateway's own queue keeps the order of the
  requests it holds past the ceiling. Where the engine refuses a call itself, a refusal read as the runs at once
  being met is the same reason; every other refusal stays what it was, the road blocked for use or for the
  provider being down.
- **A named launch still goes, and stands in the same line.** A run that names the seat is launched while its
  engine is full and waits for a slot like any other.

### A label agency does not hold is refused as it is set

- **Agency publishes what an item's `model`, `role`, `agent` and `ordered-by` labels, and each stage's
  `agent-<stage>` and `model-<stage>`, may name to the job service,** which refuses an item filed, or a label changed, naming
  anything else, with a sentence naming the value and the values it may take (the job service's API document,
  「Label values」). So the supervisor, the owner on the console and every tool that files or changes an item
  hear of a name agency does not hold as they set it.
- **The values are agency's own:** for `role` every role the store holds, though the label no longer chooses a
  stage's role, which the plan's stages give (`policy/job-review.toml`); for `agent` and each `agent-<stage>`
  every agent the store holds, switched on or off, by its key and by its label; for `model` and each
  `model-<stage>` every model an agent's road names, by its model's name and as `<provider>/<model>`; and `auto`
  under each of those, which names none (`docs/repositories.md`, 「An agent an item names」); for `ordered-by` every
  supervisor the store holds, by its name alone. An empty label is never refused.
- **They are published as they change.** Agency publishes them at once after the owner adds, changes or removes
  a role or an agent, or adds or removes a supervisor, and in every minute pass, the first a minute after its server starts, where they differ
  from what it last published, so a job service that did not answer is brought up to date at the next pass. A deployment that
  names no job service publishes nothing.
- **What cannot be refused as it is set is told at once.** A label that named something agency held when it
  was set and names nothing it can launch on now, an agent switched off or removed, a role removed, or a model
  no agent of the item's role runs any more, is told to the item's orderer as the owner makes the change
  (「An item's change is told to its orderer」, `item-agent-refused`, `item-role-unknown` and
  `item-no-candidate`). A pair the values cannot hold, a role and a model each held but no agent of that role
  on that model, is told as `item-no-candidate` from the next minute pass after the item is filed.

### Every queue notice is one line

- **A notice's order is one line of data,** made from the policy's line for its event (`policy/job-notices.toml`,
  `queue-idle.toml`, `job-review.toml`): the item by its number, what changed and the figures the reader needs, and
  nothing a number can be read back from: no title, no goal, no report, no journal and no list of the queue. What a
  kind calls for is the chat's system page (`prompts/agents/chat/system.md`), which holds a row for each tag and
  verb; the notice does not repeat it. The wording of the line names the item by `Job#<number>`.
- **The tag a line opens on is its kind's first word unless `[tags.publisher]` names another.** `[tags.publisher]`
  names the tag of a kind whose tag is not the first word of its kind. Every body is made through
  `job_notices::tagged`, so no producer states it.
- **A wait is told as its reason, as short as it can be.** A job waiting for a road says each closed provider and its
  reason, a seat's slot says `<role> slot`, a checkout `<repository> checkout`; what reopens a road and what a
  person does about it are read from the road's own view and are none of the line.
- **A notice about work going in the background says to check that work, not to note that it lives.** The kinds
  told while a job waits on a run of its own, `job-stalled`, `job-woken` and `job-run-failing`, and the overtime
  ask on a command its round rests on, carry the run's figures; the rule for reading its log, whether results still
  come, whether the failures share one cause and whether what the run waits for can still come, is the page's, and
  agency's standing line in every agent's brain (`deploy/brain-holder.toml`) carries the same
  (「A command the round rests on is held to the same clock」). `skills/bmo-agency/SKILL.md` states the same rule
  for whoever reads the supervisor's manual, and is none of what a session is handed (`docs/supervisors.md`,
  「What a send is given」).

### The queue's standing, and why each item waits

The queue's standing is the read of what is idle, what waits and why each waits, taken by the queue's minute pass.
No notice carries it as text: it is read from the store and `GET /queue/standing`.

- **The reasons are kept as records,** and a record stands for every waiting item: every minute pass writes the
  store's `queue_reasons` whole (`docs/store.md`): one row for each waiting item and each free agent, idle or not,
  its reason (`policy/job-notices.toml`, `[reasons.why]`) — an idle agent's the items it could take, one that cannot
  be used its reason, one at rest that it rests, and one that could take no open item that it has nothing to take
  —, whose it is (`system`, or `orderer` for a `waiting-why` label), and since when that same reason has held; a
  row whose subject or reason moved on is replaced. A job's own wait stands on the job as its `heldFor`.
  `GET /queue/standing` (`docs/api.md`, 「queue」) answers those rows as the last pass wrote them, each with its
  reason, its source and its since. A hold a person or a supervisor puts on an item takes its reason as it is set:
  the job service refuses a move to `held` without one.

### Whom a notice is for

- **A seat or an item of a project**, its place `project-<id>`, is told in that project's room alone, whoever owns
  it: the room the account service's owner record of `project:<id>` names, spoken by the room's voice.
- **Every other seat or item** is told in the private room of the account that owns it, spoken by the first
  supervisor by name that the account owns; one of no account is the platform owner's. A notice of one item is
  spoken by the supervisor that ordered it, as below.
- **An account or a project with nobody to tell is told nothing**, never the platform owner in its place. Where
  whom to tell cannot be read, what was told stands and the next minute pass tries again.
- **What concerns the deployment as a whole is the platform owner's**: a deployment carrying no item, the machine's
  room, memory recall, an idle support checkout and a look that has stopped.

### An item's change is told to its orderer

Every change of an item or of a job that calls for a judgement or an action is told to the supervisor that
ordered the work, as a quiet instruction in the orderer's room, and by no other road: the job plugin a
supervisor's session holds subscribes to no queue, so nothing of the queue reaches a session as the plugin's
facts. One notice is told in a private room as well: a job that ended `failed` or `blocked` in a room of its own
that is not bound to its item's scope,
told beside the instruction its orderer has in the private room of the account owning the supervisor that ordered
it, since that account's supervisor keeps its rooms' broken work in view and a room may not mend it alone.

- **Every notice of an item is spoken by the supervisor that ordered it**, named as its `agentName` by the
  `ordered-by` label of the item its room was found on (the label agency files an item with, and that a follow-up
  raised from its job inherits): the receiver keeps that supervisor where it answers the room, so the one that
  ordered the work hears of it in its own voice in a room several answer, while a notice telling one run to the
  rooms of several orderers goes out once for each room and ordering supervisor, naming that supervisor. Where
  an item names no such supervisor, a notice of a job's own is spoken by the job's `orderedBy`; any other names
  none, and the room's own voice speaks it.
- **The item's `requesterName` is the person the work was asked for, never its speaker**: it decides whether a
  move of the item was its orderer's own (「An item closed by somebody else is told to its orderer」), and a
  notice names no person as the one telling it.
- **The orderer of an item** is the supervisor of the room the item is told in, found in this order: the
  room its `told-in` label names, which the filing writes where the item stands in another room's queue and who
  asked cannot see that room; its `roomId`, the room the job service keeps bound to the item's scope, else the room its `scope` names;
  else, where the item was raised from another, that item's
  orderer, the parent read with the job service's `GET /items/{itemId}` — named by the item's `raisedBy`
  field where the job service answers one, else by its `raised-by` label — followed up the chain while each
  names no room of its own; else the owner's private room. So a worker's follow-ups, and follow-ups of
  follow-ups, are told to the supervisor whose job raised them. A chain that reaches no room, an item the job
  service no longer answers for, an item already passed on the chain, and a chain deeper than the policy's
  depth (`policy/job-notices.toml`, `orderer_depth`) all end in the owner's private room. One resolver answers
  this for every notice of an item; nothing else finds an item's orderer. A notice of a job's own — its end, its
  wait, its review — whose orderer cannot be read because the job service does not answer goes to the room the job
  was launched for, spoken by the job's `orderedBy`, so none waits on that answer or is lost for it.
- **A room bound to the item's scope is told alone.** Where the orderer's room is the `roomId` of the item it
  was found on, neither a failed or blocked end of its job nor a job's long wait or long review, nor a commit's long wait for its deployment, is copied to a private room.
- **A job's end belongs to the account that ordered it.** Its report goes to the room its item is told in, else
  to the private room the receiver names for the account owning the supervisor that ordered the item
  (`GET /accounts/{account}/private-room`); a job ordered by no supervisor of an account, or whose account the
  receiver names no room for, goes where the receiver places a notice naming no room.
- **Through the receiver.** A notice is `POST /instructions` of the receiver: an order under the sort `job` in
  the orderer's room (null for the owner's private room), with a `kind` of its row and the item's, the
  question's or the agent's name, so a newer notice of the same kind replaces one still pending there, and,
  for a row of an item or a question, one event of its row, `<event>:#<number>`. The data of every order
  stands in `policy/job-notices.toml`, beside the owner's unused-agents' and the draft's orders of
  `policy/queue-idle.toml`: an order is one line carrying that data (「Every queue notice is one line」), and what
  each kind calls for, and how the queue's tools are called, is the chat's system page and the job service's and
  agency's skills, handed with a tool's first call (「The tool brief」). The body also carries `publisher`
  where its tag is not its kind's first word. A job review's line names the check due, and its verdict is the
  `review_job` call alone (`docs/job-review.md`, 「What the orderer may do」).
- **Every notice is owed before it is told.** A notice is first written as a row of agency's outbox, the
  store's `notices` table (`docs/store.md`), keyed by its kind, or by its kind and its room where one kind is
  told to several rooms. The row carries the body it is told with, and a
  newer notice of the same kind replaces the row, as the receiver replaces the pending copy of the same kind.
  The row is sent as it is written, and then by agency's sender every `send_seconds`
  (`policy/job-notices.toml`), again and again, the wait between tries doubling from `retry_first_seconds` to
  at most `retry_most_seconds`, until the receiver takes it: an instruction once the receiver answers its
  instruction id, a withdrawal once it answers success or that the
  instruction is gone. A transport error, a 5xx, a 401, 403, 408 or 429 is never a notice's end; any other
  answer refusing the notice is said in agency's log and ends that copy, save a 404 `private-room-missing`: the
  receiver has no room for the notice yet, so it is tried again as a failed one is. A restart of agency or of the receiver
  loses no notice: the rows stand in the store, and the sender's first pass after agency starts sends every
  one still owed.
- **A notice that reaches no one is told of.** At `unplaced_tries` failed tries of a notice the receiver has no
  room for, and at once where one is refused, agency owes the default supervisor a notice of its own,
  `notice-undelivered:<key>`: an order naming no room and no agent, carrying the key, the supervisor the notice
  names and why, and nothing of what the notice said. One stands for a key at most, and its row is deleted once
  the notice it tells of is taken or let go, a copy the receiver already took not withdrawn. It is kept where its notice found no room or is standing, else let go
  once delivered. A notice of this kind that finds no room is told of by no other.
- **A change written before its notice's row stays owed in the store.** Three changes are written before their
  notice's row can be, since the orderer is read between the two: a job's end, a check of a job's review coming
  due, and a job's wait beginning. The job keeps beside them whether its end's notice is owed yet, what its
  due check is told of and when it came due, and when the wait it has not yet owed began (`docs/store.md`).
  The sender, before each pass, owes the end of every job ended at least `noticeOweGraceSeconds` ago
  (agency's setting, two minutes unless the owner sets another) whose notice is not owed yet, the check of every job standing under review with a
  check due, none owed for its item, that came due at least that long ago, and the wait of every job still
  waiting, its wait not owed, that began at least that long ago. So a restart of agency between the change and
  the row, a store that refused the row, or a job's end
  written by `bmo-agency run stop` while the server did not answer, ends with the notice told: told twice at
  worst, never not at all.
- **A row told is let go, kept, or kept standing.** How each kind is kept once the receiver took it:
  - **let go once delivered**, the notice told at least once and done: a job's end and failure, a job's wait
    and its long wait, a job's start, a checkout given up, an item opened, its lease taken, given back or run out,
    moved under its job, closed by another, waiting on a paused queue or its queue resumed, unlaunchable, naming
    an agent or a role no launch takes, without a candidate, waiting for room, a draft awaiting approval, a wait
    ended, a question past its due time or settled on its recommendation, a deployment gone live or that
    did not go live, a registration's or a node's change, the machine's room, and a chat session's absent server.
    The row stays, with the instruction's id, until the receiver says the instruction was delivered to a send:
    the sender asks `GET /instructions/{id}` every `confirm_seconds` (`policy/job-notices.toml`) once the receiver
    took it, and lets the row go at `delivered`. An instruction the receiver answers 404 for, let go without a send carrying it, is told again as it was first told, at most `resend_most` times; past that it is said in
    agency's log and let go. One still pending or handed `confirm_most_seconds` after it was first taken, or whose
    state could not be read for that long, is let go, so a room nobody answers keeps no row for good. A row held
    for its delivery is let go as the receiver takes another row's instruction of the same kind in the same room,
    which replaces its copy there; a kept one in that place stays and is followed no longer. A refusal of the first telling ends a row let go at once;
  - **kept** with the instruction's id until what it tells of has moved on, then withdrawn with the receiver's
    `DELETE /instructions/{id}`. It is followed for its delivery as one let go is, and is not told again once
    delivered; let go by the receiver with no send carrying it, it is told again `noticeRetellSeconds` later, however
    often, until `confirm_most_seconds` after it was first taken, past which it is followed no longer and its row
    stays: a job's question, withdrawn once a
    settling reply comes; a job's commit waiting for its repository's batch deployment, withdrawn once the
    item no longer waits for it; a seat's ask,
    withdrawn once its supervisor answers or the item leaves the open state; an ended job's item left
    leased, withdrawn once its lease ends or its commit waits for its deployment; and a job's send that makes no
    progress, withdrawn once it makes progress again or its send ends;
  - **standing**, owed for as long as its condition holds, until the orderer acts or the condition ends: told
    again at every start of agency and every `noticeRetellSeconds` (agency's setting, `docs/api.md`, 「settings」) after it was last told, under the same kind, so
    the receiver replaces the copy still pending rather than queueing a second one. This is a check of a job's
    review due with no move of the orderer's alone, since that check asks the orderer to act before the job can
    go on. Once the condition ends the row is let go, and the copy told last withdrawn where the receiver still
    holds it pending.
- **Owed for each transition.** A notice told once keeps a mark in agency's settings table, keyed by the item,
  the job or the question and, where one transition can come again, by the state it reached; a standing
  notice's row is its own mark. The mark is written with the notice's row, not when the receiver takes it,
  and let go once the item, the job or the question has moved on, so neither a restart nor the next pass
  owes a notice twice, and a transition that comes again is owed again. No clock decides whether a
  notice is owed beyond a seat's own ask span (`ask_again_seconds`) and a job's stall span: every other one is keyed by the
  transition it tells. A job's stall is owed by its send's own watch, not by the minute pass, and its row is its
  mark: one standing for the item is not owed again.
- **The job service's events.** In the same minute pass agency reads the job service's events as a page
  (`GET /events` with `Accept: application/json`, `kinds` `item.created`, `item.changed`, `item.wait-ended`, `note.created`,
  `question.created`, `question.due` and `reply.created`, past its cursor), keeping the last event's number as the settings row
  `job_events_after`. A pass with no cursor, or one the job service answers 410 because the cursor left its
  window, reads to the end and keeps the last number, telling nothing of what it passed but a commit waiting to
  go live: that notice stands on the item's state rather than on its change, so the last event the passed
  stretch holds of each item owes it or lets it go, and the cursor is kept only once that is done. The cursor advances
  only past events whose notices are written: a page's events are taken in order, and an event whose notice
  could not be written — its orderer not read, the store refusing the row — ends the pass there, the cursor
  kept at the event before it, so the next pass takes that event again. Taking an event again owes nothing
  twice: a row replaces its own kind, and a question past its due time or ruled moves the job's review once,
  a question past its due time owing its job's `job-review-parked` again where the review had already moved,
  so that notice is told at least once.
  An item's event carries `previousState` and `changedBy`, which are read rather than a snapshot of the item. A
  `note.created` tells nobody: a note on the item of a job that runs is kept for that job and handed to its send (「Words for a running job」), since the note's words are for the work, and a note on any other item is
  passed over. A note the store would not keep ends the pass there as a notice would, so it is taken again;
  a note taken again is kept once. An `item.created`, and an `item.changed` whose `previousState` is null, tells
  nobody either: the item's title is asked of the gate in a task the pass never waits on
  (`docs/worker-language.md`, 「What agency translates on the way in」).

| Transition | Who is told | Through | Kind and event |
|---|---|---|---|
| An open item a free seat of its place asks its supervisor to launch (「A free seat asks for the top item of its place」) | the orderer | instruction, kept while the ask stands open, owed again once `ask_again_seconds` passes with no answer, withdrawn once the ask is answered, lapses or the item leaves the open state | `queue-ask:<item>@<seat>` |
| An answer to such an ask that could not be carried out, for a reason that neither the machine's room nor a checkout freeing will pass by itself (「A kept answer is carried out when the block has passed」) | the orderer | instruction, told once for each answer that fails, replacing any copy of the same ask still pending | `queue-ask:<item>@<seat>` |
| An open item whose `model` label names a model no agent of its role in its queue, switched on, runs, or, as its launch is refused, none its launch may take; it names only the agents of the item's queue the launch may take | the orderer | instruction, from the minute pass, at once as the owner changes an agent, and as a launch is refused; once until the item gains a candidate or names another role or model | `item-no-candidate:<item>`, `item-no-candidate:#<item>` |
| An open item in a queue paused or under a hold | the orderer | instruction | `item-queue-paused:<item>`, `item-queue-paused:#<item>` |
| An open item whose assignee is no checkout and no repository agency holds, so no launch ever takes it | the orderer | instruction | `item-unlaunchable:<item>`, `item-unlaunchable:#<item>` |
| An open item whose `agent` label names no agent agency registers, one switched off, or one that names no road | the orderer | instruction, from the minute pass, at once as the owner changes an agent, and as a launch is refused; once for each label | `item-agent-refused:<item>`, `item-agent-refused:#<item>` |
| An open item whose `role` label names no role agency holds | the orderer | instruction, from the minute pass, at once as the owner changes a role, and as a launch is refused; once for each label | `item-role-unknown:<item>`, `item-role-unknown:#<item>` |
| A draft awaiting approval | the orderer | instruction | `item-awaits-approval:<item>`, `item-awaits-approval:#<item>` |
| A held item every moment its hold waits for has ended for, as the job service's `item.wait-ended` tells it: each item it waits on `done` or gone live, or dropped or merged so it never will | the orderer | instruction, from the events | `item-wait-ended:<item>`, `item-wait-ended:#<item>` |
| An item opened by a caller other than its orderer: a draft approved, a held item opened, or an item raised open with an unattended label | the orderer | instruction that rides with the next round, from the events | `item-opened:<item>`, `item-opened:#<item>` |
| An item's lease taken or given back by a caller other than its orderer and no job of agency's | the orderer | instruction that rides with the next round, from the events | `item-lease-changed:<item>`, `item-lease-changed:#<item>` |
| An item's lease run out, the job service's sweep giving the item back to `open` | the orderer | instruction, from the events | `item-lease-expired:<item>`, `item-lease-expired:#<item>` |
| An open item told as waiting on its paused queue whose queue gives leases again | the orderer | instruction that rides with the next round, from the minute pass | `item-queue-resumed:<item>`, `item-queue-resumed:#<item>` |
| An open item standing `room_wait_seconds` under a reason someone outside the queue must mend (「A waiting item whose reason someone must mend is told to its orderer」) | the orderer | instruction, from the minute pass, once for each reason | `item-waits-for-room:<item>`, `item-waits-for-room:#<item>` |
| Free agents kept from work by a waiting item for `unused_seconds` (「An idle agent with nothing to take is told to those it works for」) | the receiver of those seats (「Whom a notice is for」) | instruction, owed again where an item newly keeps a role and model for `unused_seconds`, withdrawn once no item told of waits | `agents-unused:<key>` |
| Items the ordered take could not work, and beside them a look that has stood stopped for `take_stall_seconds` (「A take that cannot work an item says so」) | the receiver of those items; the platform owner for a stopped look | instruction, kept while any stands so, owed again where what it tells changes, withdrawn once none does | `queue-take-failed:<key>`, `queue-take-failed:look` |
| An item held, dropped or merged, or its lease taken by another holder, while a job of agency's runs on it | the orderer; for a merge, the carrying item's orderer too where that is another room | instruction, from the lease pass | `item-moved-under-job:<item>`, `item-moved-under-job:#<item>` |
| An item moved to `done` by a caller other than its orderer, or by its orderer where it keeps something to do after it | the orderer | instruction, from the events; it rides with the next round where nothing is kept to do after it, or where a job of agency's worked the item | `item-closed:<item>`, `item-closed:#<item>` |
| A job's close that merged its commit, its item's record of closes carrying an entry `waiting-batch` for each repository whose commit waits for that repository's batch deployment (`docs/role-agents.md`, 「When an agent is busy」), an entry naming no repository standing for the one repository of a change that named none — owed for each set of waiting commits, naming every repository and its commit | the orderer | instruction, from the events, told afresh only where a commit is added to those told and kept until no entry of the item waits, then withdrawn; held `deploy_hold_seconds` while a job of agency's is at work on the item, and written as told, never sent, where that job's end carries the merge in its own line (`Job#N done; merged …, <standing>`, the standing naming the repositories that may deploy now in order, the goal and the items a repository waits for, the deploy order that holds or that none is set, and each repository it bars with why); some of the commits going live, another item's change, a restart or a later event naming the same commits tells it no more | `item-awaits-deploy:<item>`, `item-awaits-deploy:#<item>` |
| A deployment of any repository, whoever started it, that ended without going live — failed, rolled back, stopped by its own judgement other than a refusal, or cut off — (「A deployment's end is told」) | the orderer of each item whose waiting commit it carries, one instruction to each room and ordering supervisor; the owner's private room where it carries none | instruction, from the deployment watch, told once for each deployment | `deploy-failed:<unit>`, `deploy-failed:#<item>` for each item it carries, `deploy-failed` where it carries none |
| A deployment of any repository, whoever started it, that went live, judged by its progress record (「The deploy queue is flushed every hour」) | the orderer of each item whose waiting commit it carries, one instruction to each room and ordering supervisor; the owner's private room where it carries none | instruction, from the deployment watch, told once for each deployment; it rides with the next round where every item it carries still waits for a commit in another repository, or it carries none, and wakes where one item has none left or the items could not be read | `deploy-live:<unit>`, `deploy-live:#<item>` for each item it carries, `deploy-live` where it carries none |
| A registration's state changed: added, removed, switched on or off, its card service held or open again, its engine aside or back (「A registration's and a node's change are told to its owner」) | the owning account (「Whom a notice is for」) | instruction, from the minute pass, once for each change | `model-state:<registration>` |
| A node's link lost or heard again, for a node an agent names as its home or a registration names an address on | the account the node is the machine of | instruction, from the minute pass, once for each change | `node-link:<node>` |
| The machine's room short or returned (「A launch waits for room」) | the owner's private room | instruction, from the machine watch, once a shortage has lasted `held_long_seconds` and once at its return; the return rides with the next round | `machine-room-held`, `machine-room-returned` |
| Memory recall fallen behind or well again (「A recall that falls behind is told to the owner」) | the owner's private room | instruction, from the recall watch, once a state has been read twice running; the return to `well` rides with the next round | `recall-state` |
| A supervisor's window ended with no sleep, or its tending left needed memories out of reach (`docs/sleep.md`, 「What the owner is alerted of」) | the private room of the account that owns the supervisor, the owner's where none does | instruction, from the sleep pass, once for the day missed and once for each turn to out of reach | `sleep-missed:<agent>`, `tending-unreached:<agent>` |
| A job's question asked, one that does not say its asker tells of it itself (`bmo job ask` does: it hands every question to the supervisor as `question-for-supervisor`, and wakes the supervisor again on one it did not take up; the job service's `docs/cli.md`) | the orderer | instruction, from the events; withdrawn once a settling reply comes | `question-awaits-answer:<question>`, `question-awaits-answer:#<question>` |
| A job's question the supervisor holds whose wait passed once, so it settles it or puts it to the owner before its recommendation settles it (`job-question-due-supervisor`); a question open with the owner past its due time (`job-question-due`) | the orderer | instruction, from the events | `job-question-due-supervisor:<question>` or `job-question-due:<question>`, and `…:#<question>` |
| A job's question settled on its recommendation because its due time passed with no answer (a settling `reply.created` whose `source` is `recommendation`) | the orderer | instruction, from the events | `job-question-settled:<question>`, `job-question-settled:#<question>` |
| A job whose stage has waited `room_wait_seconds` for an earlier job to merge the same files (`docs/api.md`, 「assignments and jobs」) | the orderer | instruction, from the minute pass, once for each wait | `job-waiting:<item>`, `job-waiting:#<item>` |
| A job waiting for a road, for its card or for a slot of its role | the orderer | instruction, as the wait begins only for a wait with no end in sight (a road with no known reopening, no supply, no seat in the queue); a stage's wait for a busy agent it has not moved from once it has lasted `busy_seat_offer_seconds`; else when the wait has lasted `waitRetellSeconds`, and again at twice, four times and eight times that, then every `wait_retell_cap_seconds` (「A long wait is told again and raised」) | `job-waiting:<item>`, `job-waiting:#<item>` |
| A job that has waited `waitRaiseSeconds`, unless the orderer's room is the owner's private room or bound to the item's scope | the private room of the ordering supervisor's account, beside the orderer's `job-waiting` | instruction, once for each wait | `job-waiting-long:<item>`, `job-waiting-long:#<item>` |
| A job standing under review with no send running, owing a send agency itself | the orderer | instruction, from the minute pass, told again every `reviewRetellSeconds` while it waits (`docs/job-review.md`, 「The checks」) | `job-review-waiting:<item>`, `job-review-waiting:#<item>` |
| A job that has so stood `reviewRaiseSeconds`, unless the orderer's room is bound to the item's scope | the private room of the ordering supervisor's account, beside the orderer's `job-review-waiting` | instruction, once for each wait | `job-review-waiting-long:<item>`, `job-review-waiting-long:#<item>` |
| A job that has so stood `reviewParkSeconds`, its checkout given up and its review parked so it holds no seat (`docs/job-review.md`, 「The checks」) | the orderer | instruction, from the minute pass, once for each wait | `job-review-held:<item>`, `job-review-held:#<item>` |
| A job whose merge wait cannot hold its merge (`docs/job-review.md`, 「The close's send」) | the orderer | instruction, standing until the label changes or the item's change merges or the item ends | `job-merge-wait:<item>`, `job-merge-wait:#<item>` |
| Work sent back out of a merge wait that passed again with its merge still held (`docs/job-review.md`, 「The close's send」) | the orderer | instruction, once | `job-merge-left:<item>`, `job-merge-left:#<item>` |
| An item whose deploy order cannot be kept (「The deploy queue is flushed every hour」) | the orderer of each item concerned | instruction, standing until the label or the reason changes or the trouble is gone | `job-deploy-order:<item>`, `job-deploy-order:#<item>` |
| A job's send first going out, the job moving from `starting` to `running` | the orderer | instruction that rides with the next round, as the job runs | `job-started:<item>`, `job-started:#<item>` |
| A job standing `starting` past the starting span (「A job that stays starting is told once more」) | the orderer | instruction, from the minute pass, once a job | `job-starting-long:<item>`, `job-starting-long:#<item>` |
| A job's send that has made no progress for the stall span while it still works (「A run's tool calls are held to a clock」) | the orderer | instruction, from the send's own watch, told once a stall and kept until the send makes progress again or ends | `job-stalled:<item>`, `job-stalled:#<item>` |
| A job's program resting on a background task's notice that never went into a send of its own, woken with agency's own words, and the same job's session ended for writing nothing after that wake (「What a round owes, read off the record」) | the orderer | instruction, from the send's own watch, told at the wake and again at the end of the silence past it, kept until the send ends | `job-woken:<item>`, `job-woken:#<item>` |
| A background command a job's round rests on whose own log keeps reporting failures while the run goes (「A command the round rests on is held to the same clock」) | the orderer | instruction, from the rest's own watch, told once a command and kept until the send ends | `job-run-failing:<item>:<task>`, `job-run-failing:#<item>` |
| A job whose same check failed again past the policy's runs and minutes over checkouts that did not change (「A check run again over a checkout that did not change」) | the orderer | instruction, from the job's checks, standing until a checkout changes, the check passes or the send ends | `job-looping:<item>`, `job-looping:#<item>` |
| A job whose worked time on one stage passed the policy's minutes (「A stage that runs long is told while it runs」) | the orderer | instruction, from the stage-time clock, once a threshold | `job-stage-long:<item>`, `job-stage-long:#<item>` |
| A job or a running deployment past a target time while overruns are watched (「A job or a deployment past its target time is warned of」) | the job's orderer; the orderer of each item a deployment carries, the owner's private room where it carries none | instruction, from the overrun clock, again each `retell_minutes` until closed | `job-overrun:<row>`, `job-overrun:#<item>` |
| A job's report awaiting the one check of its review (`docs/job-review.md`, 「The checks」) | the orderer | instruction, as the report, the answer or the owner's word comes, standing until the orderer moves | `job-review:<item>`, `job-review:#<item>` |
| A job whose work waits on the owner's question past its due time, its checkout given up (`docs/job-review.md`, 「The owner's word」) | the orderer | instruction, from the events | `job-review-parked:<item>`, `job-review-parked:#<item>` |
| A job's end, however it came | the orderer; the private room of the ordering supervisor's account where the item names no room | instruction (`docs/api.md`, 「assignments and jobs」) | `job-ended:<item>`, `job-ended:#<item>` |
| A job ended `failed` or `blocked`, a dead pane's among them, whose orderer is a room other than the private room of the ordering supervisor's account and not bound to the item's scope | that account's private room, beside the orderer's `job-ended` | instruction | `job-failed:<item>`, `job-failed:#<item>` |
| An ended job's item still leased `close_wait_seconds` after the lease pass first found it so, counted from the moment its commit went live where one waited for its repository's batch deployment | the orderer | instruction, from the lease pass, told once for each lease and kept until the lease ends, the commit waits for its deployment or a new job of the item is launched | `job-awaits-close:<item>`, `job-awaits-close:#<item>` |

- **An item's after-work memories stand on its notices.** The `job-ended`, `job-failed`, `item-closed` and
  `deploy-live` notices carry the ids of the active `followup`, `promise`, `check` and `state` memories the
  ordering supervisor's brain links to the item (subject type `item`, key its number), or a line saying where
  they stand where the brain does not answer; an orderer's own close is told as `item-closed` when any are
  linked. Their text comes through 「The step recall」, which the notice names the item to as `item #N`.
- **A job that stays starting is told once more.** A job's wait is told as it begins; one that still stands
  `starting` past the starting span (agency's setting `startingSeconds`, fifteen minutes unless the owner sets another) is told to its
  orderer once more by the minute pass, with how long it has stood and what it waits for as it stands now, or that
  it names nothing, where its launch may have stalled. Each job is told so once, the time it was told kept on the
  job.
- **An item that cannot go is told to its orderer as well.** An open item in a queue that gives no lease
  waits on the queue, not on a launch: its orderer is told once that the queue holds it, the mark let go once
  the item is no longer open in such a queue. An open item whose assignee is no checkout and no repository
  agency holds never awaits a launch and would sit for good: its orderer is told once what it names, the
  mark let go once the item is no longer open or names a checkout agency holds.
- **An item naming an agent or a role no launch takes is told to its orderer.** The job service refuses a
  label agency does not hold as it is set (「A label agency does not hold is refused as it is set」), so this
  is told of what changed after it was set: an open item whose `agent` label names an agent the agency no
  longer registers, one switched off, or one that names no road, and an open item whose `role` label names a
  role agency no longer holds. Its orderer is told once for that label (`item-agent-refused`, with the
  reason and the agents the item may name, or `item-role-unknown`, with the roles agency holds), from the
  minute pass, at once as the owner adds, changes, switches or removes an agent or a role, and as a launch is
  refused for it (`docs/repositories.md`, 「An agent an item names」); the mark keeps the label told, so the
  same label is not told again and another one is, and it is let go once a job of the item is launched or the
  item no longer names it. The supervisor's manual says what to correct, and when to say in one line why it
  stays.
- **An item no agent can take for its model is told to its orderer.** An open item whose `model` label names a
  model, with no `agent` label, whose role holds no agent switched on whose road runs that model — none ever,
  or the last one removed, switched off or moved to another road — never awaits a launch and is never launched
  on another agent in its place. Its orderer is told once, naming the role, the model and the agents of the
  role with their roads; the mark keeps the role and the model told, so a change to either is told again, and
  it is let go once the item gains a candidate or is no longer open. It is told from the minute pass, at once as
  the owner adds, changes, switches or removes an agent, and as a launch is refused `no-candidate`, under the
  same mark.
- **An item's notices switched off.** The orderer, or the owner, switches the notices of one item off with the
  job service's notice switch on that item, which takes a written reason and keeps it on the item with who
  switched it and when (the job service's API document, 「Items」); a switch-off without a reason is refused
  there, and the console shows the reason beside the item. While an item's notices are off, agency tells
  nothing of the item's standing: it leaves the queue's reading whole, so no seat asks its supervisor for it and
  it is taken only by a launch named for it, and it is left out of every idle agent's items, and its
  `item-no-candidate`, `item-unlaunchable`, `item-agent-refused`, `item-role-unknown`, `item-queue-paused`,
  `item-awaits-approval`, `item-wait-ended`, `item-awaits-deploy` and `job-awaits-close` are neither owed nor
  kept, a copy kept being withdrawn. What happens once, a job's end, failure, wait and review, a question, an item moved under its
  job or closed by another, and a deployment, is told whatever the switch says, since it is the one telling
  of that event. Switched on again, the item is read afresh at the next pass and told as its standing calls
  for. No other switch silences a notice of the queue.
- **A draft awaiting approval is told to its orderer.** In the same minute pass agency reads the job
  service's items with `state` `draft`: an item a worker raised, or one anybody but the owner asked for. One
  the owner asked for opens at once and is never a draft, so nothing of his is judged twice. For each draft
  not told yet agency queues one instruction for its orderer. The order carries the item's number and title,
  who raised it (its parent item, else its requester), its repository and the first lines of its brief
  (`policy/queue-idle.toml`, `draft_brief_lines` and at most `draft_brief_chars`); the supervisor's manual
  says to judge it there: read it whole and approve it where it is sound, the approval recorded as its own,
  giving it the repository its work is in where it names none; it leaves a draft only where the work needs
  the owner's own authority (a credential, an account, money, his own files, people's data, a judgement of
  taste), or is a member's ask, and says in one line which. The mark is let
  go once the item is no longer a draft — approved, dropped or merged.
- **A held item whose wait has ended is told to its orderer.** A hold names what it waits for as data: the job
  service's `waitsFor` on the hold, each an item and its moment, `done` or `live` (the job service's API
  document, Items, 「What a hold waits for」). The job service settles each moment in the change that brings it
  and, the moment the last one ends, publishes `item.wait-ended` with the held item; agency reads it among the
  events it tells (「An item's change is told to its orderer」) and queues one instruction for the item's
  orderer, carrying its number, title and reason and each moment with whether it came or can no longer come,
  its item dropped or merged. No pass looks for an ended wait. Agency never lifts the hold or starts the item
  itself: the next step says to lift the hold and launch the item, or say in one line why not, and where a
  moment can no longer come, to hold it again on what it waits for now, open it or drop it. A hold whose
  reason alone says what it waits for ends no wait; the standing lists it as naming nothing it waits for.
- **An item moved under a running job is told from the lease pass.** Where the pass renewing a running job's
  lease finds the lease gone and the item not open — held, dropped, merged, or leased by another holder — it
  takes no lease and tells the orderer once for that job and that state: the job runs on an item that moved,
  and the supervisor's manual says to put a stop to the owner where the work is no longer wanted, else to
  say the job runs on. A merge names the carrying item, whose orderer is told too where it answers another
  room. The marks are let go once the job is no longer running.
- **An item opened, or its lease moved, by somebody else is told to its orderer.** An `item.created` whose item
  stands `open`, raised with an unattended label, and an `item.changed` that moved its item to `open` from `draft`
  or `held`, are told as `item-opened`. An `item.changed` from `open` to `leased`, or from `leased` to `open`, is a
  lease taken or given back, told as `item-lease-changed` with who moved it; one from `leased` to `open` whose
  `changedBy` is the job service's own sweep (`bmo-job`) is a lease that ran out, told as `item-lease-expired`.
  A move by the item's orderer, as 「An item closed by somebody else」 reads it, is the orderer's own and tells it
  nothing, and neither does a lease move while a job of agency's is at work on the item, which the lease pass
  tells (below). Only a lease that ran out wakes the orderer; the other moves ask nothing of it and ride with the
  next round.
- **An item told as waiting on its paused queue is told again once its queue gives leases.** The minute pass
  that lets go the mark of an item no longer in a paused queue, finding it open in a queue that gives leases,
  tells its orderer once as `item-queue-resumed`, riding with the next round, so a launch can follow.
- **An item closed by somebody else is told to its orderer.** An `item.changed` event whose item stands
  `done`, moved there from another state, by a `changedBy` that is neither the requester of the item the
  orderer was found on, nor agency's own caller name (`agency`, the name every supervisor's move through agency
  carries), nor a supervisor agency holds, is told once to the orderer, so the asker hears of work closed out of
  its sight; it rides with the next round where the item has no after-work memory. A close by the orderer is told
  only where the orderer keeps something to do after it, and rides where a job of agency's worked the item.
- **A job's question goes to the owner through its orderer.** A `question.created` event is told to the
  private room of the account the question names as `addresseeAccount`, the one whose person answers it, spoken by
  that account's supervisor (「Whom a notice is for」), where it has both; else to the orderer of the question's item,
  else to the room its `scope` names: the order carries the question, its item and its choices, and the supervisor's
  manual says to put it to the owner in his own chat and never answer it for him. It is owed under the question's
  own number, so it is told once however often its event is read, and one its asker tells of itself (`toldByAsker`)
  is not told here at all. Every row is a question of its own: two rows asking the same are two questions, each
  waited on by its asker, and are never folded into one here, since an answer to one would leave the other's asker
  waiting. The instruction's id the receiver answers is kept on the question's row, and a settling reply
  (`reply.created` whose `settles` holds) lets the row go, withdrawing it with the receiver's `DELETE
  /instructions/{id}`, or, where the question was not told yet, telling it no more; a withdrawn instruction already
  handed is no refusal. A `question.due` event, the question still open past its due time, is an owner notice
  `job-question-due` with the question, its item, its text and its choices, since only the owner can answer it; it
  is told once for the question. A question put to a person that carries a recommendation is never told as due: the
  job service settles it on the recommendation once its due time passes, a settling reply whose `source` is
  `recommendation`. That reply lets the question's row go as any settling reply does, and is also an owner notice
  `job-question-settled` with the question, its item, the answer it went with (the reply's `choice` where it is one
  of the choices, else its `text`) and the recommendation's reason (`why`), so the owner hears that his question
  went unanswered and was settled without him; the item is read with the job service's `GET
  /questions/{questionId}`, since the reply names only its question, and a question the service no longer holds is
  told to nobody. The notice is owed last, after the ruling and the let-go, and told once for the question. A
  settling reply whose `source` is `person` or `supervisor` tells the owner nothing.
- **A job's wait is told as it begins only where no end is in sight.** A job held for a road that names no time
  it reopens, for a supply that is closed, or in a queue whose role has no seat is told to its orderer for that
  wait, with the reason it waits, so the asker hears why nothing has started; the kind replaces a wait told before
  that is still pending. A wait that resolves by itself — a road that reopens at a known time, a seat or a
  checkout taken by another job — tells nothing as it begins and is told by the long wait below. A stage's wait for
  an agent another job holds that it has not moved from is also told once it has lasted `busy_seat_offer_seconds`,
  as the stage is offered to a free seat (`docs/job-review.md`, 「A stage moved to another seat」).
- **A long wait is told again and raised.** The minute pass marks when each job's present wait began, the
  job's `wait_since`, written as its `heldFor` is first seen and cleared once it is cleared. A job still waiting
  `waitRetellSeconds` (agency's setting, fifteen minutes unless the owner sets another) after its wait began is told
  to its orderer under the kind `job-waiting`, with how long it has waited and why it waits now, and again after a
  gap as long as the wait had lasted when it was last told, so at 15, 30, 60 and 120 minutes, the gap never past
  `wait_retell_cap_seconds` (policy, two hours); a job that has waited `waitRaiseSeconds` (an hour unless the owner
  sets another) is told once as well to the private room of the account owning the ordering supervisor, spoken by
  it (not where the orderer's room is bound to the item's scope), `job-waiting-long`, with the item, the checkout,
  the minutes and the reason, so a wait nobody acted on reaches the one who can, unless the orderer's room already
  is that room. When it was
  last told and whether it was raised are kept on the job (`docs/store.md`), so a restart tells neither again
  early. A commit waiting for its batch deployment is told again the same way (「The deploy queue is flushed
  every hour」).
- **A job's start is told to its orderer.** A job whose first send goes out, moving it from `starting` to
  `running`, is told once as `job-started` with its checkout, its agent, its road and how long it stood
  `starting`; it asks nothing, so it rides with the next round.
- **A registration's and a node's change are told to its owner.** The minute pass reads, for every registration
  of the model registry, the state an agent's availability reads of it (「An agent that cannot be used now」):
  `on`, `off`, `no-address`, `card-held` or `aside`; and, for every node an agent names as its home or a
  registration names an address on, whether its link is heard. A registration that is on and placed has its health
  asked only where an agent's road names it, and one whose health was not read, no agent naming it or its engine
  giving no answer, keeps the state kept for it, so no answer missed is told as a change. Each is kept as a
  settings row, `model_state:<registration>` and `node_link:<node>`; one that changes from what was kept is told
  once to the account that owns it (「Whom a notice is for」) — a registration's owner account, the account a node
  is the machine of — as `model-state:<registration>` or `node-link:<node>`, a change of no owner's where the
  receiver places a notice naming no room; with the state it left and the state it reached and the account's global
  seats whose road or home it is. A change whose account could not be read keeps its old state for a later pass. A
  registration that appears or goes is told as moving from or to `absent`, once any registration's state has been
  kept; the first pass, and a node first read, keep the state and tell nothing.
- **A failed job is told to its owning account as well.** A job's end whose outcome is `failed` or `blocked` is
  told to its orderer as every end is, and, where the orderer is a room of its own, not bound to the item's scope,
  other than the private room of the account owning the ordering supervisor, also queued as a notice `job-failed` in
  that private room, spoken by that supervisor, naming the job, the item, the checkout, the outcome and the room, so
  the account hears of a failure in a room it may not read.
- **An ended job's item left unclosed is told once for its lease.** An ended job keeps its item's lease for
  the close; the first lease pass that finds the lease still standing marks it, and each later pass that still
  finds it standing reads the item. An item whose close merged its commit, an entry of its record of closes
  reading `waiting-batch`, is not told: it stays leased until its repository's batch
  deployment closes it, and the notice of its commit awaiting its deployment already tells it; a notice of it
  told before is let go. Where a run that carried that commit ended without going live, the pass gives the lease
  back instead (`docs/api.md`, 「assignments and jobs」). Any other item is owed to its orderer once, the notice
  marked with the lease, to close the item or give the lease back, and kept, never told again for the same
  lease. The mark and the notice are let go once the lease ends.
- **The deploy queue is flushed every hour.** A repository's commits waiting for its batch deployment go live
  together. A repository may deploy as soon as any commit waiting there is held by no goal and no deploy order bars
  the repository (both below): the supervisor the merge is told to deploys it then, and the next flush, which agency
  starts itself with no supervisor's send, does so at the latest. The flush puts every repository that may deploy
  live, the owner's word on an item never read; a deployment puts the repository's whole main live and carries every
  commit merged there, those whose own
  goals are still open among them.
  - **A goal deploys a repository once.** One goal is one version. A commit that an item of a goal merged into a
    repository waits while another item of that goal still has work to do on it. Such an item is `open` or
    `leased` and changes the repository: as its `assigneeName`, in its `repositories` label or in its record of
    closes. It is through with the repository once that entry stands at `waiting-batch`; or, with no entry for
    it, once its record holds entries and every one does; or once its record is empty, its wait reason is
    `close-wait` and no job of it goes. An item's `done` is not the measure, since an item is done only once its
    change is live.
  - **Not waited for.** An unapproved draft, a held item, and an item that can only go on after a deployment: its
    `waiting-for` label or its stage's wait names a `#N:deploy`, the end of an item whose commit waits for a
    deployment, or the end of an item that is held or is itself such an item.
  - **No goal.** A commit waits for none where its item carries no `goal` label or `none`, where the goal is
    deleted or `done`, or where the goal does not list the item.
  - **Order within a goal.** Where a repository an item orders first (below) waits for a goal, those ordered after
    it wait too, the same goal's other commits there among them. Where a repository goes out, those that the items
    it carries order before it are released and go out first: the later one is started once the earlier one is live,
    unless nothing deploys the earlier one.
  - **A wait is not a fault.** A goal that work keeps coming into holds its commits as long as it takes: a long
    wait alone starts no deployment and is told to no one. Where the goals cannot be read, nothing is deployed and
    the next read tries again.
  - **Urgent work does not wait.** The testbed's `deploy` verb reads no goal and no deploy order, so a supervisor
    told to deploy now, or with urgent work, deploys at once.
  - **When.** Every `deploy_flush_read_seconds` (`policy/job-notices.toml`) agency reads the clock. A flush is
    due once the flush minutes have passed since the last one: the platform link's word on the chain kind
    `agency.deploy-flush-minutes`, else the policy's sixty, and `PATCH /settings` sets it
    (`docs/api.md`, 「settings」); the clock's every read takes the word as it stands, so a change holds from
    the next read with no deployment. The moment of the last flush is kept in the settings row `deploy_flush_last`
    (`docs/store.md`), so a restart keeps the count; the first read that finds none keeps its own moment and
    starts nothing.
  - **What waits.** At a flush agency reads the job service's items whose record of closes stands at some phase
    and that have not ended (`GET /items` with `close=open,testing,waiting-batch` and the states `draft`, `open`,
    `leased` and `held`, every page of it, since the items that ended outnumber them by far). Only an entry at
    `waiting-batch` is a commit that waits to go live: the record is the whole judgement of a merge, and a phase
    of `open` or `testing` says nothing has merged, so a review that has not reached its close offers the flush
    nothing and the flush deploys nothing of it. An item's entry names its repository, and one that names none —
    an item closed before the record — waits for the repository its `assigneeName` names. A commit the
    repository's deployment record names as running, or holds as git answers in the repository's checkout on this
    machine, is live, but not while the run that put it there has yet to end `live` (the testbed's
    `deploy-progress.json` of the same commit, a refused run aside): its entry is taken back from the item's record
    on the supervisors' own caller, so the item says only what still waits, and a commit whose deployment cannot be
    read waits as its record says. Before the entry goes, the repository is added to the item's `live-repositories`
    label, which only agency's pipeline writes; where that write fails the entry stays. The
    taking back reads the items that ended as well (`done`, `dropped`, `merged`), so a verification job waiting
    on a repository's going live is released once the commit stands live even where the item closed before it;
    an ended item's entry is never a wait, so it starts no deployment, is told to no one and carries no change
    on to a next repository, though an order of its that still holds bars as any other does. The moment
    of the flush is kept before the first deployment starts; a read the job service does not answer keeps
    nothing, so the next read flushes.
  - **An item's own change goes live in its order.** The order is the item's `deploy-order` label, pairs of
    `<first>><then>` joined by commas, as `bmo-voice>bmo-face,bmo-brain>bmo-agency`, a name with or without its
    `bmo-` naming one repository. Without the label no order holds and every waiting repository of the item may go
    at once; the order in which a record of closes lists repositories says nothing of their deployment. An order
    holds while the later repository's commit stands `waiting-batch` and is not live, and the first one either has
    an entry in the record, at any phase, or has none and is not in `live-repositories`. An order whose first
    repository's testbed declaration names no `[deploy] root` bars nothing.
  - **What an order bars.** The later repository is not started until the first one is live, so a deployment that
    ends without going live holds the later ones until a mend is live, and is told once (`deploy_failures`). The
    deployment watch that reads a run ended live takes that entry back at once and the same read offers the next
    repository, without waiting for the hour, where its goal does not hold it (「A deployment's end is told」). A
    repository is barred, too, where orders of one item or several make a circle, every repository of it; where the
    item's label holds a part that is no pair of two repositories of this machine, every repository of that item
    that waits; and where the first repository is not about to go live: the item has no entry of it at
    `waiting-batch`, or the item has ended and no item that has not ended waits on that repository. A repository
    ordered after a barred one is barred as well, and a barred repository holds the commits every other item has
    there, since a deployment puts the whole main live.
  - **An order that cannot be kept is told.** The orderer of the item is told under `job-deploy-order:<item>`,
    with the label and why: a circle and an unreadable part at once, a circle to the orderer of every item in it,
    and a first repository that is not about to go live only at a flush, and not while its entry stands `open` or
    `testing` or a job is at work on the item. The notice is withdrawn once the trouble is gone.
  - **What it starts.** For each repository that may deploy, in the base checkout agency holds of it on
    this machine, agency asks git for the commit its remote's `main` stands on and starts the testbed's
    `deploy` verb with that commit and an English reason, `deploy_flush_why`, naming the items whose commits wait
    (the testbed's `docs/boundary.md`, 「`deploy`」). The verb starts the deployment in a unit of its own and
    returns, so agency waits on none, and the testbed's deployment line runs them one after the other; where a
    deployment of that commit already stands for the repository, waiting or under way, the verb starts none and
    names that one, so a flush never stacks a second deployment of a commit (the testbed's `docs/deploy.md`, 「The
    deployment line」). A
    repository with no checkout on this machine is left to its supervisor, told as one nothing deploys (below). A repository whose last run, as its
    progress record names it, was of that very commit and ended without going live is not started again: main
    waits for the mend the failure's notice sends back, and the first flush after main moves starts it. The
    testbed refuses the same commit by its own record, its newest ended deployment having failed in its gate while
    main still stands on it, whatever run wrote the progress record last. A refusal, or a main that cannot be read,
    is written to agency's log, and told only as a repository nothing deploys or a commit that waits too long
    (below): no deployment stands for it, so the deployment watch has no run to tell, and the next flush asks again, the other repositories of the same flush started all the same.
  - **What comes of it.** The deployment watch tells a flushed deployment's outcome as it tells every
    deployment's (「A deployment's end is told」), the flush named in its order where the deployment
    record under its root names the run's commit with a reason beginning with the words `deploy_flush_why` holds
    before its list of items. A flushed run whose record a later run wrote over is told only where it failed, and
    the later run's own outcome then tells what went live.
  - **The early road stays.** The supervisor puts a repository live before the flush once the merge's notice
    says it may deploy, or at once where a person says so or it is urgent. Two deployments of one repository never
    run side by side, and one that finds its commit already live when its send comes ends there, so the flush and the supervisor never put one commit live twice.
  - **A repository nothing deploys is told.** A flush that finds commits waiting for a repository no deployment of
    this machine puts live tells the orderer of each waiting item at once: one instruction a room, naming the
    repository, why nothing deploys it and the items with their commits. Nothing deploys it where agency holds
    no checkout of it here, or where the testbed declaration in its checkout names no `[deploy] root` and the
    testbed refused the deployment the flush asked, since the testbed deploys nothing a commit's declaration
    does not place. A close writes no waiting pair for a repository whose declaration names no `[deploy] root`
    or that has no declaration at all, since its commit is live at the merge (the job service's `docs/cli.md`,
    「`bmo-job job close`」), so this telling meets a repository agency holds no checkout of, or one whose
    declaration here names no root while the one the close read did. It is told once for each set of waiting
    commits of the repository, so a later flush that
    finds the same commits tells nothing more, and one that finds another commit waiting tells again. The
    set told stands in the settings row `deploy_stalls` (`docs/store.md`).
  - **A commit that waits too long is told.** Each commit that may deploy and waits for its repository's batch
    deployment is timed from the first flush that reads it so, one its goal holds being timed only from its
    release, the moment kept in `deploy_stalls`, so the time reads at most one
    flush's minutes short. A flush that finds it still waiting `deployStaleMinutes` (agency's setting, six hours
    unless the owner sets another) after that moment tells the orderer of its item, and tells it again each further
    `deployStaleMinutes` it waits, the second telling and every later one raised to the private room of the account
    owning the ordering supervisor as well (not for an item whose orderer's room is bound to its scope), one
    instruction a room and ordering supervisor for the items the flush finds so, naming each item, the repository,
    the commit, how long it has waited and why it is not going live as that flush read it: agency holds no checkout
    of it here, its declaration places no deployment, its main could not be read, its last deployment failed at
    main's commit and main waits for a mend (that run's unit, outcome and reason), the testbed refused the
    deployment the flush asked (its words), or the flush asks its deployment and none has put the commit live yet.
    How many times each commit was told stands beside its moment in `deploy_stalls`. A commit that no longer waits
    leaves the row, and one that waits again is timed afresh.
- **A deployment's end is told.** A deployment is told whoever started it: the supervisor's
  own deploy tool, a script, the console or a shell. A supervisor's own call answers it as well, but that
  answer is lost where the call ends first, as a call whose session ended does, while the deployment goes on.
  The testbed tells a deployment's outcome to an event hook only where the deployment's caller names one, so
  agency does not wait on the hook and reads what every deployment writes.
  - **What is read.** Every `deploy_read_seconds` (`policy/job-notices.toml`) agency reads the progress record,
    `deploy-progress.json`, under the deploy root of every repository it holds on this machine, as the testbed
    declaration in the repository's checkout names it (the testbed's `docs/deploy.md`, 「Progress record」).
    The record names the run's unit, its repository, its commit, the stages it entered and, once it ended, its
    outcome and why. A run first seen running tells nothing; it is remembered with the items it carries. A run whose outcome is
    `live` is told as live (`deploy-live`), with its repository, its commit, its unit and the items it carries, so the supervisor closes each item whose every commit is now live. A run whose record names the
    live commit as `containedIn` laid nothing down, since the commit live already contains the one it was asked
    for: it is told under the same event, since its commit is served and the items it carries close alike, but
    never as having gone live: it says that nothing was laid down, which commit is live and already contains
    the one asked, that nothing was changed, and that the testbed's `testbed/deploy_rollback` takes the
    repository back to an older release, as the testbed's own answer says (the testbed's `docs/deploy.md`,
    「The deployment line」). A refusal tells nothing. A run
    that ended `failed`, `rolled-back` or `stopped` is told (`deploy-failed`); so is a run whose unit ended with
    no outcome written, which is told as cut off.
  - **A record written over is read from the journal.** Two deployments of one repository may run side by
    side, writing the same record, and the later one can write over the earlier one's outcome before a read
    takes it. So every run agency sees in a record while it runs is remembered by its unit until its outcome is
    read. A remembered unit that has ended while its record names another run is read from the journal of its
    unit: the line the testbed writes there for an event no hook takes, `event: <name> <payload>`, a
    `deploy-failed` one telling the run as failed or rolled back by its `stage`, `reason` and `rolled_back`. A
    unit whose journal holds no such line, which is so where a hook took the event, tells nothing.
  - **What it says.** The one line names the repository, the commit, the stage the run stopped in (the last it
    entered), the reason, and the items it carries by their numbers.
  - **The items it carries.** The job service's items under a close whose waiting commit of that repository
    the failed commit is or holds, as git answers in the repository's checkout: the commit of the entry
    `waiting-batch` of that repository in the item's record of closes, the repository named as the record names
    it, else as the testbed declaration in its checkout does, else by its row; on an item whose entry names no
    repository, that entry's commit (`docs/role-agents.md`, 「When an agent is busy」); for a live run, the
    run's commit read the same way, and the items remembered from its start besides, since the flush's follow-on
    takes an item's entry back as its commit goes live, before the run's end is read. Each instruction goes to each
    such item's orderer, one instruction for each room and ordering supervisor naming its items; one that carries
    none goes to the platform owner's private room, and one read while the job service does not answer names no room
    and is spoken by the supervisor the items name. A failure's next step says to name the commit that broke it and
    send that item back to be mended.
  - **Once each.** What has been read is kept as the settings row `deploy_watch` (`docs/store.md`): the unit
    last judged for each deploy root, the units seen running and not yet judged, and the items each carried. A run is judged once, by
    its record or by its journal, so neither a restart nor the next pass tells it twice. The first pass, with
    no row kept, tells nothing of what has already ended and starts remembering what runs. A notice the store
    would not take leaves the run unjudged, so the next pass tells it.

### Pressure told as a fact

- **The node service tells when this machine's standing changes,** as a `machine.changed` event
  carrying the machine, on its one stream; agency's server listens from its start. Memory `full` at
  or above the alert line, standing for the alert minutes, is its `memory` alert; the data root's
  disk under `alert_disk_free_gb` is its `disk` alert.
- **Agency publishes an alert it has not published yet,** and publishes it again only after it has
  ended and risen again. An alert that ends is not published.
- **Agency names the job behind each place** and publishes the pressure as its own `machine-pressure`
  (`docs/api.md`, 「Events」): the reading, the memory each place holds with the job's run at work in it
  and the job and item its send named, the largest processes with whose each is, and the jobs and the
  jobs with a browser as the room counts them. The consumer that holds the owner's chat tells it to the
  supervisor as a fact.
- **No job is launched while the disk is under its launch line,** since the room holds it; what to free
  is the supervisor's to find.
- **herdr not answering is the same fact.** Every call herdr leaves unanswered for five seconds is
  written to the machine's own record of them, and goes on waiting for its answer; a line per call in the temporary directory
  (`BMO_HERDR_SILENCES` names another file). Agency's watch tells new ones as `machine-pressure` (cause
  `herdr`) with the calls and how many, at most once in ten minutes.

### What each program holds

- **`bmo-agency machine memory` is the verb** that says how much memory each program on this machine
  holds. A change to how many processes stand — panes, MCP servers, runners — is judged by its
  figures taken before and after.
  - The text's titles and fixed lines are English.
- **What a process holds is the figure of record:** its proportional share (PSS) of each page it
  maps, plus its proportional share of what has been swapped out. A runtime's pages shared by many
  processes count once across all of them, and a program counts the same however much of it the
  machine had swapped out when it was read. The resident share and the swapped-out share are shown
  beside it, and the resident size (RSS), which counts shared pages again in every process, only for
  reference.
- **A program is what a process runs.** For an interpreter — bun, node, python — it is the script
  the process was started on, by the last two parts of its path, `run` and the target for a package
  script, and the module for `python -m`; for anything else it is the executable's own name.
- **What it prints:** the machine's total and available memory and its swap; the total for each
  runtime, by the executable a process was started as; then the programs of the runtimes asked for (`--runtime`, bun by
  default, repeatable), each with how many processes, what they hold, its resident and swapped-out
  parts, RSS, and the median holding.
  `--json` hands the rows back as they stand.
- **A unit's own processes:** `--unit <name>` (repeatable, `.service` taken as said or added) gives
  the programs of the processes in that user unit's control group alone — the unit's main process
  and every child it started, each child by its own program — so a service is measured as it stands,
  whatever it is written in: two units running scripts of the same name, or a binary and the child
  it starts, stay apart. `--json` hands them back under `units`.
- **Only processes the caller may read are counted,** and how many it could not read is printed with
  the figures. `BMO_PROC_ROOT` names another root, as it does for the machine's other readings.

## Reading everything running at once

`bmo-agency run list` reads, in one call, what this service is running and what is waiting on this machine
now. Human-readable text is the default, and `--json` gives the same as structure; `--full` carries every
row whole. It only reads and changes nothing. The text's headings, labels and fixed sentences are English.

- **The runs.** Every run the ledger holds open: its agent, its unit, when it started and how long ago, and
  what a stop of it is aimed at, written `stop <kind>:<id>`. A run in a unit of its own is named
  `unit:<unit>`.
- **The jobs.** Every job the harness handed over that is starting or running: its repository, its role,
  its item, its state, when it started, and its stop, `item:<item>`.
- **The executions.** Every execution with no end recorded: its line — a chat send, a runner — what
  it runs under, when it started, and its stop, `execution:<id>`.
- **herdr.** With one snapshot, per pane the run's name, its label and the agent's status. A pane whose
  agent is blocked is waiting on a confirmation, which is not a failure (「A confirmation in the middle of
  a send」 above). A herdr that did not answer is named as unanswered, never shown as holding nothing.
- **The machine.** One line read afresh: load against threads, available memory and free swap.
- **It opens the store's database with no version to refuse on,** and refuses with the reason only where it
  cannot reach it.
- **Every row names its own stop,** so no person and no script works a target out of a row's shape; the word
  a report prints is the word `bmo-agency run stop` takes (`docs/api.md`, 「The command」).
- **"Nothing running" and "could not ask" are kept apart** wherever the reading shows a place: a herdr
  nobody could ask is written by its failure, not flattened into an empty list.

## Stopping one from a shell

`bmo-agency run stop` is the shell's road to the stop verb. It reads the same picture `run list` reads —
the store's open runs, jobs and executions, this machine's herdr and systemd — and reaches each target by
what the target's kind is, the reach 「Stopping」 above holds.

- **Called with nothing, it lists what is running** with each row's target first — the same
  `<kind>:<id>` the running report prints on every line, so the word read off one is the word handed
  back to the other. A row with nothing to aim at is left out of the list and counted in a line of its
  own, because a short list read as the whole of what is running is the one way this can mislead.
- **Called with a target, it stops that one run.** `unit:` for a run in a unit of its own, its cancellation
  written, a pane asked and waited on until its run has ended, and the unit stopped by systemd where it
  still stands after that; the same word for a send agency carries, whose run the reading lists while it
  goes, its cancellation written for the send to read wherever it stands — waiting for its card or its node,
  or in its program — and the send seen gone once agency no longer keeps it in flight (`docs/sessions.md`, 「A
  restart hands the session over」); `execution:` for a chat send, the cancellation walked from its record; `item:`
  for a work order, its job marked stopped and its run stopped, and `--why '<reason>'` because the item
  carries that reason until it is taken up again. A word that is not a target is refused before anything is
  asked.
- **A chat send stopped so ends `stopped`, never `failed`.** The cancellation written over the send's run name
  ends a send that had no answer yet as `stopped`, which the ledger closes as such and the caller does not send
  again. A send cut by an interrupt, by a card taken from it, by a reset that overtook it or by a guard's cut ends
  as its own cause says, and a stop on an `execution:` target leaves no mark on the run's name, so that send ends
  as it always did.
- **A job's stop the server refuses stops nothing.** The verb asks the server to mark the job stopped and writes
  the job's rows itself only where nothing answers: it holds no control token, no server answers, or the server
  answers that the job service did not. Any other refusal is said with the target, the status and the server's
  reason, nothing is written, the job's unit is not asked and the verb ends with code 1. Under `--all` such a
  target has a line of its own and the others are still asked.
- **`--all` stops every target the reading names**, which is the owner's "stop every agent's running
  work" asked in one call, in the order the reading stands them.
- **It says which of the two a stop got to.** Asked is the run told to end, confirmed is the run seen
  gone, which the verb waits for however long the run's own ending takes; a target that could not be
  asked is never said to be confirmed, and stopping everything says how many were asked and how many of
  those were confirmed.
- **It is not on the worker's MCP server** and is not to be put on it (`docs/worker-mcp.md`).

## What was not confirmed

- The whole grammar of the lines stream-json input takes. This channel does not use it.
- MCP "channels" and the Agent SDK were seen only in documents and not run.

Launch refusal cleanup closes the coordinator job and removes its private prompt. A failed co-work setup restores the task’s previous slot association; pooled checkout directories remain reusable. Utility fallback accepts only the binaries the deployment placed in the tree's own `bin/` (the verbs binary's voice, say, mp3 and watch runners), never arbitrary commands.

### Execution entrypoints checked for launch coverage

| Entry | Physical model boundary |
|---|---|
| Task and co-work coordinator (agency's send and slot routes) | `bmo-agency job-run`: every run in a pane of its own, a co-work branch's stand-in roads as one run in the host |
| Search and browse, including search escalation | Runner → `spawnAgentProcess`; escalation invokes the search launcher again |
| A role's session compaction | the fold between sends, typed into a run's program |
| Supervisor keepalive | agency's server's keepalive pass: a send into the supervisor's resident program |
| Chat sends and chat compaction | agency's server's conversations: a send through the supervisor's resident door, or a stand-in road run in the agent's host |
| Runner and briefing coordinators | `launchDetachedExecution`, in the agent's host |

The remaining `systemd-run` constructors are task/co-work coordination, deployment
service supervision, and the four explicit utility entrypoints in `launchRunUnit`. Every one of
them, and every question put to `systemctl --user`, reaches the user's service manager through the
one environment the user-bus module builds: the caller's own, with the runtime directory named
where it was handed none and a disabled session-bus address taken off, so a launcher on a shell
with neither still reaches the manager.
This entrypoint audit does not establish complete native-child identity, reconciliation,
or live-provider outcomes; those have separate acceptance checks.

Execution identity uses an explicit logical root, with atomic per-root attempt allocation in SQLite.
Physical launches receive fresh UUID tokens. Native identifiers are archived as opaque data and hashed with
the parent/provider namespace for record IDs. Model and session associations travel separately from command
arguments; stateless harnesses keep a null session.

A task unit is its own root; its coordinator unit remains the parent association. Maintenance sends receive separate logical roots. A fallback request carries one root through provider changes and lost-session retries. Counter initialization preserves the highest existing attempt when upgrading older records. Identity fields cannot be reassigned by lifecycle updates.

Launch adapters require an installed archive before opening included work. Refusals before prompt delivery are recorded as launch errors. Structured supervisors reject expired grants and unreadable policy archives, publishing a launch outcome without starting a child. Interactive eligibility is checked again immediately before prompt delivery; uncertain delivery remains unknown.

## The tool brief

- **A tool's lessons and manual come with its first call in a session.** The hook reads the call it is
  handed: the tool's full name, a namespace's tool as `<namespace>/<tool>` and a call through the toolbook as the
  tool it names. It reads, under the run's own session token, the tool host's description of the tool,
  `bmo use <tool> --describe` and `--describe --raw`, whose `manual` is the manual and whose rest is the tool's own
  words and arguments, and up to three active lessons of the type `tip` or `check` whose situation the tool's name
  and its arguments meet, `bmo/brain_list`. The lessons are the agent's own brain's first and then the platform's
  shared ones the same reading answers under its `base`, three in all. A subagent is briefed for itself, as
  `<session>-<agent_id>`, whatever the session was handed.
- **A brief is handed in pieces** of at most 3,000 UTF-16 units, head line included, which says what the text is,
  which part of it and whether more follows (`verbs/brief_pieces.rs`). A text is cut at its level-1 and level-2
  headings, a longer section at a block's end, a line's end or a character. Nothing of it is left out.
- **A tool's own skill comes ahead of its manual.** A skill named `bmo-tools-<tool>` in a `skills` folder of the
  deploy tree of the service that registers the tool is handed with the tool's first call, after the tool's own
  words and in its own order. It is that tool's alone, never its service's skill.
- **What the call needs goes first:** the lessons, the tool's own words, the tool's own skill, the preamble of the manual and the
  sections that name the tool, those naming it most first, then the same of the skill, then the rest; a text none
  of whose sections names the tool goes in its own order. What one hook holds of that goes with the call, and the
  rest waits behind the session's memories and people for the next hooks, in order.
- **A manual or skill shared by several tools is handed once.** It is kept as a book, `book:<sha256 of the
  manual>` or `book:skill:<server>`. A later tool of the same book adds its own words and lessons, and the
  waiting sections of that book that name it come forward, ahead of what an earlier call still waits for.
- **A service's skill comes with the first call of any of its tools,** once a session, beside the tool's own manual
  where the tool host describes one and in its place where it does not. The service is the repository the tool host
  says the tool is registered for, the `service` of its description (`bmo use <tool> --describe --raw`), its `bmo-`
  left off, so `bmo/todo_list`, registered for `bmo-job`, is briefed with the job service's skill; where the host
  names none, as for a plugin's own MCP server, whose tools `bmo use --describe` does not know, or a tool put by
  hand, the tool's namespace is taken as the service. The skill is read from the service's deploy tree, among the
  `SKILL.md` files under a `skills` folder of `~/.local/share/bmo-<service>/deploy`, never one under its `tests`, `fixtures` or `examples`
  folders, whose fixtures may hold another service's skills, nor under what a build or a package manager fills: the one
  whose folder is named for the service, `bmo-<service>`, else the tree's only one. A tree holding several skills, none
  named for the service, holds other agents' skills (a research agent's own, a bench's) and briefs none. Its front
  matter is left out, and it is handed whole.
- **A part is marked only once it is stored in the place,** in `tool-briefs/<session>.txt`: `tool:<name>` for the
  tool's own words with its books, `lessons:<name>`, and each book's name. A refusal saying there is nothing to
  read (no such tool, no brain) counts as read. A read that timed out or failed is not marked.
- **A lesson read that failed is recorded** as a line `<epoch ms> bmo/brain_list <cause>` in `agency/brief-cuts`
  under the data root, the cause `timeout`, `unrun`, the exit status, or `unreadable` for output that holds no
  `memories` list, which is read again like any other failure. Neither what was printed nor the words asked by
  stands in it, and an agent with no brain leaves no line.
- **The first reading is waited for, a later one never is.** A call claims the reading in
  `tool-briefs/<session>.<tool>.asking`, and the claim goes once all of the brief was read. While it stands, no
  second read is started for a minute; a call after that reads what is missing in a process of its own, in any
  place, and goes on at once. Where the tool host or the brain does not answer within a few seconds, the first
  call goes on with what was read. In a live talk's place the call waits for none of it (「A live talk's hooks
  wait for no read」).
- **What it hands is read, never written:** the manual is the tool's own and the lessons are the brain's; the
  place keeps their pieces only until they are handed.

## The step recall

- **The brain's memories reach a send step by step.** The submit hook and a hook after every tool call read the
  situation the step stands in and call `bmo use bmo/brain_recall` with `step` true under the run's own session
  token, so only the rows the session was not handed yet come back. Where the answer's block is not empty the hook
  hands it to the program as added context under "Memories this step calls up:"; the submit hook joins it to the
  context it already adds, the program reading one answer of a hook. A call that failed fires `PostToolUseFailure`
  in place of `PostToolUse`, and the same hook stands on both.
- **A resident program's session has a key** the brain keeps what it handed under, `BMO_SESSION_KEY`: the
  program's session id, renewed as `<session id>:<epoch ms>` by the `SessionStart` of a compaction, since what was
  handed leaves the context with it. A renewed key is kept in the place for its session. The start hook and both
  recall hooks write the current session's key into the place's `session-variables.json`, which the program's record
  names as its variables file, so the brain's tools are handed it at each call. A subagent's hooks change nothing.
  A job's record names `BMO_RUN_NAME`, which the brain's tools take before this key.
- **A live talk's people come with it.** A prompt in a live talk's place, and a line whose head holds `[live]`
  (submitted, or queued into a working send), asks with `people` true. The list is kept in the place,
  `step-recall/<session>.people.json`, with the room it was read for. A session is handed, once per session key,
  the lines of those who have one, up to 4,000 characters, then rows that changed, and the lines of anyone a
  chat line names (the brain client's `naming`); a name several go by is handed as a question to ask. Matching
  reads the kept list alone and waits for nothing.
- **A chat line is a message.** Its words are asked without the line's head, with `moment` `message`; every other
  step is asked with `moment` `step`.
- **A prompt's situation** is its words, the items it names (`Item #N`), the repositories it names (a checkout
  of one), the rooms and senders its chat lines name, the working directory's origin where the session names no
  repository, and the concept `background work finished` for a background task's notice. What is named is kept for
  the session in the place, each kind until words name it anew.
- **Words queued into a working send** fire no submit hook, so the hook after a call reads them out of the session
  record: the queued lines past the byte offset the session keeps, task notices passed over. Where there are any,
  they and what they name are that step's situation in place of the call's.
- **A call's situation** is the tool's name and its short input values, a shell command's first two words, which
  are also its concept, the top folders of a file it names and the first line of a failure's error, about what the
  session's words named.
- **The ask takes instructions too:** what a launch put into the system prompt, or a job's send carries under
  its reference heading, is no pick by the gate for this step's words, so it leaves nothing out.
- **Nothing is asked** for a subagent's call, whose context is its own, for an interrupted call, where the words are
  those the session last asked by under the same key with no rows held back, or where the program holds no session token. Words are cut
  to 4,000 characters, a value shaped as a secret written as `[redacted]`.
- **The step recall never stands in a send's way:** a brain or a tool host that does not answer within a few
  seconds hands nothing. An ask cut by that bound or failed leaves a line of its time and cause in
  `agency/recall-cuts` under the data root (「A recall that falls behind is told to the owner」) and one with its
  size in `agency/recall-lost`, which nothing removes; a context that did not arrive whole leaves the same two.
  A refusal saying the session does not hold the tool or the run has no brain to ask leaves none. A supervisor's `loopRecallOn`
  switches it off (`docs/supervisors.md`, 「Its settings」): the brain's tool then answers an empty block without
  asking the brain.

## The screen news

- **A session that called `bmo/pc` is told what changed on the screen,** by the tool itself, through the
  toolbook or by `bmo use` in its shell. The hook after that call leaves the
  session watched in the place, and while it stands the hook after every call of the session asks `bmo/pc_news`
  and hands what it answers under "Screen news:", ahead of everything else it adds. A subagent's calls ask
  nothing. An answer of `watching` false, or a tool host with no such tool, ends the asking.
- **A piece of news takes 2,000 UTF-16 units at most.** Its lines up to `Changes:` are kept and of the changes,
  one a line and the oldest first, the newest that fit.
- **News is told once,** so it is asked for only where it can be handed on, and no file of the place keeps it
  but the one left for the next hook, by a live talk's read or by a hook it did not fit in, removed as it is taken
  or as the session ends (the `SessionEnd` hook). A program killed outright, or a machine gone, runs no hook, so
  such a file then stays in the place.
- **A bot's send with news not yet told goes on with it.** The stop is held with the news, after every other
  hold and against no limit of holds, and not held again until a call or a prompt follows.
- **Where a stop has no news and the screen is watched, one call waits for the next change,**
  `bmo use bmo/pc_news --async` with `next`, whose answer wakes the room. No second one is made while it runs.
- **A live talk's hook after a call waits for no news:** it is read behind and handed by the next hook.

## A hook's added context is kept under the program's limit

- **The program takes 10,000 characters of one hook's added context** and shows the model only the opening of a
  longer one, so agency keeps each under `hook_context_chars` of `policy/providers/claude-code.toml`, in UTF-16
  units (`verbs/hook_text.rs`).
- **Pieces go in whole, in order:** screen news; the memories a hook waited for; what was left in the place, memories with the
  head of a tool brief and then what a call needs of its manuals; the people; then the rest of the tool briefs,
  up to the first that does not fit. What does not fit stays in `step-recall/<session>.answers/` for the
  session's next hook; people left out are not taken as told. A piece longer than the limit goes alone.
- **The brain is asked for the room left** (`max_chars`), each ask naming its answer (`hand_key`). Under 1,000
  units of room, and for a read behind, it is asked for a whole hook's worth. A live talk's waited ask for rules
  keeps room for the opening's people from every row but a named room's rules (`spare_chars`).
- **Rows the brain held back** (`more`) leave `step-recall/<session>.more`, under which the next step asks even by
  the words last asked by.

## What a hook handed is checked in the session record

- **A hook that hands memories, people or pieces of a tool brief leaves the context's opening in the place,** its
  first 300 characters, with the `hand_key`s of its memories and the pieces, in `step-recall/<session>.handed/`.
- **The next hook looks for it among the record's `hook_additional_context` lines,** past an offset of its own.
  A context found whole arrived; one found in the program's `<persisted-output>` preview was cut
  (`cut-by-program`); one a later handed context was seen past never came (`unseen`). Calls run at once write
  their contexts in no fixed order, so `unseen` is decided at a prompt or a start alone.
- **What did not arrive whole is taken back:** its `hand_key`s stand in `step-recall/<session>.unreached/` and go
  with every ask as `unreached` until an answer says `recorded`, and what the session was told by it (the rooms
  ruled, the people) is forgotten. Its pieces of tool briefs are left in the place again under the same rank. An
  ask cut by its bound or failed is named there as well, and its words are asked again.
- **The start after a compaction hands the rules itself.** It asks by the room, the people and the words the
  session last stood on and adds the answer behind the words to read again, under the limit; in a live talk's
  place as a room newly heard is, with the people.

## A live talk's program stands in a scope of its own

- **A person waits on a live talk's answer,** so its program does not stand in herdr's unit, which shares the
  background work's processors and memory cap with every other program.
- **The program of a live talk's place on this machine is handed `BMO_PANE_SCOPE`,** and its pane head moves
  itself into a transient scope of `app.slice` just before it becomes the program, so the hooks and tool
  servers the program starts stand there too. A command of its shell tool still takes a scope of its own.
- **The scope is spared** from the background work's processors, memory cap and disk cap, and its numbers are
  `policy/talk-scope.toml`'s: a heavy processor weight, no swap, a memory ceiling of its own.
- **A head that gets no scope in the policy's wait** starts the program where it stands.

## A live talk's program is looked at every tenth of a second

- **A send into a live talk's place looks at its program as often as at a word** (`word_look_ms`), so words go
  in as soon as the program takes them and are seen taken at once.
- **A live talk's program herdr reads `unknown` is read off itself,** since herdr goes on answering so for
  seconds after a new program's input box shows. Once it has drawn itself, it is at rest before the prompt goes
  in where its screen holds an empty input box, and working afterwards where its record holds the words and the
  round goes on. While herdr reads it `unknown`, nothing is pasted or entered at a screen with no input box: a
  sign-in, a trust question or a menu.
- **The door submits a live talk's words itself,** since herdr's `agent.prompt` waits 0.3 s before its
  `enter`: words of no typed lead, up to `talk_paste_chars` and holding no escape, go in by `pane.send_text` as
  one paste, `enter` follows after `talk_enter_ms` and is pressed again at that pace until the record holds them.
  Nothing is pasted or entered at a program stopped on a question. Longer words go by `agent.prompt`.
- **Two looks still confirm an end only a second apart** (`poll_ms`): a round at rest, a command closed, a
  queued prompt gone untaken and a program gone are each taken from looks that far apart.

## A live talk's hooks wait for no read

- **The submit, recall and tool hooks of a live talk's place** (`live-<room>_<supervisor>`) are started with
  `--live-talk`. The hook hands the brain's ask or the tool's brief to a process of its own, which outlives it,
  and ends at once.
- **What that process reads is left in the place,** `step-recall/<session>.answers/`, one file each, and the
  session's next submit, recall or tool hook hands the program what fits of it, each once. Memories read under a
  session key a compaction has since renewed are dropped; a brief is kept. A tool is read by one process at a
  time.
- **A room's and a person's rules come before the first answer.** A prompt naming a room or a person the session
  was not handed under its key is asked with `step` false and waited on, the place's own room being one. An ask
  cut there is handed to the process behind and not waited on again. The supervisor's step recall switch silences
  step recalls, not this ask.
- **The talk's opening prompt waits for no rules.** It is the prompt whose last line is the receiver's opening
  instruction while the place's run answers no message; its rules are read behind, marked by
  `step-recall/<session>.ruling`. Any other prompt waits for what is left of that read, five seconds from the mark
  at most, before its own ask, and after a read that failed it asks for the rules itself, within what it has
  not yet waited of its own five seconds. A read of rules answered past five seconds from the mark is left as a
  cut, `late`.
- **A new program's first ask starts beside it.** Where the door has to start a live talk's program on this
  machine, it asks what the prompt it is about to put in calls up before the program is written, under the new
  session's key, so the hook finds it asked.
- **A read behind is cut after half a minute** and counted as any recall cut.
- **A subagent's tool call waits for its brief** as in any other place, and its hooks after a call hand it what
  its own brief still has waiting, asking the brain for nothing.

## A live talk answers before it looks anything up

- **Words ask for an answer** where a line's head is a part said in the talk and not an unfinished one, or a line
  is the receiver's instruction that asks for one (`[talk_guard]` of `policy/door-words.toml`). The submit hook
  reads them off the prompt; words a working program takes fire no submit hook, so the hook before a call reads
  them off the session record.
- **Words carrying the line that says their first words were said aloud** (`said` of `[talk_guard]`) ask for
  nothing more, and settle what was owed before them.
- **While they have none, the first call other than `speak` is refused,** once for those words, with a line saying
  an answer is owed; what to do then stands on the live talk's page. A `speak` call, made as the tool or through `bmo use`, and the send's end settle them. A subagent's call
  is never refused.
- **A decision on held lines is never refused.** `held_line` with `keep` settles the words, since the held lines then
  sound; with any other `act` it runs and leaves the answer owed.

## A recall that falls behind is told to the owner

- **Agency's recall watch reads two things every `recall_watch_seconds`:** `recall` of the brain's `GET /health`,
  its account of the last quarter hour's recalls, and the lines `agency/recall-cuts` under the data root gathered
  since the last read, which it moves aside, counts and removes. `policy/job-notices.toml` holds its numbers and
  words.
- **The state is the first of these that holds:** `unanswered`, the brain not answering in
  `recall_answer_seconds` or answering a server error; the brain's own `late`, `unranked` or `words-only`; `cut`,
  `recall_cut_lines` or more lines; else `well`.
- **The owner is told a change once,** as `recall-state` in the private room, when a state has been read twice
  running and is not the one last told. Before anything was told the state counts as `well`.
- **Nothing is judged** of a brain whose health holds no `recall`, one that refuses agency the reading, or a
  deployment with no brain.
