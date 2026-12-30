# A role's agents

A role says what a kind of work is: its prompt, its tools, its skills, its line and how its sessions are kept.
An agent is one seat of a role: a row that names its role and the one road its runs go out on. This document
states what an agent holds, how a run comes to an agent, and how the agents are changed. What a role itself
holds is `docs/agent-roles.md`; how a run waits for its slot is `docs/role-slots.md`.

## What an agent is

- **An agent is one seat of one role.** A run of a role is let in on one agent of that role and on no other
  thing: the agent it is let in on is the seat it holds, and an agent busy with one run takes no other
  (「When an agent is busy」 below). A role with three agents has three of its runs at work at once, and a role
  with none runs nothing.
- **An agent has a home node.** Its runs go out there: the machine that carries the session of the agent, chosen by
  whoever may change the agent from the nodes it may be placed on. A named home is a hub node the node service keeps
  (docs/person-nodes.md, 「Which node is a person's」). None leaves the run where its account's own node or its job's
  worker places it. Its session stands on this machine and its work on a node its owner owns
  (docs/account-isolation.md, 「The scope」): this machine's own space for an agent of no account, the account's
  isolation node and PC for an agent of any account, a platform administrator's among them. A run that nothing
  places on a node of its owner's own — an agent of a unit with no home, or of an account that stands no `admin` on
  the platform — is refused before it starts, `foreign-machine`, naming the agent and its owner, so no agent does
  its work on a node its owner does not own. An agent stands only on an owned node its account is among the owners
  of, whoever writes its home, a platform administrator's call included: a person's agent on a node its account is
  designated onto, an agent of a platform administrator's on a node that account owns, this machine's among them. A
  shared node, one no account's record and no unit's names, takes no agent until the agent's account is designated onto it (docs/person-nodes.md, 「Shared nodes and owned nodes」). A
  node lends its place and no more: it neither owns the agent nor judges what the agent may run, and a place that
  cannot be given ends the run with the reason rather than leaving it to wait.
- **An agent's road is fixed.** It names one provider, one model of it and the effort, thinking, advisor
  and subagent model its runs go out with there. Its runs go out on that road and never on another: an agent whose provider cannot answer
  now, or has no quota, takes no run until it can, and no run of its moves to another provider. An agent that
  follows its asker is the one exception (「An agent that follows its asker」 below).
- **An agent that names no road follows the supervisor that asks it.** Its run goes out on the asking
  supervisor's own provider, model and effort as they stand when it is asked; it takes no run that names no
  road and that no supervisor asked. It also takes a run whose ask names a road no agent of its role stands
  on — an item's model, a repository's pin — on that road. A role all of whose agents name no road refuses
  a run that names no road and that no supervisor asks, with why. The coder's agents are seeded so
  (`docs/role-slots.md`, 「A role that follows its supervisor」).
- **A role holds no order, no cap and no forced provider, and its agents stand in no order of priority.** How
  many of a role's runs go at once is the number of its agents that are switched on, and which road a run takes
  is its agent's. Which agent does a job's work is named by the supervisor that orders it, or, where its item
  names a model and a role instead, taken by the agency at the launch from that role's free agents on that model
  (「Which agent a run takes」).
- **A seat is always one person's** (`STRUCTURE.md`, 「Accounts, companies and units」): `ownerAccount`, the id of
  the login account whose seat it is. A run is let in only on the agents of its own account, the account of the
  supervisor that asks it, so one account's runs never take another account's seat, and an account's settings of
  a role are its own agents' prompts, bundles and skills laid over the role's preset. The platform's agents are
  the seats of no account and no unit: a run of the deployment's own, of no account, takes them alone, and no
  person's run takes them. The role itself, its preset, is the deployment's.
- **A declaration is no seat.** A row marked `declared` is the platform's word for a role, the settings and the
  road the agents people are given of it start from (「The agents an account is given」): it names no owner, takes
  no run and is taken by no launch, whatever its road.
- **Every start declares the roles that hold no declaration.** The store's settling gives each one
  `platform-<role>`, made of the role's first switched-on agent of no owner, and files no row under an account
  (`docs/store.md`, 「Its seeds」).

## What an agent row holds

- **Kept in agency's store,** the `role_agents` table (`docs/store.md`), one row an agent:
  - **its owner,** `ownerAccount`, the login account whose seat it is; a declaration names none, or the unit that
    declares it as `ownerUnit`, and never both;
  - **whether it is a declaration,** `declared`, and for a declaration whether the people given an agent of it may
    change that agent, `editable`, on by default; an agent given of a declaration names it as `declaredFrom`;
  - **the service that brought it,** `declaredBy`, none for a row of a person or a link: a declaration a service
    brings, and the seats given of it, are that service's to make, change and remove (「The agents an account is
    given」 below);
  - **the seat it was copied of,** `copiedFrom`, none for an agent that is no copy (「A seat copied into a
    place」 below);
  - **what a copy holds as its project's own,** `overrides`, the names of the settings the project set for the copy
    itself, and whether it is ending, `ending`: its source is gone, so it is kept off until its work ends and then
    removed (「A seat copied into a place」 below);
  - **its name,** its key, kebab-case and fixed once the agent is added, which every reference names it by: an
    item's `agent=` label, a run's record, a session, a log; an agent added with no name is named after its role
    and a number, `coder-01`;
  - **its label,** the name a screen, a listing and a person show it by and call it by. A label holds any
    characters a person reads, a slash among them, up to 64, and is changed like any other field
    (`role-agent set <key> --set label=…`), so renaming an agent breaks no reference. An agent written with no
    label — added with none, or set to null — is given its role's label, numbered from 2 where another agent of
    the same owner and place already reads so (`Coder`, `Coder 2`), so every agent stands by a name a person gave or its
    role gave, never by its key alone. No two agents of one owner in one place are shown alike, a
    seat of no place counted with the global place: a label another such agent is shown by, or that is another's key, and a key another agent is shown by, is refused, case
    aside, naming that agent and the step past it. A run names an agent by its key or by its label: an item's
    `agent=` label naming no key is read as a label among the agents whose seats its launch may take, case aside,
    those of the launch's own place before any other (「Which agent a run takes」); a label two of them read alike
    names neither and is refused;
  - **its role,** one the store holds;
  - **its roads,** `roads`, an ordered list, each a road: `provider`, `account` where the provider holds logins,
    `model`, `effort`, `thinking` (`on`, `off` or the provider's own), `thinkingBudget` (the most tokens its
    thinking may spend where the provider's program reads a cap; `docs/provider-order.md`, 「Effort and
    thinking」), `answerTokens`, `advisor` (the model
    its program may consult, or none; `docs/provider-order.md`, 「The advisor」) and `subagentModel` (the model its
    subagents run on, or none; `docs/provider-order.md`, 「The subagent model」), each where it is set; none where
    it follows its asker alone (「An agent's roads」 below). The first road's fields stand on the agent as
    `provider`, `account`, `model`, `effort`, `thinking`, `thinkingBudget`, `answerTokens`, `advisor` and
    `subagentModel` for a reader that reads one road;
  - **whether it follows its asker,** `followsAsker`: true or false, or none where its role's setting stands
    (「An agent that follows its asker」 below);
  - **whether it is switched on,** `enabled`; an agent switched off takes no run and counts for nothing;
  - **the place it takes work of its own from,** `place`: one queue's name, the global `todo` or one project's
    `project-<number>`, and never several (「The place a seat belongs to」 below). None for a seat of no place, which
    asks for nothing and is let in on a run that names it by its key and on no other;
  - **whether it rests,** `rest`, true where none is set: a seat at rest asks for no item of its own and still
    takes a run named for it (「A seat at rest」 below);
  - **whether its kept session is kept warm** between runs, `keepsCache`: the session its last answered run
    kept is pinged before its cache cools, so its next run there resumes it warm
    (`docs/keepalive-schedule.md`, 「An agent's kept session」);
  - **whether its runs keep their sessions,** `sessions`, `keep` or `fresh` (`docs/agent-roles.md`, 「A
    role's sessions」); an agent added with none named keeps them;
  - **its compaction threshold,** `foldRatio`, the share of its model's window a run's session may fill
    before it is folded; where it sets none, the ratio its provider declares;
  - **what it lays over its role's preset,** each none where the role's own stands: `prompt`, which then
    stands in place of the role's prompt; `providerPrompts`, by provider, the text that stands in place of
    the role's provider prompt, an empty one giving that provider's runs none (a provider it does not name
    follows the role); `bundles`, which then are the bundles its runs are given in place
    of the role's; and `skills`, the names of the skills its runs carry in place of the role's.
- **A role's preset is the default of every agent of it.** A run reads its agent first and its role for
  whatever the agent leaves unset, so an agent that sets nothing runs exactly as its role says.

## An agent that follows its asker

- **An agent may follow the supervisor that asks its run while it names a road of its own.** A run of it that a
  supervisor asks goes out on that supervisor's own provider, model and effort as they stand when it is asked, as
  an agent that names no road does; the agent's own roads follow the asker's, and the run goes out on them where
  no supervisor asked, where the asking supervisor names no road, or where none of that supervisor's roads can
  answer now. The asker's roads are taken first, and only a run they cannot take goes out on the agent's own; an
  agent's road on another login of the asker's model is a road of its own and stays in the list. A
  run let in on the agent's own roads in place of its asker's is logged once as it is let in, naming the road it
  went out on and the asking supervisor, its roads and the sentences they answered.
- **The setting is the role's, and each agent's own stands over it.** A role says whether its agents follow
  their asker, `followsAsker` on the role, false unless set; an agent says it for itself, true or false, or
  none for the role's. An agent that holds no road follows its asker whatever either says.
- **The supervisor a run is asked for is the one its slot names as `askedBy`** (`docs/role-slots.md`, 「Who
  takes a slot」), **or the one a role's session started with no slot names as `askedBy`** (`docs/api.md`,
  「sessions」): a caller that walks a role's seats itself, the research unit among them, reads the role for that
  supervisor and names it on every session it starts. A caller that names none, a unit asking for its own work
  among them, has its run go out on the agent's own road.
- **A research a supervisor asks walks that supervisor's research setting first** (`docs/supervisors.md`, 「The
  road its researches take」); where the setting takes the research agents' own, following is as above.
- **What a run of such an agent goes out with on each send** is the asking supervisor's entry on that
  supervisor's provider and the agent's own entry on any other, so a run that fell back to its own road keeps
  that road's model, effort and thinking.
- **A job of a role whose agents follow their asker** walks the asking supervisor's road first and its agents'
  own roads after it (`docs/repositories.md`, 「A job」).

## An agent's roads

- **An agent holds its roads as one list, in the order a person sets** (`docs/provider-order.md`, 「A row's roads,
  in their order」). Every road of it is checked as it is added — its provider carried and its program carrying the
  role's line, its account one the agent's owner may use, its model one the provider holds — and no road stands
  twice. A row marks the road it runs on now, and a run asks the list from that road round to the end and on from the
  head; a road is asked only where every road before it in that walk cannot take the run for a clear reason, and the
  mark moves to the next road when the run goes out on it. The mark names the road, so a road added, removed or
  moved leaves it on the same road; changing the road it marks changes the mark with it, removing that road
  clears it, and a row with no mark that names a road of its list runs on its first. The answer names the
  mark's position as `roadInUse`.
- **A clear reason is one the road judgement reads before anything goes out** (「Availability: whether a
  provider can answer now」 in `docs/cache-fallback.md`): the owner's switch on the provider off; no credential
  for it on this machine; its balance spent; the road's account closed by the account judgement; its program not
  carrying the run's line; or a block standing on the road whose kind is `access` or `limit`
  (`docs/provider-order.md`, 「A road that fails」). Nothing a run met on its way is one: a send that ended on an
  error, a request the provider refused, an answer that never came, a block of the kind `outage`, `retry-after` or of none, a
  node not heard from, an engine stopped that starts on demand. A road refused for any of these is waited for as
  it always is, never left for the next.
- **Where it applies:** every run let in on the agent — a role's run and a job alike. A run of an agent that
  follows its asker asks the asker's roads, then the agent's. A role's session started with no slot that names
  its seat walks that list too (`docs/api.md`, 「sessions」). A run that names no agent asks every candidate
  agent's first road before any agent's second, and so on down the lists, so a later road is taken only where no
  agent of the role can take the run on an earlier one. Its candidates are the seats it may be let in on alone, of
  its account, its node and its place, so it never walks another owner's seat or login. A supervisor holds a list the same way
  (`docs/supervisors.md`).
- **A job whose item names a model goes out first on its own agent's road for that model,** its login with it,
  where its agent holds one: the role's road for that model is read off its first agent by name, whose login need
  not be the job's own agent's.
- **A job whose stage names no agent takes as its fallbacks the roads of every seat of its role it may be let in
  on,** every seat's first road before any seat's second; where its item names a model, it goes out first on the
  first of those roads on that model.
- **A job goes out on the road its agent runs on now and stays on it to its end,** send after send and through its
  review: the road in use of its agent, the cursor, is the road it sets out on, kept on its row, and the agent's
  next run asks its list from the road in use. A job walks the list once from that road, never round it again. A
  job whose road can no longer answer for a clear reason when its next send is due moves to the next road of the
  list that answers, on the same agent, seat, checkout and item, and the agent's road in use moves with it where
  the road it left was spent; its next session opens on the handoff of the one it left (`docs/sessions.md`, 「The handoff a job's session
  leaves」), so it goes on with the work where that session stopped.
- **A job whose fallback road cannot carry it goes back to the road it set out on, never to its end.** Where the road
  a job moved onto cannot carry its send — its send ends on a question nobody is coming to answer, or its road
  stops answering with no road below it that answers — the job leaves that road and asks the list again from the
  road it set out on, the road it left passed over. Where none answers, it waits for its road, held with the road wait and the
  reason, and goes out on the first road that answers once one opens, on the same agent, seat, checkout and item,
  its next session opening on the handoff of the one it left.
- **A run on a road below the first is never hidden.** A run let in on one logs which road it took and the reason
  each road above it gave. A job that moves onto one says so in a line of its run log and in the handoff note on
  its item, its row names that road's provider, account and model as the road it stands on, and its roads list
  each road a send went out on with why it moved (`docs/api.md`, 「assignments and jobs」).
- **They are added, changed, removed and moved one at a time,** never written whole: `POST
  /role-agents/{name}/roads` adds one at a position, last where none is named; `PATCH
  /role-agents/{name}/roads/{position}` changes one's fields; `DELETE /role-agents/{name}/roads/{position}`
  removes one; `POST /role-agents/{name}/roads/{position}/move` moves one to another position (`docs/api.md`,
  「role-agents」). A member's change of the roads of an agent given of a fixed declaration is refused 403
  `declared-fixed`, and a person's change of their own agent's roads needs the chain's `agency.road-choice`,
  refused 403 `road-choice-withheld` without it. A write of the agent's own `provider`, `account`, `model`, `effort`, `thinking`,
  `thinkingBudget`, `answerTokens`, `advisor` or `subagentModel` changes the first road, and adds it where the list is empty. Each answers the agent
  as it stands, with `runningWork` `run-to-end`: a run already let in keeps the road it went out on, and the list
  holds from the next (`docs/change-branches.md`).

## What a run reads off its agent

- **A run finds its agent by the slot it holds, or by the seat its start named.** A send of a role's session
  takes the seat of the slot its session was started on or, the session having been started with no slot, the
  seat that start named or its road was taken from (`docs/api.md`, 「sessions」), whatever folder it works in, so
  a slot asked with no path still runs as its seat, on its seat's account and node; everything the send reads off
  its agent, below, reads that seat. Any other run takes the seat of the slot request of its role that stands
  active at the folder the run works in — a job's checkout, a worker ask's folder, a place — the newest
  where more than one stands there. A job on a work node names instead the shadow this machine keeps of its
  checkout, and takes the seat of the job's run at the checkout the shadow stands for, none where two checkouts
  of the node share the shadow's name (`docs/person-nodes.md`, 「Who reaches a node」). A run that names no
  folder, a translation among them, takes the seat of its role's only active request. A run whose seat none of
  these tells stands on its role's preset alone.
- **A job on a work node is handed what one on this machine is, by the same seat:** its bundles, its attached
  skills and MCP servers, the apps of the seat's account, and on its tool session record that account as owner,
  with what the account may do, its secret space (the unit's for a unit's seat) and the runner of its personal
  tools. No seat gives the administrator's grant (`docs/person-nodes.md`, 「Who reaches a node」).
- **Its supply:** a run on a person's seat chooses its source as it starts and keeps the choice under the seat's
  name (`docs/supply.md`, 「Choosing a source as a run starts」); a job's run chose its own.
- **Its prompt:** the agent's `prompt` stands in the place the role's prompt takes in the run's system
  prompt (`docs/agent-roles.md`, 「A role's prompt」). A system prompt is a word of the run's command, so an
  agent with a prompt of its own keeps a session of its own (`docs/sessions.md`, 「A role's session」).
- **Its provider prompt:** on the worker line, the agent's `providerPrompts` text for the run's provider, where
  it names that provider, stands where the role's provider prompt would, an empty one adding nothing
  (`docs/agent-roles.md`, 「A role's provider prompts」).
- **Its bundles:** the agent's `bundles` are the bundles the run's token is issued with and its session's
  record carries, in the place of the role's (`docs/agent-roles.md`, 「Where the role is read」); the line's
  own capabilities stand whatever the agent names.
- **Its skills,** on the worker line: the agent's `skills` where it names them, else its role's `skills`
  where the role names them, else the whole plugin the release places for the role with the skills services
  offer to its bundle (`docs/launch-lines.md`, 「What plugs into a line」). Whichever it is, a skill kept for
  maintainers is left out unless the agent's owner is one, and a maintainer's run stands in the agent's own plugin,
  `role-agents/<agent>/plugin`. Where no list names them and they differ from the release's plugin, a skill being
  offered or left out, a run with no plugin of its own seat stands on `bundle-skills/<bundle>/plugin` under the
  agents root, apart from every list's folder. A list is handed as a
  plugin of its own, a folder under the agents root — `role-agents/<agent>/plugin` for an agent's list and
  `role-skills/<role>/plugin` for a role's — holding the manifest of the role's plugin and the named skills
  alone, each from the role's plugin where that carries it, else from the first other plugin of the release
  that does, else from the service offering it. The folder is written whole whenever what it should hold differs from what it holds — the list
  changed, or a release or a service moved a skill's text — and stands at the same path run after run. A named skill no
  plugin of the release carries and no service offers any longer is left out and said in the log. A list that names none hands
  the run a plugin with no skill.
- **Its attached skills and MCP servers,** for an agent of an account (`docs/person-nodes.md`, 「Attaching skills
  and MCP servers」): each skill of the account's attached to the agent is added to the skills above, copied from the
  account's skills at home, and the plugin is then the agent's own, `role-agents/<agent>/plugin`, whichever list
  its role's skills came from; a skill whose name the role's skills hold already is left out and said in the log.
  Each MCP server of the account's attached to the agent is reached by its runs, and every other one is withheld
  from their records. A line whose carries take neither (`docs/launch-lines.md`, 「What a line carries」) carries
  none of them.
- **Its login,** on Claude Code's own road: the agent's roads in their order and the logins of its owner
  (`docs/provider-order.md`, 「A row's roads, in their order」). A run of an account whose agent names no owner
  carries that account's own logins, the account its place was placed for, as its run on the model gateway goes
  out on that account's key.
- **Its sessions:** the agent's `sessions` says whether the run resumes the session the last answered run
  left at its key and keeps its own (`docs/sessions.md`, 「A role's session」).
- **Its compaction threshold:** the agent's `foldRatio`, where it sets one, is the share a run's kept
  session is folded at as the run ends; where it sets none, the ratio its provider declares
  (`docs/sessions.md`, 「Session compaction」).

## The place a seat belongs to

- **One seat, one place.** A seat belongs to exactly one queue: the global one the supervisor's own chat works
  out of, `todo`, or one project's, `project-<number>` (`docs/agent-control.md`, 「A free seat asks for the top item
  of its place」). A seat of a project's queue takes no run of any other that names no agent, and a job's launch or stage takes
  no seat of another queue even where its item names it.
- **A queue is served by its own seats alone.** A run of a project's queue that names no agent takes that
  project's seats and never a global one. Where the queue holds none of its role that the run's account may take,
  the queue's own take waits for one, and a job's launch by hand whose item names neither an agent nor a model is
  refused 422 `no-seat-in-place`. A job of a project's item is seated on that project's seats at every stage.
- **A key of another queue's seat is read as its copy.** Where an `agent` label names by its key a seat of another
  queue than the run's and a copy of that seat stands in the run's queue (「A seat copied into a place」), the copy
  is seated; with no copy there the run is refused 422 `seat-refused`.
- **A seat of no place takes only the runs that name it.** It asks for nothing and is no launch's candidate; a
  start, a job or a send naming it by its key is let in on it. That is what a personal seat, a supervisor's own
  coder, and every seat somebody keeps back are.
- **Where the place comes from.** The store's own default for the column is the global place, so every seat written
  without one — added on the console, by the command or by a tool, or seeded for a role on an install — stands in
  the global queue, and is moved to a project's by changing its `place`. A seat that takes no place says so itself
  by a null `place`: a declaration is seeded that way, and so is a seat somebody keeps back for the runs that name
  it. The place is a queue's name as the job service holds queues; agency keeps no queue of its own and asks nothing
  whether one stands.

## A seat copied into a place

- **A project works on copies of its members' global seats,** so its queue is served by seats of its own and
  takes none of the global ones. `POST /role-agents/{agentName}/copies` copies a seat into a `place`: its whole
  row and every road, under the same owner, with a name free for that owner and outside the numbers that owner's
  own set is named by, and `copiedFrom` naming the seat.
- **A copy is made once:** where a copy of that seat already stands in that place, the call answers it.
- **A copy follows its source.** In each of fourteen settings, `label`, `homeNode`, `roads` (the first road's fields
  with the fallbacks), `followsAsker`, `enabled`, `peakRest`, `prompt`, `providerPrompts`, `bundles`, `skills`, `mcpOff`, `keepsCache`, `sessions`
  and `foldRatio`, it takes its source's value, and a change of the source reaches every copy of it as the source is
  written. Its key, role, owner, place, rest and the fields of a declaration are its own and never follow. It names
  no declaration, so no declaration reaches it. It keeps its source's label, or takes its role's where an agent of
  that place already reads so.
- **A setting changed on a copy is the project's own** and stays: a change that makes a setting differ from what the
  copy held lists its name in `overrides`, so only the settings never changed follow. A change to the value it
  already holds marks nothing. `PATCH /role-agents/{agentName}` with `follow`, a list of setting names, hands them
  back to the source's value (422 on a name that is none of the fourteen or on an agent that is no copy), and the copy
  follows them again. `own`, a list of the same names, marks each as the copy's own at the value it has once the
  request's other fields are laid; a setting named in both `follow` and `own` is refused (422), as are an unknown
  name and an agent that is no copy. Marking `enabled` as own while the copy is off is taken whatever its source's
  place use says and for a copy whose source is gone, so a project is archived by switching its copies off with
  `own` and never by switching one on. A copy is never copied again (422). A new copy starts with no road in use:
  that is the agent's own state, followed and marked by no setting.
- **A copy's switch is read by the first rule that holds:** off where the copy is ending; off where its source's
  place use is off, which drops the mark of a switch on and keeps the mark of a switch off; its own where
  `enabled` is among `overrides`; else its source's.
- **A source gone takes its copies with it.** A copy whose source is gone, or stands under another owner now, is
  marked `ending` and switched off at once, takes no new run, and cannot be switched on (409 `source-removed`); it is
  removed when no slot request is active on it and no run is seated on it. A pass runs after a removal and a change
  of an agent and every sixty seconds with the queue's reconciliation, so a source changed in the store alone reaches
  its copies there too.
- **A declaration is never copied,** and the caller may copy only a seat it may change.
- **Whether a seat is used in places,** `placeUse`, on by default: off, it is copied into no project, the copies
  already standing are switched off, and a copy may not be switched on while its source's place use is off (409
  `place-use-off`). Switching it on again switches its copies on again. A seat with place use off is still used
  in its own global place.
- **A seat of a project's place is none of a person's global set:** it is not listed among their own agents, not
  counted against the most a role holds, and stands for no seat a declaration supplies.

## A seat at rest

- **Rest stops its asking and its being chosen.** A seat at rest asks for no item of its own
  (`docs/agent-control.md`, 「A free seat asks for the top item of its place」). A job named for it is launched on it
  all the same, at once, and when that job ends the seat is resting again with its switch untouched: a one-off
  order for an urgent fix runs on a resting seat exactly as any other named launch.
- **A seat chosen for a job can work now.** A launch by model or role, a paused job going on while its agent is
  at other work and a job moved off a gone seat take only a seat that is switched on, carries no run, is usable,
  has room in its engine and rests neither by its switch nor for its provider's peak hours
  (`docs/peak-hours.md`, 「An agent that rests at peak」). One judgement says so for these and for the queue. An
  agent named by the item or a supervisor, and the agent a paused job ran on, are taken at rest too.
- **Its road comes last.** A role's roads are read with its seats at work first, the free before the busy, and its
  seats at rest after them, so a run asking as the role goes out on a road a seat at work stands on wherever one
  does, rather than on a resting seat's that no other seat stands on.
- **Rest is per place, and is not `enabled`.** A seat's rest belongs to the place it stands in, so resting the
  global seat of a model rests no project's seat of it, and resting one project's rests nothing else. A seat
  switched off takes no run at all and counts for nothing, which is another thing: a project put away switches its
  workers off, and a project at work leaves its workers resting or not as its members set them.
- **It is set from the console, the command and a tool, and it outlasts a restart.** Every seat starts at rest the
  day it is made, and every seat standing when this structure came in starts at rest, so no item is asked about
  before somebody has chosen; which seats take work of their own is chosen on the screen, never fixed in code. No
  seat's name, and no agent's, stands in agency's code or in its migrations.
- **The queue's standing reads rest as rest.** A seat at rest is no idle agent, is never named an agent an item
  could start on, and is never named busy: it carries no run, and the reason it waits is its own switch. Its own
  reason row says it rests, under the code `at-rest`, and an item whose every seat that could take it rests says so
  under `agents_resting`, which is no lack of room and never reaches the owner's notice of agents with nothing to
  take (`docs/agent-control.md`, 「The queue's standing, and why each item waits」; `docs/api.md`, 「queue」).

## A seat resting at peak

A seat whose `peakRest` is on takes no new work on a road whose provider is at its peak hours
(`docs/peak-hours.md`, 「An agent that rests at peak」).

## Which agent a run takes

- **A job names its agent, or the model and the role it runs on.** Its item names the agent with its `agent`
  label, or a model with its `model` label beside its `role` label, set by the supervisor that files and
  launches it from what it has learned of the work and of its agents, or by the owner's own word; a job whose
  item names neither is refused at its launch (`docs/repositories.md`, 「An agent an item names」). Where the
  item names an agent, nothing in the agency picks one; an `agent` label stands over a `model` label.
- **Every launch that takes an agent passes one seat judgement.** Whatever names the agent — an item's `agent`
  label, by the agent's key or by its label among the seats the launch may take, a candidate taken for its `model` label, the agent a filing is checked against, the agent a checkout
  is grown for — the agency seats it only through one judgement of the launch's seats, so no way of naming an
  agent reaches a seat the launch may not take. A launch may take the seats of the account of the supervisor
  that launches it, and the queue's own take launches an item as the account it is for, taking that account's seats
  alone; a person's supervisor takes no seat of another account, and no launch takes a declaration. An agent an item names whose seat the launch may not take is refused 422
  `seat-refused`, its sentence naming the agent and whose seat it is; the naming never widens the launch's
  seats. The judgement refuses a seat of another queue than the run's the same way, its sentence naming both
  queues (「The place a seat belongs to」). A label two agents of those seats read alike is refused 422 `agent-ambiguous`, naming each by its key. The judgement asks nothing of whether the named agent is switched on or held for named runs alone:
  naming such an agent is what lets a run take it, and one switched off is waited for (「The cap」 in
  `docs/role-slots.md`). A job already under way is the exception: a stage of it naming an agent that is deleted or
  switched off, with no active request of the job on it, moves to another seat of its role, and so does a stage that
  is not pinned whose agent another job holds (`docs/job-review.md`, 「A stage moved to another seat」).
- **The supervisor a launch is for is the one its tools were started for.** A supervisor's own `agency`
  server names that supervisor as the holder of every hold it takes and launches on, whatever the call
  names, so a supervisor never launches as another and never on another's seats (`docs/api.md`, 「The harness
  plugin」).
- **A job whose item names a model takes a free agent of its role on that model.** Its candidates are the
  agents of the item's place (「The place a seat belongs to」), of its role, that are switched on,
  on seats the launch may take (above), and whose road runs that model. At the launch the agency takes the first candidate by name that is free (「When an agent is
  busy」) and can work now (「A seat at rest」), in the same step as it writes the job: every candidate's row is held
  while they are read and the job written, so two launches at once never take one agent. Where no candidate can take
  it the launch is refused, and where the role holds no candidate at all it is refused with the agents and roads the
  role holds; the job is never let in on another agent in its place. Where agents of the role do run the model and
  none is one the launch may take, the refusal names each of them with why: switched off, or filed under an account
  or a unit the launch may not take (`docs/repositories.md`, 「An agent an item names」).
- **A run that names an agent takes that agent alone.** An ask naming an agent of the role by name is let in
  only on it, on one road of its list (「An agent's roads」), and waits for it however
  long it is busy or none of its roads can answer; it is never let in on another agent of the role. Every job's
  launch asks so, and so does every stage that names an agent or a model, the agent its launch took for a model
  as much as one its item names. A stage that is not pinned moves to a free agent of the same model instead of
  waiting for one another job holds (`docs/job-review.md`, 「A stage moved to another seat」); a job's launch is
  refused while its agent is busy (「Agency starts no job by itself」 below). A stage that names neither asks for a
  free seat of its role instead, and is let in on the first of them that is free and whose road answers now at its
  send's start.
- **A job that moves to another agent, model or session carries its handoff.** The session it leaves writes
  what is done, found, under way and left, and the next session, a relaunch of its item on another agent
  included, opens on it (`docs/sessions.md`, 「The handoff a job's session leaves」).
- **A job keeps the agent of its stage from that stage's first send to its pass.** The seat a stage's first send is let in on stays the job's through every send of the stage and every wait between them, and is given
  back only as the job ends, stopped, failed or done, as its review pauses it (`docs/job-review.md`, 「The
  owner's word」), as it waits for a road or a supply, or as the next stage runs as another role or on another road; a job that asks the role it left
  again goes back to that agent before the requests that waited longer (`docs/role-slots.md`, 「The line」), unless
  the stage is not pinned and another job holds it (`docs/job-review.md`, 「A stage moved to another seat」). A stage
  naming no agent of its own names none on the job either: as its send begins the job asks the line for a free seat
  of the stage's role, and the seat it is let in on, with the provider and model it goes out on, is written on the
  job for that stage. The first of the role's seats that is free and whose road answers is given, so a stage is
  never held to one seat while another of its role stands empty. The stage before gives its seat back where the role
  or the road differs, and the send opens a fresh session on the handoff, since the road it leaves is not the one it
  goes on (`docs/sessions.md`, 「The handoff a job's session leaves」). An agent that names no road follows the road
  of the supervisor that ordered the job, which asks the stage (`docs/repositories.md`, 「An agent an item names」).
  The seats are fixed only until the owner moves one: on his word a supervisor's `move_job` (`POST /job-moves`)
  changes the agent or model one stage names, a stage the job has not passed, judged as a launch judges a seat and
  of the stage's own role, and that stage goes on at it: a stage under way has its send cut at once and carries on
  at the new seat from the words the send went out with (`docs/job-review.md`, 「A stage moved to another seat」), a
  stage to come is asked on it when it comes.
- **Agency starts no job by itself.** A launch naming an agent that is busy, or naming a model none of whose
  candidates can take it, is refused at once (`docs/repositories.md`, 「An agent an item names」), never queued to
  start later, and no send of work goes out unless a supervisor's launch or review move asks for it now. When
  the agent, or one of the candidates, comes free its supervisor is told, and the supervisor launches
  (`docs/agent-control.md`, 「An item's change is told to its orderer」).
- **A run that names no agent is let in on a free seat of its role that is switched on, that its account may
  take, that stands in the run's place, and whose road can answer now,** taken by name where several
  are free; the agents hold no
  order of priority. A run a
  supervisor asks may take an agent that names no road, or one that follows its asker, on that supervisor's
  road; a job's stage is asked by the supervisor that ordered the job, so it takes such an agent the same way.
  A run no supervisor asks passes the agents that hold no road over and takes one that follows its asker on that
  agent's own roads.
- **One rule says which seats take a run that names no agent.** Every run is for one place: an item's launch,
  its review and each of its sends are for the place the item stands in, and every other run — a session
  started with no slot, a run that carries no item, a translation — is for the global place. A seat takes such
  a run only where it belongs to the run's own place. So a seat never answers a run of another queue, and a seat
  of no place answers none (「The place a seat belongs to」). The line's ask, a start naming no seat and the candidates an item's
  `model` label is read from all judge it in that one rule.
- **A run that names a road takes an agent of that road alone.** An ask naming a provider and a model, or a
  model alone, is let in only on an agent whose road is that one, and waits for such an agent however long
  it takes; where no agent of the role stands on that road it is let in on one that holds it as a fallback or
  names no road, and where the role holds no such agent either it is refused with the roads the role's agents
  stand on.
- **A role's session started with no slot names its seat outright.** The seat is one of that role's agents,
  taken by its key and switched on, or the start is refused (`docs/api.md`, 「sessions」). The start is no
  launch: nothing asks whose seat it is and no candidate list is walked, so a seat of no place is taken here for
  the very reason that it has none — this start names it — and one switched off is refused,
  never waited for. Naming the seat fixes its list of roads: the run goes out on the first of them that answers
  (「An agent's roads」) or is refused, and never moves to another agent's; a seat that names no road follows the
  supervisor that asks the run, and a run started with no slot asks no supervisor unless its start names
  `askedBy`, so such a seat answers no start that names none.
  A start naming `askedBy` takes only a seat that supervisor's account may take, and a seat that follows its asker
  goes out on that supervisor's roads first and its own after them, from the one of them the start names. Where
  the start names no agent, the seat is the agent the road the run goes out on was taken from, its role's order walked in its own order, of the place that start is for —
  a start is no item's launch, so the global place — and a seat of another place, or of none, answers no run
  that names none. The seat holds nothing against another run: no lease stands on it
  (「When an agent is busy」 below).
- **A translation holds no seat.** It is asked of no slot and waits in no line: it goes out on the first road that
  can answer of its role's agents that take a run naming none in the global place, with the effort and advisor of the agent that road was taken from — the
  first agent standing on it that carries no run, else the first that does (`docs/launch-lines.md`, 「Translate
  runner」). A second agent of the translator role on the same road as an earlier one is never the one a
  translation goes out as, so its effort and advisor reach no translation.
- **A run waits where no agent of its role is free for it,** in its role's line, in the order asked, a job's
  request going back to the agent it left before the others (`docs/role-slots.md`, 「The line」). Where the only agents free are ones whose provider cannot answer, the
  request says why it waits, with the provider's own sentence.
- **The slot request names its agent,** as its `seat`, from the moment it is let in, with the provider, model
  and effort it goes out on, and keeps them to its end; a job's stage writes that seat on the job's row.
- **A reservation holds seats of a role by count,** not agents by name: a reserved seat is one fewer agent a
  run may be let in on, and the request that takes the reservation's place is let in on any agent then
  free.

## When an agent is busy

- **An agent carries one job at a time, from its start until it ends:** while its send is on the model, while it
  rests on its own background work or on a shell command, and while it
  stands under review. A job waiting for a road or a supply carries none: it gives its slot request back as the
  wait begins and asks the line again when the wait ends. A launch onto an agent that carries one is refused 409 `agent-busy` with a sentence naming
  the rule and what it carries, and the item waits for a free agent, so how many jobs run at once is the number
  of agents switched on.
- **Three jobs hold no agent:** one held waiting for a road or a supply, which can run nowhere until the wait ends,
  one whose review is parked — while the owner's question waits past its due time,
  or with no send running past the review's park span (`docs/job-review.md`, 「The checks」) — since what it waits
  for may need the agent, and one whose item carries a close that merged its commit (its record entry at
  `waiting-batch`, no close of it
  testing), whose verifying, live checks and rework until its next close starts testing go on beside a new job.
  Their sends still count against their registration's most runs at once (`docs/own-llm.md`, 「What a
  registration holds」).
- **One reading answers every place that asks:** the queue's standing and a seat's ask (`docs/agent-control.md`,
  「A free seat asks for the top item of its place」), a job's launch (`docs/repositories.md`, 「An agent an item
  names」; `docs/worker-slots.md`) and the agents' route. It counts those jobs and the slot requests let in on the
  agent at work that no such job owns, each once; any run but a job's is at work while its request stands active.
- **A run that holds no lease makes no agent busy.** A run started on its role's configuration with no slot leaves
  the agent free, and any number of them go out on one agent at once (`docs/api.md`, 「sessions」;
  `docs/role-slots.md`, 「The cap」).
- **A seat carries a session started without a slot while that session stands,** whether or not a send is going
  in it, and it shows: the agent reads as carrying, its role counts it as running and `GET /slots` lists it. It
  holds no lease, so it takes nothing off the cap and makes no agent busy.
- **Which jobs wait is read, never assumed.** A job under review is read by its state. The resting mark is
  read every few seconds (`policy/resting.toml`): the runs resting on their own background work, as each
  round's watch names them, and the runs whose every open call is a shell command, as the send's watch reads
  its open calls off the send's record, a picked-up send's included. A merged close is read at the same beat
  off the job service's items whose record of closes stands at `waiting-batch` in any repository, and a reading
  of them that fails marks no job merged. Each job's mark is kept on its row until the next reading, and every change of a mark is told in one line of the service's log, naming the job, its item, its run and the part of
  the reading that holds it, so the journal alone answers why an agent stood free or busy at a moment. A job
  no reading names is at work, and a job that is not running is never marked. Every change of a mark is
  published as that job's own change (`job.changed`), so a screen follows the wait with no reload of its own.
- **The same reading keeps what each wait is made of.** Beside which part holds a run, it keeps the commands a send holds open, each with the moment its call was made and the words its program gave it for what it is,
  what the rest's watch last read of each background command's log, and the question a call was seen standing
  on. A read of where an item stands, or of the job itself, is worded from those facts as one kind and its own
  values and never out of a sentence (`docs/api.md`, 「assignments and jobs」, 「item states」). A command younger
  than `command_wait_seconds` (`policy/resting.toml`) is told as the work going on rather than as a wait,
  though all the while it holds the seat its send holds. What a place standing on another machine runs is out
  of this reading, and such a wait is told as holding no facts rather than as holding no wait.
- **A seat whose job waits is told with that job:** wherever the queue tells the seat, the telling names the job,
  its item and which part of its rest holds it (`docs/agent-control.md`, 「When an agent is idle with a
  job of its own resting」).
- **An item carries the record of its closes** (the job service's `docs/api.md`, 「Where its closes stand」): one
  entry per repository its work was closed in, each `repository`, `phase` and `commit`, in the order the change
  goes live, the repository the name its testbed declaration gives and none for a change closed in one repository
  that named none. Its phases are `open`, the commit the examination permitted to merge, `testing`, a close under
  way with its checks, and `waiting-batch`, a commit on that repository's main waiting for that repository's
  batch deployment; an entry reaches `waiting-batch` only through the `open` the review wrote, so the record is
  its own proof that what merged was examined. An entry reading `waiting-batch` marks its job merged, and one
  reading `testing` keeps it unmarked whatever the others read; the close itself, while it runs, is a shell
  command of the job's send and is read as one.

## Changing the agents

- **`GET /role-agents`** lists every agent, by role and name, each with every field of its row and the run
  it carries now, or none; `role` narrows it to one role's.
- **`POST /role-agents`** adds an agent to a role: `role` required, every other field optional. It refuses a
  role the store does not hold, a name out of the pattern or already taken, a provider agency does not
  carry, a model its provider does not hold, a provider without a model or a model without a provider, a
  bundle the policy does not declare, a skill no plugin of the release carries and no service offers, an advisor its provider
  does not take or its model is not paired with (`docs/provider-order.md`, 「The advisor」), and a subagent model
  its provider does not take (`docs/provider-order.md`, 「The subagent model」).
  An add that names no agent is given a name once its owner is known, numbered among that owner's own agents of
  the role alone, as a seat of theirs is named: `<role>-u<account>`, then `-2` and on. So a person's first agent of
  a role is named after them alone, whatever other owners hold. A row naming `ownerUnit` that is no declaration is
  refused 422 `unit-holds-no-seat`: an organisation declares agents for its people and holds no seat of its own
  (`docs/api.md`, 「declarations」).
- **`PATCH /role-agents/{agentName}`** changes any field of the row but its key, each judged as the add
  judges it; a field set to null is cleared, which for an override gives the role's own back. Renaming an
  agent is changing its `label`. A label taken is refused 409 `label-taken` on the add and the change alike.
- **Every write of an agent row is checked and written as one step:** the check that its key is free on an
  add, the check that no other agent of its owner and place reads alike with it, and the write itself run in one
  transaction holding the store's lock on agent rows, so two adds or changes arriving at once never leave two
  agents under one key or shown alike; the second is refused 409 as it would be had it come after the first.
  An agent a person adds of their own, named by the agency, is refused 409 `agent-added-meanwhile` where
  another add took that name first, and the same call made again adds it under the next free name.
- **`DELETE /role-agents/{agentName}`** removes an agent, and is refused 409 while it carries a run.
- **An account removed for good takes every agent seated for it,** each slot request of the account given back first
  and the role session bound to it ended, so no run is left carrying one (`docs/api.md`, 「owners and organisation
  units removed for good」).
- **A change holds from the next admission.** A run already let in finishes on the agent as it stood when
  it was let in; an agent switched off or removed while it carries a run takes no further run.
- **A role's own routes carry no road.** `POST /roles` and `PATCH /roles/{roleName}` take no order, no cap
  and no forced provider, and refuse one named; `GET /roles` answers each role's agents beside it.

## The agents an account is given

- **The agents a person is given are declared, by the platform and by the organisation's units.** A declaration is a
  row marked `declared` (「What an agent is」), filed under the unit that declares it (`ownerUnit`) or under none for
  the platform's own. It holds what an agent holds — its role, its label, its road, whether it is switched on, its
  prompt, provider prompts, bundles, skills and the built-in MCP tools it is held off (`mcpOff`) — with `fixed`, the groups of those settings its people may not change on the agents
  given of it, and `locked`, whether it locks its role against the links below. The groups are `roads` (provider,
  credential, model, effort, thinking, answer ceiling, advisor, subagent model, further roads, following the asker), `switch`,
  `instructions` (prompt, provider prompts), `extensions` (bundles, skills, `mcpOff`) and `settings` (cache, sessions, compaction); `editable` is true where none
  is fixed, and setting it false fixes every group. An organisation holds no seat: it declares. A declaration that
  locks its role stands as a fixed supply — each of its people is given an agent of their own of it and kept in step
  with it. A declaration that does not lock its role is the role's initial setting: it supplies no seat, makes no
  agent and stands in no list, and its settings are what an agent the person adds of the role starts from (「What an
  agent is」).
- **What stands for a person, role by role:** the declarations of the topmost link of their path that locks the role,
  where one does; else those of the nearest link that declares any agent of the role, their units the nearest first
  and the platform's last. Each locked declaration of that link gives one
  agent; where none of that link's declarations of the role is switched on, the role stands off for the person, so a
  unit turns a role off for its people by declaring it with every declaration switched off. A role no link declares
  gives nothing.
- **The declarations are written by those who speak for the link:** a platform declaration by the platform's own
  call and a platform administrator's, a unit's by a head of that unit and by the platform's (`docs/api.md`, 「declarations」).
  A declaration takes no run and is taken by no launch, whatever its road. A unit's declaration of a role a link above
  it locks is refused 403 `declaration-locked`.
- **A locked declaration reaches its people at once.** As one is made or changed, every person holding agents is given the
  seats that now stand for them: a missing seat is made, a seat given of a declaration that no longer stands for its
  role is laid on the one that does, keeping its place, rest and home, and a seat no declaration gives any more is
  switched off, marked `withdrawn`, and switched on again once its declaration gives it again; a seat its person
  switched off stays off. A declaration removed reaches them the same way: its seats are laid on what now stands for the role,
  and those nothing gives stay their people's, on. An unlocked declaration reaches no one: the agents an account holds
  of it are its own, left as they are whatever the declaration does. A person's own agents, given of none, are left as they are.
- **`POST /composed-agents/{ownerAccount}`**, the deployment's own call, makes them as the account is made ready (the
  web's `docs/web.md`, 「The join page」): for each role the person holds no agent of and that does not stand off, one
  agent of each locked declaration that stands, named `<role>-u<user>` and then numbered in the declarations' order, each
  carrying the declaration's settings and road and naming it as `declaredFrom`. Each stands in the global place, at
rest, so an unnamed run of its role may be let in on it while it asks for no item of its own
(「The place a seat belongs to」, 「A seat at rest」). A road the role's line refuses is said
  to the log and left out. It answers the agents made; asked again, it makes none twice.
- **A declaration a service brings stands apart from every link's.** `POST /declarations` with `declaredBy` (the
  platform's own call alone) makes one under the name the caller gives, every group fixed, no unit's and locking
  nothing: it is read at `GET /declarations?declaredBy=`, never in a link's list, supplies no seat to anyone and is no
  template. `POST /declarations/{declarationName}/seats` gives it a seat for an account, or for none, named
  `<declaration>-u<account>` or `<declaration>-p`: a seat of no place, so it takes only a run that names it by its
  key, which a change of the declaration reaches and which is no person's own agent (it is not counted among theirs and
  stops no composition). Removing the declaration removes its seats, refused 409 while one carries a run.
- **A role off for a person takes no agent of theirs:** a member's `POST /role-agents` for it is refused 403
  `role-off`. Where the account service does not answer, the call is refused 503 `access-unchecked`.
- **An agent a person added of a role follows the role's holds:** where a declaration standing for them holds the
  role's `instructions` or `extensions` fixed, their change of that group on the agent is refused 403
  `declared-fixed`, as their change of the role is.
- **An agent given of a declaration follows it in the groups it holds fixed:** the person's change of a field of a
  fixed group, its roads among them, is refused 403 `declared-fixed`, and each change of the declaration is laid on
  every agent given of it in those groups. The groups left free take the person's changes as「A person's own agents」
  says, and a change of the declaration reaches them only on the agents put back.

## A person's own agents

- **A role the person switched off themselves stands off for them** (`docs/agent-roles.md`, 「A person's own
  roles」): adding an agent of it is refused `role-off` and none is made for them, while the seats already supplied
  stay supplied.
- **The organisation supplies a person's agents, and the person lays their own changes over that set.** The set
  supplied is what the locked declarations standing for the person give now (「The agents an account is given」): for
  each role that does not stand off, one seat of each locked declaration, each `<role>-u<user>` and then numbered in
  the declarations' order, on the declaration's road, or on none, which follows the asker. Each seat is supplied by
  the link that declared it, and is editable or fixed as its declaration is. An unlocked declaration supplies no
  seat. The person's own layer is everything else of their agents: an agent of their own added beside the
  seats, a road chosen for an agent, a supplied agent switched off, and the settings an agent lays of its own.
- **Each change a person may make is a setting of the delegation chain,** a flag, `nearest`, allowed by default, held
  at the platform's link, a unit's and the person's, with rules for a person, a group or a unit, a head writing a
  unit's and a person's; a unit that sets it and locks it decides it for everyone under it. Agency declares them with
  its other kinds (`docs/prompt-layers.md`, 「The settings agency declares」):
  - `agency.own-agents`: whether the person may change the set — add agents of their own to a role that does not
    stand off, at most the policy's number of one role's agents (`policy/organisation.toml`) counting the seats, and
    switch a seat supplied to them off;
  - `agency.road-choice`: whether the person may choose an agent's road — a provider and a model on it with an
    effort, or none to follow the asker.
  A person's own instructions are a third, `agency.personal-instructions` (`docs/prompt-layers.md`, 「The person's
  instructions」).
- **A setting of their own agent needs the leave for what it is,** on `PATCH /own-agents` and `PATCH /role-agents`
  alike and as they add one: `prompt`, `providerPrompts` and `bundles` need `agency.own-roles`; `skills` and
  `mcpOff` need `agency.agent-extensions`; a road and `followsAsker` need `agency.road-choice`. `sessions`,
  `keepsCache` and `foldRatio` are held by a declaration's fixed `settings` alone.
- **A road a person chooses is one their supply carries now:** a source of the order their run would walk (the
  hook's order, `docs/supply.md`, 「Choosing a source as a run starts」) that
  holds a credential for the road, judged as a run's start judges it but reserving nothing. A model another person
  owns is offered to nobody else, a model the person's chain withholds is carried by no source (`docs/supply.md`,
  「The sources a run walks」), and a road is judged against its role's line as every agent's is. A road naming
  none is always open, since the agent's runs then go out on the road of the supervisor that asks them.
- **Putting a seat back takes the person's own change away:** the seat stands as its declaration stands now, in
  every group, made again where it no longer stands. It is open whatever the chain withholds, since it only returns to the set the
  organisation supplies. A seat supplied is never removed, only switched off; an agent of the person's own is
  removed, and is refused while it carries a run.
- **The settings are judged as a change is asked.** Withholding a change later keeps the person from making another;
  the agents keep the roads and the switches they stand at until the person puts them back.
- **Everything the organisation supplies is set by its heads on the organisation's own settings** (the web's
  `docs/web.md`, 「Organisation」, the agents tab): its declarations, each editable or fixed, the organisation's
  instructions, and whether its people may make each change; none of it needs the platform's agent management. A
  person's change to a seat of a fixed declaration is refused 403 `declared-fixed`, whatever the chain allows.
- **The routes** are `docs/api.md`, 「own-agents」: each acts on one person's account, the person's own caller on
  theirs alone.

## The roles the policy seeds

- **A role the policy seeds is seeded with its agents:** as many as its declaration's count, each on the road
  the declaration names, or on none where it names none. An agent is given once, with its role; a role the
  store already holds is given no agent by the policy again.
