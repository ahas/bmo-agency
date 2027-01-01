# A job's review

A job does not end on its worker's word. Every send of a job that answers is a report, and where its stage is
examined the report is examined by the supervisor that ordered the work before the job goes on or ends: the
supervisor questions the worker, sends the work back, or passes it, one report at a time, as often as it takes.
A job runs its stages one at a time: a stage whose work is examined is examined before the next is handed over,
the investigation and the implementation, which are not examined, run on of themselves on their send's word that
the step is done («A stage that is not examined runs on»), and the verifier alone rules on the change the
implementation left («Stages»). The stages are the nodes of the default pipeline, `AHAS Dev`. Where the
investigation divides the work into parts, an implementation runs for each part and the verification rules once on
the whole («Parts»). Every move of the
examination, and every report that ran on, is written onto the item's review in the job service, in order.

This document states how a job goes through its review: its stages, the checks, what the supervisor may do at
each, the ceiling past which the work may be put to the owner, the owner's word, and the record. How a job is
launched and how its end is told stand in `docs/api.md`, 「assignments and jobs」.

## The words

- **The orderer** is the supervisor of the room the item is told in, found as every queue notice finds
  it (`docs/agent-control.md`, 「An item's change is told to its orderer」). It examines the job's work, unless the
  setting `orderer_examines` hands that to agency itself (「The checks」).
- **A stage** is one step of the item's work order, in the order the steps stand. An item whose work order holds
  no step, or that has none, is one stage: its goal whole.
- **A report** is the words a work send of the job ended on: what the worker says it did. A send that ends while
  background work the job left running still goes ends no work send: the round waits for that work's notice and
  the send it wakes (`docs/agent-control.md`, 「What a round owes, read off the record」). The report is the
  answers from the first that ended once `bmo job done` was said, joined, or else the last alone; where that
  answer is to words handed in, the answers before it are joined to it, so an answer after the report never
  pushes it out.
- **A stage hands on one account of its reports,** and wherever this document says a later step is given a
  stage's report, it is given that account; the investigation's is its plan (「Parts」). The review's record keeps
  every report and answer as written, while the words under review and the job's report hold the account. An
  answer to a question, and a later report of a work stage, are merged into what stands:
  - the later body alone stands where it is at least the policy's `plan_whole_share` of the earlier one's length,
    else the earlier body stands with the later one under a heading saying that the later holds where they differ;
  - an answer to a question about a report said to be done stands beside that report whatever their lengths, its
    record entry labelled `beside`;
  - the words said into either send are all kept, what was found beside the work is the later words' own, and the
    checks owed once the change is live are the latest that named any.

  The reports of the close and of a job with no stage number are not merged, only the answers to them. A
  verification that fails ends the implementation's account, so the rework's report starts a new one.
- **A round** is one report and the examination of it. The first report of a stage opens its first round, and
  each rework the supervisor sends back opens the next.

## The states of a job under review

- **`reviewing`** stands between `running` and the job's end: a send of the job ended answered, its report is
  written onto the item's review, and the job waits on its orderer's move. No send runs, and the job keeps its
  agent's seat: the agent answers for the job until it ends, so no other job is let in on it meanwhile, however
  long that job has waited for the agent (`docs/role-agents.md`, 「Which agent a run takes」). A job under review
  runs no send, yet holds its agent until it ends, unless its review is parked — while the owner's question waits
  past its due time (「The owner's word」), with no send running past the review's park span (「The checks」), or
  while a merge wait holds its close (「The close's send」) —
  or its commit merged (`docs/role-agents.md`, 「When an agent is busy」). A job the examination reaches the close
  with nothing left to merge does not stand here: it ends at once and gives the seat back with its end
  (「The close's send」). The
  seat is the
  job's slot lease, bound to none of its sends, so the end of the send that reported does not give it back,
  and neither does a restart of agency while the job stands under review (`docs/role-slots.md`, 「The line」).
  The job's assignment keeps its checkout, every checkout lent to it stays lent (`docs/worker-slots.md`,
  「Loans across a job's review」), and its item's lease is renewed on the same clock as a running job's
  (`docs/api.md`, 「assignments and jobs」).
- **A send the review asks for runs the job again:** the job is `running` while it goes and `reviewing` once it
  has answered, as many times as the review asks. A failed verification writes the job `running` as the
  orderer's rejection does, so a job that waits for a seat or a checkout for the work it was sent back reads as
  that wait and never as a review; and a parked review that waits to go on stands under a `seat` hold while no
  agent is free for it, or a `checkout` hold naming the repository while its checkout is taken. A send that ends
  in anything but an answer — failed, blocked, stopped, cut — ends the job as any job's send ends it, its review left as it stood.
- **The job keeps where its review stands,** read on every read of the job (`docs/api.md`, 「assignments and
  jobs」): its stages, the stage under way and how many there are, the round, the check due now — kept while a
  question of it is out, and none while a work send runs or its examination already passed —, how many times
  its work was sent back (`rejections`), the owner's question where the work was put to the owner, and whether
  its checkout was given up while that question waited (「The owner's word」 below).
- **A stop reaches a job under review as it reaches any job:** no send carries it, so it is written stopped at
  once, its assignment released, the permission it holds taken back and its lease given back (「The job's
  end」).

## The head every word opens with

- **One head, made in one place, opens every word agency hands out.** Each send a worker is given opens with it: the
  step carried in the first prompt, the next step a pass hands over, the step a stage runs on to, a question, a
  correction, a rejection, the close's send, the step that works on the live system and the final report; so does
  every note pushed into a job already working, and so do the orders and notices a supervisor is told. It holds two
  things and nothing else: the item's number and what its work is to reach, and where the work stands in the plan —
  the step's number of how many, with the step's own words. What the work is to reach is the item's goal, said on
  the head's one line as it stands; an item raised before a goal was one of its fields is said with the one text it
  was written with (bmo-job's `docs/api.md`, Items, 「Its three texts」). A job running no plan of steps is at its
  one stage, and a job whose stages are all behind it is at its final report; where the item's goal cannot be read
  the head names the number alone.
- **The head is not written again inside those texts.** A send says to do *this* stage, never to do stage three of
  eleven, and an order names the round and the check without naming the item a second time: what the head above has
  said once, a text below could say differently. Every text of the review's policy is gone over by a test that holds
  to this, so a new text cannot repeat the head by accident. The words a refusal answers with are outside it: they
  stand alone, to a caller who asked about one item and was told nothing else.
- **The head is composed as the words go out,** from the same reading of the job's row its other words are composed
  from, and it stands in the words kept for a send: a job launched again after a restart opens with the head of the
  stage it was carried on to, and a send whose session could not be resumed carries the head with its own words
  above the stage's own record, never the record of the stages before it; an implementation's also lists every commit
  the job's checkouts hold outside their mains.

## Stages

- **Every job runs a pipeline,** a graph of nodes and the edges that say which follows which. The item's label
  `pipeline=<name>` names it, and an item with none runs the default pipeline, `AHAS Dev` unless the setting
  `job-pipeline-default` names another; a name no pipeline stands under refuses the launch 409 `no-pipeline`. The
  pipelines and every version written of them are kept in the store (`pipelines`, `pipeline_versions`) and edited
  through the job pipeline's own routes (bmo-pipeline's `docs/api.md`, 「Pipelines」). A job keeps the name and
  version it began on in `review_nodes`, so editing a pipeline moves no job under way.
- **`AHAS Dev` is the policy's pipeline,** in `policy/job-review.toml`, installed into the store where nobody has
  written one under its name. Its three working nodes are the job's stages, with their words and roles: the
  investigation, run by the scout, which settles briefly what the goal needs done, where and how; the
  implementation, run by the coder, which does the work; and the verification, run by the verifier, which checks
  the work against the goal and rules on it. An investigation whose report divides the work into parts runs an
  implementation for each part, in order, and one verification of the whole (「Parts」 below). A `review` node
  that stands aside (`aside = true`) follows each of them: the job runs on past it while the work before it
  passes cleanly, and it holds no stage, so the stages and their numbers are the three nodes'. The report that
  falls short is put to the orderer as that review, whose `fail` edge's `max` is how many times the work is sent
  back before the question goes to the owner; a node with no review behind it takes `escalate_after`. No item
  carries steps of its own, and nothing of a work order is read or written. The item's `agent-<stage>` and
  `model-<stage>` labels name that stage's seat, and its own `agent` and `model` name the first stage's alone
  (`docs/repositories.md`, 「An agent an item names」). A stage that names neither names no agent on the job: it
  does not ask the line for a seat by its role or model alone, and its send never goes out until the supervisor
  gives it a seat. The stage gives the seat of the stage before back, keeps a `StageWait` settings row under
  `stage_seat_wait:<job>:<key>`, and is held at its seat while the queue's take asks a free seat that may take it
  about the stage (`docs/agent-control.md`, 「A free seat asks for the top item of its place」). The supervisor
  answers `start`, giving the stage the asking seat's agent through the same move a supervisor's `POST /job-moves`
  makes, or `wait` with the reason on the first line and what it waits for on the second, leaving it waiting until
  every condition has come, and asked about again at once where one can never come; a move of the stage on its judgement names
  the agent as well. Once an agent stands on the stage's seat the wait is forgotten, the stage's send asks the line
  for that agent by name, and the seat it is let in on is written on the job, kept to that stage's pass
  (`docs/role-agents.md`, 「Which agent a run takes」). The wait is read from the store, so it stands across a
  restart of agency. A branch of a fork that names no agent waits the same way, under its own node key. A stage that
  names an agent another job holds moves to a free one by itself, and where it cannot it is asked about too, once it
  has waited long enough (「A stage moved to another seat」).
- **The job's row keeps where each node stands** in `review_nodes`: waiting, running, done or failed, which run of
  a node repeated by parts, and, on a check node, how many times its `fail` edge was taken. `review_stage` is the
  running node's place in the plan, and a row that keeps a stage number and no nodes is read as the nodes at that
  stage.
- **Edges that lead on together fork the job.** Where several edges that are not `fail` leave one node, the nodes
  they lead to run at once, each a branch, and the branches meet at a `join` node. The join waits for every branch
  and hands the node after it each branch's report under that branch's node name. While branches run, the job
  stands at the join's stage.
- **Each branch takes a seat of its own.** One job holds at most the policy's `branch_seats_most` of them at once,
  and a branch past them waits for one to end. A job whose checkout stands on a linked machine does not fork,
  and says why.
- **A branch that fails ends the wait.** A branch fails where its check fails, or where a work node's send ends
  without the word that its step is done. The other running branches are stopped and the job goes along the failed
  node's `fail` edge; where that edge is spent, or the node has none, the job puts a question to the supervisor.
  It then stands at the failed node, the other running branches waiting: a send the review asks for works that
  node, and once it ends the branches that were stopped go out again, or the job passes the join where every
  branch is done. A stop of the job cancels every branch's run.
- **A node names the agent its run takes in one of two ways,** or neither, so that its `agent` role alone
  stands. `seat` is an agent of the deployment by its key or label, as an item's `agent=` label names one
  (`docs/role-agents.md`, 「Which agent a run takes」). `declare` is an agent the node holds in itself: its
  `prompt`, `provider`, `model` and, where it needs one, `effort`; the pipeline registers it with the agency as a
  declaration of its own and takes it a seat. A node never names both, and a `join` names neither.
- **Only nodes that commit nothing run in parallel,** since branches share the job's checkout. A node whose
  `commits` is set runs beside no other, and a graph that would run it so is refused with that reason, both as it
  is saved and as it runs. A graph is refused as well where a node that two or more such edges lead into is not a
  `join`, or a `join` has fewer than two; where branches meet anywhere but at their join; where a node with
  `repeat` runs beside another; and where a `fail` edge of a node inside a branch leads anywhere but to the node
  that forked it or one before. A branch is one line of nodes from its fork to its join, so a graph is refused too
  where a branch is empty, forks again or ends before the join, and where any `fail` edge leads into a branch or a
  join.
- **Each stage keeps the seat its own send ran on:** the agent, the role it ran as and the road its sends went
  out on, written on the job under the stage's number as that stage settles its seat — the launch settles the
  first stage's, and the send going out settles every one after it. A read of the job answers the plan's stages
  in their own order, each with its own seat and whether its send has settled one yet, so two parts'
  implementations are told apart by the agents each took rather than by the one the job last took
  (`docs/api.md`, 「assignments and jobs」).
- **Each stage is given only what it needs of the work before it:** the investigation its item's goal, background
  and conversation; the implementation its goal and the investigation's report, or its own part of it; the
  verification its goal, the implementation's report and the diff of the job's branch against its main, whole or
  as files (「The sends the review asks for」). The
  item's conversation is given to the investigation alone, and no stage's session is carried into the next but a
  part's into the part directly after it (「Parts」, 「The sends the review asks for」 below). Work sent back goes on in
  the session of the stage it is sent back to.
- **The investigation and the implementation are not examined:** each send saying with `bmo job done` that its step
  is done whole hands the next stage over — the investigation the implementation, or the first part's
  implementation where its report divided the work, and the implementation the verification, carrying its own
  report and the diff of the change, carried as files where it is large. Neither report is read by the orderer where it ran on: the verifier is the
  one that judges what the coder did («The sends the review asks for»). Where a step cannot run on, what was found
  is told with its report all the same («A stage that is not examined runs on»).
- **A verification of work sent back checks only what the last verdict left and what changed after it.** The first
  verification of a stage reads the whole. Where the record holds an earlier verdict of the same stage, pass or fail,
  the latest of them is the last verdict, and the verification is given that verdict, the commit each repository was
  judged at, and the change since (「The sends the review asks for」), not the whole diff in its instruction. The
  verifier rules on every step of the plan, `holds`, `does not hold` or `could not be checked`, so the last verdict
  alone is enough to verify the next time. What it did not record as holding, what the change since touches and what
  the supervisor said after it are checked again; the rest is carried over from the verdict. What the change since
  broke fails, whatever the verdict said.
- **The verification is ruled on by the verifier itself.** Its send saying with `bmo job done` that the result
  passes passes the stage, and its report leaving the word unsaid fails it. A failed verification hands the
  last part's implementation the work again, in that implementation's own session, with the verifier's grounds,
  counted as a sending back; the implementation's next run-on hands the verification the change again. A `fail` edge
  loops so up to its `max`; the next failed verdict puts a question to the supervisor, as `escalate` does (「The
  owner's word」). A check's pass follows its `pass` edge where one leads on, and waits for the close where none
  does: the default pipeline's verification has none, so its passing hands the close over, and the job ends once the
  close's report passed. Where no commit stands outside its main, no close send can bring a report, so the
  verifier's own report is the final one: it is examined as the close's report is, with the checks the work and the
  verifier's word named owed once the change is live, and the job ends once that passed.
- **Work blocked on the supervisor is asked of them at once.** A send at any stage that leaves work which only the
  supervisor can unblock, or which this worker cannot or will not do and another has to take, says so with `bmo job done --blocked '<what blocks it and the answer needed>'`; a
  verification says it where no change to the code makes the work pass, such as a live environment that lacks
  something, a decision only a person makes or another item that has to go live first. The stage is not passed, not
  run on and not sent back: the job puts a question to the supervisor with the words of the block and the send's
  report, whether or not the orderer examines, and waits («The owner's word»). The word alone is read, never the
  report: a report that leaves it unsaid is examined as any other.
- **The verifier commits nothing and mends nothing.** It checks the change as it stands; the coder mends it when
  the verifier fails it. A report whose send said the result passes but a checkout holds files no commit took is
  a fail, so no work reaches the close outside a commit.
- **A node is one of six kinds.** `work`, `check` and `join` are described above; three more let a graph carry
  what a stage does beside a send of an agent.
  - An `instruction` node carries out its `instruction` on the report of the node before it, which is put ahead of
    the instruction as it is for a `work` node. Its `agent` may stay empty, and then its send runs on the seat of
    the nearest node before it that names one. It is not examined: it runs on once its send said its step is done.
  - A `tool` node runs no send. It calls the tool its `tool` table names (`namespace`, `name` and an `input`
    table) as the job's own run would, and the tool's result is its report, handed to the node after it. A tool
    that fails or is refused makes `tool_failed` its report, with no word that the step is done, so the orderer
    examines it. Its `instruction`, `agent`, `seat` and `declare` stay empty; its step reads `namespace/name`.
    A job that starts again after a restart calls the tool of the node it stood at once more.
  - A `review` node has the report of the node before it reviewed by the orderer, with the rulings the orderer
    gives each stage today: pass, send back, ask, correct and put to the owner. Its `pass` edge is the pass and its
    `fail` edge the sending back, which loops to the node before it and has a `max`; asking, correcting and putting
    to the owner leave the job at the review. It is examined by the orderer (`Examiner::Orderer`), and its sends
    run on the seat of the node it reviews. A review with `aside` set stands aside as the first item of this list
    says; it may follow a `check` node too, and has one `pass` edge at most. A review without it is a stage of its
    own, and reviews a `work` or `instruction` node.
  - A graph can carry the default pipeline's own shape with them: the investigation, the implementation of each
    part and the verification whose `fail` edge loops to the implementation, a `review` that stands aside behind
    each.
- **A review opens on the investigation,** or, on a job resumed from an earlier one, on the stage that job stood at
  (「A stopped job resumed」), and a rejection sends the stage under way back whole. A verifier's
  fail is a sending back to the implementation and is counted as one.

## Parts

- **One coder send is the rule, and parts are the exception.** One send carries the whole list, across repositories
  too. Only an investigation whose list runs past about twelve steps or cannot fit in one session divides it into
  parts: its send names each with `bmo job done --part '<the steps it covers>'`, two or more, at
  most the policy's `parts_most`, each at most `part_chars`. One part, or none, is the work as one line. The parts
  are the investigation's alone; no later stage names or changes one. Each part may name the repository it is meant
  for with `--part-in '<repository>'`, once for each part in the order of `--part`; the job keeps the list beside
  the parts, so the next part in the same repository can go on in the session of the one before it. A job whose
  parts name no repository takes them all for the same target.
- **The plan handed on is the latest the investigation settled,** whether a report or an answer held it, and
  wherever this document says a later stage is given the investigation's report, it is given that plan. A text
  holds the plan's steps where a line of it opens with a step's number (`1.`, `1)`, `1:`, `Step 1:` or the Korean
  form of it, after any heading, list or bold mark) and, where parts are named, what it holds besides their titles
  is longer than the titles together. Only the investigation's own words are judged: the words said into its send
  and what was found (`run_on_heading`) are left out of the judgement, not of what is handed on. Each new report
  or answer of the investigation is weighed against the plan so far:
  - one with no steps leaves the plan as it is;
  - one with steps, at least the policy's `plan_whole_share` of the plan's length, replaces it;
  - a shorter one with steps follows it, joined by `plan_amended`, and holds where the two differ;
  - where the plan so far has no steps, the new text stands.

  The plan is kept with the words under review and written as the job's finding only as the investigation is
  passed or runs on.
- **The plan then runs the investigation, one implementation for each part in the order they were named, and one
  verification of the whole work.** A job of n parts runs n + 2 stages. Each part's implementation runs on as
  every implementation does, and its word that the part is done hands the next part's implementation over, or
  the verification after the last. The verifier rules once, after the last part, on the implementation's report
  and the diff of the whole change: its fail sends the last part's
  implementation the work again with its grounds, and its pass hands over the close.
- **A part goes on in the session of the part directly before it.** The part before is the implementation one run
  earlier of the same repeated node, and it stands directly before when only review and tool nodes lie between the
  two; a node that works a send of its own, such as the verification, breaks it. Where the part before left a
  session, the next part's send goes on in it, on the head, the investigation's report, its step and the word it
  is asked for. The job's prompt is not sent again, since that session holds it; the report is, since the session
  may have been compacted. That holds where the
  report ran on and where the orderer passed it. The first send of a part opens a new session instead, on the
  handoff the session before it writes when asked (`docs/sessions.md`, 「The handoff a job's session leaves」),
  where the two parts name different repositories or ran on different seats; that session's first prompt carries the
  investigation's report beside the handoff. A part with no session before it to ask opens on the handoff its job's
  run log composes, and a rework inside a part goes on in the part's own session and asks no handoff again.
  That holds only where the session has room: before the first send of a part goes on in the session before it,
  the session's size, read from the last run's context tokens, is held against the model's room, its window less
  its answer ceiling (the road entry's, else the model's own). Where the size is above the policy's
  `part_room_share` of that room, the send leaves the session and opens on the handoff as above. A session whose
  size or whose model's window is unknown goes on, and questions and reworks are not checked.
- **A part's seat follows the rule of every stage's:** a part whose seat is not pinned and whose agent another job
  holds moves to a free one (「A stage moved to another seat」).
- **A send the model refuses for its context's size goes on in a new session, never ends the job.** The
  refusal (`road::context_refused`) is read from the send's end, blocks no road, and leaves the words said to the
  job kept for the next session. The job takes the handoff of the session the send resumed, or the run log's
  where it resumed none, notes it on the item, and sends the same words on the same road in a new session that
  opens on the handoff ahead of them; a send picked up after agency's restart goes out again on the session it
  keeps, and is moved the same way if refused again. One send opens at most the policy's `full_sessions_most`
  new sessions this way; past that, or for any other refused request, the send ends the job failed. The
  investigation's run-on to the first part and the last part's run-on to the verification open a new session.
- **A part's send is told which part is its own and names it when it says it is done.** The plan it is given names
  every part, so the send's step and the policy's `next_part` say which one is this send's and that the rest are
  other sends' work, in place of `next_stage`, and `part_done_ask` closes the instruction after the ask to run on:
  the part again, and the number of the part it really carried out, said with `bmo job done --did-part <number>`.
  This covers the sends of a part in a stage that repeats whose checks have not sent it back; a send after a
  verification failed goes to the last part's stage but may mend any part, and names none.
- **Nothing starts on a title alone.** `next_part` and `verifier_ask` have a send that holds no body of its steps
  change nothing and tell the supervisor what is missing with `bmo job done --blocked`; `plan_missing` says the
  same where the investigation's plan did not reach a send at all. No implementation is handed a plan without
  steps: the investigation does not run on with one, `run_on_no_plan` naming why, and no pass carries one on
  («The checks»).
- **Screens are looked at in the last part alone.** `part_ask` has the investigation put the parts that change a
  screen last and write screen looks and browser tests into the last part, and `next_part` has a part that others
  follow end with the tests its steps name and the quick checks, the last part running the one whole check over
  every checkout the job changed.
- **A verification after the last part is the stage's first or a re-verification as any other is:** the verdict it
  stands on is the latest of the stage's verifications, whichever part's implementation the work went back to, and
  the change since is the whole job's branch since it.
- **What a part's sends are given:** each implementation the investigation's report and its part's step; the
  verification the report of the last implementation, the investigation's report as the plan (a send that opens
  without its session holds it once), and the diff of the
  job's checkouts against their mains. A part may change any repository the job holds, its own and those lent to
  it, and the implementation commits in every checkout it changed.
- **A part's implementation runs as the coder and the verification as the verifier,** so `agent-implementation`
  and `model-implementation` name the seat of every part's implementation, and `agent-verification` and
  `model-verification` the verification's (`docs/repositories.md`, 「An agent an item names」).

## A stage that is not examined runs on

- **The step says so, and its send is asked for the word that it is done.** A stage whose policy row names no
  examiner is worked by one send that is not examined as it ends. The send handed that stage is told to say with
  `bmo job done` that the step is done, and only where it is done whole («The worker's word that the work is
  done»), then to end the send with its report and call no tool after it; a step that changed no file has nothing
  to commit. Nothing is read off the report's words.
- **With the word the stage runs on.** Where the send's word stands as its end is heard, every checkout the
  job holds is clean of uncommitted files, and every commit those checkouts hold stands in the repository
  the step names — or the step names none, and no commit stands outside the checkout the job was launched on
  — then the report is written onto the item's review as any report is, with no verdict beside it since none
  was given, the stage's task is `done`, and the next stage is handed over at once, in a new session of its own or,
  for a part directly after another, in that part's session (「Parts」). The investigation runs on only where the
  plan it has settled, over all its reports and answers, holds steps. No check comes due, no instruction goes to the orderer, and no wait is written: the job goes on
  running while nobody is told of it. A plan never ends on a step that is not examined, so a stage running
  on always has a stage behind it to hand over.
- **The paid calls ride the report.** A report written into the record to be examined, and the verifier's where
  nothing is left to merge, carries the paid calls of the job and of every job it was resumed from above the
  checks owed (`docs/paid-calls.md`, 「In the report」).
- **The checks its word named ride the final report.** The checks owed once the change is live that the word
  running a stage on named are kept on the job with the run-on, each stage's latest whole word standing, and go
  under the job's final report — the close's report, or the verifier's where nothing is left to merge — which the
  report in the job's record carries under the policy's heading. The close's word names none, so the checks kept
  on the job stand as its word. They reach the orderer on the `job-ended` line (「The job's end」), so no report is
  examined for their sake; where the orderer examines the final report, its review line names them too. A stage
  that runs on is asked for them with the word itself, since no examination of its report carries them anywhere.
- **Where the work is not whole, the report is examined at once.** Without the word, where a checkout holds files
  no commit took, where the investigation's plan holds no steps, where the stage's task cannot be read to say what it examines, or where the job's work order has
  finished, the report is examined as an examined stage's report is: the check comes due, with what was found
  beside the report, and goes to whoever examines reports (「The checks」). The moves are the same as at any other
  report, and a pass hands the next stage over as it would have.
- **The judgement is made once, and what a restart leaves uncarried goes out again from what the row keeps.** It
  is made as the send's end is heard, from the send's word, the stage's task and the job's checkouts, and it
  is the same road whether the end came back in the running process or was read off the record. Where a restart
  falls between that judgement and the next stage's send going out, the row stands at the next stage with its send
  kept and its words, and the pass that launches again what a restart left uncarried carries it from those words
  (`docs/api.md`, 「assignments and jobs」) — no second report is heard and no orderer is told twice. Where agency
  hears a send's end with no places of its own to carry the next stage's send on, it has the report examined at
  once, with that finding, rather than leaving a stage handed to nobody.
- **What ran on is still looked at, upstream.** Nothing a stage committed reaches a main branch but through the
  examination's permission, which no run-on gives: the close is reached only by a pass, and the verifier rules on
  the change with the implementation's report and its diff before it, so no work runs on to the close unjudged.

## The close's send

- **The close is the review's send, not the worker's choice.** Once the examination reaches it, agency permits
  the commit the stage passed — one entry per repository the job holds or gave back a checkout of, each naming the
  commit a held checkout's head stands at, or the tip of the job's branch for one given back or given up while a
  question waited, whoever works in that folder since — and hands over a send whose only work is the close. The permission is the job service's
  `open` phase of the item's record of closes, and only the caller the settings mark as supervising writes it:
  a job's own close merges nothing that no examination passed, whatever the job's own plan or its worker says
  (the job service's `docs/api.md`, 「Where its closes stand」).
- **One repository that cannot be read holds every permission back.** Where a checkout of a repository with an
  `origin` gives no commit, its remote cannot be asked, or git cannot tell whether main holds a commit, nothing is
  permitted and the close waits, to be read again. A verifier's pass that meets this has its report examined as the
  final one, and the pass that takes it reads the repositories again. A folder that is no git checkout, has no
  `origin` or whose remote has no main holds nothing to merge.
- **A commit a word named is owed even where its checkout has left it.** The heads each word names are kept per
  repository until a close is handed them or the job ends; one that main lacks and the checkout's head does not
  hold is permitted in the head's place, a held checkout fast-forwarded to it where it is clean and stands behind
  it.
  A head with no commit of its own never takes the place of a kept one main lacks. A kept commit whose content main
  holds under another number, as a rebase leaves it, is nothing more to merge.
- **The same close is not handed over twice with no work between.** Where the commits to permit are the ones the
  last close was handed and no work send has gone out since, the review sends no close and asks the supervisor, as a
  blocked word's question with the policy's `close_repeated` (「The owner's word」). `take_it` ends the job with
  nothing more merged; any other answer goes back to the job, whose next pass is handed the close again.
- **Where the job holds nothing its mains do not, no close is owed and the verifier's report is the final one.**
  A pass reaching the close over checkouts that hold no commit their main branch does not — a job that only
  verified or read the live system, or that changed nothing — owes no close send and waits for none, so no job
  stands in the close's wait holding the seat of an agent another job waits on. The verifier's report is examined
  as the close's report is, with the checks the work named under it, and the job ends with that pass, recorded
  once, its seat and its checkout given back.
- **Only a commit merges, so a work send commits what it changed.** The work's sends are told to commit before
  they end, and an examined report is told to its examiner with the files its checkouts hold outside any commit.
  A pass that would carry the work past its last stage — to the close or to the job's end — over such files sends
  the work back instead, as agency's own rejection under the review's actor, counted as any sending back and
  naming the files; no pass is entered. A checkout the job gave up that stands on another job's branch is not read
  for them: what stands open there is that job's. A checkout that stands but cannot be read for its files is sent back the
  same way, naming why, so a failed reading never lets the work end unseen. Whoever passes it, the orderer, agency's own review or the pass over a
  check the policy holds not, a job never ends with its work outside a commit, and the close's send is handed only
  for commits that already stand, never to commit for the work.
- **A permission no job can use is never left standing.** The permission is written after the job was read as
  reviewing, so the review reads the job again once it is written: a job a stop has meanwhile ended has the entry
  taken back and no close send goes out. A review that opens takes back every `open` or `testing` entry its item
  still holds, past the check that leaves a review already opened alone, so a job raised again is permitted only by
  its own review's close, whatever an earlier job's end left behind (「The job's end」). Both take the entries back
  as the job's end does, one call each under the ordinary caller.
- **The permission names what was examined,** and the close compares the checkout's head with it before it
  fetches, rebases, prepares or checks anything. A head holding other commits is refused naming both, and is new
  work: it goes back through the examination, and the close send that follows permits the new commit. A clean
  rebase onto a main that moved on while the close waited changes nothing of this, and the record's entry moves
  to the commit that landed.
- **The close's report is examined like any other report and holds nothing back.** The merged commit waits for
  its deployment as soon as the record says `waiting-batch`; the deployment is never held for the reading of the
  close's own words. The review goes on from that report as it goes on from any other: to the stage the plan marks
  for the live system, which stands held there until the record is empty; to the final report; or to the end. What
  the round answered is read from what stands owed, not from a mark left on the send: the examination looks at the
  job's checkouts and at the item's record, and those say on their own whether a close is owed, whether a
  deployment is, or whether nothing is.
- **A close that is asked for before its send is refused** by the job service with the sentence naming what it
  waits for — the examination of the stages ahead of it — and the worker's send reports that refusal rather than
  going around it. A job's shell is refused a push onto a repository's main for the same reason
  (`docs/live-claude-guard.md`).
- **A commit mended after the deployment goes the same road:** examined by the stage that mended it, permitted,
  closed in its own send, then deployed. The review reaches the close again whenever a checkout of the job holds
  a commit its remote's main does not.

- **A merge wait holds the close back.** The `merge-after` label of the job's item names what its merge waits
  for, parts joined by commas, all of which must come about: `#<number>`, that item's change merged, or
  `release`, the supervisor taking the label off. Any other word is no condition and holds the merge. The label
  may be set and taken off at any moment of the job; setting it on the item is setting it on the job.
- **The permission is where it is held.** While a part has not come about, agency writes no permission, whoever
  passed the work, so no send and no session can merge it. A job with nothing left to merge is not held.
- **A held job gives its seat and checkout up at once.** Its review stands parked waiting on `close`, its job's
  `jobWaiting` says what it waits for, and agency reads the condition again on the clock that hands owed sends
  over. Once every part has come about it takes a seat and a checkout again and is handed the close.
- **Whether a named item is merged** is the first of these that holds:
  1. An item merged into another is judged as that other.
  2. An item that does not exist or is dropped can never be merged.
  3. An item whose record of closes holds an `open` or `testing` entry is not merged yet.
  4. One whose record holds only `waiting-batch` entries, at least one, or that carries the `change-merged`
     label, is merged. The pipeline writes that label, the moment in epoch milliseconds, on an item whose change
     merged, since the record is emptied once the change is live.
  5. One done with neither ended with nothing merged, and can never be merged.
  6. Any other is not merged yet.
- **A read that fails holds the merge,** and is made again.
- **A wait that cannot hold its merge is told to the item's orderer,** as `job-merge-wait`: an item that can
  never be merged, items that wait for one another, a part that is no condition, each of which keeps the merge
  held until the label changes; and a label set after the merge was permitted, which takes no permission back.
- **Work sent back out of a merge wait waits on nothing while it goes again.** Where it passes again and its
  merge is still held, the item's orderer is told once, as `job-merge-left`, that only the merge is left and what
  it waits for.
- **The close's send carries the notes of the verification.** A note a send of the verification already took
  stands behind the close's instruction, and one that bars the merge ends that send as blocked instead.

## The checks

- **Who examines a report is a setting,** the settings row `orderer_examines` (`ordererExamines` on the settings
  route), the policy's default where none stands. Where the orderer examines nothing, agency examines the work
  itself, on the send's word alone («The worker's word that the work is done»), and reads nothing off the words:
  - words whose send's word stands pass the work, a report as well as an answer. The checks that word named owed
    once the change is live hold nothing: they are kept on the job and named to the orderer as the job ends
    (「The job's end」). The supervisor tells the owner and closes the item as its last commit goes live, and no
    check holds it open: one the supervisor's own tools reach may follow the close, and a fault it shows is a new
    item. No check is filed as an item or run as a job, and a check only the owner can make is left on the closed
    item in his language as its `owner-check` label, which his console lists;
  - a report whose send did not say it, or whose word a moved checkout left behind, is answered with the policy's
    question to the worker, whether anything is left and every check done;
  - an answer whose send did not say it, or whose word a moved checkout left behind, is sent back to the job with
    that question, counted as any sending back; work already sent back its most is put to the supervisor instead
    (「The owner's word」);
  - a report whose send did not say it, after an answer without it that was sent back, with every checkout standing
    as it did, is put to the supervisor as a blocked word's question and counts no sending back.
- **A plan with no steps passes nowhere.** A pass that would hand the investigation's plan to an implementation,
  whoever makes it, sends the work back to the investigation with the policy's `plan_sent_back` where the plan
  holds no steps («Parts»), counted as any sending back; a `report` the examiner wrote again is weighed with the
  plan first. Work already sent back its most is asked of the supervisor as a blocked word's question with
  `plan_unsettled`: it has no recommendation, its answer goes to the investigation, and taking the work as it
  stands asks again.
- **Of the work agency examines, the orderer is told only what agency cannot settle:** work sent back its most and the
  owner's ruling, told to it as the check due to carry out. A blocked word reaches it as a question instead
  («The owner's word»).
- **A review's present wait has a moment the console reads.** The writing that makes a check due, makes the close
  or the live stage owed, or puts the owner's question stamps `review_since` itself, and the minute pass keeps
  it while the review waits on any of them, parked or not, so `jobWaiting` of a job under review answers
  `review` with its check, its orderer and that moment (`docs/api.md`, 「assignments and jobs」).
- **A review left standing with no send running is told again, raised, and past its park span given up.** The
  minute pass marks when each job's present review wait began, the job's `review_since`, where its row stands
  `reviewing` with no review send running, no owner's question out and its review not parked, and the review owes
  a send agency itself: the close's, the stage on the live system's, or the check due to its orderer. A job still
  so waiting `reviewRetellSeconds` (agency's setting, ten minutes unless the owner sets another) after it was last
  told is told to its orderer again as `job-review-waiting`, with how long it has waited and the send it waits on;
  one that has waited `reviewRaiseSeconds` (thirty minutes unless the owner sets another) is told once to the
  private room of the account owning the ordering supervisor as well, `job-review-waiting-long`, unless the orderer's
  room is bound to the item's scope; and one that has waited `reviewParkSeconds` (an hour
  unless the owner sets another) gives its checkout up, its row marked `review_parked` so it holds no seat
  («The states of a job under review»), and its orderer told `job-review-held` to hand the send it waits on, or
  settle why none can be. The time it was last told and whether it was raised are kept on the job, so a restart
  tells neither again early, and both are cleared once a send goes out, an owner's question is put, the review is
  parked or the job ends. A job whose review was so parked takes a seat, on the same agent or another of its role,
  and its checkout again when its next send is handed («The owner's word»).

## The worker's word that the work is done

- **A send says its step is done with `bmo job done`,** run in the job's own shell, which names the job by its run,
  read from the run standing in the program's place where a standing program carries the send, as every verb reads
  a run's own variables; agency's `POST /work-done` keeps the word (`docs/api.md`, 「assignments and jobs」). Done means nothing of the step
  is left but what comes after it: the next stage, the close, the deployment, or a check on the live system once
  it is live, each such check named with `--live-check`.
- **The word is refused while a checkout the job holds keeps files no commit took,** naming them, so a job commits
  before it says it.
- **The word is refused while a configured check fails.** The checks are the rows of the store's `work_checks`
  (`docs/store.md`, 「Its tables」), seeded once from `policy/work-checks.toml` and then changed or removed by a
  platform administrator. Where the send is a work stage's, not a blocked word and not the close's, and the stage
  its `Done` leads to is a `check` node (the `review` and `tool` nodes between are passed over), every enabled
  check runs in each checkout the job holds, all of them, before anything is kept. A check that fails refuses the
  word `409 checks-failed` with the words of each failed check, so the coder that is still in its session mends it
  at once and the verification does not open; a main or a record that cannot be read refuses it `503
  checks-unread`. With no enabled check the word is kept as it was. The passed results go with the word to the
  verification (「The sends the review asks for」).
- **The investigation names the parts with the same word,** `--part` once for each, and no other stage does: the
  route keeps them on the job and refuses `409 not-investigation` elsewhere. A part outside the policy's bounds,
  empty or named twice is `400 bad-request`. `--part-in '<repository>'` names the repository each part is meant for,
  once for each part in the order of `--part` or for none: a count that differs from the parts', an empty name and a
  repository agency does not know are `400 bad-request` too. The route answers the parts it kept, and a word that names one part
  says the work still runs as one line.
- **The investigation names the code files its steps change,** `--changes '<repository>:<path>'` once for each, the
  path from the repository's root; a document that only follows the change is left out. Jobs changing one file are
  ordered by it: the later one's implementation starts once the earlier one's change is merged. An investigation
  that names none is kept all the same, and its job waits for no other's.
- **A part's send names the part it carried out,** with `--did-part <number>` counted from 1, and the route refuses
  `409 not-this-part` a word that names no part or another than the send's own, saying the part it was handed (a blocked word carries no part's number), and
  `409 no-part` a number said by a send that was handed no part. The number is the send's word of what it did and
  is not checked against the repository: a part that changes no file is done all the same and needs no commit.
  Where the send does not say it is done, the job does not go on to the next part or the verification; it stops
  at the part and is told to the supervisor as any send that did not say it.
- **The word names the files made for whoever asked for the work,** `--result <path>` once for each: a picture, a
  document, a video or another file the person who asked is to get. Each is kept on the job by its name and SHA-256
  (`docs/api.md`, 「assignments and jobs」), so another service can tell by what a file holds that it is this work's
  result. A file stands in a checkout the job holds or in the item's folder of its workbench, and a blocked word
  names none.
- **A blocked word says the step is not done.** `--blocked`, taken at every stage with no check and no part, runs
  no work check and asks the supervisor in its place («Stages», «The owner's word»).
- **The word belongs to the send it was said in.** It is kept with where each checkout the job holds stood, and
  taken as the send's end is heard: it stands only where every checkout still stands there, so a commit after it
  leaves it behind until it is said again. A send going out, and the job's end, let go of a word no end took.
- **Every send whose report is read is told how to say it:** the stage that is not examined, the examined work
  stage, the close's send and agency's own question each close with the policy's words for it. A rework of a stage
  that is not examined closes with that stage's own words as well, so a rework that ends whole runs on to the
  stage behind it, as the stage's first send does. The close's send names no check, since those owed once it is
  live were named as the work ended, and a check it names is refused.
- **What the send made of the word is kept with the words a check is told with,** so a restart between the send's
  end and the review's move reads it as the end left it. The checks it named go under those words wherever they
  are told, the orderer's own examination included. Where the stage ran on instead of being examined, or agency's
  own review passed the words, the named checks stand kept on the job, each stage's latest whole word standing,
  beside those the verifier's word named, and reach the orderer as the job ends (「The job's end」).

- **Every report of an examined stage is examined by one check,** `promises`, and costs an examining orderer one
  instruction and one verdict; a stage that is not examined runs on instead, its report written with no check
  owed («A stage that is not examined runs on»). The verification's report is ruled on by the verifier, whose
  pass or fail is the stage's verdict; its fail is a sending back to the implementation, not a check on the
  orderer. The check requires both of these together:
  - every item the work committed to — the goal, the stage's step, a rework the review sent back, each thing the
    report itself says it would do — was carried out, and nothing of it was left for later;
  - every matter the report leaves to the owner, or calls the owner's to decide, stands on a ground that makes it
    the owner's: a decision only the owner can give. A matter the worker could settle from the work, the rules and
    the documents is not the owner's.
- **What the orderer can do itself is never sent back.** Where the work is whole and only these are missing, the
  check is passed and the orderer does them, in the same send where it can, and writes what it did with the pass:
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
- **The orderer is told one check at a time, as one line:** `#<item> review: job <job>, stage <n>/<of>, round
  <round>, check <check>`, with a note after it where the words under review are the worker's answer to its question
  or the owner's word, and the checks the send named owed once the change is live. The line carries the check's name and nothing else of it: what the check requires,
  the verdict's rules, the language the result is written in and the report itself are the chat's system page and
  the tools it reads the job and the item with (`bmo/jobs` with `full`, the job service's `todo_show`). The verdict
  is the `review_job` call alone, and nothing is said in the room for it (「What the orderer may do」). The supervisor writes its own questions from what it read; nothing composes them for it.
- **The words under review are the job's record's,** told by their number: the report stands on the job once a
  round, and an answer to a question and the owner's word are written into the review's record as they come, a
  report or an answer whose send named checks owed once the change is live with those checks under it. Nothing of
  the words is copied into the line, and nothing of the result language is said in it: the page tells the
  supervisor to read a report in the language it was written and to send nothing back for its language alone
  (`docs/worker-language.md`, 「A model that writes only some languages」).
- **The check due stays owed until the orderer moves.** Its instruction is a standing notice
  (`docs/agent-control.md`, 「An item's change is told to its orderer」): told again at every start of agency
  and every `noticeRetellSeconds` after it was last told (agency's setting, `docs/api.md`, 「settings」), under the same kind, so the
  receiver replaces the copy still pending, for as long as the job stands under review with that check due,
  no send going out and no owner's question out. A move of the orderer's lets it go once the move is made,
  and agency's sender, before each of its passes, lets go of one whose job no longer stands so, however that
  came. The words a check is told with are written on the job as it comes due, so a check whose row a restart of
  agency cut off before it was written is owed by the sender
  once `noticeOweGraceSeconds` have passed since it came due (`docs/agent-control.md`, 「An item's change is told to
  its orderer」).
- **The check passed passes the stage,** and nothing of the report is owed from then on: the writing that carries
  the job on — the send going out, the wait standing, the end — lets go of the check with it, and `check` stands
  none until the next report comes. What follows is the next stage, the close the examination reached, the stage
  that works on the live system, the final report or the job's end. Where that writing cannot be made, the check
  stays due and is told again, so no job stands under review with nothing owed on it. The writings that carry a
  job forward from one report to its next send are each one writing: the stage handed over with the plan the job
  runs on, its round begun again, its wait and its check let go and its send going out; the final report's send
  with the stage let go; the live stage with the wait that holds it; the stage taken up once the item went live;
  the close's send with the wait it lets go; and the round a question, a correction or a sending back moves on,
  with the stage it stands at and the count of times the work went back. A question's send is the one that leaves
  the check due standing, since the same report is examined again once its answer comes back; every other verdict
  lets go of it, and the report the send brings comes with a check of its own. Where one of them cannot be written,
  the job stands where it did with its report still owed its verdict, never at a stage nobody is examining, at a
  round its send already left behind, or with a sending back counted and no rework going out.
- **A record may stand at a check the policy holds not:** a job under review outlives the policy its check was
  read from. Agency reads its reviewing jobs at the pace it reads the reviews that wait, and one standing
  `reviewing` with a check the policy holds not, no send going out and no owner's question out, is passed as it
  stands by agency itself, written onto the item's review under agency's own name, and the review goes on from
  there. No orderer is told of a check that does not stand.

## What the orderer may do

The orderer gives its verdict on each instruction by calling `review_job` (`POST /job-reviews`, `docs/api.md`,
「assignments and jobs」), naming the job, one action and its words, and by nothing else.

| Action | Words | What follows |
|---|---|---|
| `ask` | A question for the worker on the check due | The question goes into the job's session as a send; the worker's answer is written as the round's answer, and the orderer is told the same check again with the answer |
| `reject` | Why the work goes back | The rejection is counted once; the words go into the job's session as one work send on the stage under way; its report opens the next round |
| `pass` | Optional: what the check found | The check passes and the stage with it: the next stage, or the close and the job's end, follows |
| `escalate` | What the owner is asked, and why | The work is put to the owner (「The owner's word」 below) |

- **The call is the verdict, and the room's reply carries nothing for it:** no action's name and no account of
  the verdict. A round that came for the line alone says nothing, and a round that is already writing a reply to
  the room keeps that reply: no mark stands in the supervisor's words for either.
- **The call answers the move it made, and nothing of its report:** the job's id, its item, the state the move
  left it in and the review's position as that one writing put it — the stage, how many stages there are, the
  round, the check due, the rejections and the owner's question — so the verdict's answer never carries the words
  the instruction already told. The send a verdict asks for goes out apart from the answer, as a launch does: what
  it brings back, and any end it came to, are told by the next instruction or by the job's own end and change
  nothing of the answer already given.
- **Any reason to send the work back sends it back.** While the job's work has been sent back fewer times than
  the ceiling of the stage that is running, which is the `max` of the `fail` edge of the review that stands aside
  behind its node, else ten (`policy/job-review.toml`, `escalate_after`), `escalate` is refused 409
  `escalation-early`: the supervisor's only moves are to ask, to send it back or to pass it, and the manual
  holds it to send back whatever falls short.
- **A check that needs the job's own commit live is reported as not confirmed, naming the commit.** A job never
  deploys and moves no state of its item; the orderer puts the commit live and sends the stage back saying so.
- **Past the ceiling the choice is the supervisor's own:** send it back again, or put it to the owner.
- **An action that does not fit the job is refused:** a job not under review is 409 `not-reviewing`, an action
  outside the five 400 `bad-request`, any action but `pass` without words 400 `bad-request`, a `report` carried by any
  action but `pass` 400 `bad-request`, a job
  whose work waits on the owner's question 409 `awaits-owner` for every action but `reject` and `pass` once the
  owner has answered.
- **Who may act:** the supervisor whose harness plugin calls, whatever its program is handling now; the job need
  not be in the room the call came from, since a review instruction is taken in whatever room the orderer reads it.

## The owner's word

- **A blocked word is a question no recommendation settles.** It is put on the item as `escalate`'s is, addressed to
  the supervisor alone (`supervisorOnly`), its text the policy's `blocked_question`, its choices `blocked_go_on` and
  `take_it`, with no recommendation and no wait that settles it. While it waits, no send goes out. An answer other
  than `take_it`, a choice or words alone, is sent to the job in the same session as `blocked_answered`, and `take_it`
  has the job go on as it stands. The review puts this question itself where a report sent back for the word comes
  again with nothing moved (「The checks」), and where it holds back a repeated close, where `take_it` ends the job
  (「The close's send」). Its due time tells nobody: the job only gives its checkout and
  seat up. A question still open is told to the supervisor again after the policy's `blocked_retell_seconds`, and once
  each such span after that, as the policy's `blocked_waiting`, in place of the question's own notice. A blocked word
  counts as no sending back: the job's rejections, a `fail` edge's count and the item's `rejection` entries stay as
  they were.
- **`escalate` puts the work to the supervisor through the job service:** a question on the item (`POST
  /questions`), asked by agency, its text the review's words with the job, the stage and the rejections named and
  what each answer leads to, its choices to send the work back or to take it as it stands, each saying what follows,
  and its recommendation taking it as it stands, since sending it back again has not moved the work. It goes to the
  supervisor, never to the owner as the review wrote it: the supervisor settles it, or puts it to the owner in his
  language and its own words where it is his to decide, and past its waits the recommendation settles it (the job
  service's `docs/api.md`, 「When the due time passes」). It is told to the orderer as every job's question is
  (`question-awaits-answer`).
- **The owner is asked once for one question.** Before asking, the review reads the item's questions, and one
  still waiting (`open` or `paused`) with the same asker, words and choices is the job's question: an
  escalation made again after its question landed but its answer did not is written onto that one, so no second
  row is opened and nothing is told twice. Where the item's questions cannot be read, the escalation is refused
  `upstream-failed` rather than risk a second row.
- **Agency moves no question's state.** A question leaves `open` only by what the job service does with it: a
  settling reply answers it, and its asker withdraws it or closes it unsent. Its instruction is withdrawn only
  once a settling reply comes; a word that settles nothing withdraws nothing.
- **A review never ends a job's wait on its own question.** A job's `bmo job ask` withdraws its question only
  when its run is stopped. A review comes between the job's sends, so it never reaches a call still waiting,
  and while the item's question waits the call clock neither asks about that call nor stops it for its stall.
  Only a real stop of the job ends that wait (`docs/agent-control.md`, 「A run's tool calls are held to a
  clock」).
- **While it waits the job stays under review** and every action of the orderer's is refused `awaits-owner`.
- **Past its due time with no answer, the job gives its loans and its agent's seat up:** its assignment is
  released, while its own checkout stays the job's, since every launch has a checkout of its own anyway
  (`docs/worker-slots.md`, 「A checkout for every launch」); every checkout lent to it is parked onto its
  branch and given back (`docs/worker-slots.md`, 「Loans across a job's review」), its agent is free for other work, and the
  orderer is told `job-review-parked`, to launch the work that can go now; this is one pause in which an agent
  leaves a job before its end, the other being a review that stood with no send running past its park span
  (「The checks」), which gives the same checkout and seat up and takes them again the same way. The item stays
  leased, so no launch takes it as new work, and the job keeps its session.
- **The owner's settling answer is written as the round's ruling** and told to the orderer as the check due, with
  the owner's words; the orderer then sends the work back, folding the owner's word into the rework, or passes
  it.
- **A job that gave its seat up takes a seat and its checkout again before its next send.** This holds for both
  pauses that park a review. The seat is settled first and looked at again before each try for the checkout, so no
  checkout is held while the job waits for a seat:
  - The agent the job ran on takes the send where it is free, at rest or not: it takes one more run and is
    promised to no job.
  - Where that agent is at other work, a stage that names it and is not pinned (「A stage moved to another seat」)
    moves to an agent of the same role that can work now (`docs/role-agents.md`, 「A seat at rest」) and is promised
    to no job, on the model sought, written as a supervisor's move writes it, with a line in the job's log.
  - **The model sought** is the one the stage's seat names, else the one the stage ran on while that agent held
    it, else the job's where its row names that agent. A model of a spare road of the agent counts as the model of
    its first road, the one a seat is matched by. Where there is none, any such agent of the role is taken.
  - Where no agent can take it, the job waits under a `seat` hold, naming the model sought, and takes whichever
    frees first, the one it ran on included. The model is never let go while the job's own agent stands.
  - A pinned stage waits for its agent in that agent's line.
  - A stage naming an agent other than the one the job ran on keeps that agent, and the send goes to that agent's
    line, where a stage that is not pinned moves as any stage waiting there does. A stage naming no agent asks for a
    free seat of its role as its send begins.
  - A job at no stage whose agent is at other work has its row moved to an agent picked the same way, or waits
    the same way. Only a job that kept no stage seats drops the agent from its row, and the line gives it a free
    seat of its role.
  - A stage moved during the wait is followed to its new seat. Only a stop ends the wait.
- **The checkout follows the seat:** the same checkout, held for the job as a launch holds one, since the job's
  session and its commits stand there; then a checkout of every repository it kept a loan of, chosen and waited for
  as its launch took them, the send's words opening with where each now stands (`docs/worker-slots.md`, 「Loans
  across a job's review」). The send then asks the line for its agent's seat and waits however long that takes,
  since the review's move asked for that send. A job stopped while it waits for its seat, its checkout, a loan or
  the line goes no further. It continues the job's work as any send of the review does, on the
  same session or on its handoff (「The sends the review asks for」).
- **A fork's branches take only the checkout this way,** each asking a seat of its own.

## The owner's pass

- **The owner passes a job's stage himself from the console** (`POST /jobs/{jobId}/owner-pass`), after reading
  the item's workspace: the pass the orderer would make, written under the policy's `owner_name` with its
  `owner_pass_words`, refused as the orderer's pass is where the job is not under review, has a send going out or
  waits on the owner's question. It needs no send of his; at the last stage it hands the job its close.

## The sends the review asks for

- **A stage handed over opens a new session of its own,** on the job's prompt, the head naming where the work
  stands, the content that stage is given and its step (`policy/job-review.toml`, `[texts]`, `stage_report` and
  `stage_diff`). The session of the stage before is not continued: what a stage is to know of the stage before it
  is that stage's report, the account of it (「The words」), and nothing else of it. One exception is a part directly
  after another part of the same work, in the sense of 「Parts」, which goes on in the session of the part before it
  and is given the investigation's report again. The other is work sent back to a stage, which goes on in that
  stage's own session (below). The investigation is given its item's goal, background, what was found before filing
  it, under a heading saying to start from it, and conversation; the implementation its goal and the investigation's
  report, or its own part of it; the verification its goal, the report of the implementation it checks, the
  investigation's report as the plan the work was to follow (`plan_told`), what the orderer said of the work since,
  each sending back and correction it wrote in the order they came with the latest standing (`orderer_said`), and
  the diff of the job's branch against its main. The item's conversation is given to the investigation alone. A piece of it that was said in a voice message holds what was
  said, asked of the receiver (`POST /spoken-lines`) and marked so the run's record keeps none of it; a receiver
  that cannot say leaves the piece as the item holds it.
- **A part's send is told its part, not that the stage before it is done.** In place of `next_stage` the head's
  step is followed by `next_part`, which names the part's number, the count and its words and says the rest of the
  plan is other sends' work; the instruction ends with `part_done_ask`, also on a part's resumed send and on a
  rework the orderer asked of it, so the number is asked for wherever the part's word is. The rework of a failed
  verification is not a part's send and is not told it.
- **The verification is handed the results of the checks run when the coder said it was done,** under the section
  `stage_checks`, a line each from `stage_checks_one` with the outcome `stage_checks_passed` or
  `stage_checks_failed`, and takes them as they stand: it looks for no passing record of its own and rules only on
  whether the code is what the plan says. Where no check is configured the section is left out. A check that
  failed on work the supervisor passed, which is not stopped at the supervisor's word, is no ground for a fail by
  itself.
- **The diff stands in the instruction up to a bound, and past it is handed as files.** Up to the policy's
  `stage_diff_most` bytes over every repository together, the verification's instruction carries each repository's
  diff as a section (`stage_diff`). Past it, no diff stands in the instruction: each repository's whole diff,
  never cut, is written to `change/<repository>.diff` in the item's scratch of the job's checkout
  (`docs/worker-bench.md`, 「An item's scratch」), and the instruction lists each file with its line and byte
  counts (`stage_diff_files`, `stage_diff_file`), so one request stays within the line to the agent whatever the
  change's size and the verifier can tell that it read every file to its end. The folder is emptied and written
  anew each time the instruction is made, so a verification after a sending back or a resumed job reads the
  change as it stands. The diff is read whole from git, and a repository whose branch cannot be read, or a file
  or folder that cannot be written, is an error naming the item.
  A review's kept plan, parts, session, taken seats and live checks that cannot be read, and the item's record, the reports, what
  the orderer said or the branches a stage is given that cannot be read, end the read or the send as an error naming
  the job or item and the column; none of them is told as an empty plan, report, word or diff.
- **A re-verification is handed the last verdict and the change since, and the whole diff only as files.** Where the
  record holds, for the verification stage's number, a `report` with a body and a `head.<repository>` label, from this
  job or from a job its `resumedFrom` chain leads back to, the latest is the last verdict. The instruction then holds
  the implementation's report, the plan, what the supervisor said (each word after the verdict marked,
  `orderer_said_since_one`), the verdict with the commit each repository was judged at and now (`last_verdict`), and
  the change since. The change since is read off git, in the repository's base checkout, as what the branch changed
  against the judged change carried onto the merge-base the branch stands on now, so what main brought in is left out
  and a rebase shows only the work's own change; a file that cannot be carried over is given whole against main, with
  no conflict marker, and named (`stage_since`). A repository the verdict did not name is given whole. Past
  `stage_diff_most` the change since is a file for each repository, `change/since/<repository>.diff`
  (`stage_since_files`); where the work did not change, the instruction says so (`stage_since_none`). The whole diff
  is not in the instruction whatever its size: it is `change/<repository>.diff`, named by its counts, and read only to
  check a step the verdict did not record as holding.
- **A stage is given the whole where it cannot be told what changed:** the first verification of a stage, a stage
  with no verdict, and a repository whose judged commit git cannot read, each given as the instruction was before.
  A record that cannot be read is an error.
- **A question, a correction, a rejection and the close go on in their stage's session:** the harness session the
  job's last send answered on, named by the job, or, where a failed verification sends the work back, the one kept
  for the implementation it goes back to, resumed whatever the role's own setting for keeping sessions and however
  long the review took, since the conversation is that stage's work. Where it cannot be resumed — the road moved to
  another provider, model or effort, the prefix it was opened on moved, or, on a program whose session record agency
  reads, that record is gone — the session is asked for its handoff first and noted on the item (`docs/sessions.md`,
  「The handoff a job's session leaves」), a new session opens, and the send's prompt opens with the item's prompt,
  the handoff and the stage's own record, read from the job service, before the send's own words. A rework with no
  session to go on in is given the plan as well.
- **An implementation that takes the work up without its session is told every commit made so far,** for each
  checkout of the job with commits outside main (`policy/job-review.toml`, `carried_commits`): where it has no
  session to go on in or that session cannot be resumed, and where its stage moved to another seat. No other stage
  is told them.
- **A stage naming no agent asks for a free seat of its role as its send begins,** and is let in on the first
  seat that is free and whose road answers then, which the job writes on its row for that stage. The rest go out
  on the seat the job holds, asking for no slot of its own, so the job's next stage, question or rework runs on
  its agent before any other job waiting for that agent starts; each goes out on the job's road as
  `docs/cache-fallback.md` resolves it. A job its review paused, its seat given back,
  takes a seat again as 「The owner's word」 says.
- **What each send is told is the policy's** (`policy/job-review.toml`): the words the review hands over, said
  to be the review's, and what the send ends with — the answer to the question, or the report of the rework or
  of the stage. A question or rework sent to the investigation closes with `plan_again`, which has it write the
  whole plan again where the plan changed or stands in none of its texts; no other stage is told it.
- **Each carries the job's words that waited for it:** words said to the job and notes added to its item while
  it stood under review, or while its last send could not take them, follow the send's own words behind one
  paragraph (`docs/agent-control.md`, 「Words for a running job」), so what the owner or the orderer added
  between stages reaches the next stage without a new job.

## A stage moved to another seat

- **A stage is pinned where a person or a supervisor chose its agent:** an agent a pipeline node names, an `agent`
  or `agent-<stage>` label one of them wrote, or a `POST /job-moves` naming an agent. A pinned stage waits for that
  agent. Nothing the system writes pins a stage: the `agent` label of the queue's take, an `agent-<stage>` label an
  earlier job of the item wrote by itself, a move the system makes, the agent picked for a model, the seat a stage
  was let in on, and a `start` answered to the queue's ask. A move naming a model alone unpins the stage.
- **A supervisor moves a stage on its own judgement. A stage moves by itself only where its seat is gone, where a
  parked job's next send finds the agent it ran on at other work (「The owner's word」), or where it waits in line for
  an agent another job holds** (below). `POST /job-moves` (`docs/api.md`, 「assignments and jobs」) rewrites the seat
  a stage names, as a launch judges it; no failure of a seat or road does. A seat is gone where the agent a stage or
  a branch names leaves the register or is switched off and the job holds no active slot request on it: the stage
  then moves, as that move does, to the first agent of the node's role that stands where the job's checkout stands,
  can work now (`docs/role-agents.md`, 「A seat at rest」), is promised to no job and runs the model sought (「The
  owner's word」), and the job is never ended for it. The model is let go, and any such agent of the role taken, only
  where no seat on it that the stage may take is switched on and not set to rest; a seat busy, at its peak hours or
  with its engine full is waited for. Where none can take it the stage's agent is cleared, the model sought stays on
  the stage, and it waits for its supervisor to give it a seat (「Stages」), asking again as each seat frees. A send
  that settles no stage, its row's agent gone, is moved to an agent picked the same way, or waits under a `seat`
  hold until one can take it; where the job kept no stage seats, the row drops the agent and the line gives the send
  a free seat of its role. A move the item's labels refuse is said once in the job's log and tried again until it is
  made.
- **A stage that is not pinned leaves a busy agent at once.** The job's own send, not a fork's branch, asks its
  stage's agent first, so a free agent takes it and goes on in its session. Where another job holds that agent, the
  stage moves to a seat of its role that can work now, is promised to no job and runs the same model, the one sought
  (「The owner's word」), with a line in the job's log; the send goes out there in a new session, as a stage under way
  moved does (below). This covers work sent back, the next part and a verification opened again alike; the
  verification is still given the last verdict and the change since. Where no such agent is free, the job stays in
  line and takes whichever frees first. Where no model can be named the stage does not move, and a move that is
  refused is said once in the job's log while the job waits.
- **A stage still waiting for a busy agent is offered to a free seat.** It is a stage on the job's own line, not a
  fork's branch, that names an agent another job holds and has not moved: a pinned one, or one that could not. The
  job waits in that agent's line with a `heldFor` naming the role, the agent and that job's `Job#`. Once the wait
  has lasted the policy's `busy_seat_offer_seconds`, the orderer is told that reason once and the stage keeps a
  `StageWait` row naming the busy agent, so the queue's take asks a free seat that may take it
  (`docs/agent-control.md`, 「A free seat asks for the top item of its place」). The job stays in the line: the agent
  freeing first takes the stage in its own session, and the row is forgotten. A `start` answer moves the stage to
  the asking seat as a stage under way is moved (below).
- **A stage under way goes on at once, from where it was last saved.** The job is marked moved, and the send at
  work is cut at once with the surface's interrupt, as a stop cuts a job's send. Every wait the job holds — for a
  seat in the line, for a road, for supply — reads that mark as it reads a stop, and a send picked up across a
  restart ends on it. The call answers as the send is cut, with `runningWork` `graceful-resume`, and does not
  wait for it.
- **The send's end hands the same stage back.** The job is not ended and its stage is not examined: what the cut
  send wrote is dropped, no handoff is asked of the session, what the send spent is added to the job, and the
  stage's send goes out again on the stage's new seat, the seat of the old one given back as any stage's is. Its
  session is a new one, opened on the words the send went out with — the handoff last saved among them; where the send had continued the stage's session, those words follow the job's prompt and the stage's record, as a send
  does whose session cannot be resumed, with the plan where the stage is an implementation or a verification and
  the words do not hold it already. It runs in the same checkouts on the same job branch, so the work already
  committed is there and the investigation is not done again. The handing back starts only once the move's request to
  cancel the run has been answered, so a cancel mark written late never cuts the run the new seat starts.
- **A stop outranks a move,** the job then ending stopped as it does. A stage not yet under way, or a job no send
  carries, is moved by the seat alone, and its send is asked on the new seat when it goes out.
- **A seat a stage was moved to is promised to that job.** A live job whose current stage's seat names an agent
  that holds no active slot request of the job's own promises that seat, and the queue's take asks no free seat of
  the agent's name about any item or any other job's stage while the promise stands. A job whose review is parked,
  and a job held waiting for a road or a supply, gave its seat back and is promised none. The promise is read from
  what the job keeps (its stage seats, active request, parked mark and hold), so it holds across a restart of
  agency. It ends as the job is let in on that seat, when its active request names it.
- **A wait for a gone seat is left.** A job's send that waits in the line of an agent, or for a road or a supply,
  and finds its agent gone is marked moved and handed back as a send whose stage moved is, so the stage settles on
  another seat of its role; a branch's send gives its ask back and is asked again on the seat its stage settles on.
  The job is not ended for it.
- **A stage waiting for its supervisor is moved the same way.** A `POST /job-moves` naming the stage's agent, or
  the queue take's `start` answer to the stage's ask, writes the agent on the stage's seat; the waiting stage
  forgets its `StageWait`, lets its seat hold go and goes on as a stage moved by name does.

## A stopped job resumed

- **A supervisor resumes a job on its own judgement, and agency resumes none by itself.** `POST /jobs` with
  `resume` (`docs/api.md`, 「assignments and jobs」) launches the item's job that stopped past its first stage, or
  is past its verification without its close, again; the queue's own take never sends it.
- **A job past its verification without its close goes on from the verification,** whether it ended, stopped or
  failed there. Its checkouts were given back, so nothing says the branch still holds the commit its review
  permitted: the verification is run again, and its pass hands the close over.
- **The new job opens on the stage the stopped one stood at,** or, where that stood within a fork, on the node
  that forked it. Its row takes the stopped job's plan, stage, parts,
  finding, live checks and each node's `loops`, with the round at 1, and its `resumedFrom` names that job. It runs
  in the item's checkouts on the same job branch, so what was committed is there, and the stopped job's handoff
  stands ahead of its prompt.
- **A stage that goes on is given what a stage handed over is.** An implementation is given the investigation's
  finding, or the word that the plan is missing where there is none; a verification the account of the stage before
  it (「The words」), read off the records of every job along the `resumedFrom` chain, the finding as the plan, what
  the orderer said of the stopped job's work, and the change so far. Both are followed by the words of a stage that
  goes on from where a stopped job left off, then the request the stage's step ends with. The investigation is not
  done again.
- **A verification of a resumed job reads the verdicts of the jobs before it,** along the same `resumedFrom` chain
  (「The sends the review asks for」): the latest verdict of the stage is the last verdict whichever job wrote it.
- **A stage that goes on is given, between the words that it goes on and the request the stage's step ends with,
  the sendings back its earlier jobs left unmended,** so it mends what was sent back before it says its step is
  done; the stage the verifier rules on reads the record to judge and is handed none.
  - **Which stand owed:** the `rejection` and `correction` entries that come after the last point the joined
    record went on to a later stage — a `pass`, or a `report` labelled `ran_on` — or from its start where it
    holds neither, in the order they came. A `correction` labelled `corrects` `report` only rewrote a report and
    is no sending back.
  - **How they are read:** along the `resumedFrom` chain back to the first job, oldest first, each job's record
    read by its own `ref`, so a job that stopped before its own report still hands on what its earlier jobs
    owed. Nothing where this job took none up, or nothing stands owed.
  - **How each is told:** in the words it first went out on — a `rejection` labelled `check` in the rejection
    ask, one also labelled `uncommitted` in the uncommitted ask, a `rejection` without `check` (the verifier's)
    as its body whole, and a `correction` in the correction ask.
- **The seat is the stage's seat as the item's labels name it now.** Changing the stage's `agent-<stage>` or
  `model-<stage>` label before the call resumes the stage on another seat.
- **The record opens with an entry of its own,** which names the stopped job, the stage and the plan.

## The record

- **Every move is an entry of the item's review in the job service** (the job service's `docs/api.md`,
  「Reviews」), written by agency once the writing that carries the move out has moved the job's row — a verdict
  the store refused leaves no entry and no task move behind, and the same verdict made again counts once —, its
  `ref` `job:<jobId>`, its stage the stage's number or none for the final report, and its round:
  - `opened` as the job is launched, naming the stages;
  - `plan` where the investigation divided the work, naming each part under the investigation's stage;
  - `report` for each report, the worker's words whole; where a stage ran on to the next unexamined its label
    `ran_on` says so, and where the job held checkouts the commit each one stood at as the report was written
    stands under `head.<repository>`, one label per repository;
  - `question` and `answer` for each question and its answer, an answer that stands beside the report before it
    labelled `beside`;
  - `rejection` for each sending back, holding its words;
  - `pass` for each check passed, its label `check` naming it;
  - `escalation` and `ruling` for the work put to the owner and the owner's word; the answer to a blocked word is
    a `ruling` under the label `blocked`;
  - `accepted` as the job's work is taken whole, before the job ends.
- **A report says how long each stage took.** Below its words stands a line per stage the job's time was counted
  on: the time from its first send to its last, its target (the `overrunLimits` kind named by its node), the
  model, the checks, the testbed's line, other commands, other waiting and the wait before it began; a stage past
  `far_over` times its target names its largest part. The section is written anew with every report, and a reading
  that fails leaves the report without it.
- **A label's value is one string, and what the review holds per repository or per step is written under a key of
  its own.** The job service keeps an entry's labels as the caller's metadata of strings (its `docs/api.md`,
  「Reviews」) and refuses an entry whose label value is anything else, so a record entry carrying a structure
  would leave the move it records with no entry at all.
- **Every move is a note in the job's own log too,** one line in English with a `jobReview` object in its
  metadata: the move's `code`, the `stage` and `round` it was made at (`stage` null for the final report), and its
  `actor` (`supervisor`, `owner`, `verifier` or `agency`), so a screen words it by the code. The codes are `handed`
  and `answer-handed` (the report or the answer handed to the supervisor for its check), `verifier-handed`,
  `retold`, `raised` and `gave-up` (a check long waited, told again, raised to the owner, and the checkout given
  up), `asked`, `corrected`, `rejected`, `verifier-rejected` and `rejected-open` (files outside a commit),
  `passed` (the supervisor's, the owner's, or agency's own where it passes the report), `verifier-passed`,
  `ran-on` (a stage that went on with no examination), `escalated` and `ruled` (the work put to the owner and
  the owner's word), and `close-handed`.
- **An entry that could not be written is said in the job's log** and stops nothing.
- **The rejections are counted twice:** the job keeps its own, which the `escalate` ceiling reads and one verdict
  raises once however many steps it names, and the item answers every rejection of its review, which the console
  shows as a badge on the item's row. Neither bounds a loop: a `fail` edge is bounded by its own count, kept on its
  check node.

## The job's end

- **Once the last report passes, the job ends `ended`** with that report as its report, and its end is told to
  the orderer as `job-ended` (`docs/api.md`, 「assignments and jobs」): its assignment released, its slot given
  back, its lease kept for the item's close. The notice names that report as the one the review passed and the
  item it stands on, and carries none of its words; `job_reviews` or the item reads it. Where the job keeps checks
  owed once the change is live, the notice's line names them, `Job#N done; checks owed once it is live: a; b`, in
  the order the stages ran and each once, and no review is asked of them. The supervisor closes the item as the
  notice's next step says.
- **A job's end takes back the permission it did not use.** As the end is delivered, before its lease is given
  back, agency reads the item's record of closes and moves each entry still `open` or `testing` out of it, one
  call per entry under the ordinary caller, which cannot touch an entry waiting for its batch deployment. A
  permission the job never merged on would otherwise leave the item reading as closing with no job to close it,
  and let a job raised again close on a commit its own review never examined. A move the service refuses is
  said in the job's log and the end goes on.
- **A blocked word's question still open as its job ends is withdrawn.**
- **A job that ends any other way** — stopped, failed, blocked — ends with its review left as it stood on the
  item, and its notice carries its report whole, since no check examined it.
