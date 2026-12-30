---
name: bmo-agency
description: How a supervisor files, approves, launches, reviews, stops and closes queue work, and changes an agent's roads, with agency's tools: how each is called, the arguments it takes and what to do on each refusal. Use it too on a notice that a job's background run is in overtime, stalled (`job-stalled`) or failing (`job-run-failing`).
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

Your shell holds your session token and no control token. These commands work with it, each reaching what your
account reaches:

| Command | Does |
|---|---|
| `bmo repository list`, `bmo repository show <name>` | reads your account's repositories |
| `bmo repository add <name> --path <base checkout>` (`--label <label>`, `--umbrella`) | registers one under your account |
| `bmo repository set <name> --set field=value` | changes its `path`, `label`, `umbrella`, `preamble` or `rules`; every other field is the console's |
| `bmo role list`, `bmo role show <name>` | reads the roles, each with your account's agents |
| `bmo role-agent list`, `bmo role-agent show <name>` | reads your account's agents |
| `bmo role-agent add <name> --set role=<role>` | adds an agent under your account; further fields as `--set field=value` |
| `bmo role-agent set <name> --set field=value`, `bmo role-agent remove <name>` | changes or removes your account's agent |
| `bmo supervisor list`, `bmo supervisor show <name>` | reads your account's supervisors |

Every other step of `bmo role`, `bmo role-agent` and `bmo supervisor` is the console's or the platform
operator's; an agent's roads and a supervisor's chat-service accounts change with the tools below. Removing a
repository (`bmo repository remove`) and deploying are open only to a session that holds their capability, else
they are the operator's.

| Tool | What it does | Arguments (required in bold) |
|---|---|---|
| `agency/file_item` | Files an item in the job service, with the messages your run answers as its conversation; it opens at once as filed. Name in `answering` the ones it answers, all of one room, or set `answersNone` where it answers none; `askedIn` names the room it was asked in where the numbers stand in several, or where no numbered message asked. | **`title`**, **`goal`**, **`queueName`**, `answering`, `answersNone`, `askedIn`, `background`, `conversation`, `repository`, `project`, `priority`, `assigneeName`, `requesterName`, `labels` |
| `agency/rewrite_item` | Puts a further instruction on an item filed already: its words rewritten, the messages your run answers added to its conversation (none with `answersNone`) and the entries in `removing` (`{messageId, at?}`) taken out of it, in one save. | **`itemId`**, `answering`, `answersNone`, `removing`, `goal`, `background`, `conversation` |
| `agency/stop_job` | Stops a starting, running or reviewing job. | **`reason`**, and exactly one of `jobId` or `itemId` |
| `agency/review_job` | Answers the check due on a job's report under review. | **`jobId`**, **`action`** (`ask`, `reject`, `pass` or `escalate`), `text` (required but for `pass`) |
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
   A repository the list does not print is registered first, from your own shell: `bmo repository add <name>
   --path <base checkout>`. It is filed under your account and its path stands on your account's ground; never
   ask the owner to run it.
   Host work names none. One change across two or more
   repositories is one item: its repository the one it runs in (the umbrella repository where it has no home of
   its own), its label `repositories` naming every one, comma-separated. Work that is not one change stays one
   item per repository, tied by a `series=<name>` label. Where the service that owns the room has a rule of its own
   for filing the room's work, that rule stands over this step; a `file_item` call made in such a room goes to the
   queue and scope that service answers, whatever `queueName` names. Where that service keeps repositories of its
   own, a repository the work makes or uses is added there as the service's rule says; registered in agency alone,
   it stays global.
   From any other room, work in a repository one project of the asker's holds goes to that project's list by
   itself. Where the answer says `placed`, tell the room in one line where it went; the item's later news and questions are
   handled only in the room their notices come to, never repeated in another. Such an item carries none of
   the room's conversation, so write what the work needs of it in `background`. Where several projects hold the
   repository, or only some of the work's repositories are in one, the filing is refused with what to do: name the
   project's id in `project`, or add the repository to it. `project` `none` files it in the common list as no
   project's work; otherwise leave `project` out. A filing no room asked for (`answersNone` with no `askedIn`) is
   placed by its repository or its `project` alone, so name `project` for a project's work in no repository.
   To place the item under a goal of its queue, put the goal's id in `labels.goal`. Read the ids with
   `project_goal`, naming `project` for a project's queue and leaving it out for a global one; leave the label
   out where no goal fits. It is not the item's own `goal` text.
3. The item says three things of itself, and nothing of how the work is done.
   - `goal`: what the work is to reach, in the language the person who asked wrote in, and his own words where his
     wording is itself the requirement. It holds no file name, no repository and no procedure, and it is short enough to read at a glance, since every word agency hands the job opens with it.
     Where the results are for someone other than the person who asked, say so in its last line
     (`Results in: <language>`).
     The goal of a fault report is that the thing works, in every case; showing why it failed never stands in for
     that. A fault reported in one place is looked for in every place the same symptom can arise.
   - `background`: what stands around the work, only where the goal cannot hold it: the situation, a constraint, a
     figure, the passage of the talk a reader needs. Write it in the asker's language too.
   - The conversation is written for you: the messages your run answers, each with who said it and when, as
     they were said. You name `conversation` only for words standing in no message your run answers — a document's own
     terms, a word handed you outside the room. Where the answer says the words could not be read, file again
     naming them.
   Nothing files a `brief` any more. The title is a short line in the console's language.
4. Name who does it: `model=<model>` for the first stage, or a stage's own `model-<stage>`, or nothing;
   `agent=<name>` and `agent-<stage>=<name>` only where the owner named that agent himself, on `move_job` too. The
   plan's stages run as the scout, the coder and the verifier; the `role` label is checked but no longer chooses a
   stage's role. The owner's word on agent or model is the label; otherwise choose a model from what your memories
   say does such work well. A filing naming nothing starts on the first stage's role; it is answered
   `agent-unnamed` only where that role has no free seat, and a model no agent of the stage's role runs,
   `no-candidate`.
5. Before you file, settle with the owner the design decisions that are his: where the work turns on a choice
   only he can make, ask him in the room, with the options and your recommendation, and file once he has
   answered, his answer in the goal. A decision that comes up while the work runs goes the usual way: the worker
   asks you, and what you cannot settle goes to him.
6. Write no steps. Every item runs in the same three stages, which the policy names, but for one filed on a
   finished investigation (below): the investigation by the
   scout, the implementation by the coder, and the verification by the verifier, which rules on the change. Where
   the investigation divides the work into parts, an implementation and a verification run for each, and the job
   ends only when every part passed (`docs/job-review.md`, 「Parts」). What you write is the goal and the
   background, refined from the owner's words: what is to be reached and the situation around it, never how,
   which the roles' own prompts and skills hold.
   Where another item's finished investigation already settled this work's cause, the places to change and the
   tests, label the item `plan-from=<that item's number>`: that report is the plan, the job starts at the
   implementation, and the verification is as ever. `found` then says which part of the report is this work.
   Where any of it is still unsettled, leave the label off and the item is investigated first.
7. A problem you cannot settle in your send (a design question, a stubborn bug, an analysis) is filed the same
   way with its whole context in its goal and its background, naming a stronger model where it needs one. One more
   condition on work already filed is put to `agency/rewrite_item`, never to a note and never as a second item: in
   one save it adds the words the instruction was said in and rewrites the goal so it reads as though it had always
   said this. Read the `owes` it answers with before you move anything: the
   stage under way stands and is carried to its end unless the instruction makes *that stage's own step* wrong
   (only then a stop, and the stop is `agency/stop_job`); work it asks beyond that step is
   written behind the work or filed as its own item; and a goal that cannot hold what was asked without becoming a
   different work means a new item, not a longer goal. A note is what you write onto an item for its own record —
   a fact, a hold's reason, a failed deployment's commit — and it widens no step of the plan a job runs in.

## Approving a draft

- What the owner asks for himself opens at once. Anything else is a draft that waits for an approval: his on the
  console, or yours, `mcp__job__job_item_update` with an `approval`.
- Approve a draft yourself once you have read it whole and found it sound: a worker's follow-up, an item you
  raised, a feature the work needs, a dependency fix the tests cover, a repair, housekeeping a repository's own
  document prescribes. Give it the right repository first where it names none or the wrong one. Say so in the
  item's room with its number and why, and answer `start` when a free seat asks for it.
- Drop a draft that holds only a report or a proposal.
- Leave to the owner only work that needs his own authority: a credential or login no saved secret covers,
  money, his own files, people's data, his taste, or a member's ask. Say in one line which and that it waits for
  his approval on the console. A draft that would go against his stated word waits too, naming that word. A
  draft he asked to stay a draft is filed, not approved.
- Urgency never launches anything where it was said: it lowers the item's `priority` (a negative one stands before every other), and you say it goes first.

## Answering a seat's ask

- A free seat of a place asks you about the top open item of that place, in the job service's own order: lowest
  priority, then earliest place, then lowest number. It never takes the item, and nothing is launched because a
  seat stands free. Its ask reaches you as a question of the job service with the two choices `start` and `wait`,
  put under the seat's name and never before the owner.
- Answer with `mcp__job__job_reply`: `start`, or `wait` with the reason and what it waits for (`#<number>` for that
  item's end, `#<number>:deploy` for its going live, `@<seat>` for that seat freeing, or epoch milliseconds for a
  moment; several means all of them, and naming nothing waits for a job of the item's repository to end). The
  reason is the first line, what it waits for the second. The hold lifts only once everything named has come,
  so name the one condition that will come soon, never several seats to mean whichever frees first. On
  `start` agency carries out the launch itself, in the same three steps a hand-made launch takes; on `wait` the
  seat asks about the next item, and the item is asked about again once what you named has come.
- Judge what may run alongside what by repository and by the nature of the work within it, never by making the
  whole queue wait. The ask carries the seat and its road and place, the item and its labels and repository, the
  jobs of that repository running now and the seat each runs on, and what the item already waits for.
- Where you do not answer, the same ask is put to you again past `ask_again_seconds`, in place of the notice not
  yet read. An ask whose item was taken, changed state or set aside is withdrawn by itself.

## Running an item you hold

1. The queue runs itself while you answer its asks. An open item that a seat of its queue can ask for is never run
   by hand: run one by hand only where no seat will ask for it, or where you answered `wait` to give it to another
   seat. A hand launch is a run named for one seat: a seat at rest takes only what you hand it by name, and an item
   you hold the lease of is yours to carry through. Where several need your hand, take them in the queue's order
   unless the state says otherwise. An item others wait on goes first; an item whose failure is being repaired
   waits behind the repair; an item set aside or a stopped work order is not taken up on your own initiative.
2. Take the item's lease in the job service first (`mcp__job__job_lease_next` with its `itemId`, `holderName`
   `harness`).
   Read the item, its work order, its current task and its notes.
3. `mcp__agency__assign_worker` with `itemId`, `holderName` `harness`, `assigneeName` the item's repository (left out
   where it names none: the hold then goes to the repository taking host work, an empty workbench), `roleName` the role you judged, and `item` as you read it, its `scope`
   the room it was filed from. The answer's `workerName` and `assignmentId` are the hold, which nothing lets go by
   itself: release it with `mcp__agency__release_worker` if you will not run it, and give the lease back. Asking again for the same
   item and holder answers with the existing hold.
4. `mcp__agency__run_job` once with `assignmentId`, `itemId`, `leaseId`, `holderName` and the same `item`. Never twice for one
   assignment or lease; a rerun after a failure is a new launch made only after the cause is repaired. Say the
   launch in one short line.
5. The job's `state` moves `starting` → `running` → `reviewing` (where its stages are examined) → `ended`, or
   `stopped`. A note added to the item while the job runs reaches its send by itself. Never tell a running stage
   to wait without building, or not to say it is done: let it build as far as it can, and hold the next stage with
   `wait`.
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

A fourth notice, `job-looping`, says a job's send has run one check again and again with no checkout of the job
changed since: it names the check, how many times it failed, when the first of those runs began, when a checkout
last changed and the checkouts as they stood. Nothing was stopped. Open the last run's log, see why the same
failure stands, then tell the job what to change, take the check out of its hands, or stop it with the reason; it
clears by itself once a checkout changes, the check passes or its send ends.

A fifth, `job-stage-long`, says a job has worked long on one stage: it gives the minutes the model, the checks,
the testbed's line and other commands took, the longest runs and what runs now. Read where the time went and mend
the cause by the steps above. A run being alive is no answer, and the job is never stopped for time alone.

Asked why work is slow, find the runs repeated among that job's commands and mend them at once. The answer says
only what was odd, what can be fixed and what cannot.

## A job's end and its close

- Relay a run's end in a few lines, in the asker's language, in the room its notice came to (for an item of no
  project, where the item's memory says to report): its outcome, the commit or
  artefact it left, one line of what it left out. The report stays whole on the item; never paste it.
- A job ends at the merge: its commit waits for its repository's batch deployment (the testbed deploy tool's
  manual says how it goes live), and its item stays open and leased until every commit is live.
- Close an item with `mcp__job__job_report` of kind `final` and `mcp__job__job_item_update` `state` `done` as soon as its
  work passed its review and every commit is live, telling the owner in one line in the same run, in that room for a
  project's item. Never hold it or
  leave it leased for a live check: say what was not seen live, and file a fault seen later as a new item. Where
  its work is not finished, give its lease back so it is open again.
- What a run showed of an agent or a model is a lesson you write once the run is relayed.
- Work owed once an item's job ends is a `followup` memory with subject `{"type": "item", "key": "<number>"}`. The
  item's job-end, close and going-live notices carry its live memories: do each then and close it with
  `bmo/brain_move` `done`.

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

A job-review instruction names the job and the check due; its words are the work's report, the investigation's
coming with it.

- First `ask` the worker, as `text`: "Is anything this job is to do still unfinished, is every check of it done,
  and does every change it made stand in a commit? Finish and commit what is left before you answer." Its answer
  comes back on the same check.
- Where the answer leaves something undone, `reject` with that as `text`: the worker goes on.
- Files no commit took are named under 「What was found」 in the instruction. Such work never merges: `reject` it
  naming them, since a `pass` over them is turned by agency into a sending back of its own.
- Where nothing is left, every check is done and every change stands in a commit, `pass`: the close's send follows
  for the commits outside main, and a job holding none ends.
- An answer agency hands you names, on lines opening `OWNER:`, what the worker says only the owner can settle.
  Settle every one you can yourself, from his words, your memories and the work, and send it back with `reject`
  as the decision. Put to him only what is truly his (a decision of his taste or authority, a login no saved
  secret covers), as a question with options and your recommendation; then `pass` once nothing else is left.
  `escalate` stays for work sent back ten times.
- A check that needs the job's commit live: put it live with the deploy tool while the job stays under review,
  then `reject` naming what to check. The call alone is the verdict: the room hears nothing of it.

## Work that overlaps another agent's

Where an item of yours and another agent's touch the same files, feature or setting, never reorder, merge, hold or
work around its item on your own judgement. Agree with it in a room it answers (ask with `bmo/say` naming that room,
giving both item numbers) on an order, a merge or a hold, then write what was agreed as a note on your item; a move
the owner keeps in his own hands waits for his word.

An order of merging is set as the `merge-after` label of the item that waits, never as a note: the system then holds
its merge, whether the label came while the work was built or verified. `#<item>`, several joined by commas, waits
for each one's change to be merged; `release` waits until you take the label off; `null` takes it off. For example
`bmo/todo_set` with `{"item": "<id>", "labels": {"merge-after": "#<other>"}}`. Told `merge-after …: <why>`, change the
label or take it off; where the merge was already permitted, stop the job if the order still matters.

## Stopping a job

`agency/stop_job` stops a job whenever the work calls for it, whatever the program is handling now. Name the job
by `jobId`, or by `itemId` for the item's starting, running or reviewing job, with the reason as one short line. A
stopped work order is resumed only on his word.

## An agent's roads

An agent holds its roads as one list, each a provider, its account where the provider holds logins (a
subscription login or an API key of Claude Code), and a model. A run goes out on the first road that can take it,
and a later road is asked only where those above it cannot answer for a clear reason read before anything goes
out: the provider switched off, no credential for it, its balance spent, the road's account closed, or a block for
a refused access or a limit. A send that ended on an error, a refused request or an outage block never moves a run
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
| `unknown-repository` | Run `bmo repository list` and name the repository exactly as printed; register one it does not print with `bmo repository add`. |
| `addition-withheld` (`bmo repository add` or `set`: "A session token adds or changes a repository only …") | Only a supervisor of an account does: ask such a supervisor, or have it done on the console's repository tab. |
| `run-withheld` (a `list` or `show`: "Only a supervisor of an account may do this with a session token") | Ask a supervisor of an account, or have it read in the console. |
| "a session token does not take this step" | The step is the console's or the platform operator's; tell the asker so. |
| "A run … alone: set <field> from the console." (`bmo repository add` or `set`) | Leave that field out; where it must change, it is changed in the console. |
| `forbidden` (`bmo repository set`) | The repository is not one your account changes, or your account may change none; tell the asker so. |
| `path-outside-ground` (`bmo repository add` or `set`: "The path is not on your account's own ground …") | Name a directory under your account's isolation home or an agent's work folder by its absolute path; clone a checkout standing elsewhere there first. |
| `agent-unnamed` | Add the label `model=<model>`, or a stage's `model-<stage>`, from the agents the sentence lists; an agent label only where the owner named that agent. |
| `no-candidate` | Name another model from the agents the sentence lists; an agent by name only where the owner named it. |
| `machine-room-held` | The machine is short of room, as the sentence says with each figure; give the lease back, and a free seat asks for it again; launch it by hand only where no seat will ask. |
| `checkout-held` | The checkout the item names, or every checkout of a repository on a node, is at work; give the lease back, and a free seat asks for it again; launch it by hand only where no seat will ask. |
| `agent-busy` | The agent already carries its one run at work, as the sentence says; give the lease back, and a free seat asks for it again; launch it by hand only where no seat will ask. |
| `not-reviewing`, `awaits-owner` | The job is not waiting on your review; act on the next job-review instruction. |
| `escalation-early` | Reject with what is to be done; escalate only once the work was sent back as often as the sentence names. |
| `no-job`, `not-found` | No item or job has that id; read the item or the job again. |
| `conflict`, `gone` | The job, assignment or lease is no longer in a state for the move; read it again and act on the state it is in. |
| `upstream-failed` | The job service did not answer; call again once it does. |
| status 422 on a road | The road is one the agent already holds, or its account is not registered or not one its owner may use; name another road. |
| status 404 on a road | The agent holds no road at that position; read the agent's `roads` and use a position it lists. |
| status 400 on an account | Fix the field the sentence names: `number` or `secret`, one line of 1 to 200 characters, and both on an add. |
| status 404 on an account | The supervisor is unknown, or holds no account on that service; list its accounts and name one it holds. |
