# agency/file_item, agency/stop_job, agency/review_job, agency/plan_steps

Each call acts for the supervisor this session is held by; no argument names another agent. The turn you call in
decides the room an item is filed from and whether the owner asked for it.

## agency/file_item

Files an item in the job service. An item the owner asked for himself opens at once; any other is a draft until an
approver approves it.

- `title` (required): the item's name in the queue, a short line in the asker's language.
- `brief` (required): the run's whole instruction, in English. The run never sees this conversation.
- `queueName` (required): the queue it is filed in.
- `repository`: the repository the work is in, exactly as `bmo repository list` names it, so only that
  repository's worker takes it. Leave it out for host work. One change that reaches two or more repositories is
  one item: `repository` the one it runs in (the umbrella repository where it has no home of its own), and the
  label `repositories` naming every repository it reaches, comma-separated.
- `labels`: strings. Name who does the work with `agent=<name>`, or `model=<model>` beside `role=<role>` for the
  first free agent of that role on that model.
- `steps`: the stages the job runs in, in order, each one a self-contained English question its agent is asked: its
  words alone, or an object of `title`, the one `repository` its work changes (`null` where it changes none) and
  whether its work is `examined` as the step ends, true where left out. The plan is cut to the work and to no shape:
  no number of stages is expected, and none is given as an example. Each step is one change of one repository,
  written, tested and committed in one sitting, and the repository other steps rest on is changed first. A plan
  whose last step is not examined is refused.
- `open`: `true` where steps are still to be written behind the plan's last one, which is how you file the goal with
  its investigation alone. The job then stays under review when it passes that step, and you write the rest with a
  `pass` or with `agency/plan_steps`. Left out, the plan holds all of its steps.
- `stepsCheck`: leave it out on the first filing. The refusal `steps-unchecked` names the agent's skills and tools
  and a mark; check the steps against them, then file again with `stepsCheck` set to that mark.
- `priority`, `assigneeName` (the worker, the repository's name where `repository` names one), `requesterName`.

```
bmo use agency/file_item --json '{"queueName": "<queue>", "title": "<title>", "brief": "<brief>", "repository": "<repository>", "labels": {"role": "coder", "model": "<model>"}, "steps": [{"title": "<the first question the worker is asked>", "repository": "<repository>", "examined": true}, {"title": "<the question after it>", "repository": "<another repository>"}], "open": true}'
```

Answer: `{"id", "state" ("open" or "draft"), "scope", "labels", "workOrderRefused"}`. `workOrderRefused` is null,
or the job service's sentence where the steps were not saved as the item's work order: file the steps again as a
work order of the item.

## agency/stop_job

Stops a starting, running or reviewing job. The job's turn is asked to end first; the call answers once it has.

- `reason` (required): one short line, which becomes the job's report.
- `jobId` or `itemId`: exactly one. `itemId` stops that item's newest starting, running or reviewing job.

```
bmo use agency/stop_job --json '{"jobId": <id>, "reason": "<why, one line>"}'
```

Answer: the job, with its `id`, `itemId`, `state`, `outcome`, `report` and the rest of its record.

## agency/review_job

Answers the check due on a job's report under review, the job a job-review instruction names. A report is
examined by one check, `promises`, which requires both that everything the work committed to was carried out and
that every matter the report leaves to the owner is truly the owner's to decide; one verdict settles the report.
The instruction carries the report's **bundle**: every step of the item's plan since the last one examined, each by
its number with the report that step ended on and the commits standing in the repository it changes. A step left
unexamined ran on to the next of itself, so its report comes here with the examined one's rather than owing an
examination of its own, and the one verdict lets the whole bundle go or sends back the steps it names.

- `jobId` (required): the job under review.
- `action` (required): `ask`, `correct`, `reject`, `pass` or `escalate`.
  - `ask`: `text` is your question; it goes to the worker in the job's own session, and its answer comes back to
    you on the same check.
  - `correct`: `text` is the exact sentences of the product you would have put right, each with the file and key it
    stands in or the sentence it replaces. The job puts them in word for word, mends what quotes them and commits.
    It is a correction, not a sending back: the count of times the work was sent back does not move.
  - `reject`: `text` is why the bundle fell short. `mends` names the steps that are wrong, each
    `{"stage": <counted from one>, "words": <what is to be mended there>}`, each one a step the job has reached and
    no step twice; default: the step under way. One turn works those steps alone: the steps it does not name stand
    done, no later step is begun again, and the job stays at the stage it had reached. Each step named carries one
    sending back of its own.
  - `pass`: `text` (optional) is what the check found. `report` (optional) is the worker's report written again in
    the language the brief names, where its wording needed mending: it stands beside the worker's own words, which
    are never overwritten, and is what a person is shown. `pass` alone may also name `steps`, `open` and
    `liveStage`, the plan behind the stage it passes (see `agency/plan_steps`): the steps are saved first, and the
    stage handed over in this same call is the first of them. Where the plan cannot be saved the pass changes
    nothing of the review, and the same pass is made again after the plan is mended.
  - `escalate`: `text` is what the owner is asked and why, written for someone who knows nothing of the work.
- `text`: required for every action but `pass`.
- `report`, `steps`, `open`, `liveStage`: for `pass` only.
- `mends`: for `reject` only.

```
bmo use agency/review_job --json '{"jobId": <id>, "action": "reject", "text": "<why the bundle fell short>", "mends": [{"stage": <step>, "words": "<what is to be mended there>"}]}'
```

Answer: `{"id", "itemId", "state", "review": {"stage", "stages", "round", "check", "rejections", "question"}}`.

## agency/plan_steps

Writes the steps of an item that its work has not begun, at a time that is no verdict: after an investigation
reports what it found, when a plan must be shortened, or when the plan's live mark is settled. What the work has
reached is out of every such write's reach: those steps stand where they stand, with their words, their repository
and their examination, and this names only what follows them.

- `itemId` (required): the item whose plan is written.
- `steps`: the steps that **follow the work**, in order, each as a filing gives them. Left out, the steps stand; an
  empty list takes every step behind the work out, which ends the plan at the step the work stands on. A step whose
  words repeat another step's is refused, since a step's title names its task.
- `open`: whether steps are still to be written behind the plan's last one; left out, it stands as it stands.
- `liveStage`: the number, over the whole plan, of the first step that can only be worked once the item's own change
  stands deployed, or `null` to clear the mark; left out, it stands.

```
bmo use agency/plan_steps --json '{"itemId": <id>, "steps": [{"title": "<the second step>", "repository": "<repository>", "examined": true}, {"title": "<the third step>", "repository": "<other repository>"}], "open": false}'
```

Answer: `{"item", "steps", "open", "liveStage"}`, the plan as the save left it. Where the item holds no work order,
the steps you name are its whole plan, under the item's own title and brief.

## Refusals

An answer with `isError: true` is a refusal. Its text is `{"status", "code", "error"}`; the `error` sentence says
why.

| Refusal | What to do |
|---|---|
| `this session is held by no supervisor` | Call from a supervisor's session; nothing was filed, stopped or reviewed. |
| `bad-request` | Fix the argument the sentence names and call again. |
| `no-turn` | Call from within a turn you are carrying. |
| `unknown-repository` | Run `bmo repository list` and name the repository exactly as listed. |
| `foreign-repository` | The repository belongs to another account or unit, and your work may not run in it; tell the asker so. |
| `too-many-checkouts` | Name fewer repositories in `repositories`, or split the work into items tied by a `series=<name>` label. |
| `agent-unnamed` | Add `agent=<name>`, or `model=<model>` with `role=<role>`, from the agents the sentence lists. |
| `unknown-agent` | Name an agent the sentence or `agent-unnamed` lists. |
| `no-candidate` | Name another model, or an agent by name, from the agents the sentence lists. |
| `steps-unchecked` | Check the steps against the skills and tools it names, then file again with `stepsCheck` set to its mark. |
| `the job service refused the item: ...` | Change the item as the sentence says (a label it does not hold, a queue it does not know) and file again. |
| `upstream-failed` | The job service did not answer; call again once it does, or tell the owner. |
| `not-owner` | Only a turn whose every message is the owner's stops a job; tell the asker so. |
| `no-job` | No such job, or no starting or running job of that item; read the item or the job again. |
| status 409, `job <id> is <state>` | The job already ended or stopped; nothing to stop. |
| `not-reviewing` | The job is not under review, or a turn the review asked for is still out; wait for the next job-review instruction. |
| `awaits-owner` | The work waits on the owner's question; wait for his answer. |
| `escalation-early` | Reject with what is to be done instead; escalate only once the work was sent back as often as the sentence names. |
| `plan-open` | Steps are still to be written behind the plan's last one and the stage that passed holds it: pass it again naming its next steps in the same call, or write them with `agency/plan_steps`, or end the plan. |
| `conflict`, naming a step | That step's work has begun, so it stands where it is: change only the steps behind it, or send the stage back for a rework of that one. |
| `steps-supervisor` | The plan of a leased item moves only from a caller the job service's settings mark as supervising; the deployment's `BMO_JOB_CHAT_TOKEN` is that caller. Tell whoever runs the machine; nothing was saved. |
| `no-item` | No such item is filed; read the queue and name the item again. |
