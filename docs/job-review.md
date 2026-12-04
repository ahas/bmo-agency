# A job's review

A job does not end on its worker's word. Every turn of a job that answers is a report, and where its stage is
examined the report is examined by the supervisor that ordered the work before the job goes on or ends: the
supervisor questions the worker, sends the work back, or passes it, one report at a time, as often as it takes.
A job whose item's work order holds steps runs them one stage at a time: a stage whose step is examined is
examined before the next is handed over, and a stage whose step is not examined runs on of itself, its work
carried to the next stage by a mark of its own («A stage that is not examined runs on»). The work whole is
examined once more at the end. Every move of the examination, and every report that ran on, is written onto the
item's review in the job service, in order.

This document states how a job goes through its review: its stages, the checks, what the supervisor may do at
each, the ceiling past which the work may be put to the owner, the owner's word, and the record. How a job is
launched and how its end is told stand in `docs/api.md`, 「assignments and jobs」.

## The words

- **The orderer** is the supervisor of the room the item's work was asked in, found as every queue notice finds
  it (`docs/agent-control.md`, 「An item's change is told to its orderer」). It examines the job's work.
- **A stage** is one step of the item's work order, in the order the steps stand. An item whose work order holds
  no step, or that has none, is one stage: its goal whole.
- **A report** is the words a work turn of the job ended on: what the worker says it did. A turn that ends while
  background work the job left running still goes ends no work turn: the round waits for that work's notice and
  the turn it wakes, and the report is the words the last of its turns ended on (`docs/agent-control.md`, 「What
  a round owes, read off the record」).
- **A round** is one report and the examination of it. The first report of a stage opens its first round, and
  each rework the supervisor sends back opens the next.

## The states of a job under review

- **`reviewing`** stands between `running` and the job's end: a turn of the job ended answered, its report is
  written onto the item's review, and the job waits on its orderer's move. No turn runs, and the job keeps its
  agent's seat: the agent answers for the job until it ends, so no other job is let in on it meanwhile, however
  long that job has waited for the agent (`docs/role-agents.md`, 「Which agent a run takes」). A job under review
  runs no turn, yet holds its agent until it ends, unless its review is parked or its commit merged
  (`docs/role-agents.md`, 「When an agent is busy」). The seat is the
  job's slot lease, bound to none of its turns, so the end of the turn that reported does not give it back,
  and neither does a restart of agency while the job stands under review (`docs/role-slots.md`, 「The line」).
  The job's assignment keeps its checkout, every checkout lent to it stays lent (`docs/worker-slots.md`,
  「Loans across a job's review」), and its item's lease is renewed on the same clock as a running job's
  (`docs/api.md`, 「assignments and jobs」).
- **A turn the review asks for runs the job again:** the job is `running` while it goes and `reviewing` once it
  has answered, as many times as the review asks. A turn that ends in anything but an answer — failed, blocked,
  stopped, cut — ends the job as any job's turn ends it, its review left as it stood.
- **The job keeps where its review stands,** read on every read of the job (`docs/api.md`, 「assignments and
  jobs」): its stages, the stage under way and how many there are, the round, the check due now — kept while a
  question of it is out, and none while a work turn runs or its examination already passed —, how many times
  its work was sent back (`rejections`), the owner's question where the work was put to the owner, and whether
  its checkout was given up while that question waited (「The owner's word」 below).
- **A stop reaches a job under review as it reaches any job:** no turn carries it, so it is written stopped at
  once, its assignment released and its lease given back.

## The head every word opens with

- **One head, made in one place, opens every word agency hands out.** Each turn a worker is given opens with it: the
  step carried in the first prompt, the next step a pass hands over, the step a stage runs on to, a question, a
  correction, a rejection, the close's turn, the step that works on the live system and the final report; so does
  every note pushed into a job already working, and so do the orders and notices a supervisor is told. It holds two
  things and nothing else: the item's number and what its work is to reach, and where the work stands in the plan —
  the step's number of how many, with the step's own words. What the work is to reach is the item's goal, said on
  the head's one line as it stands; an item raised before a goal was one of its fields is said with the one text it
  was written with (bmo-job's `docs/api.md`, Items, 「Its three texts」). A job running no plan of steps is at its
  one stage, and a job whose stages are all behind it is at its final report; where the item's goal cannot be read
  the head names the number alone.
- **The head is not written again inside those texts.** A turn says to do *this* stage, never to do stage three of
  eleven, and an order names the round and the check without naming the item a second time: what the head above has
  said once, a text below could say differently. Every text of the review's policy is gone over by a test that holds
  to this, so a new text cannot repeat the head by accident. The words a refusal answers with are outside it: they
  stand alone, to a caller who asked about one item and was told nothing else.
- **The head is composed as the words go out,** from the same reading of the job's row its other words are composed
  from, and it stands in the words kept for a turn: a job launched again after a restart opens with the head of the
  stage it was carried on to, and a turn whose session could not be resumed carries the head with its own words
  above the record of the review so far.

## Stages

- **Every item agency files runs in the same two stages:** the investigation, not examined, which reports what
  the goal needs and where and runs on; then the work, examined. A filing's own steps are not read; the words of
  both stages stand in `policy/job-review.toml`.

- **The stages are the orderer's** (`docs/api.md`, 「assignments and jobs」), each the question the job's agent is
  asked at that stage; the job's worker changes none of them. A step says more than its words: it names the one
  repository its work changes, or none, and says whether its work is examined as it ends, and the plan says
  whether steps are still to be written behind its last one (`open`). The orderer writes the steps as the item is filed, again with the pass that
  passes a stage, and at any other time through `agency/plan_steps`. The item names the agent it runs on, or the
  model and the role whose free agent its launch takes, which the orderer chooses
  (`docs/repositories.md`, 「An agent an item names」); before it is filed its steps are checked against that
  agent, or the first of the role's agents on that model: the first filing is answered with that agent's skills
  and tools, so a step that needs one the agent does not hold is put on another agent or rewritten, and with the
  orderer's own lessons and what a step holds, its requirement alone; the item is filed by the filing that names
  the mark that answer gave.
- **The plan is cut to the work, and to no shape.** No number of stages stands written down anywhere, and no step
  is given as an example to copy. Where the grounds of the work are not yet known the item is filed with its
  investigation alone and its plan standing `open`, and the steps are written from what that investigation found,
  beside the pass that carries the investigation's report or at any other time through `agency/plan_steps`; where
  its findings are not simple the investigation ends with a document of them and its voice briefing for the owner,
  and the work goes on without waiting for him unless he asked to approve it. Where the grounds are known the item
  is filed with its steps.
- **A plan's steps are its requirements.** Behind the investigation, where there is one, the plan holds one step for
  each requirement its goal holds, an outcome a person would ask for on its own, never one requirement cut into
  stages of its own doing: no stage stands for a check, a sweep of a screen, the tests, the documents or a reading of
  the diff, and the conditions, guards and records of one behaviour are that behaviour's step. A step states its requirement
  clearly, as what must be true once it is done, with what is particular to that work, and says nothing of how:
  the way to it is the agent's judgement, which is what the investigation is for. **Each step is one requirement
  in one repository, done in one sitting**; a requirement that changes two takes a step in each, and the repository
  other steps rest on is changed first, so no step waits on work a later one was to do. No step repeats what every stage
  of the role does, the touched tests, the job's check, the commit, the close, reading the diff, the design sweep
  and the hand check of a changed screen and the report's shape among them: those stand in the role's own prompt
  and skills, where one change mends them for every step of every plan, and repeating them asks nothing the worker
  is not asked anyway. The language the report is written in is the goal's to name.
- **Where the work is examined is marked as the steps are written.** The investigation is examined, and so is the
  whole examination before the merge: the last step that changes a repository before the change is merged and
  examined, and any step whose work must be read before the next is handed over. A step left unexamined runs on to
  the next of itself once its turn ends with the mark and its work stands committed in the repository its step
  names (「A stage that is not examined runs on」). Where the examination finds a small wrong of words — a sentence
  of the product, a report's wording — the orderer mends it itself in the turn of its verdict, and only code and
  its tests go back to the job (「What the orderer may do」).
- **The steps behind the work are written while the work runs.** The orderer names the steps that follow the work,
  beside a `pass` that passes a stage or, at any other time, through `agency/plan_steps` (`docs/api.md`,
  「assignments and jobs」). Each road saves the plan the same way: every step the work has reached stands where it
  stands, with its words, its `repository` and its `examined`, and the steps the orderer names now stand behind
  them, with whether steps are still to be written behind the plan's last one (`open`) and its live mark
  (`liveStage`) in the same save. Where a
  pass carries steps, the stage it hands over is the first of them, said as this pass wrote it. A save that would
  give a step the work has reached another place or another field is refused by the job service naming that step,
  and a pass whose steps cannot be saved changes nothing of the review: no verdict is written, the stage stays
  under way and its report stays owed its examination. A pass writes over a plan the item already holds; an item
  holding no work order is given one by `agency/plan_steps` first.
- **An item filed with one step goes on into a plan.** A filing that names no step leaves the job one stage: its
  goal whole, examined once and ended. Where the plan stands `open` behind that one step, the orderer's first
  verdict is the pass that writes what follows it, and the stage handed over with it is the first of the steps then
  named; a job launched before any step was written is not held to the shape it launched with.
- **The plan is read from the job service as the job is launched, and again as each stage passes,** before the
  next one is handed over: the steps of the item's work order (`GET /items/{itemId}/work-order`), in order, with
  the marks the order carries — whether steps are still to be written behind the plan's last one (`open`) and the
  stage that first works on the
  live system (`liveStage`). What the job keeps is the plan as it last stood, and it is from there that a turn's
  words name the stage its turn works. So a step the orderer splits, adds or takes out ahead of the work reaches
  the job at the next pass. The work order's tasks are moved as the stages go: the stage under way is `current`, a
  stage its review passed is `done`.
- **A work order that cannot be read is asked again, never read as none.** An item the job service answers
  404 for holds no work order, and its job is one stage; any other failure — the job service not answering,
  or answering an error — is asked again after a pause that doubles from the policy's first to its longest
  (`policy/job-review.toml`), however long it takes. The job stays `starting` meanwhile, its `heldFor`
  naming the wait, told to its item's orderer once as the wait begins (`job-waiting`), and goes no further
  where it is stopped while it waits. A job launched again after agency's restart keeps the stages its review
  was opened with and writes no second `opened` entry (`docs/api.md`, 「assignments and jobs」). The same asking
  binds where a stage passes: there it is asked again up to the policy's number of asks for a pass
  (`work_order_pass_asks` in `policy/job-review.toml`), and where it still cannot be read the pass is answered
  502 `upstream-failed` with nothing of the review moved, so a pass is made again rather than a plan that cannot
  be read ending a job. Where the order is gone and the item answers 404 again, a job already running keeps the
  plan it stands on rather than being handed a plan of none. A job
  launched anew over the same item opens no stage afresh that already passed: of the plan's stages it
  opens the lowest one whose task is not `done` or `skipped`, read from the work order's tasks, and what
  passed stands passed. Where the tasks are all passed the last stage opens, and its pass ends the review
  as any last stage's does.
- **The first turn is handed the first stage alone.** Its prompt is the item's, as any job's: the goal and the step
  under way, under the head that names the stage's number of how many. No other stage is shown, and nothing the
  worker's own prompt already says of how a turn ends and is examined is said again: the words after the head say
  only that the turn works that stage alone.
- **A stage passed hands the next one over** as a turn in the same session: the head names the stage's number, how
  many there are and its step, and the words after it say only that the stage before passed. The stage that holds
  the last step is said to be the last. How many there are, and which step each is, come from the plan as this pass read it.
- **A plan still open hands nothing over.** Where the plan stands `open` and the stage that passes is its last,
  the pass is answered 409 `plan-open` with the sentence that its next steps are to be written or the plan ended:
  nothing of the review moves, so the job stays under review with its check due and its worker is given no turn.
  Nobody is told of an idle or a stalled worker, and no wait is written on the job: where an open plan ends is
  the orderer's to write, and it writes it by saving the plan. The plan judged is the plan as this pass leaves it,
  so the pass that names the steps behind this one goes on into them instead of being refused.
- **No stage merges, and the close is a turn of the review's own.** A stage of the plan works; it does not
  decide when the change reaches a main branch. The pass that finds every stage ahead of the merge behind it —
  the stage before the first that works on the live system, or the last stage of a plan with none, or the one
  stage of a job of one — looks at what the job's checkouts hold, and where one of them holds a commit its
  remote's main does not, the examination has reached the close (「The close's turn」). Nothing is handed to the
  next stage over a merge that has not been made and examined: a job of one stage closes before it ends, and a
  rejection that sends a committed step's work back brings the close turn round again over what the rework
  committed.
- **One thing stops the chain:** the work order itself finished. Where its standing state has
  reached `done` the plan holds no stage left to work, so the pass that finds it ends the review there —
  the item's review keeps the line, the stage is let go, the job ends told to its orderer — and no further
  stage turn, the final report among them, goes out after a finished plan. It is the state of the same reading
  that gave the pass its steps, so a plan is never both unread and finished: an unread plan stops the chain
  above, as a pass that cannot be made.
- **A rejection may send the work back to a step already reached.** An examination can find that an earlier
  step's work falls short — a check that shows the implementation wrong sends it back to the step that
  implemented it. The rejection names the steps that are wrong, each with what is to be mended, and one turn
  works those alone: the steps it does not name stand done, no later step is begun again and nothing waits afresh
  («A bundle and its one verdict»). The rework turn is handed each named step with the words given for it, and the
  job stays at the stage it had reached. A rejection naming no step sends back the step under way.
- **Each stage answers how many times its work was sent back:** the `rejection` entries of the item's review
  written under its number (「The record」), which the console shows on the stage's step.
- **Once the last stage has passed, a job of more than one stage is asked for its final report** in one more
  turn: the account of the work whole, every stage in it. That report is examined as a stage's is, under no stage
  of its own; passed, the job ends. A job of one stage ends once that stage passes: its report is the final one.

## A stage that is not examined runs on

- **The step says so, and its turn is asked for a mark.** A step whose task holds `examined` false is worked by
  one turn that is not examined as it ends (the job service's `docs/api.md`, 「Work orders and tasks」). The turn
  handed that stage is asked to end with `<<RUN ON>>` alone on its last line, and only there, where the step is
  done whole. A stage whose step is examined is asked for no mark, and a mark stands in no report that was asked
  for none: what a turn ended on is its report, mark included.
- **With the mark the stage runs on.** Where the turn ends with that line, every checkout the job holds is clean
  of uncommitted files, and every commit those checkouts hold stands in the repository the step names — or the
  step names none, and no commit stands outside the checkout the job was launched on — then the report is written
  onto the item's review as any report is, with no verdict beside it since none was given, the stage's task is
  `done`, and the next stage is handed over in the same session at once. No check comes due, no instruction goes to
  the orderer, and no wait is written: the job goes on running while nobody is told of it. A plan never ends on a
  step that is not examined, so a stage running on always has a stage behind it to hand over.
- **Where the work is not whole, the orderer is told at once.** Without the mark, where a checkout holds files no
  commit took, where a commit stands in a repository other than the step's own, where the stage's task cannot be
  read to say what it examines, or where the job's work order has finished, the report is examined as an examined
  stage's report is: the check comes due and its instruction goes to the orderer at once, carrying what was found
  with the report. The orderer's moves are the same as at any other report, and its pass hands the next stage over
  as it would have.
- **The judgement is made once, and what a restart leaves uncarried goes out again from what the row keeps.** It
  is made as the turn's end is heard, from the report's last line, the stage's task and the job's checkouts, and it
  is the same road whether the end came back in the running process or was read off the record. Where a restart
  falls between that judgement and the next stage's turn going out, the row stands at the next stage with its turn
  kept and its words, and the pass that launches again what a restart left uncarried carries it from those words
  (`docs/api.md`, 「assignments and jobs」) — no second report is heard and no orderer is told twice. Where agency
  hears a turn's end with no places of its own to carry the next stage's turn on, it tells the orderer at once,
  with that finding, rather than leaving a stage handed to nobody.
- **What ran on is still looked at, upstream.** Nothing a stage committed reaches a main branch but through the
  examination's permission, which no run-on gives: the close is reached only by a pass, and the stage before it is
  examined. A step that ran on is read by the examination of the bundle it ended in, and a rejection that names it
  sends its work back like any other step's.

## A bundle and its one verdict

- **An examined step brings its bundle.** The steps that ran on since the last examination were examined by
  nobody: their reports come to the orderer with the report of the examined step that ends the bundle. The
  instruction names every step of the bundle by its number, with the report that step ended on and the commits that
  step added in the repository its work changes, and **one verdict settles the bundle whole**: the orderer's `pass`
  lets all of them go and hands over the next stage as one move, and its `reject` sends back the steps it names.
  A plan that marks every step examined makes bundles of one, and the examination reads and answers exactly as it
  did before: the bundle is what unexamined steps leave behind, nothing a plan has to ask for. A job running no plan
  of steps is examined on one bundle of one, its report alone, and a lone report is told as it always was, with no
  bundle framed around it.
- **The bundle is read off the item's whole record, whichever run wrote it.** A job launched anew over an item
  whose first steps passed under an earlier one begins its bundle behind the pass that ended that one: the earlier
  steps are already settled and are not brought again, and a step that ran on unexamined under the earlier run is
  in the bundle now, with the report it ended on there. What ends a bundle is a `pass` and nothing else, and what
  belongs to one is every report written behind it.
- **A step is told with the commits its own work added.** Every report keeps the commit each checkout the job held
  stood at as it was written, and a step is named the commits between the report before it and its own — not the
  whole branch, and not another step's work. Where that earlier commit no longer stands in the branch, as after a
  rebase, everything outside the main branch is told instead and said to be so.
- **A rejection names the steps that are wrong, each with what is to be mended.** `reject` takes the steps it
  sends back, each with its number and the words of what is to be mended there, beside the `text` that says why the
  bundle fell short. **One turn works those steps alone**: the steps not named stand as their reports say, no later
  step is begun again, and nothing already passed waits afresh — what a rejection moves is the work of the steps it
  names, nothing else. Where it names no step, the step under way is the one sent back.
- **The next round shows the rework's report once, named as the report of the steps it worked.** The report the
  rework turn ends on is the bundle's again. One turn works the steps a rejection named, so its words stand once,
  named as the report of those steps; each step sent back is told without the words it was rejected for, and every
  step left alone keeps the report it had, the step under examination among them. Which steps were sent back is
  read from the rejections written **after** the last pass, of which the newest verdict's are the ones before the
  orderer now: a sending back settled by an earlier pass counts no longer, and a bundle nobody sent back is not
  told as though somebody had.
- **A step sent back from behind the bundle waits for the verdict that covers it.** A rejection may name a step an
  earlier pass settled, or any step while the job stands at its final report. Such a step is shown in the next
  round like the rest of the bundle, belongs to what the next verdict settles, and stands done again when that
  verdict lets the work go: no sent-back step is left standing at work on the item's order.
- **The count of sendings back stands on each step named.** A rejection writes one entry of the item's review
  under every step it names, holding the words it gave for that step, so each step shows how often its own work
  went back — including a step that ran on unexamined and was sent back only when its bundle came to be examined.
  The job's own count of sendings back, which is what the ceiling on putting work to the owner reads, rises once
  for one verdict, not once per step.
- **What one verdict settled is on the record.** The entry of a `pass` names the bundle it let go, so a later
  reading tells which steps one examination covered, and the steps that ran on under it are read as run-on rather
  than as examined.

## The close's turn

- **The close is the review's turn, not the worker's choice.** Once the examination reaches it, agency permits
  the commit the stage passed — one entry per repository the job holds a checkout of, each naming the commit its
  head stands at — and hands over a turn whose only work is the close. The permission is the job service's
  `open` phase of the item's record of closes, and only the caller the settings mark as supervising writes it:
  a job's own close merges nothing that no examination passed, whatever the job's own plan or its worker says
  (the job service's `docs/api.md`, 「Where its closes stand」).
- **The permission names what was examined,** and the close compares the checkout's head with it before it
  fetches, rebases, prepares or checks anything. A head holding other commits is refused naming both, and is new
  work: it goes back through the examination, and the close turn that follows permits the new commit. A clean
  rebase onto a main that moved on while the close waited changes nothing of this, and the record's entry moves
  to the commit that landed.
- **The close's report is examined like any other report and holds nothing back.** The merged commit waits for
  its deployment as soon as the record says `waiting-batch`; the deployment is never held for the reading of the
  close's own words. The review goes on from that report as it goes on from any other: to the stage the plan marks
  for the live system, which stands held there until the record is empty; to the final report; or to the end. What
  the round answered is read from what stands owed, not from a mark left on the turn: the examination looks at the
  job's checkouts and at the item's record, and those say on their own whether a close is owed, whether a
  deployment is, or whether nothing is.
- **A close that is asked for before its turn is refused** by the job service with the sentence naming what it
  waits for — the examination of the stages ahead of it — and the worker's turn reports that refusal rather than
  going around it. A job's shell is refused a push onto a repository's main for the same reason
  (`docs/live-claude-guard.md`).
- **A commit mended after the deployment goes the same road:** examined by the stage that mended it, permitted,
  closed in its own turn, then deployed. The review reaches the close again whenever a checkout of the job holds
  a commit its remote's main does not.

## A stage that works on the live system

- **The plan marks it,** as its work order's `liveStage`: the number of the first stage that can only be worked
  once the item's own change stands deployed, or none. The filing sets it with the steps, and a plan already
  saved takes or loses it afterward, a leased item's included. The orderer moves it with the steps that follow the
  work, beside a `pass` or through `agency/plan_steps`. A save that names neither mark leaves the one standing.
  Whoever runs the stages holds every stage from that mark back; agency reads the item's record of closes every
  few seconds and hands the marked stage over on its own when the record is empty, with the words that the item's
  commits are live (`docs/agent-control.md`,
  「The deploy queue is flushed」). A stage that reads the running system to investigate an answer is no such
  stage: the mark stands at the first stage that cannot be worked before the change is live.
- **The plan says its mark, and nothing reads its words.** A filing that names steps must say `liveStage`
  outright, a stage number or none, and is refused where the field is left out; a mark naming no step of the plan
  is refused (`docs/api.md`, 「Item filings」). Beyond that the service judges no plan: the words a step is written
  in are read by the model that files it and by the model that examines its report, and the order holds itself
  where a change could break it, because a close asked before the examination permitted its commit is refused (the
  job service's `docs/api.md`, 「Where its closes stand」). A step that tells the job to close therefore wastes a
  stage and merges nothing early, which is what the check of the steps is told to look for.
- **A change that must go live in several repositories in order keeps that order:** the item's record lists its
  repositories in the order the change goes live, and the deploy queue never offers a repository while an earlier
  one of the same item still waits; the pass that reads a deployment's end takes the live entry back and offers
  the next one at once, without waiting for the hourly flush.
- **A job whose stage waits is not held on its agent:** it stays under review with no turn going out, and its
  agent is free for other work until the stage is handed over (`docs/role-agents.md`, 「When an agent is busy」).
- **The marked stage is owed once the work stands behind it, and never again once the work is past it.** A stage
  written behind the mark that passes with nothing of the change waiting goes on to what follows it, and the marked
  stage the work already passed is not handed over again; one that passes while a commit of the change still waits
  to go live holds the marked stage for that commit as any wait does, and the work goes on from there once it is
  live.

## The checks

- **Who examines a report is a setting,** the settings row `orderer_examines` (`ordererExamines` on the settings
  route), the policy's default where none stands. Where the orderer examines nothing, agency examines the work
  itself: a report is answered with the policy's question to the worker, whether anything is left and every check
  done; an answer ending on the done mark passes the work, and an answer leaving work undone sends the worker on
  with a turn of its own, recorded as a `question` entry labelled `continues`, never a correction, its round moved
  on and no sending back counted. The orderer takes the answer instead, told why above it, where a line opens
  `OWNER:`, where a line opens `WAITS:` (what is left waits only on an event outside the worker's reach), or where
  the stage already took the turns of going on the policy allows (`self_go_on_limit`); it settles what it can and
  puts only the rest to the owner.

- **Every report of an examined stage is examined by one check,** `promises`, and costs its orderer one
  instruction and one verdict; a stage that is not examined runs on instead, its report written with no check owed
  («A stage that is not examined runs on»). The check requires both of these together:
  - every item the work committed to — the goal, the stage's step, a rework the review sent back, each thing the
    report itself says it would do — was carried out, and nothing of it was left for later;
  - every matter the report leaves to the owner, or calls the owner's to decide, stands on a ground that makes it
    the owner's: a decision only the owner can give. A matter the worker could settle from the work, the rules and
    the documents is not the owner's.
- **What the orderer can do itself is never sent back.** Where the work is whole and only these are missing, the
  check is passed and the orderer does them, in the same turn where it can, and writes what it did with the pass:
  the wording of anything the work wrote for a person, in whatever language that is; a sentence of the product a
  repository holds; a document of the archive to be brought to what was decided; a check on the live system its own
  tools reach; and a list whose decisions are the orderer's own, sorted. What a report found beside the work is
  filed as no item: what blocks the item's goal is written as a step of its plan, and the rest stands in the report
  for the owner, whose word alone makes it work of its own. A report
  whose words are mixed, thin or badly written is written again by the orderer on the pass: `pass` takes a `report`,
  the same report in the language the goal names, kept in the item's review as a `correction` entry beside the
  worker's own words, which are never overwritten, and carried onto the job's own line, which is what a screen and
  a room are told. The correction changes wording alone: numbers, commits, paths, results and what is said as not
  done stand as the worker wrote them. Sentences of the product go to the job by `correct`, which hands the exact
  words with the file and key each stands in or the sentence it replaces; the job puts them in word for word, mends
  what quotes them, commits, and answers with the commit. A `correction` entry is never a sending back and counts in
  none of the times the work was sent back. What stays the work's own: code and its tests, however small the change,
  for the orderer writes no patch — and a sentence that is wrong because the behaviour behind it is wrong, which is
  the work and not its wording. Where a passage is so garbled that what was done cannot be told, the orderer asks
  the worker that one fact and still writes the report itself.
- **The orderer is told one check at a time:** an instruction naming the job, the item, the stage and its step,
  the round, the rejections so far, the check due now and what it requires, the language the run writes its
  results for a person in, and the words to examine — the bundle of reports, each step by its number with its
  report and its commits, the answer to its last question, or the owner's word. Where the stage was one that was to run on and did not, the words carry what was found with the
  report: the mark its turn was asked for and did not end on, the files no commit took, the commit standing in a
  repository the step does not name, or the reading that could not be made. It says that steps a pass writes
  behind the work follow the plan's rule («A plan's steps are its requirements»), none that changes a repository
  standing behind the stage marked for the live system, whose mark moves behind it instead. It closes by naming the
  actions open on the check and saying that the verdict is the `review_job` call alone, so nothing is written in the
  room's reply for it (「What the orderer may do」). The supervisor writes its own questions from what it read;
  nothing composes them for it.
- **A report's words are told with the check that comes due,** once a round. An answer to a question and the
  owner's word are told whole with the check they come to, since nothing told them before.
- **The result language is the run's road's:** read off the road the job's last turn answered on. A run on a
  registration that names the languages it writes (`docs/own-llm.md`, 「What a registration holds」) writes its
  results in the goal's language where that is one of them and in English otherwise, and the instruction says
  so, naming the registration and its languages, and that an English report from it is no reason to send the
  work back (`docs/worker-language.md`, 「A model that writes only some languages」). Every other run writes them
  in the language its goal names, and the instruction says that. The words are the policy's
  (`policy/job-review.toml`).
- **The check due stays owed until the orderer moves.** Its instruction is a standing notice
  (`docs/agent-control.md`, 「An item's change is told to its orderer」): told again at every start of agency
  and every `noticeRetellSeconds` after it was last told (agency's setting, `docs/api.md`, 「settings」), under the same kind, so the
  receiver replaces the copy still pending, for as long as the job stands under review with that check due,
  no turn going out and no owner's question out. A move of the orderer's lets it go once the move is made,
  and agency's sender, before each of its passes, lets go of one whose job no longer stands so, however that
  came. The words a check is told with are written on the job as it comes due, so a check whose row a restart of
  agency cut off before it was written is owed by the sender
  once `noticeOweGraceSeconds` have passed since it came due (`docs/agent-control.md`, 「An item's change is told to
  its orderer」).
- **The check passed passes the stage,** and nothing of the report is owed from then on: the writing that carries
  the job on — the turn going out, the wait standing, the end — lets go of the check with it, and `check` stands
  none until the next report comes. What follows is the next stage, the close the examination reached, the stage
  that works on the live system, the final report or the job's end. Where that writing cannot be made, the check
  stays due and is told again, so no job stands under review with nothing owed on it. The writings that carry a
  job forward from one report to its next turn are each one writing: the stage handed over with the plan the job
  runs on, its round begun again, its wait and its check let go and its turn going out; the final report's turn
  with the stage let go; the live stage with the wait that holds it; the stage taken up once the item went live;
  the close's turn with the wait it lets go; and the round a question, a correction or a sending back moves on,
  with the stage it stands at and the count of times the work went back. A question's turn is the one that leaves
  the check due standing, since the same report is examined again once its answer comes back; every other verdict
  lets go of it, and the report the turn brings comes with a check of its own. Where one of them cannot be written,
  the job stands where it did with its report still owed its verdict, never at a stage nobody is examining, at a
  round its turn already left behind, or with a sending back counted and no rework going out.
- **A record may stand at a check the policy holds not:** a job under review outlives the policy its check was
  read from. Agency reads its reviewing jobs at the pace it reads the reviews that wait, and one standing
  `reviewing` with a check the policy holds not, no turn going out and no owner's question out, is passed as it
  stands by agency itself, written onto the item's review under agency's own name, and the review goes on from
  there. No orderer is told of a check that does not stand.

## What the orderer may do

The orderer gives its verdict on each instruction by calling `review_job` (`POST /job-reviews`, `docs/api.md`,
「assignments and jobs」), naming the job, one action and its words, and by nothing else.

| Action | Words | What follows |
|---|---|---|
| `ask` | A question for the worker on the check due | The question goes into the job's session as a turn; the worker's answer is written as the round's answer, and the orderer is told the same check again with the answer |
| `reject` | Why the work goes back, and the `steps` that are wrong, each with what is to be mended there | The rejection is counted once and an entry is written under each step named; the words go into the job's session as one work turn that works those steps alone, the rest of the bundle standing as it is; its report opens the next round |
| `pass` | Optional: what the check found, the `steps` that follow this stage, `open` and `liveStage` | Where steps are named the plan is saved with them first, and the stage handed over is the first of them; the check passes and the stage with it: the next stage, the close the examination reached, the final report or the job's end follows |
| `escalate` | What the owner is asked, and why | The work is put to the owner (「The owner's word」 below) |

- **The call is the verdict, and the room's reply carries nothing for it:** no action's name and no account of
  the verdict. The instruction may come into a round that is already writing a reply to the room, as words
  pushed into a working turn (`docs/agent-control.md`, 「Words that arrive while a turn is working」), and the
  receiver keeps the reply that round stands on where the answer after the push is its keep mark,
  `<<KEEP>>`. So the instruction tells the supervisor to answer `<<KEEP>>` where it has nothing to add, never an
  empty answer, which a turn's door reads as a turn that wrote no answer, and never a mark that sends
  nothing, which would drop that reply; and, where the instruction came in a round of its own with nothing for
  the room, a skip naming why.
- **The call answers the move it made, and nothing of its report:** the job's id, its item, the state the move
  left it in and the review's position as that one writing put it — the stage, how many stages there are, the
  round, the check due, the rejections and the owner's question — so the verdict's answer never carries the words
  the instruction already told. The turn a verdict asks for goes out apart from the answer, as a launch does: what
  it brings back, and any end it came to, are told by the next instruction or by the job's own end and change
  nothing of the answer already given.
- **Any reason to send the work back sends it back.** While the job's work has been sent back fewer times than
  the review policy's ceiling, ten (`policy/job-review.toml`, `escalate_after`), `escalate` is refused 409
  `escalation-early`: the supervisor's only moves are to ask, to send it back or to pass it, and the manual
  holds it to send back whatever falls short.
- **A stage that needs the job's own commit live is the plan's own mark, and the review hands it over.** The
  orderer marks the first stage that can only be worked on the live system when it sets the steps, as the work
  order's `liveStage`; the review holds every stage from that mark back until the item's record of closes is
  empty — every commit it merged stands deployed — and hands the marked stage over by itself, saying that the
  commits are live. Nothing is reported as not confirmed for want of a deployment, and the orderer sends nothing
  back by hand for one. Where a plan holds no such mark and a check still needs the live system, a job never
  deploys and moves no state of its item, so the check is reported as not confirmed naming the commit, and the
  orderer puts the commit live and sends the stage back with the words that it is live. The job is never held to
  wait on its own deployment.
- **A `pass` may write the plan behind the stage it passes** (「Stages」): its `steps` are the steps that follow
  this stage, and `open` and `liveStage` are said with them in the same save. The plan is saved before anything of
  the verdict is written, so a save the job service refuses is the answer and nothing of the review moved: 409
  `conflict` naming a step the work has reached, 403 `steps-supervisor` where the caller the deployment names does
  not supervise the work, which is what `BMO_JOB_CHAT_TOKEN` names, 400 `bad-request` where the mark names no step
  of the plan as it will stand or the plan would end on a step that is not examined, and 502 `upstream-failed`
  where the job service could not be asked at all.
- **Past the ceiling the choice is the supervisor's own:** send it back again, or put it to the owner.
- **An action that does not fit the job is refused:** a job not under review is 409 `not-reviewing`, an action
  outside the five 400 `bad-request`, any action but `pass` without words 400 `bad-request`, a `report`, `steps`,
  `open` or `liveStage` carried by any action but `pass` 400 `bad-request`, `mends` carried by any action but
  `reject` 400 `bad-request`, a `reject` naming a step the job has not reached or no step of its plan,
  400 `bad-request`, a job
  whose work waits on the owner's question 409 `awaits-owner` for every action but `reject` and `pass` once the
  owner has answered.
- **Who may act:** the supervisor whose harness plugin calls, carrying a turn now (409 `no-turn` otherwise), as
  `POST /item-filings` reads it; the job need not be in the room of that turn, since a review instruction is
  taken in whatever room the orderer reads it.

## The owner's word

- **`escalate` asks the owner through the job service:** a question on the item (`POST /questions`), asked by
  agency, its text the supervisor's words with the job, the stage and the rejections named and what each answer
  leads to, written for an owner who knows nothing of the work, its choices to send the work back or to take it as
  it stands, each saying what follows, and its due time the policy's `owner_wait_seconds`, sixty seconds, the job
  service's question wait, which holds any longer wait to it. It is put to a person, the owner, since the supervisor
  itself escalates it: agency asks it with the supervisors' own token (`BMO_JOB_CHAT_TOKEN`, or the file
  `BMO_JOB_CHAT_TOKEN_FILE` names), the one the job service lets ask a person, and names the person as its
  addressee; the question is told to the orderer as every question asked of the owner is
  (`question-awaits-answer`), and the orderer puts it to him. The deployment's shared token is never put in that
  caller's place, since asked with it the service would open the escalation for the supervisor, which answers
  nobody: where no supervisors' token is named the escalation is refused `upstream-failed`, saying what to set.
- **The owner is asked once for one question.** Before asking, the review reads the item's questions, and one
  still waiting (`open` or `paused`) with the same asker, words and choices is the job's question: an
  escalation made again after its question landed but its answer did not is written onto that one, so no second
  row is opened and nothing is told twice. Where the item's questions cannot be read, the escalation is refused
  `upstream-failed` rather than risk a second row.
- **Agency moves no question's state.** A question leaves `open` only by what the job service does with it: a
  settling reply answers it, and its asker withdraws it or closes it unsent. Its instruction is withdrawn only
  once a settling reply comes; a word that settles nothing withdraws nothing.
- **A review never ends a job's wait on its own question.** A job's `bmo job ask` withdraws its question only
  when its run is stopped. A review comes between the job's turns, so it never reaches a call still waiting,
  and while the item's question waits the call clock neither asks about that call nor stops it for its stall.
  Only a real stop of the job ends that wait (`docs/agent-control.md`, 「A run's tool calls are held to a
  clock」).
- **While it waits the job stays under review** and every action of the orderer's is refused `awaits-owner`.
- **Past its due time with no answer, the job gives its loans and its agent's seat up:** its assignment is
  released, while its own checkout stays the job's, since every launch has a checkout of its own anyway
  (`docs/worker-slots.md`, 「A checkout for every launch」); every checkout lent to it is parked onto its
  branch and given back (`docs/worker-slots.md`, 「Loans across a job's review」), its agent is free for other work, and the
  orderer is told `job-review-parked`, to launch the work that can go now; this is the one pause in which an
  agent leaves a job before its end. The item stays leased, so no launch takes it as new work, and the job keeps its session.
- **The owner's settling answer is written as the round's ruling** and told to the orderer as the check due, with
  the owner's words; the orderer then sends the work back, folding the owner's word into the rework, or passes
  it.
- **A job that gave its seat up takes its checkout again before its next turn:** the same checkout, held for
  the job as a launch holds one, since the job's session and its commits stand there; then a checkout of every repository it held a loan of, chosen and waited for as its
  launch took them, the turn's words opening with where each now stands (`docs/worker-slots.md`, 「Loans across
  a job's review」); and its agent's seat, asked in the line for that agent and waited for however long that
  takes, since the review's move asked for that turn. A job stopped while it waits for any of them goes no
  further.

## The turns the review asks for

- **Each goes on in the job's own session:** the harness session the job's last turn answered on, named by the
  job, resumed whatever the role's own setting for keeping sessions and however long the review took, since
  the conversation is the job's work. Where it cannot be resumed — the road moved to another provider, model
  or effort, the prefix it was opened on moved, or, on a program whose session record agency reads, that
  record is gone — the session is asked for its handoff first and noted on the item (`docs/sessions.md`, 「The
  handoff a job's session leaves」), a new session opens, and the turn's prompt opens with the item's prompt, the
  handoff and the job's review so far, read from the job service, before the turn's own words.
- **Each goes out on the seat the job holds,** asking for no slot of its own, so the job's next stage, question
  or rework runs on its agent before any other job waiting for that agent starts; it goes out on the job's road
  as `docs/cache-fallback.md` resolves it. Only a job its review paused, its seat given back
  (「The owner's word」 above), asks for a slot of its role again, as its first turn asked it.
- **What each turn is told is the policy's** (`policy/job-review.toml`): the words the review hands over, said
  to be the review's, and what the turn ends with — the answer to the question, or the report of the rework or
  of the stage.
- **Each carries the job's words that waited for it:** words said to the job and notes added to its item while
  it stood under review, or while its last turn could not take them, follow the turn's own words behind one
  paragraph (`docs/agent-control.md`, 「Words for a running job」), so what the owner or the orderer added
  between stages reaches the next stage without a new job.

## The record

- **Every move is an entry of the item's review in the job service** (the job service's `docs/api.md`,
  「Reviews」), written by agency once the writing that carries the move out has moved the job's row — a verdict
  the store refused leaves no entry and no task move behind, and the same verdict made again counts once —, its
  `ref` `job:<jobId>`, its stage the stage's number or none for the final report, and its round:
  - `opened` as the job is launched, naming the stages;
  - `report` for each report, the worker's words whole; where a stage ran on to the next unexamined its label
    `ran_on` says so, and where the job held checkouts the commit each one stood at as the report was written
    stands under `head.<repository>`, one label per repository;
  - `question` and `answer` for each question and its answer;
  - `rejection` once under each step a verdict sends back, holding the words given for that step, so a step's own
    sendings back are read off the record;
  - `pass` for each check passed, its label `check` naming it and its label `bundle` the stages one verdict let
    go, in the plan's order and divided by commas;
  - `escalation` and `ruling` for the work put to the owner and the owner's word;
  - `accepted` as the job's work is taken whole, before the job ends.
- **A label's value is one string, and what the review holds per repository or per step is written under a key of
  its own.** The job service keeps an entry's labels as the caller's metadata of strings (its `docs/api.md`,
  「Reviews」) and refuses an entry whose label value is anything else, so a record entry carrying a structure
  would leave the move it records with no entry at all.
- **An entry that could not be written is said in the job's log** and stops nothing.
- **The rejections are counted twice:** the job keeps its own, which the ceiling reads and one verdict raises
  once however many steps it names, and the item answers every rejection of its review, which the console shows as a
  badge on the item's row.

## The job's end

- **Once the last report passes, the job ends `ended`** with that report as its report, and its end is told to
  the orderer as `job-ended` (`docs/api.md`, 「assignments and jobs」): its assignment released, its slot given
  back, its lease kept for the item's close. The notice names that report as the one the review passed and the
  item it stands on, and carries none of its words, which the review's checks already told; `job_reviews` or
  the item reads it again. The supervisor closes the item as the notice's next step says.
- **A job that ends any other way** — stopped, failed, blocked — ends with its review left as it stood on the
  item, and its notice carries its report whole, since no check examined it.
