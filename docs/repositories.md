# Repositories

A repository is where executing work happens: a code tree with its checkouts, and what is that code
tree's own to hand a run working in it. It is a place, never an agent (`docs/agents.md`, 「Two axes」):
no repository owns a role, a session or a program, and any role may run in any repository's path. How a
repository runs several jobs at once is `docs/worker-slots.md`; what a job holds outside its sends — the
preamble, the workbench, the dev server — is `docs/worker-bench.md`.

## What a repository row holds

- **One row of the `repositories` table a repository,** its whole declaration:
  - **its name,** the key every reader finds it by, the small alphabet a URL, a unit's name and a lock
    file's take without quoting (`policy/workers.toml`); and **its label**, what a screen shows it as;
  - **its owner,** the login account it belongs to, or the organisation unit it belongs to (「An
    organisation's repository」), or neither for the platform's;
  - **its path,** the base checkout, the directory its jobs work in, which every add names: agency makes no
    checkout and no directory for a repository; and **its node,** where the base checkout stands on a work
    node that takes jobs rather than here (`docs/work-nodes.md`, 「Which nodes take jobs」);
  - **its node checkouts,** the checkouts it keeps on the work nodes that take jobs, set as one list
    (`docs/worker-slots.md`, 「Checkouts on the nodes」); the checkouts its jobs work in on this machine are
    made one for each launch and are no setting (`docs/worker-slots.md`, 「A checkout for every launch」);
  - **its prefix documents,** the paths of the documents a run's prefix carries in this repository, in
    order (`docs/worker-bench.md`, 「Prefix documents」);
  - **its preamble,** the owner's text that stands before every job's prompt in this repository
    (`docs/worker-bench.md`, 「Preamble」);
  - **its rules,** the repository's own rules a run in it is given after the worker line's standing rules,
    from the prompt folder its row names under `prompts/agents/` or none;
  - **its dev command,** the one line its jobs' dev server is started with (`docs/worker-bench.md`, 「Dev
    server」);
  - **its pinned model,** a provider and one model of it, or none (「A pinned model」 below), with the
    sampling a run on a pinned registration is sent: the supervisors' generation settings by the same names
    and bounds, less the answer ceiling, each held or left out; one left out is the engine's own default,
    which agency neither sets nor reads (`docs/own-llm.md`);
  - **whether it is an umbrella,** off unless set: a folder that holds other repositories' checkouts below it,
    whose own tree its jobs never write and whose job does its work in the checkouts lent to it
    (`docs/worker-slots.md`, 「An umbrella repository」);
  - **whether it takes host work,** off unless set: the one repository an item naming no repository goes to,
    one row at most marked, which is one added with no directory where host jobs are to start in an empty
    folder each (`docs/worker-slots.md`, 「Host work」);
  - **its downgrade heal,** on unless the owner turns it off, whether a job that fell to a lower model is
    launched on its own model again (`docs/cache-fallback.md`, 「A repository the owner keeps on its fallen
    model」).
- **A repository's owner moves with a change,** its body naming `ownerAccount` or `ownerUnit` as an add names them
  (`docs/api.md`, 「Who a caller acts for」): the owner files the platform's repositories under his own account so,
  and back.
- **Every repository is a row alike,** the platform's own services and the owner's other repositories —
  one kept outside the platform's tree among them. Nothing is built in: the operations repository is a row
  like any other.
- **A repository is added, changed and removed on the console's repository tab**, a unit's on the organisation
  screen as well (「An organisation's repository」), or through the repository
  routes (`docs/api.md`, 「repositories, prefix-checks and room-holdings」), with no restart; a removal is the
  owner's alone and takes two calls (「Removing a repository」). From a shell, `bmo repository add <name> --path
  <base checkout>` adds one — `--label` names what the console and the agent list show it by, and `--umbrella`
  marks it an umbrella — and `bmo repository remove <name>` takes one away; each asks the same route and prints
  what it wrote or the route's refusal, and the checkout and the deploy tree on disk stand as they were.
  `bmo repository list`, `show <name>` and `set <name> --set field=value` read and change them. A supervisor's
  session runs these with its session token, holding no control token.
- **A repository keeps no log of its own.** It is a place, so what ran in it is its jobs' runs, each with its
  own log; its jobs are listed by repository, newest first, and a screen shows the log of its job going, else
  of its latest.

## Who may add and change a repository

- **A setting of the delegation chain,** the kind `repositories.manage`: a flag, `nearest`, on by default,
  held at the platform's link, a unit's and a person's, with rules; a head writes a unit's and a person's.
  Agency declares it as its server stands (`docs/prompt-layers.md`, 「The settings agency declares」).
- **A member's add and change of a repository need it,** resolved for them afresh: off, every add and change
  they ask is refused 403 `repositories-withheld`, whatever their console section grants. Where the account
  service does not answer, the change is refused 503 `access-unchecked`. The owner's and the deployment's own
  calls are bound by none of it. A removal is no member's, whatever the chain says (「Removing a repository」).
- **A supervisor's session adds a repository for its account.** A run's session token adds one only where it is
  the token of a supervisor of an account; any other, a job's or a seat's among them, is refused 403
  `addition-withheld`. The add acts for that account, needs `repositories.manage` as its own add does, and files
  the row under it, so work is filed on the repository at once. It names the repository's name, path, label and
  umbrella alone. Its path, links followed, stands on the account's own ground (`docs/account-isolation.md`,
  「Every other account reaches its own ground」), else 403 `path-outside-ground`; a platform administrator's
  account names any path.
- **A supervisor's session changes its account's repositories.** The same token changes one as that account's
  change in the console is judged, naming `path`, `label`, `umbrella`, `preamble` and `rules` alone, a path
  judged as the add's. Every other field is the console's, `devCommand` and `prefixDocuments` among them, since
  agency runs the one and reads the other as its own user, outside the account's isolation.

## Removing a repository

- **A removal cannot be undone,** since the row holds the repository's whole declaration, so it is the owner's
  alone and goes through a confirmed step of two calls.
- **Only the owner removes a repository:** the console's call as a person who may change it, a run whose session
  record holds the capability `repositories.remove`, and the deployment's own call carrying no person's key.
  `repositories.remove` is one of the capabilities that operate the platform, written into the record of a
  supervisor of a platform administrator's account alone (`docs/supervisors.md`), so those supervisors hold it and
  no other person's supervisor and no job does. A record keeps what was true when it was issued,
  so the removal reads the holder's standing again as well: a supervisor whose record would be given the
  capability now, its tool limit naming it where it names any, removes though its running program's record was
  issued without it. Any other run is refused 403 `removal-withheld`, the refusal naming
  who may remove it and the step to take instead. The console's call is the person its key names, never the role
  the console names (`docs/api.md`, 「Who a caller acts for」): a person the relations answer `admin` on the
  platform, and any other is refused 403 `removal-withheld`, the owner of the repository among them. That call is
  judged as a change of the row as well, on the relations, which give a platform administrator every account's
  rows; one of a unit they do not head is refused; the platform's supervisors and the deployment's own call remove
  any.
- **The first call removes nothing.** It answers what the removal would take, the repository and every checkout
  of it, base, support and node, each with its path, node and the job holding it, together with a confirmation
  token and when the token lapses, ten minutes on (`policy/workers.toml`).
- **The second call names the token** and removes the repository, its node checkouts' rows, its support
  checkouts' with it and the base prompt it chooses under its checkout key. The token is used once and
  stands for one repository, one caller and the checkouts the first call listed: a token that is unknown,
  lapsed, another repository's or another caller's, or one whose checkouts have changed since, is refused
  409 `confirmation-mismatch`, and the caller starts again with a first call.
- **A job holding one of its checkouts refuses either call** 409 `conflict`, naming the checkout.
- **An account or an organisation unit removed for good** takes its repositories without this step, since that
  removal is a platform administrator's alone and its count answers first what it takes (「An organisation's
  repository」).

## An organisation's repository

- **A repository may belong to an organisation unit in place of an account.** A head of the unit adds one
  naming `ownerUnit` where `repositories.manage` resolves true for the unit, and changes it; the owner adds and
  changes any, and removes it as he removes any (「Removing a repository」). A head is the person the chain answers the unit's link of `repositories.manage`
  to, which it answers its writers alone. Heading the unit is the whole of it: no console section is asked
  (`docs/api.md`, 「Who a caller acts for」), so a head sets every field of the unit's repository from the
  console's organisation screen as the owner does from the repository tab.
- **Only the people of its path work on it:** a holder's work stands on it only where the holder is a person
  whose chain runs through the unit, read off the chain afresh, so no other account's agents and no work of no
  account there; anything else is refused 403 `foreign-repository` as every crossing of sides is
  (`docs/api.md`, 「A repository takes the work of its own side alone」).
- **An account or a unit removed for good takes the repositories filed under it** as a removal takes one, its node
  and support checkouts' rows with it, and is refused while a job holds a checkout of one (`docs/api.md`, 「owners
  and organisation units removed for good」).

## What a run in a repository is handed

- **A run working in a repository's checkout is handed the repository's own,** whatever its role:
  - its system prompt opens on the platform's harness opening and the role's prompt, then the worker line's
    standing rules, the repository's rules and its prefix documents, each headed by its path;
  - a job's prompt carries, under the item's title, the repository's preamble under agency's header naming
    the job's checkout, its workbench and its dev server (`docs/worker-bench.md`, 「Preamble」), then the
    item.
- **What the repository's system prompt holds is part of the prefix,** so a changed prefix document or rule
  moves the prefix of every session kept at that path, and the next run there opens a new session
  (`docs/sessions.md`, 「A role's session」). The preamble is no part of it: it stands in the job's prompt,
  so a changed preamble reaches the next job's prompt and folds no session.
- **A run whose path is no repository's** — a worker ask in a supervisor's scratch folder, a search, a
  translation — is handed nothing of a repository.

## A job

- **A job is one run of an item in a repository.** The item names the repository its work belongs to. The plan's
  stages run as the scout, the coder and the verifier (`policy/job-review.toml`); an item may name another agent
  or model for a stage, and its `role` label is checked but no longer chooses a stage's role. A job whose plan
  names no stage runs as `worker` (`docs/agent-roles.md`, 「The coder role」).
- **A job goes out when an agent of its role is free** (`docs/role-slots.md`) and the machine has room; it
  is handed a checkout of its own whatever else runs in its repository (`docs/worker-slots.md`, 「A checkout
  for every launch」). Jobs on three repositories, or three jobs on one, whose role has two agents switched on
  run two at a time, each in a checkout of its own on its agent's provider and model; the third waits for an
  agent.
- **It runs on the road of the agent its item names, or its launch takes for its model,** and on no other
  agent's (「An agent an item names」 below): that agent's provider, model and effort, let in on that agent
  alone, on the first road of that agent's list that can take it (`docs/role-agents.md`,
  「Which agent a run takes」, 「An agent's roads」).
- **It goes on in a kept session** where one is valid for its role at that checkout on that provider and
  model, under the role's session policy (`docs/sessions.md`, 「A role's session」), and its runner may hand
  the session over as the job ends.
- **A job whose work spans repositories** is one item whose label `repositories` names them, comma-separated,
  filed to the repository it runs in, an umbrella where the work has no home of its own
  (`docs/worker-slots.md`, 「An umbrella repository」). Its launch lends it a checkout of each other repository
  named before its first send, waiting for them as it waits for its seat, and it keeps them through its review
  (`docs/worker-slots.md`, 「A checkout lent to a job」, 「Loans across a job's review」).
- **Its checkout, its branch and its landing** are `docs/worker-slots.md`'s; its workbench and dev server
  are `docs/worker-bench.md`'s.

## An agent an item names

- **Every job's first stage runs as the scout unless the item names its own agent or model.** The plan's stages
  run as the scout, the coder and the verifier (`policy/job-review.toml`). The label `agent=<name>` names an agent
  of any role as the agency registers it (`docs/role-agents.md`); `model=<model>` names a model. The item's own
  `agent` and `model` name the investigation stage alone; the `role` label is still checked but no longer chooses
  the run's role, which is the stage's. The supervisor that files the item names them, and may change them before
  it launches it, choosing from what it has learned of the work and of its agents, unless the owner named them
  himself. The agent it names is one the launch may take, as a candidate for a model is, and an agent on another
  account's seat is refused 422 `seat-refused` (`docs/role-agents.md`, 「Which agent a run takes」). The job runs
  as its agent's role, goes out on that agent's road — its provider, model and effort — and is let in on that
  agent alone, waiting for it however long none of its roads can answer, never on another agent of the role and
  never on a road the agent does not hold: the first of its roads that can take it, a later one only where those
  above cannot answer for a clear reason (`docs/role-agents.md`, 「An agent's roads」). Its slot ask belongs to
  that agent's account (`docs/role-slots.md`, 「Accounts」) and its run stands on that agent's home node
  (`docs/role-agents.md`, 「What an agent is」). An agent the supervisor or the owner named pins its stage; one the
  system wrote on the item does not, and such a stage leaves it for a free one while another job holds it
  (`docs/job-review.md`, 「A stage moved to another seat」). Where the named agent moves to another role or to an
  account the ask cannot belong to, the job is ended failed at once with that reason in its report, and never left
  waiting in `starting` on a seat that can never open. Where it leaves the register or is switched off once the job
  is under way, the stage that names it moves to a seat of its role that can work now, on the model it ran on, or
  waits for its supervisor to give it one where none can, and the job goes on (`docs/job-review.md`, 「A stage moved
  to another seat」); a launch naming an agent the register does not hold is refused 422 `unknown-agent` before any
  job starts.
- **Each stage runs as its role, and may name its own agent and model.** The labels `agent-<stage>` and
  `model-<stage>`, the stage's `key` in `policy/job-review.toml`, name that stage's seat (only a node that holds
  a seat has them: not a `review`, `tool` or `join` node): an agent over a model,
  and a stage naming neither running on a free agent of its role. Where the investigation divided the work into
  parts, `agent-implementation` and `model-implementation` name the seat of every part's implementation, and
  `agent-verification` and `model-verification` the one verification after them (`docs/job-review.md`, 「Parts」). A stage naming an agent of another role runs as
  that agent's role; a stage naming a model alone takes an agent of that stage's role on it, the first free by
  name. The first stage's seat is taken at the launch, the seat of the stage a resumed job goes on from where the launch resumes a stopped job (`docs/job-review.md`, 「A stopped job resumed」); each later stage's as its send goes out, the stage before
  giving its seat back when the role or road differs, and the send opening a fresh session on the handoff. A
  stage naming neither agent nor model writes no agent on the job: its send asks the line for a free seat of the
  stage's role at its start, and the seat it is let in on, with the provider and model it goes out on, is written
  on the job as its agent for that stage (`docs/role-agents.md`, 「Which agent a run takes」). An `agent-<stage>`
  label pins its stage only where a person or a supervisor wrote it (`docs/job-review.md`, 「A stage moved to another
  seat」). A stage's agent must stand where the job's checkout does, since the run works in that checkout
  (`docs/role-agents.md`, 「What an agent is」). An agent that names no road follows the road of the supervisor that
  ordered the job, which asks it (`docs/role-agents.md`, 「An agent that follows its asker」).
- **A name agency does not hold is refused as it is set.** The job service refuses an item filed, or an
  `agent`, `role` or `model` label changed, naming an agent, a role or a model agency does not hold, from the
  values agency publishes to it (`docs/agent-control.md`, 「A label agency does not hold is refused as it is
  set」); what changes after the label was set is told to the item's orderer at once.
- **An `agent` label stands over a `model` label.** Where an item carries both, the agent it names is the job's
  and the `model` label is not read.
- **A model an item names is taken at the launch.** The `model` label names the model as an agent's road names
  it, `claude-opus-5`, or with its provider before it, `claude-code/claude-opus-5`; the role is the first stage's
  role. The launch takes the first agent by name of that role, switched on, of the account the item is for — its
  `account` label's, else its `account` field's, else its ordering supervisor's owner's — whose road runs that
  model, free and able to work (`docs/role-agents.md`, 「A seat at rest」); the choice and the job's writing are one
  step, so two launches at once take two different agents (`docs/role-agents.md`, 「Which agent a run takes」). The
  agent taken is the job's as if the item had named it: nothing about its agent, role or road changes after the
  launch, except where the owner moves a stage of the running job with a supervisor's `move_job` (`docs/api.md`,
  「assignments and jobs」).
- **A running job holds fixed what its launch read of its item.** Agency has the job service hold fixed, on the
  item's lease (bmo-job's `docs/api.md`, "While leased"), the labels `agent`, `role`, `model`, `repositories`
  and every stage's `agent-<stage>` and `model-<stage>`, the item's `assigneeName`, the repository its job runs
  in, and its `scope`, the room the job answers to, with a reason naming the job and the agent its first stage
  runs on (`docs/api.md`, 「assignments and jobs」). A change of any of them while the job is `starting`,
  `running` or `reviewing` is refused by the job service with that reason, and the supervisor makes it once the
  job is stopped, for the item's next launch. The one change a running job admits is the owner's move of one
  stage's seat, `POST /job-moves` (`docs/api.md`, 「assignments and jobs」): agency judges the seat as a launch
  judges it, rewrites the seats the job kept from its launch for that stage and the item's `agent-<stage>` and
  `model-<stage>` labels, letting those two keys go from its own lease for the write and holding them fixed
  again after it, so the stage goes on at the new seat, at once where it is under way (`docs/job-review.md`, 「A stage moved to another seat」). The item's words, its title and brief, are the work rather than
  the conditions it runs under and are not held. Every screen and answer that names a running job's agent names
  the job's own `agentName`, the agent of the stage under way, never the item's label.
- **A model no seat runs is let go.** A model a running job's stage names, or one the job keeps from a seat it
  was let in on or a road of its agent it moved onto, whose agents in the stage's role are all switched off, at
  rest or of another account than the launch was for — none following its asker — is never taken up by the line.
  The stage then runs as its role, a free agent of it on that agent's own road, rather than waiting for that model
  for good; the journal says so for the job. A model no agent of the role stands on at all is walked as it is
  named. A job taking a seat again after a pause, or off a seat that is gone, holds its model as
  `docs/job-review.md`, 「The owner's word」 and 「A stage moved to another seat」, say.
- **A row or a role that cannot be read is an error, never a default.** The job's kept stage seats and taken seats,
  its launch account, its item's model, its orderer and the role's seats are read before a send goes out; one that
  cannot be read ends the send or the launch naming the job and the column, and a job is never launched on the
  deployment's own account, taken to run a model, or judged to follow no road in its place. A row that names
  nothing names none, as before.
- **A launch whose agent is busy is refused** 409 `agent-busy` at once, its sentence naming the rule, one run
  at work for each agent, and the agent with what it carries at work; nothing queues it to start later. A launch
  taking its agent by model or role also passes over a seat that cannot work now (`docs/role-agents.md`,
  「A seat at rest」), and where no candidate is left it is refused the same way, naming each with what it carries,
  or as resting or unusable now. The launch reads the agent free or busy as the queue's standing
  and the idle agent's notice read it, from the same rows. An
  agent whose every job waits — under review, resting on its own background work or in a shell command of its send
  — is free, and the launch goes through (`docs/role-agents.md`, 「When an agent is busy」). A busy
  agent's next job is launched once that agent, or for a model any candidate, can take it: the free seat asks its
  supervisor and launches on the answer (`docs/agent-control.md`, 「A free seat asks for the top item of its
  place」), or the supervisor names the seat and launches it itself.
- **A model with no candidate is refused** 422 `no-candidate`, at the filing (`docs/api.md`,
  「assignments and jobs」) and at the launch alike, its sentence naming the role, the model and the role's agents
  with their roads; the item is never launched on another agent in its place, and its orderer is told
  (`item-no-candidate`, `docs/agent-control.md`, 「An item's change is told to its orderer」). The sentence says
  what holds: where no agent of the role runs the model, that no agent runs it; where agents of the role run it
  and none is one the launch may take, each of them with why it is not taken, switched off or filed under an
  account or a unit the launch may not take, so a refusal never says no agent runs a model that a listed agent
  stands on.
- **A launch whose item names neither an agent nor a model takes a free agent of the first stage's role.** The
  first stage runs as the scout, so an item naming nothing starts on a free scout agent; where no free agent of
  that role stands that the launch may take, an item of the global queue `todo` is refused 422 `agent-unnamed`, an
  `agent` or a `model` label that is `auto` or empty alike, with the agents of the role and the item's orderer told once
  (`docs/agent-control.md`, 「An item's change is told to its orderer」). An agent that names no road of its own
  follows the road of the supervisor that ordered the job; where that supervisor names no road, the launch is
  refused 422 `agent-names-no-road` with the agent's name. An agent the agency does not register refuses the
  launch 422 `unknown-agent` with the label's text.
- **A project's item takes its project's seats alone** (`docs/role-agents.md`, 「The place a seat belongs to」).
  Where the project's queue holds no seat of the role, a launch whose item names neither an agent nor a model is
  refused 422 `no-seat-in-place`, and the item's orderer is told.
- **A role an item names** with its label `role=<name>` must be a role the store holds, and one it does not
  hold refuses the launch 422 `unknown-role` with the label's text. The label no longer chooses a stage's role,
  which the plan's stages give; it is checked alone.
- **What chose a job's provider and model is its agent,** named by its item, taken for its item's model, or taken
  by the stage's role, which the job says (`chosenBy`, `docs/api.md`, 「assignments and jobs」).

## A pinned model

- **A repository may pin a model:** a provider and one model of it — a model the Claude CLI's catalogue
  names on Claude Code, a member of a provider's own road, or an offered registration on the registry's
  provider (`docs/provider-order.md`, 「Models a provider holds」).
- **A pin carries the runs in the repository that name no agent,** a word said at its checkout among them,
  whatever role they run as: the run goes out on the pinned provider and model, let in on an agent of its role
  that stands on that road alone, at the effort that agent names. A pin no agent of the role stands on refuses
  the run's slot with the roads the role's agents hold (`docs/role-agents.md`, 「Which agent a run takes」). A
  job goes out on its agent's road, so no pin carries a job.
- **A pinned model that is unavailable makes the repository's work wait.** Where the pinned provider has no
  quota, cannot answer now, or the pinned registration's engine is down, the run is
  held with the reason and goes out once the pin can answer again; it never falls back to another
  provider or model.
- **A pinned run still holds a slot of its role,** the agent on the pinned road it is let in on.
- **The pin is set and cleared on the repository's row;** the next run reads it.

## The words said to a repository

- **A supervisor's worker ask** runs a `worker` run in the folder it names, the asking supervisor's scratch
  folder where it names none; a run in a repository's checkout is handed that repository's own
  (`docs/tools.md`, 「The worker ask」). It takes a slot of the worker role,
  and a repository's checkout like a job, and waits for both however long it takes.
- **A person typing into a run's pane** speaks to that run while it stands.
- **A word said to the worker** goes by the repository, `POST /repositories/{repositoryName}/words`: into the
  job's send going in one of its checkouts where the provider takes it, and otherwise a send of its own on
  the session the worker role keeps at the checkout, under the checkout's lock and the worker-words clock
  (`docs/agent-control.md`, 「Words said to a worker」). It is the owner's alone, and the words and their
  answer stand in the worker's log.
