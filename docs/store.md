# The store

Agency keeps its rows in one PostgreSQL database, the store. The `store` crate opens it, binds and runs
statements on it, reads the model registry out of it, makes its tables and gives a fresh store its
seeds. The server reaches the store only through it. The read-only connection is the `store-read` crate's,
which `store` hands on and the agent host takes alone, since a work node builds it from agency's crates and
none of another repository's.

## Its tables

- **Made by the store's migrations, which start at the 1.0.0 baseline:** one migration makes every table,
  column, key, index and sequence the store holds, in the shape and the column order the store keeps them,
  and a later change to the shape is a migration of its own after it. A slot request keeps the number of its
  owner's last ask, drawn from `role_slot_asks`, a sequence of the store's own (`docs/role-slots.md`, 「The
  line」).
- **The record of what ran is `agency_migrations`,** a table of the store's own, so the store may stand
  in a database beside another service's tables without either's record in the other's way.
- **Every process that brings the store to its shape takes one step,** which first reads the record and
  then runs the migrations: the server's settling, and a test's template alike.
- **An install from the last release before 1.0.0 is taken as it stands:** a store whose record names every
  migration of that release, and nothing else, holds the baseline's shape already, so the step rewrites its
  record to name the baseline alone, in one transaction, and touches no table and no row. A store whose
  record names only part of them is from an older release and is refused, the refusal naming the last
  migration it holds: that release's last migration runs on it first. A store with no record, or an empty
  one, is given the baseline whole.
- **A migration is not undone:** a store that must go back is dropped and made again.
- **The store names its own tables,** the ones its migration makes, so what reads every table of the
  store — a room forgotten among them — reads them and no other service's beside them in one database.
- **The tables, by what they keep:**
  - the supervisors: `supervisors`, one row a supervisor — its name, label, owner account, the words that
    call it, its prompt and brain folders, its session scope and prompt shape, whether the deployment seeds it,
    its roads in order (`roads`, a JSON list, each a provider, the account where the provider holds logins, a model,
    and the effort, thinking, answer ceiling and advisor there), its warming per provider as a
    JSON object, its compaction threshold, its card rank, the repository its items go to, and when it was made and last
    changed in epoch milliseconds (`docs/supervisors.md`, 「What a supervisor row holds」), and the built-in skills and
    MCP tool sets it is held off (`skills_off`, `mcp_off`, JSON lists, `docs/person-nodes.md`, 「Built-in skills and MCP
    tools」); a room forgotten
    leaves every row of it, since a supervisor is its account's and never a room's;
  - the roles: `roles`, one row a role — its name, its label, its prompt or none, its description or none,
    the bundles it gives as a JSON list, the skills its runs carry as a JSON list or none, its line, what its declaration gave the agents it was seeded with —
    a road list, a count, a sessions setting, a compaction threshold and a callability, which nothing reads
    once its agents stand — whether its agents follow the supervisor that asks a run of them, whether its prompt
    text is the release's or a person's own, `follows_release`, the account whose own role it is or none,
    `owner_account`, the place a screen
    lists it at, and when it was made and last changed in epoch milliseconds
    — and `role_seeded`, the name of every role the policy's seed has given (`docs/agent-roles.md`, 「What a
    role row holds」);
  - what an account lays over a role: `role_layers`, one row a role and an account — a prompt, a description,
    bundles and skills, each none where the role's value stands, whether the account switched the role off, and
    when it was written; it goes with its role (`docs/agent-roles.md`, 「A person's own roles」);
  - the repositories: `repositories`, one row a repository — its name, label, owner account or owner unit,
    path, node,
    prefix documents, preamble, rules folder, dev command, pinned provider
    and model or none, whether it is an umbrella, whether it takes host work, one row at most, and the sampling a run on a pinned registration is sent (`docs/repositories.md`,
    「What a repository row holds」); `repository_node_checkouts`, its checkouts on the work nodes; and
    `support_checkouts`, the support checkouts a repository's launches have made, each its repository,
    slot, when it was recorded and the folder it stands at, none for one made beside its base before the folders
    moved (`docs/worker-slots.md`, 「A checkout for every launch」);
  - what ran: `agent_log`, `agent_executions`, `execution_attempts`, `branch_agents` and `session_resets`,
    each naming the supervisor or the role and path a line, an execution or a reset is of;
  - the sessions roles keep: `role_sessions`, one row a session a role's run opened — the role, the path,
    the provider, model, effort and login, the command's key, the session, when it opened and last
    answered in epoch milliseconds, how many runs it carried, the tokens its last answered send carried and
    the share of the window they filled, and whether a run holds it now — taken by a run as it starts and
    written again once it has answered, and read for the role's session history (`docs/sessions.md`, 「A
    role's session」);
  - the base prompts: `base_prompts`, which marks each prompt whose text is the release's with
    `follows_release`, `agent_base_prompts`, and `base_prompt_seeded`, the name of
    every seed the store has been given (`docs/base-prompts.md`, 「The seeds」);
  - the supervisor's own documents the owner keeps a text of: `chat_documents`, one row a document's
    name and its text, with when and by whom it was last saved (`docs/agent-documents.md`,
    「A supervisor of the window shape」);
  - the accounts: `claude_accounts`, one row an account of the Claude Code provider — its id, name, its place among
    its owner's accounts, which a person's run on personal supply takes them in (`docs/supply.md`), on/off, when it
    was added and when its login was found gone; its `credential_kind`,
    `directory`, `token`, `endpoint` or `api-key`, and its `credential_path`, the configuration directory, the
    token file or the endpoint or `api-key` account's own configuration home; for an endpoint account its
    `endpoint_url`, its `key_file` and its `endpoint_models`, a JSON object from the family words
    `opus`, `sonnet` and `haiku` to the endpoint's model ids, empty on the other kinds; for an `api-key`
    account its `key_file`, the secret's path under the data root's `env/`, and its `workspace`, a workspace's id or
    none; its `owner_account`, the person it belongs
    to, or its `owner_unit`, the organisation unit it belongs to, or neither for the platform's; its `node`, the
    node a person's login was signed in on and stands on, or none; and its
    `base_prompt`, the name of a kept base prompt or none, which a kept prompt cannot be removed
    from under (`docs/cache-fallback.md`, 「The Claude Code provider's accounts」,
    `docs/base-prompts.md`, `docs/supply.md`);
  - a person's own usage sources (`docs/usage-sources.md`): `usage_sources`, one row a source — the person, its
    name, address, the secret's name or none, on/off, when it was added, the last reading's meters as JSON and when
    it was read, and the last failure and when it was met;
  - what people bring and what they spend (`docs/supply.md`): `personal_supply`, one row a person's or an
    organisation unit's own key for a gateway road — the person or the unit, one of them, the road, the secret's name, its place, on/off, when it was added and when
    it was found refused; `gateway_call_keys`, one row an account's call key — the account, the key's SHA-256
    digest, when it was issued and when it was revoked; `paid_call_permits` and `paid_calls`, a job's permits for
    calls on a paid key and the calls sent on them (`docs/paid-calls.md`); `gateway_requests`, one row a request the gateway
    carried — when, the account or none, the model, the run name and the program's session or none, its input
    and output tokens, its cost in millionths of a US dollar and the paid-call permit it went out on or none; `supply_reservations`, one row a reservation of a run on organisation supply — the run, the step it was opened at, the account, the source, the unit whose
    supply it is for organisation supply, the consumer's reservation, its amount and the amount it was opened at, what it has covered,
    when it expires, the step last used on it and its state, `open`, `captured` or `released`; and
    `supply_settlements`, the supply outbox, one row an ask owed to the supply hook keyed by its idempotency
    key — the ask as JSON, when it was owed, when it is due next, how many tries it took and the last one's
    failure;
  - the accounts' usage windows: `usage_windows`, one row a window of a slot — its `mode`, its
    `account` (empty on a provider that holds no logins of agency's) and its `name` together naming it,
    the fraction used, when it resets in epoch seconds or none, when it was seen, its length in minutes
    or none, its limit's name or none and when its fraction was last read (`figure_at`, none on a row from
    before it was kept, which counts as when it was seen) (`docs/usage-windows.md`); and `usage_balances`, one row a
    slot's balance — its `mode` and `account` naming it, its `amount`, its `currency`, when it was
    seen, and the request allowance read with it, used, ceiling, left and what it covers, each none where its
    provider states none (`docs/usage-windows.md`, 「Balances」);
  - the roles' agents: `role_agents`, one row a seat of a role — its name (its key), its label or none, its role, the account whose seat it
    is or none, its roads in order (`roads`, a JSON list, each a provider, the account where the provider holds
    logins, a model, and the effort, thinking, answer ceiling, advisor and subagent model there; empty where it holds none),
    whether it is switched on, the one queue it takes work of its own from (`place`, null for a seat of no place,
    which takes only the runs that name it) and whether it rests (`rest`, docs/role-agents.md, 「A seat at rest」),
    whether it is used in places (`place_use`, docs/role-agents.md, 「A seat copied into a place」), for a copy the
    settings its project holds as its own (`overrides`, a JSON list or null) and whether its source is gone (`ending`), whether it is a
    declaration rather than a seat (`declared`), filed then under the unit declaring it or none for the platform's,
    whether the people given an agent of it may change that agent (`editable`), the declaration a seat was given of
    or none (`declared_from`),
    whether its kept session is kept warm, whether its runs keep their sessions, its compaction threshold or none,
    whether it follows the supervisor that asks its run or none for its role's setting, and the prompt, provider
    prompts (`provider_prompts`, a JSON object by provider or null), bundles and skills it lays over
    its role's, each none where the role's own stands (`docs/role-agents.md`), and the built-in MCP tool sets it is held
    off (`mcp_off`);
  - the agents' attachments: `agent_attachments`, one row an item attached to a holder — the account, the holder's
    kind, `supervisor` or `agent`, its name, the item's kind, `skill` or `mcp`, its name, and when it was attached
    in epoch milliseconds (`docs/person-nodes.md`, 「Attaching skills and MCP servers」);
  - the accounts' MCP servers: `mcp_servers`, one row a server agency put at home for an account — the account, the
    server's name, the key its home copy stands under, and when the row was written in epoch milliseconds
    (`docs/person-nodes.md`, 「MCP servers」);
  - the accounts' nodes: `person_nodes`, one row an account and a node it owns — its id, the node, whether the
    node is co-owned with other accounts for it, whether it is the account's own machine, whether it is its
    default node, one an account at most, and when it was set (`docs/person-nodes.md`, 「Which node is a
    person's」, 「Several accounts on one node」);
  - the units' nodes: `unit_nodes`, one row a unit and a node it holds, with when it was given
    (`docs/person-nodes.md`, 「An organisation's nodes」);
  - the role slots: `role_slot_requests`, one row a slot request with its lease — the account it belongs to or
    none, which says the seats it may take and the cap it counts, the one agent it asks to be
    let in on, `agent_wanted`, where its asker named one, the queue its run is for, whose seats or the global
    ones it takes where it names none, `seat_place`, its title and the supervisor that asked it where its
    asker named them, the agent it was let in on, its `seat`, what it is
    bound to, the role session among it, whether the line has seen its bound run standing, and who gave it
    back —;
    `role_slot_reservations`;
    and `place_writes`, the standing branch checkouts' list (`docs/role-slots.md`);
  - the roles' provider prompts: `role_provider_prompts`, one row a role and a provider — the text, whether it
    is the release's or a person's own, and when it
    was set — and `role_provider_prompt_seeded`, the role and provider of each one the policy gave
    (`docs/agent-roles.md`, 「A role's provider prompts」);
  - the models and their roads: `model_catalogue`, `model_uses`, `registered_models` — a registration's
    card service, its instances' role files, its languages, a JSON list or none, its owner's `owner_account` or none,
    whether it is `enabled` and its `most_runs` at once or none among its columns —, `registered_model_addresses` — an address reached through
    its owner's PC keeping the `reach_port` of this machine's loopback it is asked at, unique among them
    (`docs/own-llm.md`, 「A person's local AI」) —, `card_demands`, one row a demand agency asked of the arbiter's master and
    has not yet given back — its id, the service, the registration, its holder, the slot's lease and the
    demand it was asked within where they stand, and when it was asked (`docs/own-llm.md`, 「An engine the
    arbiter stands」) —, and `model_fallbacks`;
  - the work nodes: `node_workplaces`, `node_rotation`, `node_assignments`; the nodes themselves, how
    each is reached among it, are the node service's and read from it (`docs/api.md`, 「The node
    service」);
  - the gate kinds the gate declared: `gate_kinds`, one row a kind's place in the order — its key, the
    part of a send and the step there, the condition it runs under, and what the gate says of its probe,
    switch and answer — written whole by the declaration `docs/api.md`, 「Gate kinds」 states;
  - the live Claude guard: `live_claude_openings`, `live_claude_runs`; an opening is kept under the run
    it was opened for, `run`, and carries its job and item only where a caller names them, since a
    job's rows are the job unit's (`docs/live-claude-guard.md`);
  - the overruns (`docs/api.md`, 「settings」): `job_overruns`, one row a job or a deployment unit found past a
    target time — the job or the unit, one of them, its item and repository or none, `kinds`, a JSON list of each
    kind passed with its limit and the time taken in minutes, when it was opened and last told, and, once closed,
    when and by whom, what was found, the cause, what was done, the evidence and the item filed to mend it. A job
    and a unit each hold one open row at most; and `job_overrun_recipients`, one row a supervisor and room told of an
    overrun, the supervisor empty where the orderer names none;
  - the moves of the cache prefix: `prefix_moves`;
  - the work a harness hands over: `assignments`, one row an item held for a repository — the item, the
    holder, the repository, the role it runs as and its state, and for a loan when its give-back began
    (`docs/worker-slots.md`, 「Loans across a job's review」) — and `jobs`, one row the item's run — the
    item and lease the harness named, the assignment, the repository, the role, the supervisor that ordered the
    item and the holder that launched the job, the agent its item named where it named one, the other repositories its item named to be lent, the checkout, the session and run it opened, the model its send went out on, every road its sends went out on and why each was left, the
    reason it waits where no road can answer, its state, outcome and report, where its review stands — its
    stages, the stage, round and check under way, its rejections, the owner's question its work waits on and
    whether it gave its checkout up meanwhile, the words its due check is told with and when it came due, and when
    its present review wait began, was last told and was raised to the owner (`docs/job-review.md`) —, the name and
    SHA-256 of each file the job named as made for whoever asked for the work (`results`), when the
    wait it has not yet told its orderer of began, when its present wait began,
    was last told and was raised to the owner (`wait_since`, `wait_told_at`, `wait_raised_at`,
    `docs/agent-control.md`, 「A long wait is told again and raised」), whether the notice of its
    end is owed yet, whether its ended job's
    lease is kept standing for the item's close, what its send spent (its
    input, output, cache-read and cache-write tokens) and their sum, its cost in millionths of a US dollar and
    the supply source it last went out on, the prompt it was launched with and the
    newest of its item's notes that prompt carried, and the words of the send it carries until that send ends, which a server that starts launches a job whose send had not gone out again from (`docs/sessions.md`, 「A restart hands the session over」);
    `job_sessions`, one row a session a send of a job started, with the job and when; `job_words`, one row a word
    for a job that runs — said to it or a note added to its item — with who said it, the note it came from, when
    it was kept, when a send of the job took it and which outcome — taken, waiting or kept — the job's log last
    said of it (`docs/agent-control.md`, 「Words for a running job」); and what a session carries: `session_work`, its item and results, and `session_loads`,
    the documents loaded into it (`docs/api.md`, 「Assignments and jobs」);
  - the run ledger: `runs`, one row a run — its supervisor or its role and path, its title, its room, its `work_unit`, the
    account or unit its agent was seated on when it opened (`owner_account` and `owner_unit`, below), how deep
    it runs, its bound, when it started and finished in epoch milliseconds, how it ended, who started it, the
    tokens its context held, what it spent (its input, output, cache-read and cache-write tokens, and its
    cost in millionths of a US dollar) and the supply source it went out on, the
    search it carried, the round it belongs to, the message its answer went out as and whether agency carries its send — opened and closed by the job unit, and a job send's, a chat send's and a role session's send's by agency (`docs/api.md`,
    「runs」, `docs/run-records.md`, 「The run ledger」); a room forgotten takes its runs with it, and a
    supervisor's reset of its conversation takes the supervisor's and those of the rooms it answers alone
    (`docs/supervisors.md`, 「Starting it afresh」);
  - the clocks runs are held to and the asks past them: `run_clocks`, one row a clocked run — its name,
    the name it runs under, its role or supervisor, what it is doing, when it started, its clock and when
    it ended — and `clock_asks`, one row an ask — the run, the facts it carried, when it was asked, the
    verdict, until when a keep holds, who gave it, why and when it closed
    (`docs/agent-control.md`, 「A clock asks, it never cuts」); a row ended a week ago goes as the next
    clock is opened;
  - the events the stream carries: `stream_events`, one row an event — its number, its kind, when it was
    published in epoch milliseconds and its data as JSON — the newest 50,000 kept, its numbering kept in
    two settings rows (below; `docs/api.md`, 「events」);
  - the life of a send: `run_liveness`, one row a send put into a program's pane, keyed by the send's
    execution — its run, line and session, its phase, the pane, the program's pid and birth, the record
    files it reads, herdr's last reading of the pane and when, the record's length and when it last grew,
    when the place last took a status-line call and a hook event, when it opened and was last written,
    and its ending, when it ended and the reading the ending stood on — opened as the send opens, written
    as its wait looks and closed with its ending (`docs/agent-control.md`, 「Telling that a send's program
    is gone」); a row ended a week ago goes as a send's next row is opened;
  - when each held session last answered: `answered_at`, epoch milliseconds, on `supervisors`,
    `own_room_sessions` and `room_sessions`, empty where no session is held;
  - the system prompt each supervisor's harness session opened on: `session_prompts`, one row a session by the
    name agency knows it by (`docs/supervisors.md`, 「A changed system prompt」);
  - the supervisors' room sessions and settings: `room_sessions`, `own_room_sessions`, the
    session a supervisor of the agent scope holds in a room with a program of its own (`docs/supervisors.md`, 「A
    room with a program of its own」),
    `supervisor_settings` (`docs/supervisors.md`, 「Its settings」), `room_session_settings`, what a room keeps over
    its supervisor's settings (`docs/supervisors.md`, 「A room's own settings」), `live_talk_settings_rooms`, the room
    whose settings a room's live talk reads in place of its own, and `supervisor_sleep`, one row a supervisor's
    sleep — whether it sleeps, its own hour or none, the day it last slept for and when it last tried
    (`docs/sleep.md`, 「Its setting」);
    the window a room holds open for an agent is the room's owner's, and agency keeps none;
  - the pairs of supervisors that share their memories: `supervisor_memory_shares`, one row a pair, its two names
    in byte order, with who set it and when (`docs/supervisors.md`, 「Sharing memories」);
  - the lines one BMO handed another: `relays`, one row a line — the sending and receiving BMOs, the room,
    the line, the kind, `relay` or `chat`, the state it came to, the answer or the reason, and when it was
    sent in epoch milliseconds (`docs/relays.md`, 「The record」);
  - the notices owed to an orderer or the owner: `notices`, agency's outbox, one row a notice keyed by its kind
    — the receiver's route it goes by (an instruction or a withdrawal), the body it is told
    with as JSON, how it is kept once told (let go, kept or standing), the mark it was owed for, the
    receiver's id of the copy told last, when it was owed, when it was last told, when it is due next, how
    many tries it took and the last one's failure, and, for a notice told once or kept, whether it waits for the receiver to
    say a send carried it, when the receiver first took it and how often it was told again — written as a notice is
    owed and sent until the receiver takes it (`docs/agent-control.md`, 「An item's change is told to its orderer」);
  - the queue's reasons and its asks (`docs/agent-control.md`, 「The queue's standing, and why each item waits」 and 「A free seat asks for the top item of its place」): `queue_reasons`, one row a waiting item
    (`item:<number>`) or a free agent (`agent:<name>`, its kind `idle` where it is idle) — its reason as the standing
    says it, the one word a screen has fixed words of its own for, whose
    it is (`system` or `orderer`), since when the same reason holds and when the minute pass last read it —, written
    whole by each pass; and `queue_asks`, one row an ask a seat put to its supervisor over one item — the seat, the
    item's place, the job service's question it was answered on, its state (`open` while the supervisor holds
    it, `pending` while its `start` answer is kept, then `launched`,
    `waiting`, `refused` or `withdrawn`), the answer it got, the sentence of why, when it was last told, and for a
    kept answer the moment the item last changed, moved on by each try that did not start, from which its lapse is
    read;
  - what the store of extensions holds beside the tool host's catalogue: `catalogue_pieces`, one row an instruction
    piece an installed content item left with an account — the item's key, whether it is that item's persona, its
    system prompt or its voice, the text, the version it came with and when it was stood (`docs/person-nodes.md`, 「Shared
    apps」); `catalogue_owners`, one row a shared plugin — its relation object and the account that owns it
    (`docs/account-isolation.md`, 「Relations」); `supervisor_choices`, one row a persona or a voice chosen for a
    supervisor — the account that chose it, the item and for a voice its name at the speech service
    (`docs/supervisors.md`, 「A chosen persona and voice」); `catalogue_github`, one row an item a company's store installed from a GitHub repository — its
    catalogue id, where it came from, the ref and commit it is pinned to, whether a public list named it (`listed`), who installed it, when the repository was
    last looked at, what stands there now and whether that makes an update wait (`docs/person-nodes.md`,
    「Installing from a repository」); `catalogue_index`, one row a public plugin list — its address, its file as last read with its `ETag`, when it was read and asked, and why the latest look failed (`docs/api.md`, 「The public plugin lists」); and `catalogue_registry`, one row an item a company's store installed from an
    outside skill registry — its catalogue id, the registry, publisher and slug it came from, the version and source
    hash it is pinned to, the registry's verdict, who installed it, when the registry was last looked at, the newest
    version seen there and whether that makes an update wait (`docs/person-nodes.md`,
    「Installing from a registry」);
  - the owner relations agency wrote to the account service: `relation_writes`, one row a tuple — its object,
    its subject and when it was written — so a removal takes back only what agency wrote
    (`docs/account-isolation.md`, 「Relations」);
  - the pipelines a job may run: `pipelines`, one row a name — its latest version and when it was removed, if it
    was —, and `pipeline_versions`, one row a version written — the definition of nodes and edges, who wrote it
    (`install` or a caller) and when — never changed once written (`docs/job-review.md`, 「Stages」);
  - the checks run when a coder says the work is done: `work_checks`, one row a check — its name, label, the shell
    command that runs in a checkout, the words handed back to the coder where it fails, the repositories it is
    for (none is every one), whether it runs once a job, whether it is on, how many seconds it may run and when
    it was last changed — and `work_check_seeded`, the name of every check the policy has given
    (`docs/job-review.md`, 「The worker's word that the work is done」);
  - the rest windows: `rest_windows`, one row a window — the account it is the own of (none for the platform's),
    whether it is for every provider, the ISO weekdays it starts on (a JSON list), its start and end as `HH:MM`, its
    IANA time zone and when it was last written —, `rest_window_providers`, the providers a window names, and
    `account_rest_without_defaults`, the providers an account takes none of the platform's windows for;
    `provider_peak_seeded` holds the name of every window the policy has given; an agent keeps `peak_rest` and
    `peak_work_until`, a slot request `under_way` (`docs/peak-hours.md`);
  - the settings, below.
- **The run records are the receiver's,** not this store's: what a send wrote down beside its run is
  kept by the receiver, beside the run it was written under (`docs/api.md`, 「Tables a consumer
  shares」).
- **Ownership of a row stands in the same two columns across the tables that hold an owner:** `owner_account`,
  the id of the user it belongs to, or `owner_unit`, the organisation unit it belongs to, never both and
  neither for the platform's own. The repositories, the roles' agents, the Claude accounts, the personal supply
  and the registrations are alike in this, while a supervisor holds `owner_account` alone, since no organisation
  holds an agent, and a run's ledger row carries its agent's
  owners in the same two columns as it opened (`docs/run-records.md`, 「The run ledger」); what a run's row
  names the unit its work runs under is its own `work_unit`, which is no owner.
- **Agency reads an account's owner and never fills one in itself,** since who the users are is the caller's;
  the owner of a supervisor or a repository is the one its registration is handed, and agency never chooses
  one itself.
- **A supervisor's `prompts`** names the folder under `prompts/agents/` that holds what that supervisor alone
  is given, one plain name, or none for one given no folder of its own, as a supervisor added on the console
  starts; a repository's names the folder its rules are read from. A pieces-shaped send's persona is read
  from this folder, never from the agent's name (`docs/harness-machine.md`, 「A supervisor's system
  prompt」). Whoever makes the row writes it, a seed among them; a row written without it names none.

## The settings table

- **One row per key, a text value each,** for the values agency keeps that need no table of their own.
- **The families it holds,** a family being a key or a key with a suffix after its colon:
  - a run's cancellation, `execution_cancel:*`, and the owner's switch on each provider,
    `provider_switch:*` by the provider, which the agent host reads again before it starts a child
    (`docs/agent-control.md`, 「The host」);
  - an agent's sampling, `agent_sampling:*`, and its own gate switches, `agent_gate:*`, which agency keeps
    and a send's consumer reads;
  - a supervisor's session record, `agent_session:*`;
  - the replacements supervisors' sessions owe, kept until they are made: `handoff_owed:*` by the agent, why
    its one session across rooms owes one, and `room_handoff_owed:*` by the agent and the room, as JSON, the
    handover a room's own session owes, why, and what its handoff send goes out on (`docs/sessions.md`,
    「Session replacement」);
  - when a supervisor's session was last asked for its handoff, `handoff_asked:*` by the agent and the room,
    which paces the asks to one a minute (`docs/sessions.md`, 「A restart hands the session over」);
  - who holds a session and why its prefix last changed, `session_holder:*` by the session's id, as JSON;
  - a supervisor's session opened without the handoff it was owed, `handoff_lost:*` by the session's id, kept
    with the moment, followed by `skipped` where it was skipped on purpose, until a send begun after it has answered,
    and read back on its state as `handoffLost` and `handoffSkipped`;
  - the agent picked for a feature, `agent_function:*` by the feature's name, an agent's name or `off`;
  - the agent a role's first road was given to, `<role>_road_given`, that the road was judged,
    `<role>_road_tried`, why a role waits for a model, `<role>_road_wanting`, as JSON, what a model's trial found,
    `role_trial:<trial>:<words' digest>:<provider>:<model>:<upstream model>`, and whether a registered model reads
    pictures, `picture_probe:<model>:<upstream model>` (`docs/agent-roles.md`, 「A role's first road」);
  - the roads an agent's last questions failed on, `agent_road_failed:<agent>`, as JSON (`docs/own-llm.md`,
    「An agent answers as a model」);
  - a send in flight, `run_in_flight:*` by its run, as JSON: the session, the caller's
    key, the agent, the room, the send's run in the ledger, the job and when it began, kept while the send goes and read by the next server's start (`docs/sessions.md`, 「A restart hands the session over」);
  - the node a send in flight waits on, `run_node_wait:*` by its run, the node's name, kept while the send
    waits for a person's node to be heard and let go with the send, read by the deployment's quiet and the next
    server's start (`docs/person-nodes.md`, 「Which node is a person's」);
  - a keyed send's end, `send_end:*` by the session and the caller's key, as JSON: the session, the key, the
    send's `SendEnd`, its `prefix`, any `refused` code and when it ended, kept for the span `policy/send-keys.toml` names so a send repeated
    with the key is answered with it (`docs/api.md`, 「sessions」), and dropped past it by the
    reconciliation's pass;
  - the event stream's numbering: `event_numbers_reserved`, the number every number a process gave
    stays below, written ahead of the numbers a process gives, and `events_dropped_through`, the
    highest number the store has dropped (`docs/api.md`, 「events」);
  - the four switches of `docs/api.md`, 「settings」, while each still stands in a row: the research
    supervisor, the deploy flush minutes and the two DeepSeek secret names now stand on the delegation chain's
    platform links, and a row found as the server settles is moved onto its link once and given up; where no
    account service is named, the row keeps the value (`docs/store.md`, 「Its tables」 says which keys:
    `research_supervisor`, `deploy_flush_minutes`, `deepseek_card_secret`, `deepseek_login_secret`);
  - the queue notices' spans and sizes of `docs/api.md`, 「settings」, each under its own key, the setting's name
    in snake case (`notice_retell_seconds`,
    `notice_owe_grace_seconds`, `wait_retell_seconds`, `wait_raise_seconds`, `starting_seconds`,
    `deploy_stale_minutes`), a positive whole number, absent where the default stands;
  - the overrun watch of `docs/api.md`, 「settings」: `overrun_watch`, `true` or `false`, and `overrun_limits`, a
    JSON list of each kind's minutes and its repositories', each absent where the policy's stands;
  - the live talk review switch of `docs/api.md`, 「settings」: `live_review`, `true` or `false`, absent while it
    was never set, which reads as off;
  - `live_review_owners`, the owners whose supervisors reviewed their own live talks before that switch, a JSON
    list with the platform as null, written by the migration that dropped the column and removed once the server
    has carried it to `live_review`;
  - the background work's bounds of `docs/api.md`, 「settings」: `background_processor_percent` and
    `background_memory_percent`, each a positive whole number, and `background_spared_units` and
    `unswapped_units`, each a JSON array of unit name patterns, each absent where the default stands;
  - a hook registration that outlives a restart, `hook_kept:*` by its point, as JSON: its address and the name of
    the token file under the data root's `env/`, never the token (`docs/api.md`, 「hooks」);
  - a person's supply notice told once, `supply_told:*` by the key or login and the moment it was found refused
    (`docs/supply.md`, 「Running out mid-send」);
  - a supervisor's reset point, `reset_point:*` (`docs/supervisors.md`, 「What the reset cuts off」);
  - the machine watch's notes: `herdr_leftovers_told`;
  - the logins watch's notes: `claude_node_token_gone:*` and its notice keys;
  - a job's road and its stop: `job_route_block:*`, `job_stop:*`;
  - the browser mark of a job's send, `job_browser:*` by the job, as JSON: the send's part and its looks,
    by call where the command named one
    (`docs/live-claude-guard.md`, 「A job looks at a screen once, and once more after a mend」);
  - the queue's notices (`docs/agent-control.md`, 「A free seat asks for the top item of its place」,
    「An idle agent with nothing to take is told to those it works for」 and 「An item's change is told to its
    orderer」): the moment an item was first seen keeping a free agent of a role and
    model from work, `queue_agent_unused:*`, and the mark that its receiver was told of it,
    `queue_agent_unused_told:*`, both by the item, receiver, role and model (`<item>:<receiver>:<role>:<model>`); the label
    values last published to the job service, `label_values:*`
    by the label (「A label agency does not hold is refused as it is set」); the marks of a notice owed once, by
    the item or the job it tells of, `queue_paused_told:*`, `queue_unlaunchable_told:*`, `queue_agent_told:*`
    (the item's refused `agent` label), `queue_role_told:*` (the item's unknown `role` label),
    `queue_no_candidate_told:*` (the role and model told as having no candidate), `queue_draft_told:*`,
    `queue_wait_told:*`, `queue_room_told:*` (the kind of reason an item was told to its orderer under),
    `queue_take_failed:*` (an item the ordered take could not work: the road of the take that failed it, the
    sentence said of it and the moment it was kept, as one JSON record; let go when that road is worked for the
    item, or the item leaves the queue — never by a look that did not reach it: 「A take that cannot work an item
    says so」 in `docs/agent-control.md`),
    `job_moved_told:*` and `job_close_mark:*` (the moment the item was found left leased, renewed while its commit waits for a deployment); the last state told of each registration and each node,
    `model_state:*` and `node_link:*`; the job service's event cursor,
    `job_events_after`, past which no event's notice is left unwritten; and the deployment watch's
    `deploy_watch`, as JSON, the unit last judged for each deploy root under `judged` and the units seen
    running and not yet judged, each with its deploy root, under `running`, and the items each carried when first seen, under `carried` (`docs/agent-control.md`, 「A
    deployment that did not go live is told」); and the deploy queue's flush's: `deploy_flush_last`, the epoch
    milliseconds of the last flush, and `deploy_stalls`, as JSON, the moment each waiting commit was first read free to deploy under
    `since`, keyed by its repository, item and commit, those told as waiting too long under `stale` with how many
    times each was told, and each
    repository told as one nothing deploys under `undeployable`, with the waiting commits it was told for
    (`docs/agent-control.md`, 「The deploy queue is flushed every hour」);
  - the machine's room: its seven limits, `machine_limit:<name>`, the launcher's notice of launches held,
    `machine_launch_held`, its `at` and `held` as JSON, and the last state of the room told to the owner,
    `machine_room_told`, `held`, `free` or `short:<epoch ms>`; and the job and item a job's run named while it
    goes, `worker_job:*` by the checkout, as JSON (`docs/agent-control.md`, 「Room on the machine」);
  - the rest: `rest_until`, `rest_until:*`, each a moment in epoch seconds, `rest_kind`, and `rest_told`, the
    kind of the silence told as it began, kept until its end is answered; and one model's rest on one login,
    `model_rest:<account>:<model>`, as JSON: its `until` in epoch seconds, none where it waits for the
    login's next reading, and the moment it was `written` (`docs/cache-fallback.md`, 「The account
    judgement」);
  - an account's unread mark, `usage_windows_unread:*` by the account, the moment its reader first found
    its token could not be read with (`docs/usage-windows.md`, 「The Claude account reader」);
  - an account's credits mark, `usage_credits_pay:*` by the account, the moment a reading last found its
    usage credits paying (`docs/usage-windows.md`, 「What reads the windows」).
  No setting names a platform administrator: that standing is the account service's relation
  (`docs/account-isolation.md`, 「Relations」).

## Its seeds

- **The values are the deployment's,** handed to the settling by whoever settles the store; the store
  names none of them and supplies only when each is written.
- **Agency's server settles the store as it starts** with the values agency's policy declares
  (`docs/policy.md`): the account `policy/seeds.toml` names, its credential the Claude Code login
  directory of the machine the server runs on — `CLAUDE_CONFIG_DIR`, else `.claude` under the home
  folder; the catalogue entries `policy/seeds.toml` declares, of which the repository's own declares none,
  since a model file is a deployment's; the base prompts `policy/base-prompts.toml` declares, each with the
  text of its seed file under the code tree's `prompts/base/`; the checks `policy/work-checks.toml` declares, the peak hours `policy/peak-hours.toml` declares, and the roles `policy/roles.toml` declares,
  each with its prompt and its description as `docs/agent-roles.md`, 「The roles the policy seeds」, states
  them — a prompt file's text under the code tree's `prompts/roles/` and the declaration's description — its
  provider order and its compaction threshold, and each provider prompt the declaration names, its file's text
  under `prompts/roles/`, given once by the role and the provider whether the role was seeded then or before. A
  supervisor and a repository are the deployment's to add; the registry's provider is named on a road by the
  owner.
- **The settling** brings the store to its shape (「Its tables」), then writes every seed and the release's
  prompts in one transaction.
- **The prompts follow the release.** A prompt the release gives — a role's own, a role's for one provider, or
  a base prompt — is written over every row marked `follows_release` as the store is settled, and a row whose
  text already equals the release's is not written at all, so a start that changed no prompt changes no row
  and moves no run's cached prefix. The mark says which row is whose, so nothing is guessed from the text as
  the server starts: the write that changes a prompt text marks its row a person's own, and a row so marked is
  never read by these statements. Where the release gives a slot no text — a role whose declaration names no
  prompt file, a prompt the release no longer declares — there is nothing to follow and the row stands as it
  is. A prompt put back to following the release takes the release's text at once and waits on no start
  (`docs/agent-roles.md`, 「The roles the policy seeds」, `docs/base-prompts.md`, 「How a seed reaches the
  store」).
- **The mark's beginning** is one decision over the rows that stood before it: a text equal to a text the
  repository has given for that prompt, trailing whitespace aside, follows the release, and any other text is
  a person's own and stays. A base prompt a caller saved is their own whatever its text, since its row already
  names the save. The record of texts released is part of the build, so a machine that only runs the service
  needs no repository history to settle its store.
- **The account:** a store holding no account is given the one the seed names, the login the machine
  already has; a list the owner has written to is left alone.
- **No row is filed under an account by the settling:** a supervisor, an agent or a slot of no account stays the
  platform's, and a supervisor of no owner has its sends refused (`docs/agent-ownership.md`, 「What the
  supervisor's row carries」).
- **The roles' declarations:** each role holding no declaration is given one,
  `platform-<role>`, made of the role's first switched-on agent of no owner, its owner none and marked
  `declared` (`docs/role-agents.md`, 「What an agent is」); a role with no such agent holds none.
- **The model catalogue:** its entries are written once, as its table is made (`docs/model-catalogue.md`,
  「Where it is kept」).
- **The roles:** each is given once by its name and recorded as given, a role of its name already held
  left as it stands and one the owner removed left removed; its prompt is given with it and marked as the
  release's, and reaches the row again from then on (「The prompts follow the release」); the order the policy
  declares them in is the order a screen lists them, and a role added later is listed after them. Every other
  field of the row — its label, bundles, description, line, sessions, threshold, order and cap — is given with
  the role once and left to the owner after.
- **The work checks:** each check `policy/work-checks.toml` declares is given once by its name and recorded as
  given, so one the owner removed stays removed after a later settling and one the owner changed is left as it
  is; a check of its name already held stands. They follow no release: a correction to a seeded command is carried by
  a migration, which reaches only a row whose command still equals the old seed's.
- **The peak hours:** each window `policy/peak-hours.toml` declares is given once by its name and recorded as
  given, so one the owner removed or changed stays so.
- **The base prompts:** each is given once by its name and recorded as given, a prompt of its name
  already kept left as it stands and one the owner removed left removed, its text marked as the release's where
  the row is written now; the agents its declaration
  names are given the choice of it only where its prompt is written (`docs/base-prompts.md`, 「The
  seeds」).

## Connecting

- **The store's address** is the one `BMO_ARCHIVE_URL` names: in the process's own environment, else in
  the server's environment file, the data root's `env/agency.env`, else the one the data root's
  `env/archive-url` holds; a process with none of them names no store.
- **The address stays with agency's own processes.** A program agency starts is not handed it: the
  variable names agency's store, not the archive that program reads. A program reads its own archive
  from the data root's setting, and a command of agency's that runs inside a program's session finds
  the store in `env/agency.env`, which the deployment keeps and the session does not replace.
- **The server's store is the canonical one.** The server reads `env/agency.env` as its unit's
  environment, and the command and the model gateway, which run without it, read the address out of the
  same file, so the registry the command writes, the one the gateway serves and the one the server runs on
  are one. `env/archive-url` names another service's database where both files stand, and agency reads it
  only on an installation whose `env/agency.env` names no store.
- **The service opens a pool,** which never hands out a connection opened before the store's shape last
  moved under the process: a statement met with PostgreSQL's code for a plan whose table moved is run
  once more on a fresh connection.
- **A tool or a host handed the store's address opens one read-only connection,** but for the model
  gateway's request records, which its launcher writes on a connection of their own, one row a statement:
  every transaction on a read-only connection is read-only, and an opening the server refuses while it restarts is tried again with a doubling
  pause until the server answers, however long its restart takes.
- **Every number is bound at its widest,** a whole number as a 64-bit integer and a fraction as a
  double, so a statement prepared once takes every later value.
