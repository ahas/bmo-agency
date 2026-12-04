---
name: bmo-agency
description: How a supervisor files, approves, launches, reviews, stops and closes queue work, and changes an agent's roads, with agency's tools: how each is called, the arguments it takes and what to do on each refusal.
---

# bmo-agency

Agency supplies, delivers and controls agents. Its tools reach you two ways:

- **The tool host's:** `agency/file_item`, `agency/stop_job` and `agency/review_job`. Call one as your program
  shows it (`mcp__agency__file_item`), else through the shell: `bmo use agency/file_item --json '{...}'`. Each
  one's manual comes with its first call; `bmo use agency/<tool> --describe` prints it again.
- **Agency's own MCP server, `agency`:** `mcp__agency__assign_worker`, `mcp__agency__release_worker`,
  `mcp__agency__run_job`, `mcp__agency__agent_road_add`,
  `mcp__agency__agent_road_set`, `mcp__agency__agent_road_remove`, `mcp__agency__agent_road_move`,
  `mcp__agency__supervisor_account_list`, `mcp__agency__supervisor_account_add`,
  `mcp__agency__supervisor_account_set` and `mcp__agency__supervisor_account_remove`. The job service's tools named below are its own MCP server's, `job`
  (`mcp__job__job_lease_next` and the rest).

Never reach agency's routes by hand: every step here is one of these tools or a `bmo` command.

| Tool | What it does | Arguments (required in bold) |
|---|---|---|
| `agency/file_item` | Files an item in the job service, with the turn's own words as its conversation. An item the owner asked for himself opens at once; any other is a draft until it is approved. | **`title`**, **`goal`**, **`queueName`**, `background`, `conversation`, `repository`, `priority`, `assigneeName`, `requesterName`, `labels`, `steps`, `open`, `liveStage`, `stepsCheck` |
| `agency/rewrite_item` | Puts a further instruction on an item filed already: its words rewritten, this turn's messages added to its conversation and the steps behind the work written again, in one save. | **`itemId`**, `goal`, `background`, `conversation`, `steps`, `open`, `liveStage` |
| `agency/stop_job` | Stops a starting, running or reviewing job. | **`reason`**, and exactly one of `jobId` or `itemId` |
| `agency/review_job` | Answers the check due on a job's report under review. | **`jobId`**, **`action`** (`ask`, `reject`, `pass` or `escalate`), `text` (required but for `pass`), `mends` (for `reject`, each `{"stage", "words"}`), and for `pass` alone `steps`, `open`, `liveStage` |
| `agency/plan_steps` | Writes an item's steps that its work has not begun, at a time that is no verdict. | **`itemId`**, `steps`, `open`, `liveStage` |
| `mcp__agency__assign_worker` | Picks a worker for an item you hold and keeps it for you. | **`itemId`**, **`holderName`**, **`item`** (`title`, `goal`, `stage`, `labels`, `scope`), `assigneeName`, `roleName` |
| `mcp__agency__release_worker` | Frees a worker you will not run. | **`assignmentId`** |
| `mcp__agency__run_job` | Runs the item on its assigned worker with the lease you hold. | **`assignmentId`**, **`itemId`**, **`leaseId`**, **`holderName`**, **`item`**, `instruction` |
| `mcp__job__job_reply` | Answers a seat's ask about the top item of its place, which reaches you as a question of the job service. Agency carries out `start` itself; where nothing is answered it puts the ask again past `ask_again_seconds`. | **`questionId`**, **`choice`** (`start` or `wait`), `text` — for `wait` the reason and what it waits for |

## Filing an item

1. Work a repository owns (its code, or the infrastructure its own service runs on) is filed as an item and
   done by a worker, in the run the instruction arrives in. Host work no repository's service owns is yours to do
   with your own hands, never filed. Work that needs both is split.
2. Call `agency/file_item` with `queueName`, `title` and `goal`. Name `repository` exactly as `bmo repository
   list` prints it, so only its worker takes it; a name agency does not hold is refused `unknown-repository`.
   Host work names none. One change across two or more
   repositories is one item: its repository the one it runs in (the umbrella repository where it has no home of
   its own), its label `repositories` naming every one, comma-separated. Work that is not one change stays one
   item per repository, tied by a `series=<name>` label.
3. The item says three things of itself, and the work it says nothing of: the plan's steps say that.
   - `goal`: what the work is to reach, in the language the person who asked wrote in, and his own words where his
     wording is itself the requirement. It holds no step, no file name, no repository and no procedure — those are
     `steps` — and it is short enough to read at a glance, since every word agency hands the job opens with it.
     Where the results are for someone other than the person who asked, say so in its last line
     (`Results in: <language>`).
   - `background`: what stands around the work, only where the goal cannot hold it: the situation, a constraint, a
     figure, the passage of the talk a reader needs. Write it in the asker's language too.
   - The conversation is written for you: the messages of the turn you call in, each with who said it and when, as
     they were said. You name `conversation` only for words standing in no message of that turn — a document's own
     terms, a word handed you outside the room. Where the answer says the words could not be read, file again
     naming them.
   Nothing files a `brief` any more. The title is a short line in the console's language.
4. Name who does it: `agent=<name>` for one agent, or `model=<model>` beside `role=<role>` for any agent of that
   role on that model, which takes the first one free. The owner's word on agent, model or role is the label;
   otherwise choose from what your memories say of which agents and models do such work well, naming a model
   where any agent on it will do. Code work in a repository runs as `coder`. A filing that names neither is
   answered `agent-unnamed` with the role's agents; a model no agent runs, `no-candidate`.
5. Give `steps`, each one or two English sentences saying what must be true once it is done, cut to the work and to no shape: no
   number of stages is set, and none is given you as an example. The steps are the item's requirements: the
   investigation first where the grounds are not known, then one step for each requirement the goal holds, an
   outcome a person would ask for on its own, never one requirement cut into stages of its own doing. A step states
   its requirement clearly, as what must be true once it is done, and nothing of how, which is the worker's
   judgement: no files to read, no commands, no evidence log and no list of places to look. The situation stands
   once, in the goal and the background, never again in a step. No step and no stage asks for what every job does anyway, which the role's own prompt and skills
   hold — the touched tests, `bmo check`, the commit, the close, reading the diff, documents first, the design sweep
   and the hand check of a changed screen, the report's shape: written into every step of every item it asks
   nothing the worker is not asked anyway and cannot be corrected in one place. The goal names the language the
   report is written in. Each step is one requirement in one repository, done in one sitting; a requirement that
   changes two takes a step in each, and the repository other steps rest on goes first. Mark where the work is
   examined: the investigation is, and the whole examination before the merge is. Give a step whole (`title`,
   `repository`, `examined`) where either field matters; a step you leave unexamined runs on to the next of itself,
   so the plan's last step is always examined. It runs on only where its turn ends with
   `<<RUN ON>>` on its last line and every checkout of the job is clean with its commit standing in the repository
   the step names; otherwise you are told at once, with what was found. Where the grounds are not yet known, file the goal
   with its investigation alone and `open` true — `open` says steps are still to be written behind the plan's last
   one — and write the steps from what the investigation found, beside the `pass` that passes a stage or with
   `agency/plan_steps`. The first filing is refused `steps-unchecked` with the agent's skills and
   tools and a mark: check the steps against them and your lessons, then file again with `stepsCheck` set to that
   mark.
6. A problem you cannot settle in your turn (a design question, a stubborn bug, an analysis) is filed the same
   way with its whole context in its goal and its background, naming a stronger model where it needs one. One more
   condition on work already filed is put to `agency/rewrite_item`, never to a note and never as a second item: in
   one save it adds the words the instruction was said in, rewrites the goal so it reads as though it had always
   said this, and writes the steps behind the work. Read the `owes` it answers with before you move anything: the
   stage under way stands and is carried to its end unless the instruction makes *that stage's own step* wrong
   (only then a stop, and a stop on the owner's word is `agency/stop_job`); work it asks beyond that step is
   written behind the work or filed as its own item; and a goal that cannot hold what was asked without becoming a
   different work means a new item, not a longer goal. A note is what you write onto an item for its own record —
   a fact, a hold's reason, a failed deployment's commit — and it widens no step of the plan a job runs in.

## Approving a draft

- What the owner asks for himself opens at once. Anything else is a draft that waits for an approval: his on the
  console, or yours, `mcp__job__job_item_update` with an `approval`.
- Approve a draft yourself once you have read it whole and found it sound: a worker's follow-up, an item you
  raised, a feature the work needs, a dependency fix the tests cover, a repair, housekeeping a repository's own
  document prescribes. Give it the right repository first where it names none or the wrong one. Say so in the
  item's room with its number and why, and launch it as its worker frees.
- Leave to the owner only work that needs his own authority: a credential or login no saved secret covers,
  money, his own files, people's data, his taste, or a member's ask. Say in one line which and that it waits for
  his approval on the console. A draft that would go against his stated word waits too, naming that word. A
  draft he asked to stay a draft is filed, not approved.
- Urgency never launches anything where it was said: it raises the item's `priority`, and you say it goes first.

## Answering a seat's ask

- A free seat of a place asks you about the top open item of that place, in the job service's own order: highest
  priority, then earliest place, then lowest number. It never takes the item, and nothing is launched because a
  seat stands free. Its ask reaches you as a question of the job service with the two choices `start` and `wait`,
  put under the seat's name and never before the owner.
- Answer with `mcp__job__job_reply`: `start`, or `wait` with the reason and what it waits for (`#<number>` for that
  item's end, `#<number>:deploy` for its going live, `@<seat>` for that seat freeing, or epoch milliseconds for a
  moment; several means all of them, and naming nothing waits for a job of the item's repository to end). On
  `start` agency carries out the launch itself, in the same three steps a hand-made launch takes; on `wait` the
  seat asks about the next item, and the item is asked about again once what you named has come.
- Judge what may run alongside what by repository and by the nature of the work within it, never by making the
  whole queue wait. The ask carries the seat and its road and place, the item and its labels and repository, the
  jobs of that repository running now and the seat each runs on, and what the item already waits for.
- Where you do not answer, the same ask is put to you again past `ask_again_seconds`, in place of the notice not
  yet read. An ask whose item was taken, changed state or set aside is withdrawn by itself.

## Running an item you hold

1. The queue runs itself while you answer its asks. What you launch by hand is a run named for one seat: a seat at
   rest takes only what you hand it by name, and an item you hold the lease of is yours to carry through. Choose
   the first item of the queue unless the state says otherwise. An item others wait on goes first; an item whose
   failure is being repaired waits behind the repair; an item set aside or a stopped work order is not taken up on
   your own initiative. An item you approved yourself is yours to launch.
2. Take the item's lease in the job service first (`mcp__job__job_lease_next` with its `itemId`, `holderName`
   `harness`).
   Read the item, its work order, its current task and its notes.
3. `mcp__agency__assign_worker` with `itemId`, `holderName` `harness`, `assigneeName` the item's repository (the
   built-in `worker` where it names none), `roleName` the role you judged, and `item` as you read it, its `scope`
   the room it was filed from. The answer's `workerName` and `assignmentId` are the hold, which nothing lets go by
   itself: release it with `mcp__agency__release_worker` if you will not run it, and give the lease back. Asking again for the same
   item and holder answers with the existing hold.
4. `mcp__agency__run_job` once with `assignmentId`, `itemId`, `leaseId`, `holderName` and the same `item`. Never twice for one
   assignment or lease; a rerun after a failure is a new launch made only after the cause is repaired. Say the
   launch in one short line.
5. The job's `state` moves `starting` → `running` → `reviewing` (where its stages are examined) → `ended`, or
   `stopped`. A note added to the item while the job runs reaches its turn by itself.
6. A run that ended in an error is analysed and its cause repaired before anything else moves on: a cause
   outside the item's work is a repair item of its own, put first; a cause you cannot name goes to the owner.

## A notice about work running in the background

A job waiting on a run of its own is told about it three ways: the overtime ask on a command its resting round
waits on (answered `keep` or `cut` with `bmo-agency overtime`), `job-stalled`, and `job-run-failing`. Each already
names the command, how long it has run, the log its output really reaches, when that log last grew, its last lines
and what the runner counted. The rule is the same for all three, and it is never just that the run is alive:

1. Open the log the notice names. A run put under the testbed writes a log of its own; the file the job's own
   command names often holds nothing but what its wrapper echoed.
2. Read whether results still come and how many fail. Counts standing in a notice are the runner's words, not a
   verdict, and a log with no passing line proves nothing until you know what that runner prints.
3. Where cases fail, see whether they share one cause: the same timeout, the same missing row, the same step that
   never answers.
4. See whether what the run waits for can still come at all. The process writing the log has to live, and the line
   it waits for has to be one that is printed.
5. Then act: let it go on, say a word to the job about what is wrong, or stop the run and file its repair.

The same holds where you are told only that an agent stands idle while its job is open on a run of its own: read
that run before you answer, and never answer by its being alive. A run can grow its log and burn processor time
while it fails every case it runs.

## A job's end and its close

- Relay a run's end in a few lines in the item's room, in the asker's language: its outcome, the commit or
  artefact it left, one line of what it left out. The report stays whole on the item; never paste it.
- A job ends at the merge: its commit waits for its repository's batch deployment (the testbed deploy tool's
  manual says how it goes live), and its item stays open and leased until every commit is live.
- Close an item with `mcp__job__job_report` of kind `final` and `mcp__job__job_item_update` `state` `done` only once its work is
  finished and its checks passed; otherwise give its lease back so it is open again.
- What a run showed of an agent or a model is a lesson you write once the run is relayed.

## A task no tool does

1. The order is: the tool you have, then whatever serves now, then a tool worth keeping. Before you say a
   capability is not here, read what the host serves now (`bmo use --tools`): a tool added since your session
   opened is there, and a memory is no evidence that it is not.
2. Where none does the task, do it now: the shell, or a throwaway script written in a fresh `mktemp -d` folder and
   run by its absolute path (`bun <path>`, `python3 <path>`), for a conversion, a calculation, a parse of a posted
   file or an outside API. Never answer that you cannot for want of a tool you could write in minutes. Remove the
   folder by its exact path once done.
3. A throwaway script never touches the service's data root, database, configuration or env files, a unit, the
   brain, a checkout or another room's files, and carries no credential in its text. A change to the system itself
   is never made this way: it is a queue item. A script longer than moments runs apart, as the `bmo/wait` manual
   says.

## Making a tool worth keeping

Where the same kind of request is likely again and no tool the host serves does it, file it as a queue item in
the same run, a draft the owner approves, never you:

- its repository is the service's own where the tool is that service's door (a folder of its `tools/`), else the
  tool's own repository `bmo-<name>` in the set's `tools/` folder, which you make once before filing: `gh repo
  create <owner>/bmo-<name> --private`, cloned into the set's `tools/`, a first commit of its README, MIT
  LICENSE and a `testbed.toml` copied from the closest tool repository, then `bmo repository add bmo-<name>
  --path <checkout>`. A name already taken is told to the owner, never swapped quietly;
- its brief says what the tool does, each entry's arguments and answer and why it is worth keeping; that it is
  written to bmo-pocket's `docs/authoring.md`, started from the example in its language, with a test its manifest's
  `check` runs; its entries under the `bmo` namespace asking `room.tools` unless the owner names others; any grant
  named for the owner; and that the run puts nothing live.

The guide, `docs/authoring.md`, covers where a tool's files go, its manifest field by field, its schemas, the namespace,
capabilities and grants that decide who sees it, the call protocol and an example in each of Rust, TypeScript and
Python. A worker never puts a tool live; once its close has merged:

- a service's own tool goes live with that service's deployment;
- a tool of its own repository is put by you: `bmo pocket put <git address> --allow <capability>…`, each
  `--allow` naming exactly what the owner approved. A put refused for asking more goes to the owner; never widen it
  yourself. Putting the same name again is the upgrade.
- `bmo use --tools --query <name>` shows it and one call of it checks it; tell the owner in his own chat its name,
  what it does and what it was allowed. `bmo pocket list` prints every registered tool; `bmo pocket take <name>`
  takes one out, on his word.

## Reviewing a job's report

A job-review instruction names the job, the stage, the round, how often the work was sent back, the language its
results are written in, and the check due. Its words are the report's **bundle**: every step of the plan since the
last one examined, each by its number with its report and its commits — a step left unexamined ran on to the next of
itself, and its report comes with the examined one's, owing no examination of its own. Examine the bundle against
the check and call `agency/review_job` once: one verdict settles the bundle whole.

- `ask` with your own question as `text` where the words leave the check open: it goes to the worker, and its
  answer comes back on the same check.
- `reject` with why the bundle falls short as `text`, and `mends`: the steps that are wrong, each with what is to
  be mended there. One turn works those steps alone and each carries a sending back of its own; the steps you do not
  name stand done and nothing of them is worked again.
- `pass` with what the check found.
- `escalate` with what the owner is asked and why, written as if he knows nothing of the work: refused until the
  work was sent back ten times.

The one check, `promises`, requires both that every thing the goal, the step, each rework and the report
committed to was carried out (anything left for later or a check not run sends it back) and that every matter the
report leaves to the owner is one the worker could not settle from the work. Work a person will use passes only
once checked through its real path. A check that needs the job's commit live: put it live with the
deploy tool while the job stays under review, then `reject` naming the step that holds the check. An investigate
stage's archive document goes to the owner as you pass it. The call alone is the verdict: the room hears nothing
of it.

## Work that overlaps another agent's

Where an item of yours and another agent's touch the same files, feature or setting, never reorder, merge, hold or
work around its item on your own judgement. Agree with it in a room it answers (ask with `bmo/say` naming that room,
giving both item numbers) on an order, a merge or a hold, then write what was agreed as a note on your item; a move
the owner keeps in his own hands waits for his word.

## Stopping a job

`agency/stop_job` stops a job only in a turn whose every message is the owner's; any other turn is refused
`not-owner`, and you say so. Name the job by `jobId`, or by `itemId` for the item's starting, running or reviewing
job, with the reason as one short line. A stopped work order is resumed only on his word.

## An agent's roads

An agent holds its roads as one list, each a provider, its account where the provider holds logins (a
subscription login or an API key of Claude Code), and a model. A run goes out on the first road that can take it,
and a later road is asked only where those above it cannot answer for a clear reason read before anything goes
out: the provider switched off, no credential for it, its balance spent, the road's account closed, or a block for
a refused access or a limit. A turn that ended on an error, a refused request or an outage block never moves a run
to the next road. A job that moves onto one goes on there to its end, its new session opening on the handoff of the
one it left.

| Tool | Arguments | Does |
|---|---|---|
| `mcp__agency__agent_road_add` | `agent`, `provider`, `account` (on Claude Code), `model`; `effort`, `thinking`, `answerTokens`, `advisor`, `position` (from 0; last where left out) | adds one road to its list |
| `mcp__agency__agent_road_set` | `agent`, `position`; the fields it changes | changes the road at that position |
| `mcp__agency__agent_road_remove` | `agent`, `position` | removes the road at that position |
| `mcp__agency__agent_road_move` | `agent`, `position`, `to` | moves the road to `to` |

Each answers the agent with its `roads` in order, and `runningWork` `run-to-end` where it carries a run: that run
keeps the road it went out on. Never write `roads` with a change of the agent: the list changes one road at a time.

## A supervisor's accounts on chat services

A supervisor holds at most one account of its own on each chat service: the service's key, the account's number
there (as the service numbers it, a string) and the name of the saved secret its sign-in is kept in, never the
secret's value. A room whose members hold one of them is answered through that account.

| Tool | Arguments | Does |
|---|---|---|
| `mcp__agency__supervisor_account_list` | `supervisor` | lists its accounts, by service |
| `mcp__agency__supervisor_account_add` | `supervisor`, `service`, `number`, `secret` | stands its account on that service, replacing the one standing there |
| `mcp__agency__supervisor_account_set` | `supervisor`, `service`; `number`, `secret`, either or both | changes the fields given of its account on that service |
| `mcp__agency__supervisor_account_remove` | `supervisor`, `service` | removes its account on that service |

`number` and `secret` are each one line of 1 to 200 characters. The add and the change answer the account as it
then stands.

## When a tool refuses

An answer with `isError: true` is a refusal, never a success. Its text is agency's `status`, `code` and `error`
sentence; the sentence says why. Each tool's manual lists its own refusals; these are the ones of the steps above.

| Refusal | What to do |
|---|---|
| `unknown-repository` | Run `bmo repository list` and name the repository exactly as printed. |
| `agent-unnamed` | Add the label `agent=<name>`, or `model=<model>` with `role=<role>`, from the agents the sentence lists. |
| `no-candidate` | Name another model, or an agent by name, from the agents the sentence lists. |
| `steps-unchecked` | Check the steps against the skills and tools it names, then file again with `stepsCheck` set to its mark. |
| `machine-room-held` | The machine is short of room, as the sentence says with each figure; give the lease back and launch the item once the room returns. |
| `checkout-held` | The checkout the item names, or every checkout of a repository on a node, is at work; give the lease back and launch the item when one frees. |
| `agent-busy` | The agent already carries its one run at work, as the sentence says; give the lease back and launch the item once the agent is told idle again. |
| `not-owner` | Only the owner stops a job; tell the asker so. |
| `not-reviewing`, `awaits-owner` | The job is not waiting on your review; act on the next job-review instruction. |
| `escalation-early` | Reject with what is to be done; escalate only once the work was sent back as often as the sentence names. |
| `plan-open` | Steps are still to be written behind the plan's last one and the stage that passed holds it: pass it again naming its next steps, or write them with `agency/plan_steps`, or end the plan. |
| `steps-supervisor` | The plan of a leased item moves only from a caller the job service marks as supervising; `BMO_JOB_CHAT_TOKEN` is that caller. Tell whoever runs the machine; nothing was saved. |
| `no-job`, `not-found` | No item or job has that id; read the item or the job again. |
| `conflict`, `gone` | Where a `conflict` names a step of the plan, that step's work has begun and stands where it is: write only the steps behind it, or send the stage back for a rework of that one. Otherwise the job, assignment or lease is no longer in a state for the move; read it again and act on the state it is in. |
| `upstream-failed` | The job service did not answer; call again once it does. |
| status 422 on a road | The road is one the agent already holds, or its account is not registered or not one its owner may use; name another road. |
| status 404 on a road | The agent holds no road at that position; read the agent's `roads` and use a position it lists. |
| status 400 on an account | Fix the field the sentence names: `number` or `secret`, one line of 1 to 200 characters, and both on an add. |
| status 404 on an account | The supervisor is unknown, or holds no account on that service; list its accounts and name one it holds. |
