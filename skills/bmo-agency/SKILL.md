---
name: bmo-agency
description: How a supervisor files, approves, launches, reviews, stops and closes queue work with the bmo-agency tools: the arguments each takes, the judgement each step asks, and what each refusal means.
---

# bmo-agency

The agency supplies, delivers and controls agents. Its MCP server lists nine tools, each one call of the
agency's API. Call each through the tool, never through the agency's routes by hand.

## The tools

| Tool | What it does | Arguments (required in bold) |
|---|---|---|
| `file_item` | Files an item in the job service. An item the owner asked for himself opens at once; any other waits as a draft for his approval. | **`title`** (a short line in the asker's language), **`brief`** (the whole instruction, in English), **`queueName`**, `repository`, `priority`, `assigneeName`, `requesterName`, `labels`, `steps`, `stepsCheck` |
| `assign_worker` | Picks a worker for an item you hold and keeps it for you. | **`itemId`**, **`holderName`**, **`item`** (`title`, `brief`, `workOrder`, `notes`, `labels` as you read them), `assigneeName` |
| `release_worker` | Frees a worker you will not run. | **`assignmentId`** |
| `run_job` | Runs the item on its assigned worker with the lease you hold. | **`assignmentId`**, **`itemId`**, **`leaseId`**, **`holderName`**, **`item`** |
| `review_job` | Answers the check due on a job's report under review. | **`jobId`**, **`action`** (`ask`, `reject`, `pass` or `escalate`), `text`, `stage` (for `reject`) |
| `stop_job` | Stops a starting or running job on the owner's word. | **`reason`** (a short line, which becomes the job's report), and one of `jobId` or `itemId` |

`bmo use agency/<tool> --describe` prints any of them in full where the tool is reached through the tool host.

## Filing an item

1. Work a repository owns (its code, or the infrastructure its own service stands on) is filed as an item and
   done by a worker, in the run the instruction arrives in. Host work no repository's service owns is yours to do
   with your own hands, never filed. Work that needs both is split.
2. Call `file_item` with `queueName`, `title` and `brief`. Name `repository` exactly as `GET /repositories` lists
   it (`bmo-arbiter`, never `arbiter`), so only its worker takes it; a name agency does not hold is refused
   `unknown-repository` with the names to choose from. Host work names none. One change across two or more
   repositories is one item: its repository the one it runs in (the umbrella repository where it has no home of
   its own), its label `repositories` naming every one, comma-separated. Work that is not one change stays one
   item per repository, tied by a `series=<name>` label.
3. The brief is the run's whole instruction: the run never sees this conversation. Write it in English,
   self-contained, identifiers and paths as written, with a line `Results in: <language>` naming the language of
   the person who asked. Quote the owner only where his wording is itself the requirement, in a fenced block,
   followed by its English. The title is a short line in the console's language.
4. Name who does it: `agent=<name>` for one agent, or `model=<model>` beside `role=<role>` for any agent of that
   role on that model, which takes the first one free. The owner's word on agent, model or role is the label;
   otherwise choose from what your memories say of which agents and models do such work well, naming a model
   where any agent on it will do. Code work in a repository runs as `coder`. A filing that names neither is
   answered `agent-unnamed` with the role's agents; a model no agent runs, `no-candidate`.
5. Give `steps`, one self-contained English question per stage: investigate, implement, verify unless the work
   calls for another shape; implementation is always one step. The first filing is refused `steps-unchecked`
   with the agent's skills and tools and a mark: check the steps against them and your lessons, then file again
   with `stepsCheck` set to that mark.
6. A problem you cannot settle in your turn (a design question, a stubborn bug, an analysis) is filed the same
   way with its whole context in the brief, naming a stronger model where it needs one. One more condition on
   work that already stands goes onto that item as a note, never a second item.

## Approving a draft

- What the owner asks for himself opens at once. Anything else is a draft that waits for an approval: his on the
  console, or yours, `job_item_update` with an `approval`.
- Approve a draft yourself once you have read it whole and found it sound: a worker's follow-up, an item you
  raised, a feature the work needs, a dependency fix the tests cover, a repair, housekeeping a repository's own
  document prescribes. Give it the right repository first where it names none or the wrong one. Say so in the
  item's room with its number and why, and launch it as its worker frees.
- Leave to the owner only work that needs his own authority: a credential or login no saved secret covers,
  money, his own files, people's data, his taste, or a member's ask. Say in one line which and that it waits for
  his approval on the console. A draft that would go against his stated word waits too, naming that word. A
  draft he asked to stay a draft is filed, not approved.
- Urgency never launches anything where it was said: it raises the item's `priority`, and you say it goes first.

## Running an item you hold

1. Choose what a free worker runs: the first item of the queue unless the state says otherwise. An item others
   wait on goes first; an item whose failure is being repaired waits behind the repair; an item set aside or a
   stopped work order is not taken up on your own initiative. An item you approved yourself is yours to launch.
2. Take the item's lease in the job service first (`job_lease_next` with its `itemId`, `holderName` `harness`).
   Read the item, its work order, its current task and its notes.
3. `assign_worker` with `itemId`, `holderName` `harness`, `assigneeName` the item's repository (the built-in
   `worker` where it names none), `roleName` the role you judged, and `item` as you read it, `scope` the room it
   was filed from. The answer's `workerName` and `assignmentId` are the hold, which nothing lets go by itself:
   release it with `release_worker` if you will not run it, and give the lease back. Asking again for the same
   item and holder answers the standing hold.
4. `run_job` once with `assignmentId`, `itemId`, `leaseId`, `holderName` and the same `item`. Never twice for one
   assignment or lease; a rerun after a failure is a new launch made only after the cause is repaired. Say the
   launch in one short line.
5. The job's `state` moves `starting` → `running` → `reviewing` (where its stages are examined) → `ended`, or
   `stopped`. A note added to the item while the job runs reaches its turn by itself.
6. A run that ended in an error is analysed and its cause repaired before anything else moves on: a cause
   outside the item's work is a repair item of its own, put first; a cause you cannot name goes to the owner.

## A job's end and its close

- Relay a run's end in a few lines in the item's room, in the asker's language: its outcome, the commit or
  artefact it left, one line of what it left out. The report stays whole on the item; never paste it.
- A job ends at the merge: its commit waits for its repository's batch deployment (the testbed deploy tool's
  manual says how it goes live), and its item stays open and leased until every commit is live.
- Close an item with `job_report` of kind `final` and `job_item_update` `state` `done` only once its work is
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

The guide, `docs/authoring.md`, covers where a tool stands, its manifest field by field, its schemas, the namespace,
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
results are written in, and the check due. Examine the words against the check and call `review_job` once:

- `ask` with your own question as `text` where the words leave the check open: it goes to the worker, and its
  answer comes back on the same check.
- `reject` with why and what is to be done as `text`, where anything falls short; `stage` names an earlier stage
  the shortfall is in, counted from one.
- `pass` with what the check found.
- `escalate` with what the owner is asked and why, written as if he knows nothing of the work: refused until the
  work was sent back ten times.

The checks: `promises`, every thing the brief, the step, each rework and the report committed to is carried out
(anything left for later or a check not run sends it back); `decisions`, a matter left to the owner that the
worker could settle from the work is sent back. Work a person will use passes only once checked through its real
path. A verify stage leaves nothing unconfirmed. A check that needs the job's commit live: put it live with the
deploy tool while the job stays under review, then `reject` naming the stage that holds the check. An investigate
stage's archive document goes to the owner as you pass it. The call alone is the verdict: the room hears nothing
of it.

## Work that overlaps another agent's

Where an item of yours and another agent's touch the same files, feature or setting, never reorder, merge, hold or
work around its item on your own judgement. Agree with it in a room it answers (ask with `say` naming that room,
giving both item numbers) on an order, a merge or a hold, then write what was agreed as a note on your item; a move
the absolute rules keep for the owner waits for his word.

## Stopping a job

`stop_job` only on the owner's word: only a turn whose every message is the owner's stops one; anyone else is refused `not-owner`, and you say so. A stopped work order is resumed only on his word. Name the job by
`jobId`, or by `itemId` for the item's starting or running job, with the reason as one short line.

## An agent's fallback roads

An agent's own road is its primary. Its fallback roads, in order, are asked only where the road before them
cannot answer for a clear reason read before anything goes out: the provider switched off, no credential for it,
its balance spent, no login open, or a block for a refused access or a limit. A turn that ended on an error, a
refused request or an outage block never moves a run onto a fallback. A job that moves onto one goes on there to
its end, its new session opening on the handoff of the one it left.

| Tool | Arguments | Does |
|---|---|---|
| `agent_fallback_add` | `agent`, `provider`, `model`; `effort`, `thinking`, `answerTokens`, `advisor`, `position` (from 0; last where left out) | adds one fallback road |
| `agent_fallback_remove` | `agent`, `position` | removes the fallback at that position |
| `agent_fallback_move` | `agent`, `position`, `to` | moves the fallback to `to` |

Each answers the agent with its `fallbacks` in order, and `runningWork` `run-to-end` where it carries a run: that run
keeps the road it went out on. A road the agent already holds, its own road again, and an agent that names no road of
its own are refused 422; a position it holds no fallback at is 404. Never write `fallbacks` with a change of the agent:
that is refused, since the list changes one road at a time.

## When a tool refuses

A refusal is a tool error whose text is the agency's `status`, `code` and `error` sentence; an answer marked
`isError` is never a success. Read the sentence: it says what to do next. The usual ones:

- `no-worker-free`: no worker is free now; ask again later or name another assignee.
- `steps-unchecked`: check the steps against the skills and tools it names, then file again with `stepsCheck`.
- `not-found`: nothing stands under that id; read the item or the job again.
- `conflict`: the job's state does not allow the move; read the job and act on the state it is in.
