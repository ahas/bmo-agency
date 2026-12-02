# agency/file_item, agency/stop_job, agency/review_job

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
- `steps`: the stages the job runs in, in order, each one self-contained English question its agent is asked.
- `stepsCheck`: leave it out on the first filing. The refusal `steps-unchecked` names the agent's skills and tools
  and a mark; check the steps against them, then file again with `stepsCheck` set to that mark.
- `priority`, `assigneeName` (the worker, the repository's name where `repository` names one), `requesterName`.

```
bmo use agency/file_item --json '{"queueName": "<queue>", "title": "<title>", "brief": "<brief>", "repository": "<repository>", "labels": {"role": "coder", "model": "<model>"}, "steps": ["<question one>", "<question two>"]}'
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

- `jobId` (required): the job under review.
- `action` (required): `ask`, `correct`, `reject`, `pass` or `escalate`.
  - `ask`: `text` is your question; it goes to the worker in the job's own session, and its answer comes back to
    you on the same check.
  - `correct`: `text` is the exact sentences of the product you would have put right, each with the file and key it
    stands in or the sentence it replaces. The job puts them in word for word, mends what quotes them and commits.
    It is a correction, not a sending back: the count of times the work was sent back does not move.
  - `reject`: `text` is why and what is to be done. `stage`, counted from one, sends the work back to an earlier
    stage it has reached; default: the stage under way. That stage's step is handed over again and the stages after
    it follow again.
  - `pass`: `text` (optional) is what the check found. `report` (optional) is the worker's report written again in
    the language the brief names, where its wording needed mending: it stands beside the worker's own words, which
    are never overwritten, and is what a person is shown.
  - `escalate`: `text` is what the owner is asked and why, written for someone who knows nothing of the work.
- `text`: required for every action but `pass`.
- `report`: for `pass` only.
- `stage`: for `reject` only.

```
bmo use agency/review_job --json '{"jobId": <id>, "action": "reject", "text": "<why, and what is to be done>", "stage": <stage>}'
```

Answer: `{"id", "itemId", "state", "review": {"stage", "stages", "round", "check", "rejections", "question"}}`.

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
| `plan-open` | The plan is not finished with and the stage that passed holds its last step: save the plan again with its next steps, or end it, then pass the stage again. |
