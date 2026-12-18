# What a change does to running work

Every change to a setting or a state agency acts on meets the work already running under it: a job's send on a
worker agent, a supervisor's send, a session. Each kind of change takes exactly one of three branches, written
here, and the verb's answer and the notice the change raises say which branch it took.

- **Run to the end.** What runs finishes as it started, and the change holds from the next run. The default.
- **Graceful resume.** Only where the running work cannot go on — the node under it died, its session is
  replaced, agency restarts for a deployment — and then by a checkpoint or a handover the next run takes up.
- **Stop.** Only where somebody said in so many words to stop it, or where going on is unsafe.

A change never ends running work as a side effect: work past a lowered limit waits in the queue rather than
failing on its next request.

## How a verb and a notice say it

- **A change verb's answer names the branch in `runningWork`:** `run-to-end`, `graceful-resume` or `stop`. A
  service that can tell whether work runs under the change names it where some does and leaves it out where none
  does; a service that cannot tell names it on every answer of the change, as the branch any work running under
  it takes. The same field and words stand in every service's change answers: agency's, the job service's, the
  node service's and the receiver's.
- **A notice of a change that meets running work says the branch in its words:** an item moved under its job, a
  registration's state moved and a node's link moved each say what the work running on it does
  (`policy/job-notices.toml`).

## The kinds of change

| Change | Branch | What holds |
|---|---|---|
| An agent's provider, model, effort or advisor changed (`PATCH /role-agents/{name}`) | Run to the end | The run goes on as it was admitted; the change holds from the next admission, and the answer says so with `runningWork` `run-to-end` (`docs/api.md`, 「role-agents」). |
| An agent's or a supervisor's roads added, changed, removed or moved (`/role-agents/{name}/roads`, `/supervisors/{name}/roads`) | Run to the end | A run already let in keeps the road it went out on; the list holds from the next run, and the answer says so with `runningWork` `run-to-end` (`docs/role-agents.md`, 「An agent's roads」). |
| The road a job went out on stops answering for a clear reason under it | Graceful resume | The job moves to the next road of the agent's list that answers, on the same seat and checkout, its new session opening on the handoff of the one it left, and stays there to its end (`docs/role-agents.md`, 「An agent's roads」). |
| A registration's most runs lowered (`PATCH /models/{modelKey}`, `mostRuns`) | Run to the end | A run at work on it goes on: the gateway holds each request past the most in the registration's own line until one in hand ends, so none is refused for the limit; a job not yet let in on it waits in the queue, its slot request held with the most as its reason, until a run on it ends. The answer says so with `runningWork` `run-to-end` where a run goes on it (`docs/own-llm.md`, 「What a registration holds」). |
| An agent switched off | Run to the end | Its run goes on; nothing new is admitted on it. |
| An agent removed | Run to the end | The removal is refused `409` while the agent carries a run, saying so. Its copies in projects go with it: at once where they rest, once their work ends where they carry a run, kept off meanwhile. |
| A supervisor's road changed (`PATCH /supervisors/{name}`) | Run to the end, then graceful resume | The send running finishes on the road it went out on; its end hands the session over to one on the new road (`docs/supervisors.md`, 「Where a supervisor's send runs」). |
| A supervisor removed (`DELETE /supervisors/{name}`) | Stop | The owner's removal is an order to stop: its program ends with its sessions (`docs/supervisors.md`, 「Adding and removing a supervisor」). |
| A role changed | Run to the end | Its runs go on; the change holds from the next admission, and the answer says so with `runningWork` `run-to-end` where a run of it goes. |
| A role removed | Run to the end | The removal is refused `409` while a run of it goes or waits. |
| A provider switched off (`PATCH /providers/{name}`) | Run to the end | Only the switch is written; a run going out on it goes on, and no new run goes out on it; the answer says so with `runningWork` `run-to-end` where a run goes out on it. |
| A person's node renamed or re-placed | Run to the end | A waiting send is placed by the record standing now (`docs/person-nodes.md`); the node service's `PATCH /nodes/{nodeName}` answers `runningWork` `run-to-end`, a run already on the node finishing on the login it went out on. |
| A node's link gone silent under a running job | Graceful resume | The job is taken up again in its checkout once its road answers (`docs/worker-slots.md`); the owner's `node-link` notice says so. |
| An account's window full | Run to the end | The run is never cut; the login takes no new run (`docs/usage-windows.md`). |
| A source refused under a run (`429`, `401`, `402`) | Graceful resume | The same run goes out on the next source in a new session that continues its checkout (`docs/supply.md`). |
| No source left under a run | Graceful resume | The run goes on one reservation more, then its send is interrupted and the job waits for supply holding no slot, going out again once a source takes it (`docs/supply.md`, 「Running out mid-send」). |
| Agency restarted for a deployment | Graceful resume | A running job survives and its lease is taken again; a supervisor's send is kept in flight and re-attached (`docs/sessions.md`). |
| A queue paused or held in the job service | Run to the end | Running items keep their leases; only the next lease is held, and the job service's answer says so with `runningWork` `run-to-end` where an item of the queue is leased. |
| An item's frozen labels changed while leased | Run to the end | The job service refuses the change `409` `item-frozen`; a label a lease does not freeze changes and the job goes on as launched, the answer naming `runningWork` `run-to-end`. |
| A running job's stage moved to another seat (`POST /job-moves`) | Graceful resume | The seat the job's record keeps for that stage and the item's labels naming it change; where the stage is under way, its send at work is cut at once and what it wrote dropped, and the same stage goes on at the new seat, a new session opening on the words the send went out with (the handoff last saved among them), in the same checkout and on the same branch, the old seat given back; a stage not yet under way is asked on the new seat when it comes (`docs/job-review.md`, 「A stage moved to another seat」). |
| An item moved, dropped or merged under its job | Run to the end | The job goes on; the job service's answer names `runningWork` `run-to-end`, and its orderer is told `item-moved-under-job`, which says the job runs to its end (「An item's change is told to its orderer」 in `docs/agent-control.md`). |
| A room's supervisors changed while a send runs | Run to the end | The send finishes; the list holds from the room's next send, and the receiver's answer names `runningWork` `run-to-end` where a round of the room is running. |
