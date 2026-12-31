# The boundary API

This document is agency's boundary: every route it exposes, every event it publishes, every hook a
consumer registers, and the tables whose shape a consumer reads or writes. A consumer reaches agency
only across this boundary and never into a crate or a module behind it; agency reaches a consumer only
by publishing an event or calling a hook the consumer registered. What a send is told, whom an agent
answers, which role a piece of work runs as, and whether an answer may go out are the
consumer's, decided above this boundary and handed in; agency supplies, carries and controls, and judges
none of it.

`docs/openapi.json` is the machine contract: every route's parameters, bodies, answers and codes, the
events, the tools of the harness plugin, and the removed and moved-out members. It is generated from
the service's own types by `bmo-agency openapi`, each route saying what it is where it registers
(`moved!`; the catalogue's in a short table beside the generator), over what the committed document holds of the routes this binary does not link; a test fails
where the committed document differs from what the code generates. The pipeline's routes are linked into
bmo-pipeline's program alone, so after a change of one the document is written by `bmo-pipeline openapi`,
and bmo-pipeline's tests hold the committed document to every route of both. The committed document is compiled
into the program, so write a new one to another file and move it over; redirecting into `docs/openapi.json`
empties it before the build reads it. This document states what the routes are for and how the pieces fit; where
a field's exact shape matters, the OpenAPI document is the one to read.

## The shapes the boundary is made of

- **A route** is an operation agency's server answers: a verb and a path, a request body and a response
  body, and the status codes and kebab-case outcome codes it answers with.
- **An event** is something agency publishes as it happens. Agency does not wait on a subscriber and reads
  nothing back from one.
- **A hook** is a decision agency hands up: a consumer registers one, and agency calls it at the point
  named. Every hook has a default that does nothing.
- **A table** whose contract is shared is one a consumer reads or writes directly beside agency.
- **A client** is the Rust crate and the TypeScript package agency publishes from `docs/openapi.json`.

## Versioning

- The version is the set's (bmo-chat's `docs/conventions.md`, 「Versions」): a release tags the commit
  `v<version>`, a build reads it off the tag and the testbed hands it to the build as `BMO_VERSION`, and the
  MCP server names it. The workspace manifest's version and the OpenAPI document's are a placeholder that
  never moves; a deployment is told apart by its commit.
- A change to this document and a change to the boundary go in one commit. A change to a route, an event, a
  hook or a shared table's contract repairs this document in the same commit.
- Toward the next release, a removed or renamed route, field or event counts as a major step, an addition as
  a minor one, anything else as a patch.

## The control port

- Every route is answered by agency's server, `bin/agency-server`, on the loopback, on the port
  `AGENCY_CONTROL_PORT` names (3220 where it names none), under `Authorization: Bearer <bearer>`: a unit's key, the
  token `AGENCY_CONTROL_TOKEN` holds (the old token a key is followed by: `docs/account-isolation.md`, 「A unit's
  key」) or, on the routes below, a run's session token. A request with no bearer, or one the server cannot take for
  any of them, is answered 401, as is any such bearer on a path no route answers.
- **A client reads the port from the data root's `env/agency.env`** where its own environment names none.
- **A route a run calls for itself also takes the run's session token,** the `BMO_MCP_TOKEN` the tool host
  issued the run's program (`docs/tools.md`, 「The session record」), since a run's program is handed no
  control token. The server asks the tool host for the record the token stands for, with the host's issuer
  token, and the route answers for the record's holder alone, by its name and the capabilities the record
  holds. These routes take it:
  - `POST /borrowings` and `POST /work-done`, a job's own calls;
  - `GET` and `POST /repositories`, and `GET`, `PATCH` and `DELETE /repositories/{repositoryName}`;
  - `GET /roles`, `GET /roles/{roleName}`, `GET /supervisors` and `GET /supervisors/{supervisorName}`;
  - `GET` and `POST /role-agents`, and `GET`, `PATCH` and `DELETE /role-agents/{agentName}`.

  A session token on any other route is judged as a unit's key, which it is none of, and refused 401 or 403, as
  is one the host does not know or cannot be asked about. On each of these routes the run's own tuple judges the
  call as well (`docs/account-isolation.md`, 「Relations」): the run must be open and act for an owner who holds
  what the route needs, else 403 `run-ended` or `run-not-acting`.
- **On the repository, role, role agent and supervisor routes, a repository's removal aside, a session token acts
  as its supervisor's account,** whatever `Owner-Key` or `Owner-Role` it carries, and reaches what that account reaches
  (「Who a caller acts for」). A holder that is no supervisor of an account, a job's or a seat's token among them,
  is refused 403 `run-withheld` on a read and on a role agent's add, change or removal, and `addition-withheld`
  on a repository's add or change. A read of a role keeps the agents that account reaches alone.
- **A unit also calls under its key,** `Authorization: Bearer <key>`: the account service answers which unit the key
  belongs to and whether it holds `viewer` (a GET) or `editor` (any other method) on `agency/route:<first path
  segment>`, and, where the call names a person with `Owner-Key`, `act_for` on that person's `agency/user:<id>`.
  Agency declares what each unit holds in its `relations.toml`. A key it holds nothing for is answered 403, one that
  cannot be judged 503.
- Both variables stand in the data root's `env/agency.env`. A verb whose environment names no port reads the
  port there, under the data root `BMO_DATA_DIR` names: a job's own program is handed neither variable
  (`docs/agent-control.md`, 「A run apart is handed the launcher's `HOME` by name」), and a verb it runs reaches
  the server on the deployment's port all the same. Of the verbs `bmo-agency quiet`, the
  deployment's own, reads the token there, and so do `supervisor add` and `supervisor greet` in a process holding no
  run's session token (`docs/cli.md`, 「A supervisor added from the shell」), as do the hosted tools and the agent
  host's own calls; a job asks with its session token instead (above). A program agency starts that
  holds the token is handed it as the file it stands in, `AGENCY_CONTROL_TOKEN_FILE` (`docs/agent-control.md`,
  「A token is handed as the file it stands in」), and every reader of the token reads that file where the
  variable is not set.
- **The control token** is the installer's token `agency.control`, minted as `sk-bmo-` followed by 64 hex
  characters, so the shared secret shapes find it by its prefix; one minted before without the prefix keeps
  working, since the server compares the token whole. `bmo install --rotate agency.control` makes it anew: the
  new token replaces the old in `env/agency.token`, `env/agency.env` and the console's `env/web-console.env`,
  and the services reading it are restarted.
- The same file names the variables a line hands the session records of its runs
  (`docs/tools.md`, 「A tool's folder」): for the chat and worker lines, `BMO_GATE_URL`, the gate's address, and
  `BMO_GATE_TOKEN_FILE`, the path of the gate's token file under the data root's `env/`.
- The same file names the tool host's port, `BMO_MCP_HOST_PORT`, with the value the tool host's own
  `env/pocket.env` gives it (3290 where neither names one): every MCP configuration agency writes points
  its tool host servers at that port, and a line whose port is not the host's has no tool of the host's,
  a dsh session refusing to open on it.
- A route takes and answers JSON, keys in camelCase, times in epoch milliseconds, ids as signed 64-bit
  integers. A failure is a non-2xx status with `code` and `error`. A list is a page: `items` and `more`,
  asked with `after` or `before` and `limit`.
- A route that changes state takes a PATCH with the field it changes; an action that leaves a record is a
  POST creating it; a computation that keeps nothing is a POST named for its result.
- **A field a body may leave out is optional in the document and the clients,** and a body that leaves it out
  asks nothing of it: a change leaves it as it stands, an ask takes its default. A caller sends only what it
  means; where a route reads `null` as a value of its own — clearing a field, `auto` — the route says so.
- **A path segment is percent-decoded once before a route reads it,** so a name escaped the standard way and
  the same name written plain reach the same record, and a segment may carry a reserved character, `/`
  among them, escaped. A segment whose escape is not a `%` followed by two hex digits, or that decodes to
  bytes that are not UTF-8, is answered 400 `bad-path-escape`.
- No path carries a version. A gateway mounts the service under `/api/agency/` and passes the path on
  unchanged.
- Where the job pipeline's routes are served apart, a request on a path and method agency does not answer goes
  to the pipeline, which judges it (「Sessions」).

### Who a caller acts for

- **The console names the signed-in person on a call** with `Owner-Key`, the account's user id, and
  `Owner-Role`, `administrator` or `member`, the same headers it sets on every call it relays.
- **A caller carrying neither header is a service of the deployment** — a unit under its key, a tool, a job, the shell —
  and keeps every route's present behaviour on the routes its key holds the door of (`docs/account-isolation.md`,
  「A unit's key」). It reaches every row of such a route; no call is the platform's by naming no one. A run's
  session token is never the service's (「The control port」).
- **A call the server makes on its own boundary is the service's call,** made on the control token it answers its
  callers with and judged as any outside caller's would be. Its refusal comes back with the machine-read code the
  route answered by, beside its sentence, so the calling module can act on which rule stopped it — the ordered take
  telling a block that will pass from an answer that cannot be taken (`docs/agent-control.md`, 「A kept answer is
  carried out when the block has passed」).
- **A call carrying a key is the person it names, `Owner-Role: administrator` included.** `Owner-Role` widens no
  reach on any route this section governs. What that person may see, change or use is the account service's
  relations' word (`docs/account-isolation.md`, 「Relations」), checked as the call is judged and recorded nowhere
  in agency: a row filed under an account or a unit they hold `editor` on, which its owner holds, and the units
  they head. A person the relations answer `admin` on the platform is a platform administrator, and there may be
  several: beside what they reach as a person, they reach the platform's own rows, those filed under no account and
  no unit, change the roles, file a row under another account and act on the platform's supply as the platform
  does. Whether anyone reaches another account's rows is the relations' answer as well: the account service's rules
  give every platform administrator, and the heads of the units above an owner, `admin` on what the owner holds,
  which counts as `editor` (bmo-web's `docs/accounts.md`, 「Relations」).
  A check the account service does not answer, or a person's call where no account service is named, is refused
  503 `access-unchecked`.
- **A call naming `Owner-Role` and no key is a console login with no user, never the platform's,** and is refused
  403 `forbidden`, as a key that is no user id is.
- **The platform's supply is reached by a platform administrator as the platform reaches it** (`docs/supply.md`,
  「Owned supply」), so on the supply routes, `/fallback`, `/accounts`, `/claude-logins`, `/personal-supply`,
  `/supply-test`, `/gateway-members`, the registry's owner fields under `/models` and the custom providers, a
  platform administrator's call reads every account, each person's roads, and makes the
  changes `docs/supply.md` gives an administrator alone, filing an account under a unit and naming a gateway
  member's or a registration's owner. In what follows, 「the administrator」 is a platform
  administrator so answered.
- **A read of one's own accounts alone is `owned=true`** on `GET /fallback` and `GET /accounts`: the accounts the
  caller holds `owner` on in the relations, filed under them or under a unit they belong to, with no platform slot
  and no person's roads. Standing `admin` owns nothing, so the administrator reads their own as every person does;
  the deployment's own call, which names no person, owns none. A person's own usage and own logins read this way.
- **A member's access to agent management is the console's.** Agent management is five parts, each under the
  console section of the agent management tab that holds it (the web's `docs/accounts.md`, 「Console
  sections」), a role's agents standing under the roles section with the roles:

  | Paths under | Section |
  |---|---|
  | `/supervisors` | `supervisors` |
  | `/roles`, `/role-agents` | `roles` |
  | `/repositories` | `repositories` |
  | `/models` | `models` |
  | `/model-catalogue` | `model-files` |

  The console judges these before it calls (the web's `docs/web.md`, 「Access」): a `GET` or `HEAD` needs the
  section's read, and every other method its write. Agency asks nobody about a person's sections and judges no
  section itself; it answers whoever its token lets in.
- **The agent list is read under any part of agent management.** The console's agent management screen opens
  on any one of its five parts the reader may read, and its shared reads open on any part read: the agent
  list is the supervisors, the roles and the repositories read together, and an agent's own page stands under
  those three parts. So a `GET` or `HEAD` under `/supervisors`, `/roles`, `/role-agents` or `/repositories` goes
  on where the person may read any one of the five sections; a read under `/models` or `/model-catalogue` needs that
  route's own section, and every change needs its own route's write. What the console reads of the agents
  for its own bookkeeping, outside agent management's screen, carries no key and is the deployment's own.
- Agency keeps no permission and no organisation of its own: the console's sections are the only permission, and
  what the organisation says — who heads a unit, the units under it, a setting's value for a person or a unit — is
  asked of the authority when a judgement needs it (「Calls agency makes」), never copied. An authority that is named
  and does not answer makes the call 503 `access-unchecked`, so no access is guessed.
- **A member's change of a repository needs repository management** on the delegation chain, and a repository
  an organisation unit owns is changed by that unit's heads (`docs/repositories.md`, 「Who may add and change a
  repository」 and 「An organisation's repository」). The same rule stands the other resources an organisation
  unit holds: a declaration and a registered model filed under the unit, and the run records of the agents
  given of its declarations, belong to that unit's heads alone — heading the unit is the whole of who
  may, the chain's answer of who writes the unit's link of `agency.unit-resources.manage` being the head
  check, and a head of a unit heading the units below it as the chain answers them. **Such a call asks no
  console section:** a member's `POST` naming `ownerUnit` — a `POST /models` naming `unit` — and a change or
  removal of a row a unit owns asks no section; the chain's head check refuses anyone else.
- **The reach over these rows is bmo-app-sdk's** (its `docs/service.md`, 「The reach over a service's rows」):
  agency names the kind its units' rows are guarded by, `agency.unit-resources.manage`, and reads each row's
  two owner columns; the SDK judges whose a row is, reaches a unit's rows where the chain answers the unit's link
  to the caller as one who writes it, narrows a list by its owner parameters and words the refusals. Where no
  account service is named, a member reaches no unit's rows. A change, an add under a unit and a removal of a
  unit's row ask the SDK's head check on the same link, which goes on where the chain answers the link's entry to
  the caller with `writable` true, a lock above the link withholding it, and refuses a row of a unit the caller
  does not head in the SDK's words. A refusal the SDK words
  carries `whoMay`, who may do what was refused, and `next`, the step to take instead, beside `code` and `error`,
  each where it says one.
- **A section's write reaches a member's own rows alone.** Every row of agent management but a role is filed
  under the login account it belongs to, its `ownerAccount`, the user id `Owner-Key` names, or under an
  organisation unit, its `ownerUnit`, or under neither, the platform's; a body naming both owners is refused.
  A member's change — any method but `GET` and `HEAD` — of a supervisor, a repository or a role agent the path
  names goes on only where that row is filed under the member's own account — one filed under another account,
  or one of the platform's, is refused 403 `forbidden`, the sentence naming the row and whose it is, before
  the route reads the body — or, where the row is filed under a unit, where the member heads it. A row a
  member adds — `POST /supervisors`, `POST /repositories`, `POST /role-agents`, `POST /models` — is filed
  under their own account, or, where the body names `ownerUnit` (`unit` for a model), under a unit they head —
  a role agent excepted, which a unit never holds (「role agents」); a body naming another account as
  `ownerAccount` is refused 403 `forbidden`; a member's change of a role agent keeps its filing the same way. A change naming `ownerAccount` or `ownerUnit` files a repository anew, as an add
  would file it: under an account the caller reaches, under a unit they head, or under the platform where
  `ownerAccount` is null, the platform's and the administrator's call alone; naming both is refused 400. The roles under `/roles` are the platform's presets, and a
  member's `POST`, `PATCH` or `DELETE` under `/roles` is refused 403 `forbidden` whatever the section grants; a person's own roles and their changes over the platform's stand under 「own-roles」. A
  path naming a row the store does not hold goes on to its route, which answers it as it does. The caller
  carrying no key changes every row and files it where the body says. The administrator's call changes the rows
  of its own account and the platform's, and those of the units it heads; a row it adds is filed under the
  platform where the body names no owner, a supervisor under its own account instead, and under the account the
  body names, another's among them.
- **The lists answer the rows the caller reaches.** `GET /supervisors`, `/role-agents`, `/repositories`,
  `/models` and `/runs` answer a member the rows filed under their own account and those filed under the units
  they head, a head above heading the units below; rows of the platform's and of another account stand in no
  member's list, and the read of a single row the reader does not reach is answered as none stood there. Each
  list takes `ownerAccount`, `unit`, and `unitSubtree=true` with `unit` — the named unit and every unit under
  it, the units below read off the account service — and answers only the rows both named and reached; a
  member may name their own account and a unit they head alone, refused 403 `forbidden` otherwise, and values
  that are not ids or name both axes at once are refused 400. The deployment's own call names any owner
  and reaches every row. `platform=true` answers the platform's own rows alone, those filed under no account and no
  unit, to the deployment's call and the administrator's; anyone else is refused 403 `forbidden`, and naming
  `ownerAccount` or `unit` beside it, or any other value, is refused 400. The administrator's call names owners as
  a member does, and a list it narrows by no owner holds the platform's rows beside the rows it reaches as a
  person.
- **The run log and the usage answer the same reach.** A member's read of the log of a run, an agent or a job
  meets the lines written under the agents they reach alone, and a note they write goes into such a log only,
  refused 403 `forbidden` elsewhere; a member's usage figures stand over the work they reach (「log-lines」,
  「accounts, rest and usage」). The deployment's own call reads and writes every line and groups over
  everything; the administrator's call reaches, beside what it reaches as a person, the lines and the work of the
  platform's own agents, filed under no account and no unit.
- **A person's own supply is theirs alone** (`docs/supply.md`, 「What a person brings」). On `/fallback`,
  `/accounts`, `/claude-logins` and `/personal-supply`, a call naming a member with `Owner-Key`, whatever its
  `Owner-Role`, acts on that person's own Claude accounts and keys alone: what it reads holds no other
  account, an account it adds is pinned to that person, a change naming another's account is answered 404
  `unknown-account` as if it stood nowhere, and the actions that order the accounts or choose one are refused 403
  `forbidden`. The administrator's call and the deployment's own read every account in the lists,
  each carrying its `userId`, and of each person's supply only `personalSupply`: the person and the roads their
  supply serves; `GET /accounts` asked by `userName` or `user` still answers whether that person holds a login,
  as the job unit asks it. A key that is not a person's number is refused 403 `forbidden`.

## Routes by resource

### health

| Method | Path | Does |
|---|---|---|
| GET | `/health` | Readiness and version. |
| GET | `/quiet` | The work the server holds that the next server could not pick up. |

**The quiet** answers `Quiet`: `quiet`, true where the server holds no such work, and `work`, one entry for
each send it carries that is no job's, whose agent still stands, and that no program's record names yet, each
with its `run`, `session`, `agent` and `since`, the moment the send began, in epoch milliseconds
(`docs/sessions.md`, 「A restart hands the session over」). `bmo-agency quiet` reads it for the deployment.

**The drain.** Asked to stop by `SIGTERM`, the server stops taking connections and answers any call that
still reaches it `503` `stopping` with `Retry-After`; it ends every event stream with a `stopping` frame,
answers a send still waiting `503` `stopping` with the send's key, and lets every other call in hand
finish within the drain's span, `short_calls_seconds` in `policy/drain.toml`. It then writes every event it
published to the store, given the same span again, and exits. A caller that reads `stopping` asks again once
the server stands; nothing it was carried for is lost by the answer, and a reader resuming its stream there is
sent every event published before the stop.

### events

| Method | Path | Does |
|---|---|---|
| GET | `/events` | Agency's one stream, as server-sent events or a page with `Accept: application/json`. |
| POST | `/events` | A process of agency's own publishes an event. |

An event's SSE name is its kind, `<resource>.<change>` where it tells a member's change, its id is the
service's event number, and its data is `{"id","kind","at","data"}`, the inner `data` the member as a GET
answers it, its key alone for a deleted member, or the fact a kind of its own carries (「Events」 below). A
reader narrows with `kinds`.

- **Numbers only rise.** An event's number is never given twice and keeps rising across the service's
  restarts: a server that starts goes on above every number a process before it gave.
- **What is kept.** Every event the stream carries is kept in the store, the newest 50,000 of them; an
  older one is dropped as newer ones come. A restart drops none.
- **Resuming.** A reader resumes with `Last-Event-ID` or `after`, the last number it read: the stream
  sends every kept event after that number, of the kinds it reads, oldest first, and then the live ones
  as they come, none twice. The page answers the same kept events, `limit` at a time, with `more` where
  there are others after them. A stream opened with no number is sent what is published from then on; a
  page asked with none answers from the oldest kept. A number this numbering never gave is read on from
  the newest number it has given, so what is published after the notice is sent.
- **Told when it is too late.** Where events after the number named are no longer kept — it is older
  than the oldest kept — or the number is one the service never gave, the stream first sends
  `events.missed`, with no id of its own, its data `after`, the number named, and `keptFrom`, the oldest
  number kept or null where none is; the page answers the same as `missed`, null otherwise. What happened
  between is not told again: the reader reads afresh the state it follows, then reads on from the
  events sent after the notice.
- **Told when the server stops.** A server that drains ends every stream it serves with one `stopping`
  frame, with no id of its own, its data `{"kind":"stopping","at"}`, and closes it; the reader opens the
  stream again from the last number it read once the server stands, and loses nothing.

### hooks

| Method | Path | Does |
|---|---|---|
| GET | `/hooks` | The hook points and what is registered at each. |
| PUT | `/hooks/{point}` | Register a downstream's URL at a hook point. |
| DELETE | `/hooks/{point}` | Take a registration away. |
| GET | `/road-verbs` | The verbs a room's road performs, as the consumer answers them. |

The hook points are `typed-line`, `room-title` and `road-verbs`, registered by the receiver, `pane-claims`,
registered by the consumer that owns which panes it keeps standing, `supply`, registered by the consumer
that answers who pays for a person's run, and `room-queue`, registered by the consumer that files a room's work in a
queue of its own (「Hook points」).
The job pipeline answers four more (`agency_server::job_listener`): `job-moment`, each moment of a job's send, answered
with the mark of a check going round in a loop or null; `job-road-left`, the prompt a job's send goes out with on the
next login of its road; `job-session-handed-over`, asked before a job's session is closed; and `agents-changed`, told
as an agent or a role changes. In the server's own process the pipeline registers them as it stands; a pipeline in a
process of its own registers them by address, where each is asked at its `POST /job-hooks`, and each outlives a
restart. To such a pipeline a moment that changes a job's state is not posted but published as `job.moment`
(「Hook points」).
A point nobody registers answers its default, which composes or claims nothing. A registration takes `url` and,
where the consumer checks a bearer, `token`. A point that declares it outlives a restart — `typed-line`, `supply`,
`room-queue` and the job pipeline's four — keeps its address in the store's settings and its token in a file under
the data root's `env/`, `agency-hooks/<point>.token`, and is registered again from them as the server starts;
taking it away removes both. A consumer standing on this machine's loopback is asked under agency's key first, its
registered token sent only where it refuses the key 401 or 403; a consumer elsewhere is sent its registered token
alone. `road-verbs` is what agency asks a room's road, for a caller that holds its words to the verbs that road
performs.

### supervisors

| Method | Path | Does |
|---|---|---|
| GET | `/supervisors` | Every supervisor the caller reaches, each with the account that owns it; a supervisor of one room only with `bound=all`. |
| POST | `/supervisors` | Register a supervisor; it is given its brain. `personaItem`, a persona installed for its owner, is chosen for it in the same write, and one the owner does not hold is 400 with `field` `personaItem`, registering nothing. |
| GET | `/supervisors/{supervisorName}` | One supervisor the caller reaches: its row, order, warming, threshold, gates, sampling, voice and its own voice, and what it stands on now. |
| GET | `/supervisors/{supervisorName}/choices` | The personas and voices to choose from for it, and what is chosen (`docs/supervisors.md`, 「A chosen persona and voice」). |
| GET | `/supervisors/{supervisorName}/choices/persona-picture` | The picture of a persona its owner holds, `item`. |
| PUT | `/supervisors/{supervisorName}/choices` | Choose its persona or voice, or return it to its own. |
| GET | `/supervisors/{supervisorName}/rooms` | The rooms a supervisor's sends went into, each with its last run there. |
| GET | `/supervisors/{supervisorName}/reset-point` | A supervisor's reset point alone. |
| GET | `/supervisors/{supervisorName}/live-review` | Whether a supervisor's ended live talks are reviewed. |
| GET | `/supervisors/{supervisorName}/road` | A supervisor's roads, the one its next send goes out on, and whether it can take a send now. |
| POST | `/supervisors/{supervisorName}/roads` | Add one road to a supervisor's list, at a position. |
| PATCH | `/supervisors/{supervisorName}/roads/{position}` | Change one road of a supervisor's list. |
| DELETE | `/supervisors/{supervisorName}/roads/{position}` | Remove one road of a supervisor's list, never its last. |
| POST | `/supervisors/{supervisorName}/roads/{position}/move` | Move one road of a supervisor's list to another position. |
| POST | `/supervisors/{supervisorName}/roads/{position}/use` | Run a supervisor on one road of its list now, the list's order unchanged. |
| GET | `/supervisors/{supervisorName}/settings` | A supervisor's settings, its system prompt and its room sessions. |
| PATCH | `/supervisors/{supervisorName}/settings` | Change a supervisor's reference switch, persona, generation settings, registration or thinking. |
| GET | `/supervisors/{supervisorName}/memory-shares` | The supervisors a supervisor shares its memories with. |
| PUT | `/supervisors/{supervisorName}/memory-shares` | Set whom a supervisor shares its memories with. |
| GET | `/supervisors/{supervisorName}/sleep` | Whether a supervisor sleeps, at what hour, and its record. |
| PUT | `/supervisors/{supervisorName}/sleep` | Set whether a supervisor sleeps and its own hour. |
| GET | `/supervisors/{supervisorName}/typed-line` | The line a person typed into a supervisor's program that it is on now. |
| POST | `/supervisors/{supervisorName}/resets` | Start a supervisor afresh in the ranges named; `dryRun` counts it first. |
| PATCH | `/supervisors/{supervisorName}` | Change a supervisor's label, call names, road, warming, threshold, gates, sampling or voice, mark whether it serves the platform, or take its seeded mark off. |
| DELETE | `/supervisors/{supervisorName}` | End a supervisor's registration; `forgetBrain` lets its brain go with it. |

- **Every supervisor is a row** (`docs/supervisors.md`), and these routes add, change, reset and end any of
  them alike.
- **A supervisor is owned by a login account,** `ownerAccount`, the id of the user it belongs to, the same id
  an account's `owner_account` names (`docs/store.md`), and never by an organisation unit, which holds no agent
  and declares agents for its people instead: a supervisor is always someone's, and a row that names no account is refused its sends, 422 `no-owner`. A member named
  on the call registers, changes, resets and ends the supervisors of their own account (「Who a caller acts
  for」); the platform's own call writes the owner it is handed and is refused one it names none of.
- **A supervisor answers its row:** `name`, `label`, `ownerAccount`; `aliases`, its call names as one line
  joined by a comma and a space, or null for none (`docs/supervisors.md`, 「Its call names」); `nameTag`, the
  words its answers carry in its owner's own account, or null for the default (`docs/supervisors.md`, 「Its name
  tag」); `icon`, its own icon, the role's where it holds none; `accounts`, its accounts on chat services, each `service`, `number` and `secret` (「Its accounts on chat
  services」); `sessionScope`,
  `promptShape`, `brainFolder`, `repository`, the repository its TODO items go to; its road, `provider`, `model`, `effort`,
  `thinking`, `thinkingBudget`, `answerTokens` and `advisor`, its first road's; `roads`, its roads by rank, and
  `roadInUse`, the position in them of the road its sends try first (`docs/supervisors.md`, 「What a supervisor row
  holds」); `cardRank`, the rank of the demands of
  the runs for it, or null; `researchRoad`, the road the researches it asks go out on (`docs/supervisors.md`,
  「The road its researches take」); `warming`, for each provider whether its prefix is kept warm there; `foldRatio`, its
  compaction threshold; `gates`, `voice` and `sampling`; `seeded`, true for a supervisor the deployment seeds,
  which `DELETE` refuses 409 `seeded`, and which the platform's own call or the administrator's alone takes off with
  `PATCH` naming `seeded: false`, any other caller refused 403 `forbidden`, so a supervisor no longer seeded can be
  ended and registered again; `servesPlatform`, true for a supervisor serving the platform (`docs/supervisors.md`,
  「Serving the platform」), which the platform's own call or the administrator's alone sets with `PATCH`, any other
  caller refused 403 `forbidden`; and `resetPoint`, the moment in epoch milliseconds
  its last reset cut its sends off at (`docs/supervisors.md`, 「What the reset cuts off」), or null where it
  was never reset. The reset also publishes each move of the point as it makes it (「Events」), so a consumer
  that missed one reads the point again here or at `GET /supervisors/{supervisorName}/reset-point`.
- **A supervisor of one room** answers `boundRoom`, the room's number, null for any other
  (`docs/supervisors.md`, 「A supervisor of one room」). The list leaves it out unless the query names `bound=all`.
  Its accounts on chat services, a relay or chat from or to it, a memory share with it, naming it the research
  supervisor and marking it as serving the platform are each refused 409 `room-bound`.
- **`GET /supervisors/{supervisorName}/road`** answers whether the supervisor's road can take a send now, judged
  as a send's start judges it (`docs/provider-order.md`, 「Whether a road can answer」): `supervisor`, its
  road's `provider`, `model`, `effort` and `thinking`, `answers`, true where a send would go out on it now,
  and `reason`, the sentence a send would fail with where it cannot, null where it can. A supervisor of a person
  other than the administrator is judged on the supply its send would take, walked as a send's start walks it but
  reserving nothing (`docs/supply.md`, 「Choosing a source as a run starts」): its road on Claude Code is open on
  the logins that source carries alone, and where no source is left it answers false with the one sentence the send would end with (`docs/supply.md`, 「Why none is left」). A consumer that holds a
  room's send while Claude Code's accounts rest reads it before it lets the send wait: a supervisor whose road
  is on another provider answers through the rest. 404 `not-found` for no supervisor of the name.
- **`GET /supervisors/{supervisorName}/reset-point`** answers `supervisor` and `resetPoint` alone, the same point
  the full read answers, for a consumer that reads it on every send it sends; 404 `not-found` for no supervisor of
  the name. The point's one source is agency's store, which the reset writes; the event and both reads are views
  of it, and a consumer keeps no point of its own.
- **`GET /supervisors/{supervisorName}/live-review`** answers `supervisor` and `liveReview`, true where the
  `liveReview` switch (「settings」) is on and holds for it, for a consumer that asks as a live talk has ended;
  404 `not-found` for no supervisor of the name, and 503 `access-unchecked` where the account service does not say
  whether its owner is an administrator, or has not yet said it of the owners kept from each supervisor's own
  switch (`docs/store.md`, `live_review_owners`), which the server carries to the one switch as it starts, on
  where one of them is the platform or an administrator.
- **`GET /supervisors/{supervisorName}/rooms`** answers `items`, every room the supervisor's sends went into, as
  the run ledger records them (`docs/run-records.md`, 「The run ledger」), the latest first: `roomId`; `runs`, how
  many of its runs the ledger holds there; and `lastRunId`, `lastRunUnit`, `lastStartedAt` and
  `lastFinishedAt` in epoch milliseconds, its latest run there, which a screen opens its log by. Which rooms a
  supervisor answers is the room's owner's — the receiver keeps every room's answerers (`docs/supervisors.md`,
  「Who a send goes out as」) — so this read names where it has spoken, never where it may; a room it answers and
  never spoke in is not listed, and a room forgotten takes its runs with it. 404 `not-found` for no supervisor of
  the name.
- **A road** is `provider`, a provider agency carries, `model`, `effort` (a level of the reasoning policy or
  null), `thinking` (`on`, `off` or null for the provider's own), `thinkingBudget` (a whole number above zero,
  on a provider whose program reads a cap on its thinking, or null for none; `docs/provider-order.md`,
  「Effort and thinking」), `advisor` (a model of the provider's catalogue
  or a family word its program takes, on a provider whose `takesAdvisor` is true, or null for none) and, on the
  registry's provider, `answerTokens` or null (`docs/provider-order.md`, 「What a road is」, 「The advisor」). The
  same shape is an agent's, which may also name `subagentModel` (a model of the provider's catalogue or a family
  word its program takes, on a provider whose `takesSubagentModel` is true, or null for none;
  `docs/provider-order.md`, 「The subagent model」).
- **`POST /supervisors` takes the registration,** each field judged in this order and nothing written until
  all have passed (`docs/supervisors.md`, 「Adding and removing a supervisor」): `name`, a lowercase letter,
  then lowercase letters, digits and hyphens, forty characters at most, held by no supervisor yet, 409
  `name-taken` where one holds it; `label`, given; the road, `provider` and `model` with `effort`, `thinking`,
  `answerTokens` and `advisor` where it names them, judged as a road is (below);
  `repository`, a repository the store holds, or none; `ownerAccount`, an account the caller reaches, else the
  account of the person the call names, an `ownerUnit` refused 422 `unit-holds-no-seat` since an organisation holds
  no supervisor and declares agents instead, the administrator's among them; the deployment's own call, which names no person, names one or is
  refused 400 `owner-required`; and
  `foldRatio`, the first provider's declared default where none is given. The row is written as one added
  on the console is: the `room` scope, the `pieces` shape, warmed on its road's provider, the brain folder
  `agents/<name>`, and no prompt folder. `persona`, where given, is stored as its settings keep it, judged as a
  settings save judges it. A registration under the deployment's agent name (`AGENCY_AGENT_KEY`) is the platform's
  own call's or the administrator's alone, any other caller refused 403 `forbidden`, and is written serving the
  platform (`docs/supervisors.md`, 「Serving the platform」).
- **A supervisor added on the console is added through the receiver,** which owns the rooms it answers: the
  console asks the receiver, the receiver writes the console's room, the supervisor's number there and the
  room's `supervisors` list, and asks `POST /supervisors` for the supervisor's half. Agency holds no room's
  list.
- **A road is refused** 400 `bad-request` with `field` beside `error`, naming the field: no provider or no
  model, a provider agency does not carry, a model the
  provider does not hold — a catalogue that reads and does not name it, a member its gateway road does not
  hold, a registration with no address —, an effort the model does not take, and an advisor (`field`
  `advisor`) on a provider that takes none, one that is neither a model the catalogue holds nor a family word,
  or one the road's model is not paired with (`docs/provider-order.md`, 「The advisor」). A catalogue that
  cannot be read refuses nothing. A body naming `order`, `quotaShare` or `active` is refused 400 with that field: a
  supervisor holds no order and nothing is forced over its road.
- **The answer is 201,** `supervisor`, as the read answers it, and `brain`, what became of its brain:
  `made`, `kept` where one already stood under its key, `none` where no brain is deployed, or `failed`, the
  failure logged. The registration stands whatever the brain answers; the brain is filed under its owner's
  id as the account key, and none is made for a supervisor of no owner.
- **A supervisor's accounts on chat services** (`docs/supervisors.md`, 「Its accounts on chat services」):
  `GET /supervisors/{supervisorName}/accounts` lists them, each `service`, `number` (a string, as the service
  numbers it) and `secret` (the saved secret's name); `PUT /supervisors/{supervisorName}/accounts/{service}`
  stands the one of that service, `number` and `secret` both given, each 1 to 200 characters with no line break,
  else refused 400 naming the field; `PUT` and `PATCH` (which changes the fields it names) answer the account as it
  then stands; `DELETE` removes it, answering the `supervisor` and the `service`, 404 `not-found` where none
  stands. An unknown supervisor is 404 `not-found` on every one.
- **`PATCH /supervisors/{supervisorName}` changes the fields the body names:** `label`, `aliases`, `nameTag` (one
  line of at most forty characters, an emoji in it as written, or null or blank for the default, else refused 400
  with `field` `nameTag`), `icon` (one icon name of the console's set, at most eighty characters with no space, or
  null or blank for the role's, else refused 400 with `field` `icon`), the road —
  `provider` and `model`, both or neither, `effort`, `thinking`, `thinkingBudget`, `answerTokens` and `advisor` —, `warming`, `foldRatio`,
  `cardRank` (a whole number of zero or more, or null for none), `researchRoad` (`{"kind": "agent"}` or null
  for the research agents' own, `{"kind": "supervisor"}`, or `{"kind": "chosen"}` with `provider` and `model`
  judged as a supervisor's road is, else refused 400 with `field` `researchRoad`), `repository`, `gates`,
  `sampling` and `voice`, each judged as the registration judges it; a road's fields it does not name keep what the road
  holds, except that a changed provider or model drops the effort, thinking, thinking budget, answer ceiling
  and advisor the body does not name, since they were the old model's. `aliases` is the whole list of the supervisor's call names, or
  null or an empty list for none: at most ten, each one to forty characters once trimmed and holding no comma,
  else refused 400 `bad-request` with `field` `aliases`. A body naming `order`, `quotaShare` or `active` is
  refused 400 with that field. A changed road — its provider, model, effort, thinking or the budget on it, or its
  answer ceiling —
  reaches the supervisor's next send, and what its sessions held is replaced on it through their handoff: the
  one session across rooms is asked for its handoff through the receiver and let go, each room's own session
  writes its note in one more send on the road it was opened on and its next generation opens on it, and the
  program standing on one of them ends with them so the pane no longer shows the old road. The replacement is
  owed, not made under a send: a send already going finishes where it went out, and its end makes the
  replacement while the agent is quiet (`docs/supervisors.md`, 「Where a supervisor's send runs」). The route
  answers once the change is written and the replacement owed, never waiting for a handoff: the replacement
  is made behind the answer.
- **`DELETE /supervisors/{supervisorName}` ends a registration,** taking `force`, `forgetBrain` and `rooms` in
  its query:
  - 404 `not-found` for no supervisor of the name;
  - 409 `seeded` for a supervisor the deployment seeds, whatever `force` says;
  - 409 `running` for a supervisor a send holds now, unless `force`, which ends it under the send.
  - Its conversation is reset first (`docs/supervisors.md`, 「Starting it afresh」), each of the `rooms`
    named — a list of room numbers joined by commas — read as a room it shares, so the rooms keep their
    record; its person range is reset with it where `forgetBrain` is true.
  - Then in one write its settings, its base prompt choice, its session reset asks, its gate switches, its
    sampling, its reset point and its row; then what stands for it: its program, its workspace, its place and home folder, its
    execution rows, the agent host's records of it and its lock. What could not go is logged.
  - **Its brain is data and stays,** unless `forgetBrain` is true.
  - The answer is 204.
- **`GET /supervisors/{supervisorName}/settings`** answers a supervisor as its settings page shows it
  (`docs/supervisors.md`, 「Its settings」): `agent` and `label`; `icon`; `builtin`, whether the deployment
  seeds it; `promptShape`; `provider` and `model`, its road; `registration`, the registration its road names
  where it stands on the registry's provider, or null, and `registrations`, every offered registration, each
  `name` and `label`; `entries`, the model files behind that registration, `serving`, the one its engine
  serves now, and `modelUse`, the engine's latest use; `settings` — `referenceOn`, `brainOn`, `loopRecallOn`, `toolsAllowed` (a
  list of capabilities, or null for everything), `persona`, `liveOn`, `liveHearing`, `liveVoice`, `liveSilenceMs`, `livePatienceMs`, `liveForwardness`, `messageLanguage`, `voiceLanguage`, `briefingLanguage` (each as stored, null for the default), `generation`, `updatedAt` and `updatedBy`; `liveWaits`, the `min`, `max` and `default` of `liveSilenceMs` and `livePatienceMs`; `outputLanguages`, the
  languages each output language setting may be set to, by its name; `generationSettings`, every generation setting with its bounds, as a
  repository's `samplingSettings` are answered (「repositories」), `max_tokens` held under the registration's
  window where it holds one of its own; `thinking`, on, off or null for the provider's own; `personaFile`, the persona its prompt folder's
  file holds; `basePrompt` and `basePrompts`; `system`, the system prompt its next send carries —
  `characters`, `hash` and `text` — where its prompt shape is `pieces`, and null for the `window` shape; and
  `sessions`, its room sessions, each `chatId`, the room's `title`, `generation`, `systemResetAt`,
  `resetWaiting` and `lastResetAt`. 404 `not-found` for no supervisor of the name.
- **`PATCH /supervisors/{supervisorName}/settings`** takes `referenceOn`, `brainOn`, `loopRecallOn`, switches, `toolsAllowed`,
  a list of capabilities the supervisor could hold or null for everything (`docs/supervisors.md`, 「Its
  settings」), `persona`, `liveOn`, a switch, `liveHearing` and `liveVoice`, each a speech-service registration's number or null,
  `liveSilenceMs` and `livePatienceMs`, each whole milliseconds within `liveWaits` or null, the second never
  shorter than the first, `liveForwardness`, `asked`, `pauses`, `free` or null,
  `messageLanguage`, `voiceLanguage` and `briefingLanguage`, each a language of
  `outputLanguages` or null,
  `generation`, an object
  of settings by name, a null letting one go back to the engine's default, `registration`, an offered
  registration its road is moved to on the registry's provider, or null, which leaves the road as it stands,
  since a supervisor always names a road,
  `thinking` and `by`, who saves, each judged before anything is written; a field it does not name is
  refused 400 with `field` beside `error`, and so is a value outside its setting's bounds. A save that
  changes its generation settings, its reference switch, its brain switch, its step recall switch or its tool
  limit asks a reset of every room session it holds, each carried out by its handover. One that moves its thinking or its
  registration moves its road, which replaces its sessions through their handoff as the row's route does,
  behind the answer (「`PATCH /supervisors/{supervisorName}`」 above). The answer is the settings read as it then stands.
- **`GET` and `PUT /supervisors/{supervisorName}/sleep`** read and set the supervisor's sleep (`docs/sleep.md`,
  「Its setting」). The reading answers `on`, `hour` (its own, 0 to 23, or null for the policy's), `defaultHour`
  (the policy's), `sleptOn` (the day it last slept for, `YYYY-MM-DD`, or null) and `triedAt` (the moment it last
  tried, or null); a supervisor whose setting was never written answers `on` true and `hour` null. The setting
  takes `on`, required, and `hour`, a whole hour from 0 to 23 or null, each refused 400 otherwise, and answers the
  reading as it then stands. A supervisor the store does not hold is answered 404.
- **`GET` and `PUT /supervisors/{supervisorName}/memory-shares`** read and set whom the supervisor shares its
  memories with (`docs/supervisors.md`, 「Sharing memories」). Both answer `with`, the partners chosen, and `reads`,
  each partner it can read now as `name`, `label` and `ownerAccount`. `PUT` takes `with`, the whole list of
  partners, and `by`, who saves; a name that is the supervisor's own or of none held, and a pair with a supervisor
  no account owns, are refused 400, a pair the caller or the owners may not make 403, and a check the account
  service did not answer 503, with nothing written. A supervisor the store does not hold is answered 404.
- **`GET /supervisors/{supervisorName}/typed-line`** answers `line`: the line a person typed into the
  supervisor's program while the program is still on it (`docs/agent-control.md`, 「A person's typed send, read」),
  or null. A line is `startedAt` and `typedBy`, the account that alone reaches the pane: the account the
  supervisor is filed under for a program on this machine, null on a node or for a supervisor of no account. It is read
  afresh on every call and states facts only; whether they open anything is the caller's. A supervisor the store
  does not hold is answered 404.
- **`POST /supervisors/{supervisorName}/resets`** starts a supervisor afresh (`docs/supervisors.md`,
  「Starting it afresh」): `conversation` and `person`, the ranges, at least one switched on; `alone` and
  `shared`, the rooms the caller says it answers alone and those it shares with other supervisors, each a list
  of room numbers; `dryRun`, true to count what it would take and write nothing; and `by`. It answers 200
  with `agent`, `label`, `ranges`, `alone` and `shared`, each room's `chatId` and `title`, `rows`, what it
  took or would take of each table and range, `files`, the harness records, and `brain`, the brain's
  answer for the person range or null. 400 for a body naming no range, and for a supervisor whose brain
  folder is the brain's root.

### relays

| Method | Path | Does |
|---|---|---|
| POST | `/relays` | Hand a line from one BMO to another person's BMO, recorded for both sides. |
| POST | `/chats` | Open a chat into another person's room and hand it a line, answered with that BMO's answer. |
| GET | `/relays` | The relays one BMO sent or received, the latest first. |

- **A relay is one BMO's word to another** (`docs/relays.md`). The body is `from`, the sending BMO;
  `to`, the receiving BMO; `text`, the line; `room`, the room it is said in; and `person`, the receiving
  person's account id where the sender names one. The receiving BMO's own session is started or taken up and
  the line goes into it as a send, marked as another BMO's word.
- **The answer is the record,** `{ "relay": Relay, "answer": <the receiving BMO's answer or null> }`, 201
  where the line was taken. A receiving BMO in a send is answered 409 `relay-busy`, and a send that failed 422 `relay-failed`; each is also recorded with the
  state it came to. An unknown receiving BMO is 404 `unknown-supervisor`, an unknown sender 422
  `unknown-sender`, a line to itself 409 `relay-to-self`, a line to another supervisor of the same person 422
  `relay-to-supervisor` (the two meet in a room one of them answers, by the name that wakes the other), and a
  `person` that is not the receiving BMO's account 422 `person-mismatch`.
- **`GET /relays`** takes `agent`, the BMO's name, and an optional `limit`, and answers `items`, the relays it
  sent or received, the latest first: `id`, `from`, `to`, `room`, `kind`, `line`, `state`, `answer`,
  `reason` and `createdAt`.

### roles

| Method | Path | Does |
|---|---|---|
| GET | `/roles` | Every role, every bundle a role may give and every line a role may name. |
| POST | `/roles` | Add a role. |
| GET | `/roles/{roleName}` | One role, with how many of its runs go and wait. |
| PATCH | `/roles/{roleName}` | Change any field of a role. |
| DELETE | `/roles/{roleName}` | Remove a role no run holds or waits for and no default names. |
| POST | `/roles/{roleName}/move` | Move one role to another position in the roles' order. |
| GET | `/roles/{roleName}/sessions` | The sessions the role's runs opened, newest first. |
| GET | `/role-agents` | Every agent of every role the caller reaches, by role and name, or one role's. |
| POST | `/role-agents` | Add an agent to a role. |
| GET | `/role-agents/{agentName}` | One agent, as the list answers it; 404 for one the caller does not reach. |
| PATCH | `/role-agents/{agentName}` | Change any field of an agent. |
| DELETE | `/role-agents/{agentName}` | Remove an agent that carries no run. |
| POST | `/role-agents/{agentName}/copies` | Copy a seat into a place, answering the copy already there where one stands. |
| POST | `/role-agents/{agentName}/roads` | Add one road to an agent's list, at a position. |
| PATCH | `/role-agents/{agentName}/roads/{position}` | Change one road of an agent's list. |
| DELETE | `/role-agents/{agentName}/roads/{position}` | Remove one road of an agent's list. |
| POST | `/role-agents/{agentName}/roads/{position}/move` | Move one road of an agent's list to another position. |
| POST | `/composed-agents/{ownerAccount}` | Make a person's agents as the declarations standing for them give. |
| GET | `/declarations` | The declarations of a unit (`unit`), of the platform (no `unit`) or of a service (`declaredBy`). |
| POST | `/declarations` | Declare an agent for a unit's people or the platform's, or for a service that brings it (`declaredBy`). |
| PATCH | `/declarations/{declarationName}` | Change any field of a declaration, laid on the agents given of it where it is fixed. |
| DELETE | `/declarations/{declarationName}` | Remove a declaration; the agents given of it stand on as their people's own, or go with it where a service brought it. |
| POST | `/declarations/{declarationName}/seats` | Give a service's declaration a seat for an account, answering the seat already there where one stands. |

- **The agents an account is given** are `docs/role-agents.md`, 「The agents an account is given」: the agents
  made by the deployment's own call alone, and a role off for a member refused their `POST /role-agents` with 403
  `role-off`.
- **A person's own role stands apart from these routes** (`docs/agent-roles.md`, 「A person's own roles」): `GET
  /roles` leaves it out; `GET /roles/{roleName}` and its sessions answer it to its owner and to the call naming
  nobody, and 404 to anyone else; `PATCH`, `DELETE` and `move` answer it 404; `POST /roles` refuses a name ending
  in `-u` and digits, 422; `POST /role-agents` under another owner and `POST /declarations` refuse it 422
  `unknown-role`.

### declarations

- **`GET /declarations`** answers `link` (`platform` or `unit:<id>`), `writable`, whether the caller writes this
  link's declarations, and `items`, each declaration as `GET /role-agents` answers an agent with `declared` true,
  `editable`, `fixed`, `locked` and `ownerUnit`, in the order people's seats are numbered by, the oldest first.
  The platform's are read by any caller; a unit's by anyone its chain lets read the unit.
- **`POST /declarations`** takes `unit` (absent for the platform's), `role`, and any field `POST /role-agents`
  takes but its owners and `declared`, with `fixed`, a list of the groups `roads`, `switch`, `instructions`,
  `extensions` and `settings` held fixed (none where absent), or `editable`, false fixing every group, and `locked` (false where
  absent); a unit's declaration of a role a link above it locks is refused 403 `declaration-locked`. It judges them
  as an add judges an agent's, names the row `<role>-p` for the platform's and `<role>-n<unit>` for a unit's, then
  numbered, and answers 201 with the row. The platform's own call and the administrator's write the platform's and any unit's; a head of a
  unit writes that unit's; anyone else is refused 403 `forbidden`.
- **`PATCH /declarations/{declarationName}`** changes any field but its name, its role and its link, judged the same
  way, and refused 403 `declaration-locked` for a unit's whose role a link above locks. Every agent given of it
  (`declaredFrom`) is given its fields of each group it holds fixed after the change. Both make every person's seats
  stand as the declarations now give them (`docs/role-agents.md`, 「The agents an account is given」). A name that is no declaration is 404.
- **`DELETE /declarations/{declarationName}`** removes it, answering 204. The agents given of it stay their people's,
  naming it no more, and the declarations standing for its role now reach its people as a change does.
- **A service brings declarations of its own** (`docs/role-agents.md`, 「What an agent row holds」), by the
  platform's own call alone, each row marked `declaredBy`, which belongs to no link and supplies no seat to anyone:
  - `GET /declarations?declaredBy=<service>` answers that service's declarations;
  - `POST /declarations` with `declaredBy` and `name`, the key the service makes it under, then `role` and the agent
    fields; it refuses `unit` and `locked` 422, fixes every group, and answers 201;
  - `PATCH` changes it as any declaration and lays the change on every seat given of it;
  - `DELETE` removes it with every seat given of it, refused 409 `conflict` while one of them carries a run;
  - `POST /declarations/{declarationName}/seats` takes `ownerAccount`, a login account's id or null, and answers 201
    with the seat it made, or 200 with the one already there. The seat is named `<declaration>-u<account>`, or
    `<declaration>-p` for none, holds no place and rests, so it takes only a run that names it by its key. A
    declaration of a link is refused 422.

- **The roles are the store's rows** (`docs/agent-roles.md`, 「What a role row holds」), and these routes are
  the one way to change them.
- **A role is answered with every field of its row:** `name`; `code`, its kebab-case word, which is its name
  and what a screen shows the role by (`docs/agent-roles.md`, 「A role's label」); `label`, the English word a
  log keeps; `prompt`, its text or null; `description`, its text or null; `bundles`, each `name`, `code` (the
  name with each dot a hyphen, so `room.chat` is `room-chat`) and `label`; `skills`, the names of the skills
  its runs carry, or null where it sets none and its runs carry the whole plugin the release places for it and
  the skills services offer to its bundle;
  `line`; `agents`, its agents in the
  order a run looks for a free one, each as 「role agents」 below answers it; `maxConcurrent`, how many of
  them are switched on; `followsAsker`, whether its agents follow the supervisor that asks a run of them, each
  one's own road standing where no supervisor's does or that road cannot answer now (`docs/role-agents.md`, 「An
  agent that follows its asker」), an agent's own setting standing over it; `followsSupervisor`, true while each
  of its switched-on agents names no road or follows its asker, so its runs a supervisor asks go out on that
  supervisor's road (`docs/role-slots.md`, 「A role that follows its supervisor」) and a screen shows its road as
  the supervisor's; `providerPrompts`, each text its runs are given beside its
  prompt by the provider their program stands on (`docs/agent-roles.md`, 「A role's provider prompts」);
  `promptFollowsRelease`, whether its own prompt is the release's, written again from its file at every start,
  or a person's own, left alone; `promptDiffersFromRelease`, whether that text differs from what the release
  gives it now, false where the release gives it none; `providerPromptsFollowing` and
  `providerPromptsDiffering`, the providers whose prompt of the role is the release's and those whose text
  differs from what the release gives them now; and
  what stands of it now: `running` and `waiting`, how
  many of its runs go, seated runs among them, and wait, `provider`, the provider its next run goes out on, or null where none of its
  agents' roads can answer now or none names a road, and `waitingFor`, why its runs wait, or null, null too
  while it follows the supervisor. Both are judged on the switched-on agents' roads with each agent's owner's
  logins, whoever reads, an agent's first road before any agent's fallback; `waitingFor` names each agent and why,
  and a run's read keeps the agents its account reaches alone.
- **`GET /roles/{roleName}?askedBy=<supervisor>` answers the role as a run that supervisor asks reads it,** for a
  caller that walks the role's seats itself with no slot (「sessions」): `askedBy`, the supervisor; `agents`, only
  the seats that supervisor's account may take, the account its row names, else the platform's seats of no account
  (`docs/role-slots.md`, 「Accounts」), a declaration never among them; and on each agent `askerRoads`, the
  supervisor's roads in their order where the agent follows its asker (`followsSupervisor`), an empty list where it
  does not (`docs/role-agents.md`, 「An agent that follows its asker」). A supervisor the store does not hold is
  refused 422 `unknown-supervisor`. Beside them `askerResearchRoads` answers the roads that supervisor's research
  setting names, which a research it asks walks before any seat (`docs/supervisors.md`, 「The road its researches
  take」), empty where it takes the research agents' own. A read of one role that features are told with also
  answers `functions`, each with `name`, `on`, `why` and `roads` (`docs/agent-roles.md`, 「A feature's agent」). Asked with no `askedBy`, the role answers as above,
  every agent with no `askerRoads`.
- **`GET /roles` answers `roles`, `bundles`, `skills` and `lines`:** every role in the order a screen lists
  them, every bundle the policy declares with its `name`, `code` and `label`, the name of every skill a
  plugin of the release carries or a service offers, which a role or an agent may name, and every line agency carries a role may
  name.
- **`POST /roles` takes `name`, `label`, `bundles` and `line`,** and may add `prompt`, `description`, `skills`,
  `providerPrompts`, `promptFollowsRelease`, `providerPromptsFollowRelease`, `followsAsker`, false where it
  names none, and `declaredBy`, the unit declaring it (1 to 40
  lowercase letters, digits and hyphens; `docs/agent-roles.md`, 「A role a unit declares」), and
  answers 201 with the role, which holds no agent yet. It is refused 422 `unprocessable-entity`, with one
  English sentence and nothing written, for a name out of the roles policy's pattern or past its length or
  already held; an empty label or one past the policy's length; a bundle the policy does not declare; a line
  agency does not carry; a prompt or description that is not text; `skills` that is not a list of names or
  names a skill no plugin of the release carries and no service offers; `providerPrompts` that is not an object naming providers of
  this build, each with text or null; `followsAsker` that is not true or false;
  and `order`, `quotaShare`, `maxConcurrent`, `active`, `sessions` or `foldRatio`, none of which
  a role holds: each is its agent's (「role agents」 below). A role is the platform's preset: a member's `POST`,
  `PATCH` or `DELETE` of one is refused 403 `forbidden` (「Who a caller acts for」).
- **`PATCH /roles/{roleName}` changes the fields the body names** and answers 200 with the role, `runningWork`
  `run-to-end` on it where a run of the role goes (`docs/change-branches.md`), each judged as
  `POST` judges it; a `prompt`, a `description` or `skills` given as null clears it; `providerPrompts` sets the
  text of each provider it names and takes away each it names as null, and leaves every other provider's as
  it stands. A role removed takes its provider prompts with it. `promptFollowsRelease` given true puts the role's
  own prompt back to the release: its text is written into the row at once and the row is written again from the
  release's file at every start; given false it marks the text the row holds as the writer's own and changes
  nothing else. `providerPromptsFollowRelease`, a list of providers, does the same for each provider's prompt.
  Writing a `prompt` or a `providerPrompts` text marks its row the writer's own, and no start writes it again.
  Either is refused 422 `unprocessable-entity` where the release gives that slot no text. 404 `not-found` for a
  role the store does not hold. A change reaches the role's next run; a run already let in finishes under the
  row it began under.
- **Role agents.** `GET /role-agents` answers `items`, every agent the caller reaches by role and by name,
  narrowed to one role's by `role` and to one owner's by `ownerAccount`, `unit` and `unitSubtree`, or to the
  platform's own by `platform=true` (「Who a caller acts for」); each is its row (`docs/role-agents.md`, 「What an agent row holds」):
  `name`, `role`, `ownerAccount`, `ownerUnit`, `homeNode`, `provider`, `account`, `model`, `effort`, `thinking`, `thinkingBudget`, `answerTokens`, `advisor`, `subagentModel` — its first road's, null where it holds none —, `enabled`,
  `keepsCache`, `place` (the one queue the seat takes work of its own from, or null for a seat of no place, which
  takes only the runs that name it, `docs/role-agents.md`, 「The place a seat belongs to」), `rest` (whether it rests,
  asking for nothing of its own while a named run still goes out on it, `docs/role-agents.md`, 「A seat at rest」),
  `peakRest`, `peakWorkUntil` and `peakRestUntil` (its resting at its provider's peak hours, times in epoch seconds,
  `docs/peak-hours.md`, 「An agent that rests at peak」),
  `placeUse` (whether it is used in projects, on by default: off, it is copied into no project and its copies take
  no work, `docs/role-agents.md`, 「A seat copied into a place」), `declared` (a declaration the agents people are given are made from, which takes no run, `docs/role-agents.md`, 「What an agent is」), `copiedFrom` (the seat it was copied of, or null, `docs/role-agents.md`, 「A seat copied into a place」), `overrides` (for a copy, the names of the settings its project set for itself, which its source's changes do not reach) and `ending` (for a copy, whether its source is gone so it is kept off until its work ends and then removed), `sessions`, `foldRatio`, `prompt`, `providerPrompts` (by provider, the text in place of its role's provider prompt, an empty one giving none; a provider not named follows the role), `bundles`, `skills`, `mcpOff` (the built-in extensions whose MCP tools it is held off, `docs/person-nodes.md`, 「Built-in skills and MCP tools」), `addedAt`, `followsAsker`, true or false
  where it sets whether it follows its asker and null where its role's setting stands (`docs/role-agents.md`, 「An
  agent that follows its asker」), with `followsSupervisor`, true where it names no road or follows its asker by its
  own setting or its role's, `carries`, whether a run stands let in on it now or a seated run stands on it (`docs/role-agents.md`, 「When an agent is busy」), `busy`, whether it takes no other run now as a launch reads it, a
  job of it marked resting leaving it free (`docs/role-agents.md`, 「When an agent is busy」), and `roads`, its roads in order, each `provider`, `account`
  (the Claude account's id, a gateway road's `key:<row>`, or null), `model`, `effort`, `thinking`, `thinkingBudget`, `answerTokens`, `advisor` and `subagentModel`, an empty
  list where it holds none, and `roadInUse`, the position in them of the road its runs try first (`docs/role-agents.md`, 「An agent's roads」). A role's `agents` are answered
  the same way. `POST /role-agents` takes `role` and
  may add any other field, `name` being the role and a number where none is named, and answers 201 with the
  agent; `PATCH /role-agents/{agentName}` changes the fields the body names, a field given as null cleared, a road field
  changing the first road and adding it where the list is empty,
  and answers 200; `providerPrompts` changes the providers it names alone, a text set, an empty one giving that provider's runs none and null giving the role's back, and one that is no object of providers of this build each with a text or null is refused 422; `peakWork` true works through the peak it rests for, refused 409 `not-peak-resting` where it
  rests for none, and false rests again; a person's change of their own agent, and their add of one, is refused 403
  `declared-fixed`, `road-choice-withheld`, `own-roles-withheld` or `agent-extensions-withheld` as
  `docs/role-agents.md`, 「A person's own agents」, says; `follow`, a list of setting names, hands those settings of a copy back to its source's value (422 for a name that is none of the fourteen a copy follows or for an agent that is no copy), `own`, a list of the same names, marks each as the copy's own at the value it has after the request's other fields are laid (422 as `follow` is, and for a name in both lists; `enabled` off is marked whatever the source's place use says or whether it is gone), and a change that makes a copy's setting differ from what it held lists the setting in `overrides`; the answer carries `runningWork` `run-to-end` where the agent carries a run: the run finishes as it was
  admitted and the change holds from the next admission (`docs/change-branches.md`). Both refuse 422 a role the store does not hold (`unknown-role`), a name out of the
  pattern, a provider without a model or a model without a provider, a provider that holds logins without an
  account, an account on the registry's provider, a key on Claude Code, a key of another road or none held, a credential the agent's owner may not use, a road judged as a supervisor's road is
  against the role's line, a bundle the policy does not declare, and a `followsAsker` that is not true, false or
  null; `POST` refuses 409 a name
  already taken. `DELETE /role-agents/{agentName}` answers 204, 404 for an agent the store does not hold and
  409 while it carries a run; the copies of the agent go with it at once, or once the work they carry ends
  (`docs/role-agents.md`, 「A seat copied into a place」). An agent added, switched or removed holds from the next admission, and one
  more seat lets in at once the reserved slots it frees. A member named on the call adds agents under their
  own account and changes and removes those alone; a body naming both owners is refused 422 (「Who a caller acts
  for」). A unit holds no seat: an agent naming `ownerUnit` is refused 422 `unit-holds-no-seat`, a unit's agents
  being declarations (「declarations」). A member's change of an agent given of a fixed declaration is refused 403
  `declared-fixed`; a change of a declaration the platform makes here is laid on every agent given of it where it
  is fixed.
- **`POST /role-agents/{agentName}/copies`** takes `place`, the queue the copy takes work of its own from, and
  answers 201 with the copy made, or 200 with the copy of that agent already standing there (`docs/role-agents.md`,
  「A seat copied into a place」). It refuses 404 an agent the store does not hold, 409 `place-use-off` a seat whose
  place use is off, 422 a declaration or a body
  naming no place, 403 a caller who may not change the agent, and 409 `label-taken` where the copy would read alike
  with another agent of its owner and place under its source's label and its role's.
- **An agent's roads are changed one at a time** (`docs/role-agents.md`, 「An agent's roads」), never written whole
  by `PATCH /role-agents/{agentName}`, which refuses `roads` 422. `POST /role-agents/{agentName}/roads` takes a
  road — `provider`, `account` where the provider holds logins and `model`, and `effort`, `thinking`,
  `thinkingBudget`, `answerTokens`, `advisor` and `subagentModel` where given — and `position`, counted from 0, the end where none is named; `PATCH
  /role-agents/{agentName}/roads/{position}` takes the fields it changes; `DELETE
  /role-agents/{agentName}/roads/{position}` takes none; `POST .../roads/{position}/move` takes `to`, the position
  it moves to. Each answers 200 with the agent, `runningWork` `run-to-end` where it carries a run, and refuses 404
  an agent the store does not hold or a position it holds no road at; 422 a road judged as a road is and refused
  the same way, a `subagentModel` its provider refuses (the sentence starting `subagentModel: `), a road the agent already holds, and a position past the list's end. The same caller who may change
  the agent may change its roads; a member's change is refused 403 `declared-fixed` on an agent given of a fixed
  declaration, and a person's change of their own agent's 403 `road-choice-withheld` where their chain withholds
  `agency.road-choice`. A supervisor's roads are changed the same way through
  `/supervisors/{supervisorName}/roads`, which refuses the removal of its last road 422; `POST
  .../roads/{position}/use` takes no body and puts that road in use, the order unchanged.
- **`DELETE /roles/{roleName}`** answers 204; 404 `not-found` for a role the store does not hold, and 409
  `conflict` while a run of it goes or waits, or for a role the roles policy names as a default.
- **`GET /roles/{roleName}/sessions` answers `items`,** the sessions the role's runs opened, newest first, a
  page asked with `before` and `limit`, each with its `sessionId`, `path`, `provider`, `model`, `effort`,
  `account` (null off a provider that holds logins), `openedAt` and `lastAnsweredAt` in epoch milliseconds,
  `runs`, how many runs it carried, `context`, the tokens its last answered send carried and the share of the
  window they filled, and `valid`, whether the next run of that key would resume it (`docs/sessions.md`,
  「The session history of a role」).

### own-roles

| Method | Path | Does |
|---|---|---|
| GET | `/own-roles/{ownerAccount}` | The platform's roles as a person reads them, their own roles, and what they may change. |
| POST | `/own-roles/{ownerAccount}` | Add a role of the person's own, with one agent of it. |
| PATCH | `/own-roles/{ownerAccount}/{roleName}` | Change a role of the person's own, or what they lay over one of the platform's. |
| DELETE | `/own-roles/{ownerAccount}/{roleName}` | Remove a role of the person's own, or put a role of the platform's back as it stands there. |

- **What they do is `docs/agent-roles.md`, 「A person's own roles」.** Who acts on which account is as under
  「own-agents」. `docs/openapi.json` states the bodies and answers.
- **`POST`** takes `name`, `label`, `line` and `bundles`, and optionally `prompt`, `description`, `skills` and
  `followsAsker`; it answers 201. Refusals: 403 `own-roles-withheld`, 409 `too-many-roles`, 409
  `agent-added-meanwhile`, and 422 for a field out of shape, a name of theirs taken, or `providerPrompts`,
  `providerPromptsFollowRelease`, `declaredBy` or `promptFollowsRelease`.
- **`PATCH`** of a role of their own takes the same fields but `name`; of one of the platform's, `prompt`,
  `description`, `bundles`, `skills` and `off`, a field given as null following the role again, any other field
  refused 422. Refusals: 404 `not-found`, 403 `own-roles-withheld`, 403 `declaration-locked`, 403
  `declared-fixed`, 409 `role-needed`.
- **`DELETE`** answers 204, open whatever the chain withholds. A role of their own is refused 409 `conflict` while
  a run of it goes or waits.

### own-agents

| Method | Path | Does |
|---|---|---|
| GET | `/own-agents/{ownerAccount}` | The agents supplied to a person, their own changes over them, and what they may change. |
| GET | `/own-agents/{ownerAccount}/models/{providerName}` | The models of a provider a person may stand an agent on, each with whether their supply carries it now. |
| POST | `/own-agents/{ownerAccount}` | Add an agent of the person's own to a role their organisation leaves on. |
| PATCH | `/own-agents/{ownerAccount}/{agentName}` | Lay a person's agent on another road, switch it on or off, or give it settings of its own. |
| POST | `/own-agents/{ownerAccount}/{agentName}/back` | Stand a seat supplied to the person again as supplied, made where it no longer stands. |
| DELETE | `/own-agents/{ownerAccount}/{agentName}` | Remove an agent of the person's own; a supplied one is switched off instead. |
| GET | `/own-agents/{ownerAccount}/rest-hours` | A person's rest hours (`docs/peak-hours.md`, 「A person's own rest hours」). |
| POST | `/own-agents/{ownerAccount}/rest-hours` | Add a rest window of the person's own. |
| PUT | `/own-agents/{ownerAccount}/rest-hours` | Write the providers the person takes none of the platform's windows for. |
| PUT | `/own-agents/{ownerAccount}/rest-hours/{id}` | Write a window of the person's own anew. |
| DELETE | `/own-agents/{ownerAccount}/rest-hours/{id}` | Remove a window of the person's own. |
| GET | `/own-instructions/{ownerAccount}` | A person's own instructions, whether they may give any, and the organisation's, which stand before them. |
| POST | `/own-instructions/{ownerAccount}/judge` | Judge a person's own instructions, which the console then writes on their own link of its chain. |

- **What they do is `docs/role-agents.md`, 「A person's own agents」, and `docs/prompt-layers.md`, 「The person's
  instructions」.** A caller naming a person with `Owner-Key`, the administrator's account among them and whatever
  its `Owner-Role`, acts on that person's own account alone, any other account in the path refused 403 `forbidden`; the deployment's own caller acts on the
  account the path names, as the console does for the signed-in person. These paths stand under no part of agent
  management: whether the person may make a change is the delegation chain's word for that person, never a console
  section.
- **`GET /own-agents/{ownerAccount}`** answers `account`; `add` and `road`, each `allowed` and `from`, the link that
  said it where one did; `roles`, every role the store holds, each with `role`, `label`, `description`, `line`,
  `off` and `offFrom`, `most`, the most agents of one role a person holds, `preset`, what an agent of the role follows
  where it lays nothing of its own (`prompt`, `providerPrompts`, `bundles`, `skills` and `followsAsker`, the
  person's own layer over the role in them), and `agents`, the agents the person holds
  — the seats supplied of them, of the locked declarations standing for the person and only where the person holds
  an agent of the seat, in their order, and then the person's own — each `name`, `agent` (the row as `GET /role-agents`
  answers it), `supplied` (`road`, its `provider`, `model` and `effort` or null to follow the
  asker, `from`, the link that declared it, `declaration`, its name, and `editable`, whether the person may change
  it; null for an agent no locked declaration supplies), `fixed`, the groups held fixed on it, `origins`, where each
  setting comes from (`prompt`, `bundles`, `skills`, `followsAsker`, `mcpOff`, `sessions`, `keepsCache` and
  `foldRatio`, each `role`, `default`, `supplied` or `own`, and `providerPrompts`, the same by provider for those
  the agent names) and `changed`, whether a supplied agent differs from its declaration in any group; `ownRoles` and
  `extensions`, each `allowed` and `from`; `bundles` and `skills`, what an agent may be given; and `providers`, every provider the build carries with its `name`, `label`
  and `lines`, every line agency runs and the same on each, each with `off` — `owner` where the owner's switch stands it off, `chain` where the person's chain
  closes it, `from` naming the link that said so, and null where its sources stand open for the person
  (`docs/supply.md`, 「A closed provider is read as closed, not as absent」).
- **`GET /own-agents/{ownerAccount}/models/{providerName}`** answers `provider` and `models`, the provider's offered
  models less any another person owns and any filed under a unit the person's account does not stand on, each
  `id`, `efforts`, `inService` and `supplied`, whether the person's supply
  carries it now — which a provider the chain closes leaves every model of without exception.
- **`POST /own-agents/{ownerAccount}`** takes `role` and, optionally, `label`, the name the agent is shown by, and
  `provider`, `model` and `effort`; it answers 201 with the agent. Refusals: 403 `own-agents-withheld`, 403
  `role-off`, 422 `unknown-role`, 409 `too-many-agents`, 409 `agent-added-meanwhile` where another add took its name
  first (`docs/role-agents.md`), for a label 422 `bad-label` and 409 `label-taken` where another of the person's
  agents is shown by it, and for a road named 403 `road-choice-withheld` and 409 `road-not-supplied`.
- **`PATCH /own-agents/{ownerAccount}/{agentName}`** takes a road — `provider` with `model` and `effort`, or both
  null to follow the asker —, `enabled`, `placeUse`, `peakRest`, `peakWork` (409 `not-peak-resting` where the
  agent rests for no peak), and the settings `followsAsker`, `sessions`, `keepsCache`, `foldRatio`, `prompt`,
  `providerPrompts`, `bundles`, `skills` and `mcpOff`, each judged as `PATCH /role-agents/{agentName}` judges it
  (422): null has `prompt`, `bundles`, `skills` and `followsAsker` follow the role again and `foldRatio` and `mcpOff`
  take their default, `providerPrompts` takes null by provider only, and `sessions` and `keepsCache` take none; 403
  `own-roles-withheld` and `agent-extensions-withheld` for a setting the person's chain withholds
  (`docs/role-agents.md`, 「A person's own agents」), 404 `not-found` for no agent of the person's, 403
  `road-choice-withheld` and 409 `road-not-supplied` for a road, 403 `own-agents-withheld` for a supplied agent
  switched off, 403 `declared-fixed` for a group held fixed on it, 409 `place-use-off` for a copy switched on
  while its source's place use is off, and 409 `source-removed` for a copy whose source is gone
  (`docs/role-agents.md`, 「A seat copied into a place」).
- **`POST /own-agents/{ownerAccount}/{agentName}/back`** answers the agent standing as supplied; 404 `not-supplied`
  for a name no seat supplied to the person holds. **`DELETE`** answers 204; 409 `supplied-agent` for a seat
  supplied and 409 `agent-busy` while it carries a run.
- **`GET /own-agents/{ownerAccount}/rest-hours`** answers `windows`, the person's own, `defaults`, the platform's,
  naming only providers the person may choose, `withoutDefaults`, the providers they take none of the platform's for,
  and `providers`, those they may choose, each `name` and `label`. **`POST`** adds a window, 201 with it; **`PUT`**
  takes `withoutDefaults` and answers as `GET` does; **`PUT /{id}`** takes a window's whole form and answers it, and
  **`DELETE /{id}`** answers 204. A window's form and a window answered are those of `/peak-hours`
  (「providers, models and model files」). 400 with `field` for a body that does not read, 404 for no window of the
  person's.
- **`GET /own-instructions/{ownerAccount}`** answers `allowed` (`allowed`, `from`), `all`, `agents` (a text by an
  agent's name, the names of agents the person no longer holds left out), `named` (the person's supervisors and role
  agents, each `name`, `label`, `kind` and `role`), `organisation` (every link's text of the organisation's
  instructions, outermost first, each `from` and `text`) and `mostCharacters`. **`POST
  /own-instructions/{ownerAccount}/judge`** takes `all` and `agents` and answers `{ value }`, the value the console
  writes on the person's link, null for none; 403 `instructions-withheld`, 422 `bad-instructions` for a text out of
  shape and 422 `unknown-agent` for a name that is no agent of the person's. Agency writes nothing on the chain.
- Every route answers 503 `access-unchecked` where the account service does not answer.

### room-supervisors

A supervisor of one room (`docs/supervisors.md`, 「A supervisor of one room」), chosen for, made, read, changed and
rested. Whether a person manages the room is its owner's to judge before it calls; what is judged here is what that
person and the supervisor's owner may use. A run's session token takes none of these, and each answers 404 for a
supervisor that is of no one room.

| method | route | use |
| --- | --- | --- |
| GET | `/room-supervisors/choices` | The models, skills, MCP servers and capabilities the caller may choose. |
| POST | `/room-supervisors` | Make one, its maker its owner. |
| GET | `/room-supervisors/{supervisorName}` | One as it stands. |
| PATCH | `/room-supervisors/{supervisorName}` | Set fields of one. |
| PUT | `/room-supervisors/{supervisorName}/rest` | `{ resting }`: its nightly sleep off while it rests. |

- **The choices** take a person's `Owner-Key`: the models that person may use and is supplied, of the providers whose
  sends can be held to a tool limit; the built-in skills and MCP tool sets and, where their organisation lets them
  change extensions, what their account holds; the capabilities a tool limit of theirs may name; and `unlimited`,
  those of them one with no tool limit holds.
- **The making** takes a person's `Owner-Key` and `room`, `label`, `icon`, `persona`, `provider`, `model`, `effort`,
  `toolsAllowed`, `skills` and `mcp` (each the whole list of `{ name, builtIn }`); the name is agency's own. It
  answers 201 with `supervisor` and `brain`, whole or not at all: where its brain is not made, 502
  `upstream-failed` and no row.
- **The read** answers those fields with `boundRoom`, `liveOn`, `resting` and `mayAdd`, whether the caller is its
  owner.
- **A change** takes a person's `Owner-Key` and any of the making's fields but `room`, and `liveOn`; a field left out
  stands. `provider` and `model` are named together, and a null `toolsAllowed` is everything it may hold. Adding to
  what it is handed, a capability, a skill or an MCP server, takes its owner (403 `forbidden`); taking away and
  every other field take the call alone. A model must be one both the caller and the owner may use (409
  `road-not-supplied`).

### own-room-settings

What a room keeps over one supervisor's settings for the sessions that answer in it (`docs/supervisors.md`, 「A
room's own settings」). Whether a person manages the room is its owner's to judge before it calls; what is judged here
is what that person and the supervisor's owner may use. A run's session token takes none of these.

| method | route | use |
| --- | --- | --- |
| GET | `/own-room-settings/{roomId}` | The supervisors the room keeps settings of, and the names of what each sets. |
| GET | `/own-room-settings/{roomId}/{supervisorName}` | Each setting beside the supervisor's. |
| GET | `/own-room-settings/{roomId}/{supervisorName}/models` | The models the room may be given. |
| PATCH | `/own-room-settings/{roomId}/{supervisorName}` | Set fields for the room. |
| DELETE | `/own-room-settings/{roomId}/{supervisorName}` | Follow that supervisor in everything again. |
| DELETE | `/own-room-settings/{roomId}` | Follow every supervisor again. |

- **The read** answers `origins` (`supervisor` or `own`, per setting), the room's `instructions`, `model` and
  `effort` each as the supervisor's and the one in use, and `skills` and `mcp`: each item with whether the supervisor
  is handed it and whether the room adds or removes it. `mayAdd` says whether the caller may change the supervisor;
  what the owner's account holds and the supervisor is not handed is listed only then. The supervisor's own
  instructions are never answered.
- **The models** answer each provider with `models`, or with `unread` `catalogue-unread` where its catalogue was not read.
- **A change** takes `instructions`, `provider` with `model`, `effort`, `skills` and `mcp` (each `{ added, removed }`
  of `{ name, builtIn }`, the whole of it); a field left out stands, and null gives it back to the supervisor. It
  takes a person's `Owner-Key`. Adding to what the supervisor is handed takes a person who may change it and whose
  organisation lets them change extensions (403 `forbidden`, `agent-extensions-withheld`); taking away and giving
  back take the call alone. A model must be one both the caller and the supervisor's owner may use and are supplied
  (409 `road-not-supplied`), an effort one that model takes (422 `bad-effort`), instructions within the
  organisation's limit and withheld from neither (403 `instructions-withheld`). A row changed while the change was
  judged is refused 409 `changed-meanwhile`.

### prompt-documents

- **A base prompt follows the release** while its row is marked as the release's: its text is written again
  from its seed file at every start, and a row already holding that text is not written. `followsRelease` says
  which a prompt is and `differsFromRelease` whether its text differs from what the release gives it now. A
  save that changes the text marks the prompt its writer's own, and no start writes it again;
  `action: follow` marks it the release's again and writes the release's text at once, reaching every session
  that chose it as a save of it does. It is refused 400 with `field` `action` where the release gives that
  prompt no text (`docs/base-prompts.md`, 「The text follows the release」).

| Method | Path | Does |
|---|---|---|
| GET | `/prompt-documents` | Deployed prompt documents: base prompts, rulebooks, personas, agent definitions, system prompts. |
| GET | `/prompt-documents/{documentName}` | One prompt document with its version. |
| PATCH | `/prompt-documents/{documentName}` | Change a base prompt or its chooser, or put it back to the release. |
| GET | `/rulebooks` | The shared rulebooks named, as the deploy tree holds them. |

### chat-documents

| Method | Path | Does |
|---|---|---|
| GET | `/chat-documents` | The supervisor's own documents the owner may keep — its page and the absolute rules — each with the text it stands as, where that text comes from, and its version. |
| PATCH | `/chat-documents/{documentName}` | Save the owner's text of one document, or reset it to its file. |

- **A document stands as the owner's text where one is saved,** and as its file under the deploy tree
  where none is; `source` says which, and `version` is the moment the stored text was last saved.
- **The two names** are `page` and `absolute-rules`; any other name is refused 404.
- **A save** takes `text` of 1 to the bound the base prompts' policy states, and `by`, the caller's
  name; an empty or oversized text is refused 400. **A reset** takes no text and lets the file stand
  again.
- **The chat line reads them afresh at every launch,** so a save reaches the next send with no
  restart; a save that changes the composed prompt hands the session over, as a changed document does
  (`docs/supervisors.md`, 「A session in each room」).

### document-moves

| Method | Path | Does |
|---|---|---|
| POST | `/document-moves` | Word that session documents moved, so sessions read them again. |

### sessions

| Method | Path | Does |
|---|---|---|
| GET | `/sessions` | Every session, by agent or scope. |
| POST | `/sessions` | Start a session at a scope: a supervisor's, a role's run at a path, or a conversation. |
| GET | `/sessions/{sessionId}` | A session's state: provider, model, place, holder, why the prefix changed, the fold ratio. |
| GET | `/sessions/{sessionId}/streaming` | The block the session's answer is writing right now, as the model gateway counts it. |
| PATCH | `/sessions/{sessionId}` | Move a conversation's provider and model, or hand a role's kept session over. |
| DELETE | `/sessions/{sessionId}` | End a session, or clear a room's session. |
| POST | `/sessions/{sessionId}/messages` | Send a message into a session and be answered with its end. |
| GET | `/sessions/{sessionId}/output` | What the session's current or last run has written so far. |
| POST | `/sessions/{sessionId}/interrupt` | Interrupt the run a session is carrying, or the send standing under a key. |
| POST | `/sessions/{sessionId}/words` | Push words into the session's working run. |
| GET | `/sessions/{sessionId}/words` | Which of the pushed words the run's program has not read. |
| POST | `/sessions/{sessionId}/files` | Where the session's program opens a file of this machine. |
| GET | `/sessions/{sessionId}/files` | What the session's program wrote there. |
| POST | `/sessions/{sessionId}/answers` | Answer a question a send asked. |
| POST | `/sessions/{sessionId}/folds` | Fold a session, compacting its context. |
| POST | `/sessions/{sessionId}/rests` | Put a live talk's session to rest (`docs/supervisors.md`, 「The live talk's own session」): no body, answered `201` with `sessionId` and `at`; `session-busy` while the session is in a run, `backend-refused` for a session of another scope. |
| POST | `/session-reset` | Ask to clear one agent's session in a room — `agent`, `chatId?`, `by?`, `clean?` (`docs/session-resets.md`) — answered with the session as it stands after; the next round opens a new one. |

**The block a session's answer is writing.** `GET /sessions/{sessionId}/streaming` answers what the model
gateway holds of the answer the session's program is streaming now (`docs/own-llm.md`, 「The gateway」):
`index`, `kind` (`thinking`, `text` or `tool`) and `bytes`, the bytes that block has written so far. It is read
for a supervisor's session, by the program session the supervisor holds; it answers 204 with no body where
the session is no supervisor's, its supervisor holds no program session, its road does not go through the
gateway, or no block is being written now, and where the gateway does not answer. A send's lines say a block
only once it has ended, so this is the one place a block still being written is read.

**A question in the middle of a send carries what the screen shows, never a choice among options.** A send whose program holds the pane at a permission question, or at another screen the reading does not
know, carries the question on the session's state and publishes it as `question.created`;
`POST /sessions/{sessionId}/answers` answers it with `allow`, `leave` or `refuse` (`Answer`), the
question's `Asks` naming a permission question or an unknown screen. The CLI's own question tool puts
a choice among options, which that shape cannot answer; no run on the worker line is shown it, and a
job asks its supervisor through the job service's question, which the supervisor settles or puts to the owner
(`docs/launch-lines.md`, 「Worker line」).

A job's run is a role's run at its checkout. A session is started at one scope — `agent`, `room`, `own-room` or
`live-talk` for a supervisor, `role` for a role's run, or `conversation` — and the scope says what is kept. `own-room` names
a room, `roomId`, whose sends stand on a program of their own beside the supervisor's other rooms, in the shape
of the supervisor's own scope (`docs/supervisors.md`, 「A room with a program of its own」). A send of an `own-room`
session whose room block names another room answers that room, on the session and settings of `roomId`: its run,
ledger row, road events and `BMO_RUN_CHAT` name the room the block names. `live-talk` names
the session that answers a room's live talk apart from the supervisor's own, which is not folded; its start
answers `resumed`, whether it goes on in the session kept, and its sends follow that start
(`docs/supervisors.md`, 「The live talk's own session」). A live talk's start may name `settingsRoomId`, the room
whose settings the talk reads in place of its own room's, and a start without it has the talk read its own. Its id names its
owner and the scope: the supervisor's name alone for its session, `<supervisor>@<room>` for a room's,
`<supervisor>@own-<room>` for a room with a program of its own,
`<supervisor>@live-<room>` for a live talk's, and a
number the service gives it for a role's run (`<role>@run:<n>`) and a conversation
(`<supervisor>@conversation:<n>`), so every start of one of those is a session of its own; a number whose
role's session's place the process before left standing for a send picked up across a restart is passed over.
A checkout on a node is a role's owner named `base@node` (`docs/worker-slots.md`), so its id holds two `@`;
the scope marker is read after the LAST one — the owner runs up to it, and a room's id, being a number, never
holds one.

A conversation is the caller's: its start names the model, the provider (Claude Code where it names none) and,
where it names one, the folder its sends go out on, and its sends are ordinary prompts with the context around
them and no work parts. A provider whose program keeps a session continues the one its last answered send left.
The session stands in the server's memory from its start to its end.

**There is no `worker` scope.** A run in a repository is a role's run at its checkout's path: its sender asks
the slot and starts the role's session on it. A start naming `worker` is refused 400; no list names a
`<repository>@worker` session, and its state, change, end and fold routes and a send to it answer 404
`unknown`.

A role's session is the session of one run of a role (`docs/agents.md`, 「A run in a pane of its own」). It runs
on the slot its caller was let in on (「slots, reservations and places」): its start names `slot`, that slot
request's token, and the session runs as the slot's role on the provider, model and effort the slot was let
in on, on the role's line. A start naming no `slot` goes out on a seat of the role it names instead, below.

- **`slot`** must name a request that is `active`; a token no request holds, or one waiting, reserved or given
  back, is refused 422 `slot-not-active`.
- **`role`**, where the start names one, is the slot's role; another is refused 422 `contradicts-slot`, and a
  role the store does not hold 422 `unknown-role`.
- **`provider` and `model`**, where the start names them, are the slot's own; either differing is refused 422
  `contradicts-slot`, so a start never moves a run off the road its slot was let in on.
- **`cwd`** is the path the run works at: the one the start names, else the slot's `path` where the start names
  a slot, else the line's own deployed directory.
- **A slot carries several sessions in turn.** A start naming a slot binds its lease to the session it opens,
  whether or not the lease was bound to another before, and that other session's end no longer gives the
  lease back; ending the session the lease is bound to does (`docs/role-slots.md`, 「The line」). A caller
  running sessions one after another on one slot starts the next before it ends the one before.

**A start naming no `slot` goes out on a seat of its role.** Only its `role` is required, and a start naming
none is refused 400. The run goes out as one of that role's agents, its seat, on that seat's road, effort and
home node, read from the role's own configuration (`docs/role-agents.md`, 「Which agent a run takes」). The seat
is the agent the start names as `agent` (`agentName`), by its key, and that agent's list of roads is then walked
in its order (`docs/role-agents.md`, 「An agent's roads」), from the road the start names where it names one; where
the start names no agent, the role's own order is walked, the roads of its agents carrying no run first, and the
seat is the agent the road the run goes out on was taken from, of the place the start is for — a start is no
item's launch, so the global place — and never a seat of another place, or of none, which take only the runs that
name them. Such a run asks no place in the role's line and binds no
lease: it is counted against no cap and makes no agent busy, and what bounds it is its road and the cards the
arbiter grants where the engine watch stands one (`docs/role-slots.md`, 「The cap」; `docs/role-agents.md`,
「When an agent is busy」; `docs/own-llm.md`, 「An engine the card master stands」).

- **The session still goes by its role's name.** An `agent` named on a start holding no slot names what the run
  goes out as, not what the session is known by: the start's answer, the session's state and every listing of
  sessions name the role as `agentName`, and the session carries the role as `role` and the role's `foldRatio`.
  Its sends are composed as the seat, and stand where the seat's home node stands.
- **A role the store does not hold** is refused 422 `unknown-role`; an `agent` that is none of that role's
  422 `unknown-agent`, the sentence naming the role's agents, and one the owner switched off 422 `agent-off`.
- **`askedBy`** names the supervisor whose send asked the run, which a caller learns from its own call, never from
  what a model wrote. The run is then that supervisor's ask as a slot's run is (「A run a supervisor asks」 below).
  A supervisor the store does not hold is refused 422 `unknown-supervisor`, and a value that is not a text that
  is not empty 400.
- **`provider` and `model`**, where a start naming an `agent` names them with it, are those of one of that seat's
  roads, or, on a start naming `askedBy` whose seat follows its asker, of one of that supervisor's roads; anything
  else is refused 422 `contradicts-seat`, so such a start never moves a run off the roads its seat holds. A start
  naming no
  `agent` may name a road of its own, `provider` and `model` together, and goes out on exactly that, as the
  research setting of the supervisor its `askedBy` names holds it where it names that road.
- **A run the role seats no agent on** — its road one none of the role's agents stands on, or one only an agent
  held for the runs that name it stands on — goes out all the same, composed as its role's preset alone and
  keeping no session (`docs/role-agents.md`, 「What a run reads off its agent」; `docs/agent-roles.md`,
  「A role's sessions」). On Claude Code's own road such a run a supervisor asks, no job's, is that supervisor's
  account's: it stands on that account's node and goes out on a login of it.
- **A start whose road cannot be answered now** — its seat's roads, the one it names, or its role's order walked —
  is refused 409 `road-closed`, the sentence naming each road and why it cannot (`docs/provider-order.md`,
  「Whether a road can answer」). The start is answered at once: a run that holds no slot stands in no line, so
  nothing waits there for a road to reopen.
- **A run that holds no slot asks no supervisor unless its start names `askedBy`,** so where it names none, a
  role whose order holds no road — every switched-on agent naming none, or none switched on at all — or a seat
  naming none, is refused 422 with why where the start names no `provider` (「A role that follows its
  supervisor」 in `docs/role-slots.md`).
- **A run a supervisor asks** (`askedBy`) is let in only on a seat that supervisor's account may take, a seat
  of another account refused 422 `other-account`, and where the start names no agent its role's order is walked
  among those seats alone. A seat that follows its asker and is named with no road goes out on the supervisor's
  roads first, in their order, and on its own roads after them; one naming no road goes out on the supervisor's
  roads alone, refused 422 with why where the supervisor names none. A run on one of the supervisor's roads takes
  that road's effort; its sends take the supervisor's entry on that provider and the seat's own on any other; and
  its demand's rank, named by neither `cardRank` nor `cardPool`, is that supervisor's
  (`docs/role-agents.md`, 「An agent that follows its asker」).

A role's session's first prompt carries no reference the gate reads: the gate reads a brain only for the
supervisor a call names, and a role's session names none. A job's first prompt carries the reading's
entries but the services' sheet (「assignments and jobs」), and a co-work branch's prompt is composed by its
parent.

A role's session may be handed its instructions whole, for a consumer that composes its own — the research unit,
which asks for the sessions its searches, browses, rounds and branches go out in, is one: the
start names `systemPrompt`, the instructions, and `line`, the runner line it goes out on — `search` or `browse`,
whose system prompt is the platform's harness opening and then that text, with the line's standing MCP
configuration and the tools it allows, or `plain`, whose system prompt is that text alone, with no tool and no MCP
server (`docs/launch-lines.md`, 「Search runner」, 「Browse runner」 and 「Plain runner」). A send into such a session goes out on the role's line whole, never in a
standing branch checkout. Its prompt is the caller's, whole, and its answer is the run's reply text. Its sends
carry no clock: each lasts until it ends or is stopped. A start that hands no instructions opens on the role's
prompt. Beside them its road is checked, and the start may name the rest below:

- **The road's check:** a provider agency does not carry, or one the owner switched off, is refused 503
  `line-not-carried` on whatever line the session stands — the slot's for a role's session, the one named for
  a conversation — the sentence saying which (`docs/launch-lines.md`, 「Providers and what a route may
  promise」).
- **`demandId` and `within`:** on a registration naming a card service, a granted demand of the caller's
  own that every send of the session stands on, with no other asked, or the caller's granted demand each send's own is asked within (`docs/own-llm.md`, 「An engine the card master stands」); each a demand's id, a
  positive whole number, refused 400 otherwise. A start naming no `demandId` on a slot whose lease holds a
  demand stands on that demand.
- **`cardRank` and `cardPool`:** the rank a demand its sends ask stands at, a whole number of zero or more, and
  its pool, `key` and `cards`, a text that is not empty and a whole number of one or more; each refused 400
  otherwise (the arbiter's `docs/placement.md`, 「A demand's rank」, 「A pool」). Named by neither, the rank is that of
  the supervisor that asked the session's slot, its `askedBy`, or the one a start with no slot names as
  `askedBy`, as `docs/own-llm.md` says, and there is no pool; a session started with no slot and naming no
  `askedBy` was asked by no supervisor, so named by neither its demand is asked at the default rank in no pool.
- **`labels`:** an object the session's record carries, each key and its value written under that key of the
  record's `labels`, for the placed tools that read them; a key agency writes itself — `line`, `checkout`,
  `archive`, `role`, `place`, `reads`, `unit`, `company` and `secrets` — is refused 400. The record's `reads` holds the
  media the run's model reads natively, as `docs/provider-order.md` 「The media a model reads」 judges them from
  the road the run goes out on.
- **`toolsAllowed`:** the capabilities the record keeps, of those the line and the session's role give it; a
  record keeps them all where the start names none, and the list never widens them.
- **`continues` and `continuesElse`:** the program's own session the session's sends continue, the
  session an earlier send's end named as `continues` (below), and the words a send goes out with instead where that
  session cannot be resumed; each a text that is not empty, refused 400 otherwise, and `continuesElse` refused
  400 without `continues`. The named session is resumed while its record stands under the login the send goes
  out on, whatever the agent's `sessions` setting; where it does not stand, or, on Claude Code's own road, where the
  start gives `continuesElse` and the session's cache cannot be read or the session has cooled and grown long, the send
  opens a new session on those words, or on its
  own prompt where the start named none
  (`docs/sessions.md`, 「A role's session」). A send's own `resume` word stands over it: where a send names a
  session of its own or asks a fresh one, `continues` and the `continuesElse` that answers for it hold the sends that name nothing (below).
- **`continuesPrefix`:** the key of the command the session `continues` names last went out under, a text that is not
  empty, refused 400 without `continues`: a send whose own command stands under another key is put back to its
  caller before anything goes in, its prefix having moved under the session, save, on Claude Code's own road, one
  whose tools moved, or that has cooled and grown long, and whose start gives `continuesElse`, which goes out on those words
  in a new session (`docs/sessions.md`, 「The handoff
  a job's session leaves」).
- **`fresh`:** true where a start naming no session opens a new one rather than the one its agent kept, as a job's
  first send does; false where it names none, and refused 400 where it is no boolean.
- **`road`:** the parts of its road the caller resolved for the session's sends — `answerTokens`, `thinking`,
  `thinkingBudget`, `subagentModel` and `accounts`, each optional within and nothing else — which each send then goes out on in
  place of what the role's order holds for the session's provider and model; refused 400 otherwise.
- **`bindSlot`:** false where the slot the start names stays unbound, so its lease outlives the session, as a job's
  does across its sends; a start naming none binds it.
- **`composed`:** true where the caller has composed the start itself, as the job pipeline does: no slot and no
  seat is laid on it, the session goes by the agent it names, its provider, model, folder and role are the
  body's own, and `effort`, a text that is not empty, is read with them. Named by the control token's holder
  alone, refused 403 otherwise; false where it names none, and refused 400 where it is no boolean.

**The job pipeline's own routes.** The pipeline stands in a process of its own, bmo-pipeline's program, and
`AGENCY_JOB_ROUTES` in the server's environment, an `http://host:port` address, says where it answers. Agency sends
a request that matches none of its own routes there as it came, before judging its bearer, and hands back the answer
as it comes, so the callers call the control port; the pipeline judges the caller as the control port does, and one
that does not answer is refused 503 `job-pipeline-unanswered`. Agency asks it at `GET /jobs/{jobId}/carried` whether
it carries a send of an ended job before closing that job's open run as cut, reading the job as carried where no
answer comes. With the variable unset or empty, or holding any other value, which the server's log names, no job
route is answered. The routes that define the pipelines a job runs, `/pipelines`, `/pipelines/{name}` and
`/pipeline-default`, and those of the pipelines an owner holds, `/owned-pipelines/{owner}` and
`/owned-pipelines/{owner}/{name}`, are among them: their graph format, checks and codes are bmo-pipeline's `docs/api.md`,
「Pipelines」, and agency's OpenAPI document (`docs/openapi.json`) describes their shapes. So are the routes of the
checks run when a coder says the work is done, `GET` and `POST /work-checks` and `PUT` and `DELETE`
`/work-checks/{name}`, whose rows agency's store keeps (`docs/store.md`, 「Its tables」) and whose codes are
bmo-pipeline's `docs/api.md`, 「Work checks」.

**Keeping the pipeline in step.** bmo-pipeline is built from this repository's crates and reads the store they
migrate. Every migration, the jobs' tables' among them, runs in agency's server as it starts and in no other
process, so a change of a schema is deployed to agency before the pipeline. The pipeline's testbed declaration names
agency upstream, which runs its suite only as agency's version major moves (bmo-testbed's `docs/suite.md`, 「The
dependents of a major change」), and the nightly round runs it once a day. A change of `crates/store`, `crates/store-read`,
`crates/client`, `crates/testing`, `crates/server-base`, `crates/peers`, `crates/command-reading`,
`crates/run-log`, `crates/run-groups`, or the hook points and routes the pipeline reaches (`job_listener`, `job_facts`,
`/kept-runs`, which the handoff of a job's kept shells is read from) therefore borrows
bmo-pipeline in the same job, whose checkout then builds against the job's agency tree (`docs/worker-slots.md`,
「The job's checkouts reach one another」), and runs its tests there:
`bmo-testbed cargo test -p bmo-pipeline --test main`.

**A role's session's send goes out on the session's road.** Its provider, model and effort are the session's,
its folder the session's `cwd`, and its instructions and bundles its role's; a send's body adds only what is
the send's own, every part optional: `name`, the run's name, one agency gives where none is named; `title`,
what a person watching reads over the run, the role's name where none is named; `chat`, the room its run's
lines stand under, none where it names none; `unit`, the unit it runs under; `resume`, which session it goes
on — `{ "kind": "auto" }` where it names none, `{ "kind": "fresh" }`, or `{ "kind": "session", "id": … }`
with an `id` a text that is not empty, refused 400 otherwise. Where the send's word names a session or asks
a fresh one, it wins over the start's `continues`: a send asked `fresh` goes on no session its agent kept and
leaves no session a later run of that key resumes, whatever the agent's `sessions` setting; a send naming a
session goes on that one while its record stands and on a new session of its own words where it does not,
taking none of the keeps; `auto`, or none, follows the agent's `sessions` as before
(`docs/sessions.md`, 「A role's session」); `hearsWords`, whether words pushed into the send reach it, true
where it names none, so every run stands to be spoken to unless its caller says otherwise; `variables`,
what its program is started with beside its own; and `orderer`, the supervisor the run works for, whose own
variables its program holds beside the data root's, named by the control token's holder alone and refused 403
otherwise. A send's road is its session's: a send body naming `provider`, `model`, `mapping`, `workKey` or `tier`
is refused 400.

Each send of a role's session that asks nothing of its own goes out in a pane of its own, on the session the
role gives it: the one kept
for the role at the path on the provider and model where the role keeps sessions and it is valid, a new one
otherwise (`docs/sessions.md`, 「A role's session」). Agency asks nothing of such a session after a send's
answer: any further send, a round among them, is its caller's. A server that starts ends every role's session
the process before it left, since a role's session does not outlive the process that started it, except one
carrying a send in flight, a job's among them: that send is picked up from the session's place and the
session ends with it (`docs/sessions.md`, 「A restart hands the session over」). Before it takes one down it
writes to its log what it found there — the program the place records, whether that process is alive, and
what the pane's head was last answered — after closing the liveness rows that process left open and picking
up the sends it left in flight. A thrown-away session one of those sends still runs on answers its state by
its id while that send goes on, and ends with it. The kept session it answered on stays for the next run of
its key.

A send's context may name `round`, the receiver's name for the round of the room the send belongs to,
which the send's run keeps (「runs」 below).

**A send names the files its words hand over.** Its context may name `files`, each a path on this machine its
prompt names, a file of the room a person sent; none where it names none. Where the session's program stands on
a node of this machine, an account's isolation node, each file the node's link would send along with a program
that names it is laid on the node at the path the link reads it at, written by the account's own user, and the
prompt names that path in its place (`docs/account-isolation.md`, 「A room's files on the node」). A file
that is not there, that may not go or that could not be laid is left as the words name it. On a program of
this machine, or on a node of another machine, the words go as they are. Words pushed into a working send name
their files the same way, as `files` beside `words`.

A send on the chat line ends its system prompt with the base persona: the base layer of the agent's own
brain, read at the send's launch (「Calls agency makes」). The send context's `basePersona` is the fallback,
standing in that place only where the brain gives none (`docs/sessions.md`, 「Document reload」). A persona chosen
for the supervisor stands there instead of either (`docs/supervisors.md`, 「A chosen persona and voice」).

A room's session is readable by its id from its start, before its first send has opened a generation:
the read answers its supervisor's road and its place, at generation 0,
and its first send opens the first generation on that road. A start writes nothing of the session, so the
list of sessions names a room's once its first send has opened one. A supervisor's session is readable once
the supervisor holds one; a supervisor whose provider's program carries its own sends, dsh's, holds no session
id of its own, its sends going through its resident's inbox, so its session is readable from its start as a
room's is: its supervisor's road, its resident's context and its `foldRatio`.

A conversation moves its provider and model on the change route, each left as it stands where the body
names only the other, and starts its next send on a fresh session where the road keeps one. A hand-over is a
role's kept session's: where a job's send last answered on the session, the session is asked for its handoff
first, noted on the job's item (「assignments and jobs」), and where the job pipeline registered by address does not
answer that ask, the hand-over is refused 503 `job-pipeline-unanswered` with the session kept; it then closes the
session kept for the role at that path on that provider and model and drops its record, and the holder the body
names is kept for the session's state. A supervisor's and a room's session go out on the supervisor's one road,
and its row is where that road is changed. `holder` and `prefixChangeReason` are read back on the session wherever
it is listed or read.

A supervisor's and a room's session, one of an `own-room` scope too, carry `handoffLost`, true from the moment agency opened the session or its
generation in place of one whose handoff was not had — the receiver's ask failed, or a room's handoff send
failed or wrote no note — until a send of that session begun after it has answered, false otherwise. `handoffSkipped`
is true beside it where the handoff was skipped on purpose, the session's cache having cooled, and both are true
ahead of a send that will skip it. The receiver opens
that first send on what it keeps of the session's answers (`docs/sessions.md`, 「A restart hands the session
over」).

A supervisor's and a room's session, one of an `own-room` scope too, carry `unopened`, true while no send has
opened the harness session under them: one never used, or one replaced that no send has reached since. It is
false on a provider whose program carries its own sends, which keeps no session id.

A supervisor's session, a room's of an `own-room` scope too, carries `replacementOwed`, the reason agency owes a replacement of it and makes it itself, or
null where it owes none; the debt stands until the replacement is made (`docs/sessions.md`, 「Session
replacement」).

A session's state carries `foldRatio`: the share of its model's window its context may fill before the
session is folded once the send that crossed it is over, the compaction threshold of its supervisor or its
role, read afresh with each read, so a change on the console reaches the next read of every session. A room's
and a supervisor's session carry `context` beside it, the context their last send left — `carried`, its
tokens, and `window`, the model's window — or null where no send has ended on it since agency's process
started or since it last folded or ended; on a resident program that carries its own sends it is read off the
program's record (`docs/sessions.md`, 「Session compaction」). Beside it stands `foldsItself`: true for a
room's or a supervisor's session on such a program, which compacts itself at the session's `foldRatio` and
takes no fold call, and false for every other session. It carries `supervisor` or `role` beside them, the row
the session runs for, so a consumer whose settings are kept per supervisor matches the session by it. It carries
`runGoing`, the `run` the session carries now, or null while it carries none; a caller outside agency's process reads there what words may be pushed into. A listing does not
say it.

A send is carried to its end whether or not its sender still waits on the send: a sender that lets
go of the request, or goes down while the send works, leaves the send running, and the send ends as it
would have, its run closed and its end published as `session.changed`. Agency's own restart is no end of a send either: a send whose program keeps its record in its place is picked up by the server that starts
next, and its end is published as `session.changed` under the same `run`, a job's send ending its job; a send no record names ends failed (`docs/sessions.md`, 「A restart hands the session over」). The output
read answers a send picked up after a restart under its `run` as it answered it before.

**A send's body is `SendAsk`.** `POST /sessions/{sessionId}/messages` takes `prompt`, required, and every other part optional: `key`, the caller's key for a re-attachment below; `endsSession`, below; its context parts — `room`, the room it answers (`chatId`, with `text` and `mark` where it carries them); `round`, the receiver's name for the round of the room the send belongs to; `via`, the road it answers on where it is not the room's own; `basePersona`; `answers`, the messages it answers; `began`, the moment it took its words; `files`, the paths of the room's files the prompt names; `handoff`, true on each send of a handoff agency asked for, which alone goes into the session lent to it (`docs/sessions.md`, 「A restart hands the session over」); `job` and `item`, the job and item a worker's send is of; and, for a role's session's send, the parts it names of its own: `name`, `title`, `chat`, `unit`, `user`, `resume`, `hearsWords`, `variables` and `orderer`. It answers 201 with the send's `SendEnd`, and is refused 400 `bad-request` where the prompt is not text or a part does not read, 404 `unknown-session` where the id names no session, 409 `session-busy` where the session is in a run and takes no other send until it ends, and 503 `stopping` with `key` and `Retry-After` where the server drains. A repeat of a keyed send is answered `201` with its kept end as below.

**A send may end its session.** With `endsSession` true, agency ends the session, as `DELETE /sessions/{sessionId}` does, once the send has ended, however it ended and whether or not its sender still waits, so a role slot bound to the session is given back. A send refused `session-busy`, or refused for what its body asks before it is handed to the session, ends nothing. The session's id is unknown from then on; a repeat of a keyed send is still answered with its kept end.

**A send is re-attached to by its caller's key.** A send may name `key`, a text that is not empty and that
its caller does not give to another send of the session; anything else is refused 400. The key is kept with
the send while it goes and with its end once it has ended:

- **A repeat of the send with the same key on the same session** sends nothing: it attaches to the send
  standing under the key, the one this server sent or the one it picked up at its start, and is answered
  with that send's end as the first send would have been.
- **A repeat after the send has ended** is answered at once with its end, as kept: its `delivery`, `run`,
  `outcome`, `ending`, `answer`, `answers`, `reason`, `engineError`, `went_out`, `reply`, `failure`, `spans`,
  `compacted` and `continues`, with `prefix` and `refused` where they stood. An end is kept for
  `kept_seconds` in `policy/send-keys.toml`; a repeat after that, or one naming a key no send of the
  session stood under, is a new send.
- **A send refused before it began** — the session in a run, unknown, or the send's body refused —
  keeps nothing under its key, and a repeat is asked as a new send.
- **A send that names no key** is carried as before: its caller follows it by its answer and by the `run` on
  `session.changed`.
- **A send cut by the server's drain** is answered `503` `stopping` with `key`, the key it named, and
  `Retry-After`: the send goes on in its program and is kept in flight, and the caller sends again with
  the same key once the server stands.

A send is named from its start: `session.changed` carries its `run`, and the send answers with that same
run once the send ends. The send's answer is a `SendEnd`, as `session.changed` carries it, with the command's
`prefix` added, which the event never carries; a repeat of a keyed send answers that as kept too. A keyed send
refused after it began is answered with its failed end, and `refused` names the fault's code.

The output read, `GET /sessions/{sessionId}/output`, answers `RunOutput`: `run`, the run the session carries now
or carried last; `running`, true until the run's end is published as `session.changed`; `text`, every text block it has written so far; and `waiting`,
what it waits for while nothing holds it back but that wait, or null. The interrupt and the words pushed into a
send act on the run going now; each answers `unknown-session` where the id names no session or no run it carries,
`no-run` where no run goes in the session and `run-ended` where the run the session carried has ended.

**The interrupt of a job still at work ends no session.** The send of a job not ended and with no stop marked
on it is cut in a stop's place: a working send is cut and read on, a resting one is told and goes on waiting, and
the answer below then reads a send still going as `202` (`docs/agent-control.md`, 「An interrupt ends no job's
session」).

**An interrupt may name a send by its key.** A body `InterruptAsk` with `key` stops the send standing under that
key in the session and no other, one picked up across a restart included, which the session's current run does not
name. It is answered as below, and 409 `no-run` where no send stands under that key. With no body, or none naming a
key, the run the session is carrying is interrupted.

**The interrupt says whether the send has ended.** Any other send gets a stop over its run, which the send reads
wherever it stands — waiting for its card or its node, in its program, or after its program's end while the
reading of its price is waited on — and waits for the send to end, up to
the interrupt's bound (`policy/run-stop.toml`). The answer is `RunInterrupted`: `run`, the run; `sessionId`; `state`,
`interrupted` where it ended and `running` where it still goes; `waiting`, what it waits for while it still goes;
`outcome`, `stopped` where it ended and null otherwise; and `ending`, that word where it ended and null otherwise. A
send that has ended within it is answered `200` with `state` `interrupted` and `outcome` `stopped`; one still going
is answered `202` with `state` `running`, `outcome` null and what it waits for in `waiting`: the stop still stands
over it, and its end comes as `session.changed`. So no answer says stopped of a send that goes on. It is refused
404 `unknown-session` where the id names no session or no run it carries, 409 `no-run` where no run goes in the
session and 410 `run-ended` where the run the session carried has ended. A session's send that has ended keeps
what it wrote until the session's next send begins.

**Words pushed into a working run.** `POST /sessions/{sessionId}/words` offers words, and any files with
them, to the send the session is working now (`docs/agent-control.md`, 「Words that arrive while a send is
working」). Its body is `SendWords`: `words`; `files`, each a path on this machine its words name, laid on
the node the session's program stands on as a send's files are; and `answers`, the numbers of the room messages
the words carry, none where it names none; and `now`, true where the working program is to read them at once
rather than at its next step (`docs/agent-control.md`, 「Words that arrive while a send is working」). The door notes the numbers in the place before it types the words in,
under the name of the run they go into, for the items that run files to answer (`pushed.json`, beside the run's
`handed` and `pushing` marks). The answer is `WordsTaken`: `words` and `said` —
`delivered`, where the working send took them; `waiting`, where its program stands on a person's answer; or
`refused`, where it takes no words mid-send. It is refused 404 `unknown-session` where the id names no
session, 409 `no-run` where no run goes in the session, and 410 `run-ended` where the run the session
carried has ended.

- **The words are offered to the run the session carries now,** and taken only where its provider declares it
  takes words mid-send (`docs/agent-control.md`, 「Words that arrive while a send is working」). A run takes
  them while it works and while it rests. A provider
  that takes no words mid-send, or a program that holds its pane on a person, answers them `refused` or
  `waiting`; agency keeps nothing, and they belong to whoever said them.
- **The run's record says what was sent and what became of it:** a `prompt` line named `word` under the
  run, and a `note` line under it saying what became of them. A job's report ends with the same words, read
  off its run's log, so what a job was told mid-send stands beside its answer (`docs/run-records.md`, 「The
  run ledger」); each word is told in the first report after it was said, and in no later one.
- **Words said to a job or a repository's worker** go by their own roads, `POST /jobs/{jobId}/words` and
  `POST /repositories/{repositoryName}/words` (「assignments and jobs」, 「repositories, prefix-checks and
  room-holdings」), which take `WordsAsk` and answer `WordsSent` with who may say checked.

**One file of a session's.** A caller whose words name a file of this machine it keeps under the data root asks
first where the session's program opens it (`docs/account-isolation.md`, 「A room's files on the node」).
`POST /sessions/{sessionId}/files` takes `path` and `use` and answers `path` and `why`: the path itself where the
program stands on this machine; on a node, the path there, holding a copy written now with `use` `read`, or only its
folder with `write`; `path` null with `why` where it cannot be given. `GET /sessions/{sessionId}/files?path=`, `path`
naming the file as this machine holds it, answers `text`, what the program wrote at its node's place for it, or
`text` null with `why`. Both refuse 404 `unknown-session`.

**Words the program has not read.** `GET /sessions/{sessionId}/words` answers `WordsUnread`: `run`, the run the
session is working now, and `unread`, the numbers of the room messages carried by words pushed into it that still
stand in its program's queue (`docs/agent-control.md`, 「Words that arrive while a send is working」). Words that
went straight in as a prompt, or that the program has taken off its queue, are not among them. It refuses as the
push does: 404 `unknown-session`, 409 `no-run`, 410 `run-ended`.

**A running send says what it waits for.** `waiting` is null while nothing holds the send back, and while
the run waits before its program is put to work it names the wait, typed: `for`, what it waits for —
`card`, a card the arbiter's master has not yet granted the run on a registration naming a card service
(`docs/own-llm.md`, 「An engine the card master stands」), or `node-program`, a program on a node that has stood
past its notice without taking the send, or whose node's far end could not listen on a port the program reaches
home through (`docs/work-nodes.md`, 「When a node drops」), or `node-link`, a person's node whose link is not
heard, on which a send of its account waits before it starts (`docs/person-nodes.md`, 「Which node is a
person's」), or `server-concurrency`, a seat on the model server, whose registration already runs as many
requests at once as it serves, so the gateway holds the send's request in its line until one ends
(`docs/own-llm.md`, 「The gateway」); this one is shown while the program is already at work, looked at on the
engine wait's clock and let go once the request is let in —, `service`, the card
service, the node or the registration, `reason`, why it waits as it stands now — the master's reason, the master unreached, the
gateway taking the granted card's entry into its table, or the program on the node not yet taking the send, or the port its far end could not listen on, or the node's link not heard —,
and `since`, the moment in epoch milliseconds the wait began. A `node-program` wait the bound overtakes ends
the send `unsubmitted`, its `reason` saying how long the program stood on which node, or which port its far end
could not listen on; a `node-link` wait its bound overtakes ends the send failed, its `reason` naming the node
and how long its link went unheard, and a stop standing over its run ends it `stopped`. The wait is
published as `session.changed` — `session`, `run`, `at` and `waiting` — as it begins, each time its reason
changes, and once more with `waiting` left out as it clears, on the grant or on the wait's end, so a consumer
shows it on the room's working line from the event or from the read and never from the run's log. A send
that ended waits for nothing.

A send's end — the send's answer and `session.changed` alike — carries `ending` beside `outcome`: the word the send's wait ended on, typed, and `reason`, why a send with no answer has none, or null. A send put into a
program's pane ends `answered`, `silent` (back at rest, its record closing the send with no answer),
`stalled` (a role session's send made no progress past its bound and was interrupted, `docs/agent-control.md`), `errored` (the program's own error in the answer's place, or the failed request its program reported through its failure hook), `card-taken` (a demand of a better rank took the card of the demand the send stood on, so the send was stopped; what it wrote is unfinished and `reason` names who took it), `vanished` (herdr says its pane is gone),
`program-lost` (the program's process is gone and its record never closed the send), `silent-peer` (no
program can be named for the send, the pane shows none, and nothing the program writes moved between two
looks), `blocked`, `untrusted`, `unsubmitted`, `overran` or `stopped`
(`docs/agent-control.md`, 「Telling that a send's program is gone」); a send that went out on a road with no
such pane ends `answered`, `blocked`, `stopped` or `failed`, and a worker's send put back before anything
went in `reprepared`. A job's send that agency's restart let go for the job to be launched again ends `let-go`
for a send repeated under its key, its `continues` the session its program worked in, or null where no
program took it. No send whose program cannot answer is left waiting: each of these is an observed
event, and none is a clock's. A role's session's send cut because the slot its session is bound to was given
back — by its holder's finish or its owner's release (「slots, reservations and places」) — ends `stopped`
with the reason `released`.

A send's end carries `answers` beside `answer`: the answer of each send of its program the round spanned, in
order, each `text`, that send's last response, and `opened`, what opened that send — `handed` for words handed
over, the round's own prompt or words pushed into it, and `program` for a send the program opened on its own, a
background task's notice. Each carries `endedAt`, when that send ended in epoch milliseconds, where its record
stamps it; the answer a notice of agency's own drew stands in the entry before it, under its own end. `answer` is the round's answer built from them (`docs/agent-control.md`, 「The round's
answer」); agency judges none of them, and a consumer that weighs what a later send answered against an earlier
one reads them here. A send whose road reads no such sends carries `answers` empty, and `answer` alone stands. A send on a line that carries its background apart, the chat line, spans no send the program opened on its own, so
its `answers` hold no `program` entry (`docs/agent-control.md`, 「Background work on a line that carries it
apart」).

A send's end carries `compacted`, true where the program compacted its session while the send ran, as its own
record marks it: what the session was handed before then stands in it as a summary alone, so a consumer that
keeps what it handed a session lets go of that record, as after a fold, rather than recording the send's own as
held (`docs/sessions.md`, 「Session compaction」). A road whose record marks no compaction carries it false.

Every route that takes a body names the request type it reads, holding only the fields that route reads;
`docs/openapi.json` names that type, and no route's request is a response type reused.

### typed-line-contexts

| Method | Path | Does |
|---|---|---|
| POST | `/typed-line-contexts` | The context the submit hook would add to a typed line. |

### runs

| Method | Path | Does |
|---|---|---|
| GET | `/runs` | Runs newest first, of the owners the caller reaches: open or closed, by agent, room, round, names or the search they carried; with the tokens spent so far. |
| POST | `/runs` | Open a run in the ledger, under the title a body names. |
| GET | `/runs/{runId}` | One run the caller reaches, its clock among its fields. |
| PATCH | `/runs/{runId}` | Close a run, or stop it, or attach the message its answer went out as. |

A run is a row of the ledger (`docs/run-records.md`, 「The run ledger」): a unit the job unit opens and
closes, a job's send, which agency's job runner opens and closes, and a chat send's run and a role session's send's run, which agency opens as the send starts and closes as it ends. Each
answers `title`, what the run was asked to do: a role session's send's title, or the title the body opening
it named, else null; `roomId`, the room it ran for; `round`, the round the receiver named in the send's context; and
`messageId`, the message its answer went out as once the receiver attaches it, the latest message the send answers until then, or null where the send named neither; and `stage`, the 1-upward stage of the item's
work order a job send's run works (`docs/run-records.md`, 「The run ledger」), null on every other kind of run
and on a job's send opened before the stage stood kept. A chat send's, a role session's send's and a
job send's run answer
what the send spent once it is closed: `usage`, its `inputTokens`, `outputTokens`, `cacheReadTokens` and
`cacheWriteTokens` summed over the models that answered, each null where no model reported that kind, and
`spentTokens`, the kinds reported together; both are null on a run whose road reported no figures, and on an
open run. A kind no model reported is never answered as 0. Every send of a round, each question,
item and check of the draft process among them, is a run of its own under the round.

The list answers the newest runs first, `limit` of them (50 where it names none, at most 500), and pages
by a run's id: with `before`, the runs before that id; with `after`, the runs after it nearest to it; with
neither, the newest. `more` says whether more runs lie beyond the page in the direction it was asked —
older ones, or with `after` newer ones. It narrows by `live` — `true` the runs still open, `false` the
closed ones —, by `agentName`, by `roomId`, by `round`, and by `names`, a comma-separated list each
matched against a run's work unit and its round, every filter named holding at once; `search` answers instead
every run that carried that search, newest first. By `ownerAccount`, `unit` and `unitSubtree=true` it narrows
to one owner's runs — a unit and, with the subtree, every unit under it — and by `platform=true` to the platform's
own (「Who a caller acts for」); a
member sees only the runs standing under the accounts and units they reach. A query naming anything else, or a
value that does not read as its filter's kind, is refused 400. Each run answers `ownerAccount` and `ownerUnit`,
the owners its agent was seated on when it opened, and `unitName`, the name its log lines are written under —
its work unit, which names no organisation unit. A change naming `messageId` alone attaches the message, on an open or a closed run alike, and
leaves the run's closing as it stands. A closed run answers `counts.tools`, how many tool calls its log
lines held within its span as it closed; an open run's `counts` is empty.

### background-work

| Method | Path | Does |
|---|---|---|
| GET | `/background-work` | The background work every supervisor's program still runs after the send that launched it, oldest first; by room. |
| POST | `/background-work/{task}/stop` | Stop one task still running, and with it whatever its stop cannot leave running. |
| GET | `/background-work/{task}/output` | What one task has written: its last lines, or the whole of it within a bound. |
| GET | `/background-work/{task}/lines` | A subagent's record as log lines: the newest page, or a page before or after an id. |

A supervisor's background work is a shell command or a subagent its program put in its own background and that
outlived the send that launched it (`docs/agent-control.md`, 「Background work on a line that carries it apart」).
Each answers `task`, the program's id for it; `kind`, `shell` or `subagent`, or whatever else the program names
it; `description`, what it was launched as; `command`, a shell's command, else null; `roomId`, the room the
launching send was in, null for work launched in no room; `agentName`, the supervisor whose program runs it, or
null; `runName`, the run whose program launched it, which is how a consumer ties a task to the job of its own
that rests on it; `launchedAt`, the moment its launch was written down, which is the stop of the send that
launched it; and `status`, `running` on the list. The list holds the work still running and nothing that ended,
was stopped, was lost with its program or was dropped by it, and nothing the background watch already settled;
it narrows by `roomId`, and a value that does not read as a whole number is refused 400. It is read from every
supervisor's background record as it stands at the call, so it answers a launch within a moment of its being
written, ahead of the watch's own look; an end the record does not hold — a notice the program took up without a
submit, or work it dropped — leaves the list on the watch's look that settles it. A job under way that rests on
tasks of its own answers the same tasks, beside their moments and what their logs came to, under its own
`jobWaiting` (「assignments and jobs」).

`POST /background-work/{task}/stop` stops one task the list answers, in any room, outside any send
(`docs/agent-control.md`, 「Background work on a line that carries it apart」); a task the list does not answer is
404 `not-found`. Its body is a JSON object, `{}` at the least, whose `reason`, a string, is optional and written to
the server's log. A shell on a place standing on this machine is written down as stopped in its place's background
record and its own processes are ended, the program and its other work left standing. Any other task — a
subagent, a kind the program names otherwise, or any task on a place standing on a node — is reached only by
ending the place's program, which ends every task of that place with it: every task of the place still running
is written down as stopped first, the program is ended, and every process of its tree still standing after it is
ended; the program's loop stands it again on the same session. While agency carries a send in that agent's
program — a room send it marked, or a run of its own the place names still open — such a stop is refused 409
`run-working`, so no round is cut; a shell's stop is never refused for it. Every ending is a polite end and a
kill past `stop_grace_ms`, within `stop_bound_seconds` (`policy/background-work.toml`). The answer is 200 with
`ended`, every task the stop took, each as the list answers one under the status `stopped`, so a screen can say
what went with it; `programEnded`, whether the place's program was ended; and `left`, the process ids still
standing once the bound passed, empty where every process went. Each task taken is told to its room once as
stopped, as a send's stop tells it.

`GET /background-work/{task}/output` reads what any task a background record launched has written, running or
ended, by its id; 404 `not-found` for an id no record launched. A shell's output is the text of the output file the
program writes it to, line by line. A subagent's is its own record rendered as lines: each line of each text its
model wrote, and each call it made as one line, the tool's name and what the call names first of its
description, command, prompt (its first line), file path, path, pattern, URL and query. `lines` is how many of the
last lines are answered, a whole number, 40 where left out, from 1 to 5000 and a number beyond either answered
as that end; a value that is no whole number is refused 400. `all=true` answers the whole of it instead, cut to
the last 20000 lines. Either way the file is read back from its end and no further than its last 2 MiB; these
numbers are `output_lines`, `output_most_lines`, `output_all_lines` and `output_bytes` in
`policy/background-work.toml`, and a call's line keeps `output_call_chars` of what it names. The answer
is `task`; `kind`; `lines`, oldest first; `more`, whether earlier lines were left out; and `running`, whether the
list still answers the task. Output that cannot be reached — a task on a place standing on a node, or a file no
longer there — is 404 `no-output`.

`GET /background-work/{task}/lines` reads a subagent's own record as log lines, in the shape and page of one
agent's log (「log-lines」), no further back than the record's last `lines_bytes` (`policy/background-work.toml`),
with credentials masked as the log masks them. A line's `id` is this route's own, not one of `agent_log`'s, and
stays as the record grows; `jobId`, `stage` and `fields.detail` are null, and `runId` is 0 where the ledger holds
no run of the launch. `before`, `after` and `limit` page as the agent log's do, so a reader follows the task by
`after` its last id; `before` and `after` together, or a value that is no whole number, are 400 `bad-request`.
A member reads it only of an agent they reach, and any other task is 404 `not-found` to them, as is an id no
record launched. Lines that cannot be reached are 404 `no-output`, and a task that is no subagent 404 `no-lines`.

### log-lines

| Method | Path | Does |
|---|---|---|
| GET | `/log-lines` | Log lines across runs: by run, job or agent, kinds, stage, before or after. |
| POST | `/log-lines` | Add a note in the bot's own words to a run's log, beside the run's own lines. |
| GET | `/log/agents/{agentName}/lines` | One agent's log across its runs: the newest page, a page before or after an id, or the page at a moment. |

`GET /log-lines` reads the lines that meet every filter it is given: `runId`, `jobId` and `agentName` (the
agent the lines stand under), at least one of them, else it is refused 400; `kinds`, a comma-separated
list of line kinds; and `stage`, a stage of a job's plan counted from 1, which keeps the lines written under
that stage alone. Every line answers its `stage`, null for a line of no stage (`docs/run-records.md`,
「Agent log」). With no cursor, or with `after`, it reads the page after that line id; with `before`
alone, the page just before that line id; with both, the lines between them. Each page stands oldest line
first and answers `items`, with `more` saying further lines wait the way it was read; `limit` is 500 where
left out and at most 500.

A signed-in member's read of these routes, and of a job's lines, stands over the agents they reach — one's own
account's and those of the units they head — alone: a line written under an agent outside that reach goes from
every page and count, the reached names standing inside the query so a page keeps its cursors whole, and a log
whose every agent lies outside reads as none stands there. A role's name carries no owner of its own, so its
page goes on over the agents of it the reader reaches. A note a member posts `POST /log-lines` goes into the
log of a reached agent only, refused 403 `forbidden` elsewhere; the deployment's own call reads and writes every
line, and the administrator's the lines of the agents it reaches and of the platform's own (「Who a caller acts
for」).

`runId` names a run as its lines were written under it, or a run of the ledger by its id, whose lines
are the ones written under its unit. Each line answers the ledger's `runId` where the ledger holds its run, and
that run's `roomId`, `round` and `messageId`, null where it holds none.

A run's tool calls are its `tool` lines, each naming the tool and carrying a `ref`, and the `tool-result`
line with the same `ref` saying how the call ended in its `state`, `succeeded` or `failed`. A run on a
road whose program carries its own sends has them too, read off that program's record: there a call's
line carries no arguments and its result's text says how long the call ran (`docs/run-records.md`,
「Agent log」).

A line's `metadata` is the JSON object the writer kept beside it, null where it kept none. A line read off
an assistant message of a Claude Code program's record carries `request` there, the message's `id` and the
`usage` the provider stated for that request — `input_tokens`, `output_tokens`, `cache_read_input_tokens`
and `cache_creation_input_tokens`, each where the record states it — so a reader of the run as it goes
counts each request once by its `id` and needs no end of the send for its figures. A job's lines
keep the metadata their writer filed, and a pane program's shell call carries Claude Code's
`toolUseResult.bashEditDiff` there, with the files, their hunks, the count of files whose hunks were left
out and the paths the call changed. A `note` the call clock wrote about a job's tool call carries
`toolClock` there, the call's id, tool, one-line command, process id and elapsed time and what befell it;
a clock note filed before its fields were kept is answered with them read back out of its words
(`docs/agent-control.md`, 「A run's tool calls are held to a clock」).

- **One agent's log across its runs** is `GET /log/agents/{agentName}/lines`, in the same line shape. A role's
  name reads the lines under it and the lines of every agent of that role, a job's lines standing under the agent
  its item names (`docs/run-records.md`, 「Agent log」):
  - no cursor reads the newest page, oldest line first, and `hasMore` says older lines wait;
  - `before` reads the page before that line id, oldest line first, and `hasMore` says older lines wait;
  - `after` reads the page after that line id, oldest line first, and `hasMore` says newer lines wait;
  - `at` opens the page where the line at or shortly after that moment stands, beginning at the head of
    its run (a run's name is not unique for ever); `chat` narrows the moment to one room. Such a page
    answers `hasOlder` for the lines before its head, and `hasMore` for newer lines; a moment already
    left out of the log reads the newest page.
  - The page answers `items`, `hasMore` and `hasOlder`; `limit` is 500 where left out and at most 500.
  - Every read of it that goes by line id walks each agent's own lines apart, the named agent's and each
    agent's of the role, in the order the page goes, and merges what they gave by id. A page therefore costs
    the same however many lines other agents wrote since the agent's last one: an agent that last wrote a
    million lines ago opens as quickly as one writing now, and so does the question whether any line stands
    before a page. Finding the line at a moment is narrowed by the moment itself.

### executions

| Method | Path | Does |
|---|---|---|
| GET | `/executions` | Executions, latest first. |
| POST | `/executions` | Launch a run's program in the agent host. |
| GET | `/executions/{executionId}` | One execution. |
| PATCH | `/executions/{executionId}` | Cancel an execution or take the cancel back. |

`PATCH` with `cancelled` true cancels the execution's name and every execution it owns and ends each one still
going (`docs/agent-control.md`, 「Stopping」). With `cancelled` false or left out, a call with no body included,
it takes back the cancellations standing over them, naming them in `dropped`.

### asides

| Method | Path | Does |
|---|---|---|
| POST | `/asides` | Offer words to a run's working send. |

It reads what only agency's server process holds, for a caller outside it.

- **`POST /asides`** takes `run` and `words`, offers the words to the door of the run's working send and
  answers once a look of that send says what became of them: `said` is `delivered`, `waiting` where the send
  stands on a person's answer, or `refused`. A run with no door
  listening and no send holding words for one is answered 409 `not-listening`.

### supply choices

| Method | Path | Does |
|---|---|---|
| PUT | `/supply-choices/{agentName}` | Keep the supply a run was chosen. |

A run's launch reads the source its send was chosen from this server's memory, which a restart of this server
takes with it. A job pipeline in a process of its own tells each choice here once the job's seat is given and
before the send goes out, under the job's checkout and under `job:<id>`, so the choice stands here whenever a
launch reads it: the body is the choice whole, `source.kind` being `deployment`, `personal`, `owned` or
`organisation` with its `unit` and `reservation`. It is answered 204.

### run waits

| Method | Path | Does |
|---|---|---|
| GET | `/run-waits` | What each run waits on. |

The watches that read a send keep what it waits on in agency's server process, and a caller outside it reads it
here, every run something waits for in one answer. An item of `items` names its `run`; `holding`, `work` where
its program rests on its own background work, `command` where its run waits on shell commands alone, else null,
beside `parked` and `inCommand` for each of the two; `restingSince`, when the present rest began; `answer`, the
question of its own the send was last seen waiting on and from when; `rests`, the shell commands it rests on;
`logs`, what was last read of each of those commands' logs, by task; `commandRun`, the shell commands its send
stands in, `since` when the oldest of them was made and `commands`, each `command`, `description` and `at`; and
`background`, every shell the send has left running in the background, at rest or at work, shaped as `rests` and
kept until the shell's end notice or the send's end. A run with only `background` is listed, its `holding` null.

### kept runs

| Method | Path | Does |
|---|---|---|
| GET | `/kept-runs` | The shells jobs left running past their ends. |

A job's send that ends with shells still running keeps them (`docs/run-groups.md`, 「A job's background work
kept past its end」), and whoever hands the job's work on reads them here, `run` naming one run's alone. An item of
`items` names its `run`, `job` and `task`; the `command` and its `description`; `backgroundedAt` and `keptAt`;
`pid`, the first of its recorded processes; `running`, whether any of them still runs; `output`, the file the
task's output goes to; and `log`, the command's log where one was found. The longest kept stands first. An item
is gone once the sweep has found none of its processes running. The words a handoff tells a kept shell with are
`policy/job-handoff.toml`'s `kept`, `kept_run` and `kept_log`.

### tool calls

| Method | Path | Does |
|---|---|---|
| POST | `/tool-calls` | Call one tool under a worker session of a job's run. |

A job pipeline in a process of its own holds no issuer token of the tool host, and a tool its graph names is to reach
no further than a send of the same job would. Only the deployment's own callers ask it: a run's session token is
refused.

- **`POST /tool-calls`** takes `agent`, `role`, `checkout`, `run`, `namespace`, `name` and `input`, the tool's own
  arguments as an object. It issues a session for the `worker` line, as the run's send would hold, with the role's
  bundles and `agent`, `role` and `run` named as the send's own variables, calls the tool under that token and takes
  the session back before it answers, whether the call went through or not. It answers the tool host's call whole:
  `namespace`, `name`, `result`, which is the tool's MCP result as it wrote it, `isError` among it, and `spentMs`.
- A field left out or empty is answered 400. A line that grants the role no tool is 409 `no-tools`. A call the
  tool host refuses is answered with the status and the code the host gave; a host that does not answer is 502
  `tool-host-unreached`.

### overtime-requests

| Method | Path | Does |
|---|---|---|
| GET | `/overtime-requests` | Runs asking for more time. |
| PATCH | `/overtime-requests/{requestId}` | Answer an overtime request. |

### stop-marks

| Method | Path | Does |
|---|---|---|
| GET | `/stop-marks/{jobId}` | Why a job is to stop, if it is. |
| PUT | `/stop-marks/{jobId}` | Mark a job to stop: its send's end writes it `stopped` with the mark's reason, and it goes out on no further road. |
| DELETE | `/stop-marks/{jobId}` | Clear a job's stop mark. |

### slots, reservations and places

| Method | Path | Does |
|---|---|---|
| GET | `/slots` | Every role's slots: the runs let in, reserved and waiting. |
| GET | `/slot-requests` | Open slot requests, by role, by owner or waiting. |
| POST | `/slot-requests` | Ask for a slot of a role; its provider and model are those of the agent it is let in on. |
| POST | `/slot-judgements` | Whether a slot asked so would wait at its first ask. |
| DELETE | `/slot-requests` | An owner's release: every request, reservation and bound role session the owner holds given back. |
| GET | `/slot-requests/{token}` | One slot request. |
| PATCH | `/slot-requests/{token}` | Move a slot request: admitted, bound to its launched run, finished. |
| GET | `/reservations` | Held slot reservations. |
| POST | `/reservations` | Reserve slots of a role for an owner. |
| PATCH | `/reservations/{token}` | Release a reservation with its outcome. |
| GET | `/places` | Branch places, by node and checkout. |
| POST | `/places` | Take a branch place and its folder. |
| GET | `/places/{placeId}` | One place. |
| PATCH | `/places/{placeId}` | Prepare, remember or retire a place, or record its last write. |

A slot is asked under a role the store holds (「roles」), with the source, the owner and the request key its
caller names and the path its run will work at, and is refused 422 `unknown-role` under any other and 400
where it names none, whatever its source (`docs/role-slots.md`, 「Who takes a slot」). An ask may name `provider` and `model` together, the road the run
goes out on: it is let in on an agent of the role that stands on that road alone, and is refused 422 with
the roads the role's agents hold where none does (`docs/role-agents.md`, 「Which agent a run takes」); or
`model` alone, whose
provider is that of the role's first agent naming that model; a `provider` named alone is refused 400. It
may name `placeKey`, the key only one active request holds at once, and `seatPlace`, the queue the run is for,
whose seats alone an ask naming no agent may be let in on: an ask naming none is for the global place, and a run
of a project's queue names that project
(`docs/role-agents.md`, 「The place a seat belongs to」). A slot let in on an agent that names no
road goes out on the road of the supervisor its `askedBy` names; asked under no supervisor the store holds,
it is refused 422
`unprocessable-entity` saying the role follows the supervisor that asks it. A request answers `seat`, the
agent it is let in on, null until it is.

An ask may name `agent`, the one agent of the role it is to be let in on, refused 422 where the role holds no
such agent switched on; `account`, the account it belongs to in place of its supervisor's, named by the control
token's holder alone and refused 403 otherwise; and `effort`, the effort of the road it fixes in place of the
role order's, an empty text for none, refused 400 where the ask fixes no road. `underWay` true says the work is
already under way, so no agent's peak hours hold it back (`docs/peak-hours.md`, 「An agent that rests at peak」).

`POST /slot-judgements` takes the body of an ask and answers `{ "waits": <bool> }`, whether a request asked so
would wait at its first ask, behind every request in the line, as the line judges it now. It writes nothing.

A request key names one request for good (`docs/role-slots.md`, 「Request keys」). Asked again with the same key
while that request stands — `waiting`, `reserved` or `active` — the ask answers 201 with that request and
changes nothing of it; asked again once the request was given back, `released` or `cancelled`, it is refused
422 `unprocessable-entity` and opens nothing, and a new run asks under a new key.

A slot request answers its `state` — `waiting` in its role's line, `reserved` under a reservation, `active`
once let in, and `released` or `cancelled` once given back — and the `role`, `path`, `provider`, `model` and
`effort` it is let in on, `effort` null where the order names none; `heldFor`, why it waits where its
provider has no quota, or null; `endedBy`, who gave it back — `holder`, `owner` or `run-ended` — or null while
it stands; and `session`, the role session it is bound to or continues, or null. A request is asked for
admission by a `PATCH` naming no `bound` or `finished` state, which answers `request`, `state`, `endedBy` and
`outcome`: `request` is the request, `active`, where it is let in now or was already, and null otherwise;
`state` is the request's state now, so `waiting` and `reserved` say its send has not come or a reservation lets
it in rather than its token, and `released` or `cancelled` say it was given back, by `endedBy` and with
`outcome`, the words it was given back with; a caller asks again only while it is `waiting`. A request's
admissions are its owner asking: the
line keeps the order requests were asked in, and a slot goes to the first waiting request whose owner is
asking now and whose provider has quota (`docs/role-slots.md`, 「The line」). A `PATCH` with `{ "state":
"bound", "childId": … }` binds an active request to the run it launched and answers the request: a unit's, a
pane's or an execution's name, or the id of a role session agency holds, to which the lease is then bound
(`docs/role-slots.md`, 「The line」). A role's start naming an active slot binds it to the session it opens,
whether or not it was bound before; a later binding naming another child leaves it bound to that session and
keeps the child as the run's name until the next start on the slot. A request is
given back with `{ "state": "finished", "outcome": … }`, and cancelled, where it never ran, with `{ "state":
"finished", "cancel": true, "outcome": … }`; either answers `{ "held": <bool>, "stoodDown": <bool>, "note":
<text or null> }`. A request given back while bound to a role session ends that session, a send running in it
cut first and the answer given once the session has ended (`docs/role-slots.md`, 「The line」).

A slot on a registration naming a card service asks its demand once the line lets it in (`docs/own-llm.md`,
「An engine the card master stands」): the admission answers `demand` beside `request` — its `id`, `state`,
`nodeName` once a card is granted and `reason` while it waits, null on any other slot — and answers `request`
null until the card is granted, the caller asking again, with no clock of agency's. An admission may name
`cardRank` and `cardPool`, as a session's start names them, the demand a slot asks of its own; `demandId`, a granted demand of the caller's own the slot stands on, refused 400 `demand-gone` where the
master no longer holds it; or `within`, the asking run's granted demand the slot's own is asked within. A
demand the slot asked is given back as the slot is finished, or on the line's next minute whatever ended its
lease. A job's slot, of source `job`, asks none: each of the job's sends holds its own.

A slot request may carry `title`, one line naming the work it is asked for, and `askedBy`, the supervisor
that asked for it, each kept as given; a `PATCH` binding it may name the run its child is. Each is null where
none was named. A request answers `account`, the account it belongs to: its asking supervisor's owner account,
or null for the deployment's own (`docs/role-slots.md`, 「Accounts」).

`GET /slots` answers `items`, for every role its `role`, `maxConcurrent`, `active`, `reserved` and `waiting`, and
`runs`, each active run and each seated run: its `token`, `role`, `path`, `provider`, `model`, `source` and
`since` in epoch milliseconds; `agent`, the agent of the role it was let in on (`docs/role-agents.md`), or null
where none is named; `place`, the place of that agent, or null where none is named or it is of no place;
`session`, the role session it is bound to, or null; `runName`, the run a binding named where one did since the
slot's last start, else for a slot bound to a role session the run name of that session's running send, null
while no send runs, and for any other slot the child it is bound to, null until bound; `jobId`, the job whose run
it is where its source is `job`, else null; and `title`. A screen opens a tile's log by its job's where `jobId`
is named, else by its `runName` where it stands, else by its `session`. A seated run is a role session still open
on a seat it was started on with no slot (`docs/role-agents.md`, 「When an agent is busy」), which `active` does
not count: its `token`, `since`, `jobId` and `title` are null, its `source` is the line it stands on, `path` its
working folder and `runName` the run of its running send, null between sends.

`DELETE /slot-requests` takes `owner` in its query and gives back everything that owner holds, each request
and reservation kept with `outcome` where the query names one (`docs/role-slots.md`, 「An owner's release」):
each of its requests that waits or stands reserved, cancelled; each that is let in, released; each reservation
it holds, released; and each role session one of its leases is bound to, ended: a send running in such a session is cut first, ending `stopped` with the reason `released`, and the
session is ended once that send has ended. Every one is given back as `owner`. It answers as soon as the
requests and reservations are given back, 200 with `cancelled`, `released` and `reservations`, the counts given
back, and `sessionsEnded`, the ids of the bound sessions it ends; their ending is carried on by agency after
the answer, whether or not the caller waits, since a send's end is an event of its program and may be long in coming,
and the caller is never held on it. 400 where no owner is named. An owner holding nothing answers zero counts.

A reservation is asked under a role, an owner, a key and a count, and answers its token and the requests that
stand for its slots; reserving again with the same key changes only the count (`docs/role-slots.md`,
「Reserving slots」).

A place's id is its path, percent-encoded in the path segment. A list without a node names the standing branch
checkouts under the data root — one for each place of each pool, its number, the role that last ran in it,
whether a run holds it now (`taken`) or a branch last answered in it (`remembered`), and the write it last
took. `checkout` narrows the list to that checkout's pool; `nodeName` with `checkout` names the shadow the
node's link keeps of that checkout instead.

### providers, models and model files

| Method | Path | Does |
|---|---|---|
| GET | `/providers` | Every provider, built-in and custom, with its switch, its form and what it has left. |
| POST | `/providers` | Add a custom provider from its form (`docs/providers.md`). |
| GET | `/providers/{providerName}` | One provider. |
| PATCH | `/providers/{providerName}` | Throw the owner's switch on a provider, or set the workspace its requests are spent in where it takes one (`docs/provider-presence.md`, 「A provider's workspace」); change the fields of a custom provider's form the body names; thrown off while a run goes out on it, the answer names `runningWork` `run-to-end` (`docs/change-branches.md`). |
| DELETE | `/providers/{providerName}` | Remove a custom provider; a built-in one is refused. |
| POST | `/peak-hours` | Add a window of the platform's peak hours (`docs/peak-hours.md`). |
| PUT | `/peak-hours/{id}` | Write a window anew. |
| DELETE | `/peak-hours/{id}` | Remove a window. |
| GET | `/models` | The registered models the caller reaches. |
| POST | `/models` | Register a model. |
| GET | `/models/{modelKey}` | One registered model the caller reaches, and its health. |
| PATCH | `/models/{modelKey}` | Change a model's registration. |
| DELETE | `/models/{modelKey}` | Take a model's registration away. |
| PUT | `/models/{modelKey}/addresses/{node}` | Set one address of a model's registration, its key named by a file. |
| GET | `/provider-models/{providerName}` | The models a provider holds, for an order's chooser. |
| GET | `/model-catalogue` | The model files the deployment's engines serve, and each engine's latest choice. |
| POST | `/model-catalogue` | Save or remove a model file's entry, or choose one for its engine. |
| GET | `/fallback` | The Claude accounts, the account in use and the chosen one. |
| PATCH | `/fallback` | Add, change, order, switch or choose the Claude accounts. |
| POST | `/claude-logins` | Start a Claude account's sign-in through the CLI: an account there by `account`, or a new one by `name` or named by agency where the start names neither; answers the sign-in's `login`, the `url` to approve it at and the account's `name`. |
| POST | `/claude-logins/{login}/code` | Hand the sign-in the code its page showed; answers the accounts as the fallback's change does once the login is written. |
| DELETE | `/claude-logins/{login}` | Give a sign-in up, ending the CLI it holds. |
| GET | `/gateway-members` | The gateway's members, each with its road, label and owner. |
| PATCH | `/gateway-members/{memberName}` | Set or take away a member's owner. |

Each provider answers `name`, `code` (its name, the kebab-case word a screen words it by), `label`,
`enabled`, `registered`, `gateway`, `lines`, every line agency runs, the same on every provider since every
provider stands on every line, and `quota`: what it has left as the order reads it
(`docs/provider-order.md`, 「Quota: what a provider has left」) — `left`, a fraction from 0 to 1 or null where
it reports none, `window`, the name of the window that counted, `balance` for a provider that keeps one,
with `currency` and `balanceSeenAt`, the currency it is in and when it was seen in epoch seconds,
`requests`, the request allowance read with it — `used`, `limit`, `left` and `scope`, what it covers or
null — or null where its provider
states none (`docs/usage-windows.md`, 「Balances」), and `resetsAt` in epoch seconds where the counting
window names one. The quota is the provider's as a whole and names no model, so a spent balance reads as
no quota left although a run on a model the provider says costs nothing still goes out on it
(`docs/provider-order.md`, 「Quota: what a provider has left」). `gateway` says its models are served by
agency's model gateway — the registry's registrations and the member roads of Codex, OpenRouter and
DeepSeek — and `registered` says the models are the registry's registrations alone. `ownersEngine` says its
engine is the owner's own, so what a session on it reads stays with the owner: the provider's own declaration
(`docs/provider-presence.md`), true for the registry's registrations and Claude Code on the owner's logins and
false for every road that hands what it reads to an outside service (`docs/supervisors.md`, 「What confines a
session allowed files」). A consumer judging where a session's reading goes reads it, never `registered` or
`gateway` in its place, since a provider may be neither and still not the owner's own.
`effortWithoutThinking` says the effort a road names holds while its thinking is off
(`docs/provider-order.md`, 「Effort and thinking」). `takesAdvisor` says a road of it may name an advisor, the provider's own answer (`docs/provider-order.md`, 「The
advisor」): true for Claude Code on its own logins and for the Anthropic API, false for every other provider
carried through the gateway; and `advisorWords` the family words such a road may name its advisor by beside a
model of the provider's own, empty where it takes none. `takesSubagentModel` and `subagentModelWords` answer the same for an agent's road's subagent
model (`docs/provider-order.md`, 「The subagent model」). A provider that cannot answer now says why twice over (`docs/provider-presence.md`): `reason`, the English sentence, and
`reasonCode`, its kebab-case code, both null on a provider that can answer. Each provider answers
`foldRatioDefault` as well: the compaction threshold a supervisor or an agent whose road is on it is given
where its add names none — the provider's own declaration, the general share `policy/resident-run.toml` names (`fold_ratio`) where it declares none (`docs/supervisors.md`,
「What a provider declares for a conversation」) — so a screen marks the threshold equal to it as the default.
A provider that reads its own key from a file answers `keyFile`, that file's name under the data root's `env/`
(`docs/provider-presence.md`): OpenRouter's and DeepSeek's, null on every other, so a console that writes the
deployment's secrets there sets the key where the provider reads it. Its content is never reported.

The gateway's members are the members file's (`docs/own-llm.md`, 「The gateway's members」): each `name`, `road`
or null, `label`, `provider`, `account`, the account it belongs to or null, and `unit`, the organisation unit it
is filed under or null — never both owners, and neither for the platform's; no key file and no
key is answered. The list answers what the caller reaches: the administrator's and the deployment's own read
every member, and a member reads its own members and those filed under the units they head, the members of the
platform and of other accounts and units standing in no such list. A member's change takes `account` or `unit`,
a whole number or null, one owner at most, and writes it into the file, every other
field and member left as it stands; it answers the member as it now stands, 404 `unknown-member` for a name the file
holds none of, 400 with `field` for an owner that is not a whole number or for a change naming both, 503
`members-unread` where the file
cannot be read and 500 `members-unwritten` where it cannot be written. The change is the administrator's and the
deployment's own: a member's `PATCH` is refused 403 `forbidden`. A registration's owner is its `account`, a user
id or null, or, filed under an organisation unit, its `unit` — never both, answered with the registration and
changed with `PATCH /models/{modelKey}` (`docs/supply.md`, 「Owned supply」). The account is the owner's alone to
set, a member's `PATCH` naming it refused; the unit is the platform's call's or a head of that unit's, and a
head may change and remove the registrations of their unit alone (「Who a caller acts for」).

A provider's change throws the owner's switch on it; the last provider left on is not thrown off, since
nothing would answer. A provider that is off answers on no road (`docs/provider-order.md`, 「The owner's
switch on a provider」).

Every provider answers its place in the form (`docs/providers.md`): `builtIn`, whether the build carries it;
`road`, the provider a road names to reach it, its own name for a built-in provider and `registered` for a
custom one; and `protocol`, `openai` or `anthropic`, null for Codex, which stands outside the form. A custom
provider answers the rest of its form beside them: `keyFile`, the saved secret's name or null; `addresses`, each
`node`, `url` and `mostRuns`, a whole number from 1 or null; `headers`, an object of the header names every request to
its addresses carries, each with its value, empty where it names none; and `models`, each model it lists as the
registry holds it, `key`, `label`, `model`, `contextTokens`, `answerTokens` and `thinking`. A built-in provider answers
`addresses` and `models` null, its own declaration's, read through `/provider-models`. Every other field a custom
provider answers is the registry's provider's, whose road it goes out on, and its `reason` and `reasonCode` are
null. The list answers the built-in providers in the build's order, then the custom ones in the order they were
added.

`POST /providers` adds a custom provider: `name`, the registry's rule for a name and none another provider holds,
refused 409 `provider-name-taken`; `label`, its name where none is given; `protocol`; `keyFile`, a file under the data root's `env/`, by
the registry's rule for a key file, or null; `addresses`, one or more, each `node`, `url` held to the protocol's path (`/chat/completions`
for `openai`, `/v1/messages` for `anthropic`) and `mostRuns`; `models`, each a model's key, or an object of `key`
with any of `model`, `contextTokens`, `answerTokens` and `thinking`, saved on the model by the registry's rules and
making it where the registry holds none of the key; `headers`, an object of header names, each letters, digits and
`-`, with a text value on one line, none where absent; `enabled`, on where absent; and its owner, `account` or `unit`,
else the person the call acts for, refused 400 naming `account` where neither stands (`docs/providers.md`, 「Who owns
a custom provider」). It answers 201 with the provider as the read answers it. A field the form refuses is 400 with the sentence and its `field`: a label another
provider is shown by, case aside; a node label twice, or one whose joined label (the provider's name, a hyphen and
the node label) the registry's rule refuses; a model twice, one the registry holds none of with no settings
named, or one naming a card service; a model's own address under the joined label.

A custom provider's `PATCH` takes any of `label`, `protocol`, `keyFile`, `addresses`, `models`, `headers`, `enabled`,
`account` and `unit`, a list or the headers replacing the ones standing whole, and an owner never taken away; any other field is 400. A built-in provider's `PATCH` naming any of them
but `enabled` is refused 409 `built-in`, and one naming a field no provider holds is 400 with its `field`. Each change lays the provider's addresses on its models again in the
transaction it writes in (`docs/providers.md`, 「A custom provider's addresses on its models」); one that would
leave a model something names with no address, while the provider stays on, is refused 400 naming what names it.
Adding, changing and removing a custom provider are the administrator's and the deployment's own, since its
models write any owner's registrations: a member's call is refused 403 `forbidden`. Each stands every program on a
model the provider lists again, as a change of a model does, and a custom provider switched off while a run goes
out on a model it lists answers `runningWork` `run-to-end`.
`DELETE /providers/{providerName}` answers 204 for a custom provider, refused 400 likewise, 409 `built-in` for a built-in
provider and 404 for a name no provider holds.

Every provider answers `peakHours`, the platform's windows of peak hours that are for it (`docs/peak-hours.md`), each
`id`, `providers` (the names it is for, or null for every provider), `days`, `starts`, `ends`, `timezone`, and
`startsAt` and `endsAt`, the occurrence running or to come in epoch seconds. `POST /peak-hours` takes `providers`,
`days`, `starts`, `ends` and `timezone` and answers 201 with the window, `PUT` takes the same whole and answers 200
with it, and `DELETE` answers 204. A field that does not read is 400 with its `field`, `providers` among them where it
is missing, empty or names no provider; a window that is not the platform's is 404; and the three are the
administrator's and the deployment's own: a member's call is refused 403 `forbidden`.

`GET /provider-models/{providerName}` answers `provider`, `models` and `staleReadAt`, the moment of a stale
read in epoch seconds or null, with the models an order's entry may name on that provider
(`docs/provider-order.md`, 「Models a provider holds」). Each model is `id`; `efforts`, the levels it takes, null
in the list standing for the provider's own default; `free`, whether it costs nothing where the catalogue
prices it, else null; `inService`, whether it is served rather than superseded where the catalogue tells them
apart, else null; and `contextTokens`, `answerTokens` and `thinking`, its window, its answer ceiling and its
thinking default, named for a gateway road's member and the registry's registration and null for a model of
the Claude CLI's catalogue, which states none of them; a registration naming a card service states no window,
since a run on it reads the one its card's instance opened. Claude Code's are the CLI's catalogue; a gateway
road's are its members; the registry's are its offered registrations. A catalogue that cannot be read answers
the provider's refusal, never an empty list.

A registered model is one registration of the registry's provider: the list, the create, the read, the change
and the take-away all read or write the registrations, so the list holds exactly what can be changed and
removed. A model's key names its provider and the model apart — `provider::model`, or the provider as a query
and the model in the path. Each answer carries `name` beside its `key`, the registration's own name, which is
what a road and a repository's pin name on the registry's provider; `label`, the name a screen shows it by, which
a change sets and no reference names (`docs/own-llm.md`, 「What a registration holds」); and the registration's own run
settings, `contextTokens`, its window, null on a registration naming a card service, whose runs read the
window the instance on their card opened (`docs/own-llm.md`, 「The context window」), `answerTokens`, its answer
ceiling, and `thinking`, its thinking default — what a run on it does where its road leaves thinking to the provider (`docs/own-llm.md`,
「Registered models」), so a screen marks the entry's thinking equal to it as the default. A create starts a registration
under its own name as its label, at the registry's smallest window — none where it names a card service —
and answer and with no address, filed under
a unit where the body names `unit` and its caller heads one, and is
refused where the name already stands. `healthy` and `lastAnsweredAt` are read back: `healthy` is whether the
engine answers now, by its `/health` or, where it serves none, its model list (`docs/harness-machine.md`,
「An engine's health」), and `lastAnsweredAt` the moment it last answered a probe, in seconds. Each answer carries
`usedBy`, every supervisor whose road names it, every role an agent of which stands on
it, every repository whose pin names it and every custom provider whose model list names it, and a take-away is refused 400
naming them while any does. Each answer carries `cardService`, the arbiter service the registration's engine is or null,
and `roleFiles`, whether that service's instances keep role files; the create and the change take both, and a
change names at least one of `model`, `label`, `cardService`, `roleFiles`, `languages`, `mostRuns`, `account` and `unit`. Each
answer carries `mostRuns`, how many jobs its engine serves at once or null for no number of its own; the create and
the change take a whole number from 1 or null, refused 400 with `field` otherwise (`docs/own-llm.md`, 「What a
registration holds」). A change answers `runningWork` `run-to-end` where a run stands let in on the registration:
each run at work on it goes on, and the change holds from the next request and the next admission
(`docs/change-branches.md`). Each answer carries
`languages`, the languages a run on the registration writes a result for a person in, each by its English
name, empty where it names none, which means every language; the create and the change take it as a list,
an empty list or null naming none (`docs/own-llm.md`, 「What a registration holds」). Naming a card service takes the
registration's addresses away, and its `healthy` is the arbiter master's (`docs/own-llm.md`, 「An engine the
arbiter stands」). Each answer carries
`addresses`, every address the registration is served at, in the registry's order, so a screen can show where a
model stands and edit its own: each `node`, the short label naming it, `url`, the address itself, `mostRuns`, its
most requests at once or null for no limit of its own, and `provider`, the custom provider that laid it or null for
the model's own address. A registration naming a card service holds no addresses and answers none. A registration's
addresses are the registry's, set by the address route and with `bmo-agency agent --register-address`; an address a
custom provider laid belongs to the provider, and only the provider's change writes it
(`docs/providers.md`, 「A custom provider's addresses on its models」).

`PUT /models/{modelKey}/addresses/{node}` adds the address of the node the path names, or changes the one standing
there in place, as the command's `--register-address` does, its key named rather than given: it takes `url`, held to
the registry's rule (an http or https address ending in `/chat/completions`), and `keyFile`, one plain file name
under the data root's `env/` — the platform's space of the console's secret store — or null or absent for no key. It
takes `mostRuns` too, the address's most requests at once, a whole number from 1 or null for no limit of its own,
left as it stands where absent (`docs/providers.md`, 「One model at several addresses」).
Agency keeps the name alone: it neither writes, reads back nor removes that file, and a key file it wrote for the
address before is taken away (`docs/own-llm.md`, 「The keys」). The node is a node label by the registry's rule. It
answers 200 with the model as the read answers it, and stands every program on a pin naming the model again as a
change does. It is the administrator's and the deployment's own: a member's call is refused 403 `forbidden`. A key
naming no registration of the registry's provider is 404, and a registration naming a card service, a node label,
an address or a key file the registry refuses, 400 with the registry's sentence and the `field` it names. An
address a custom provider laid is the provider's: the route refuses to change or remove it, 400 naming the
provider.

The model catalogue is a resource of its own, never of `/models`: the files the deployment's own engines
serve, each with its sizes, its source, its nodes and the registration it stands behind, and the latest
choice for each engine (`docs/model-catalogue.md`). Its entries are not models, and `/models` neither lists
nor changes them.

The fallback's view answers `accounts`, every Claude account with its kind, path, workspace where an `api-key`
account names one, switch, login standing (`standing` wherever a token for the work nodes backs a directory
account's login, `docs/cache-fallback.md`, 「A login that is about to end」), `onToken` — whether its runs here go out
on its token for the work nodes now (`docs/cache-fallback.md`, 「A directory account carries on by its token」) —, `loginCommand`, the command that
signs its login in again, null where this machine holds no login, `nodeToken`, its token for the work nodes where it
is `gone`, `missing` or `ending`, as `stands` with `endsAt` in epoch seconds or null, else null, `nodeTokenCommand`,
the command that makes that token, null for an account that has none, `nodeTokenEndsAt`, when the token kept apart
for the work nodes ends in epoch seconds, null where none is held, its rest and its own `session`,
`week` and `balance`, the same the accounts list answers (「accounts, rest and usage」), and `roads`, how many roads
of supervisors and agents name it. Its change takes the account actions `add-account`, `update-account`,
`remove-account` and `set-account-enabled` (`docs/cache-fallback.md`, 「The Claude Code provider's accounts」), a
unit's account among them for the administrator and the deployment's own call alone, an
`api-key` account's `workspace` among the fields the first two take; `add-account` adds a person's account to them,
a person's `api-key` account naming neither `name` nor `path` taking its secret's name, from `-2` on where one of
theirs holds it, and a configuration home of its own under the data root,
the deployment's own hand naming its owner with `owner`, a person's id, or `unit`, and is refused 422 `owner-needed`
where it names neither (`docs/supply.md`, 「Who owns a login」); `remove-account` is refused 409 `account-in-use`
while a road names the account, naming the rows. No order of accounts and no choice of one is any part of it.

A sign-in (`docs/cache-fallback.md`, 「Signing an account in from the console」) starts with `account`, a
directory account's id, or `name`, a new account's name, and answers 201 with `login`, the sign-in's identifier,
`url`, the address the owner approves it at, and `name`, the name of the account it signs in. It is refused 400
where it names neither or both, 404 where the account is none, 422 `not-a-directory` for an account that keeps no
login of its own, 409 `directory-taken` where a new account's directory already holds anything, and 422 `no-link`
with what the CLI said where the CLI gave no address within the bound. The code takes `code`, a non-empty string, and answers 200 as the fallback's change does,
`{ok, accounts}`; a sign-in that is none, or has ended, is 404 `no-sign-in`, and a code the CLI did not take is
422 `sign-in-refused`, saying what the CLI said with the code taken out, and ends the sign-in. Giving it up
answers 204, and 404 `no-sign-in` for one that is none.

### road-blocks and launch-room

| Method | Path | Does |
|---|---|---|
| GET | `/road-blocks` | Roads blocked now, by model or role; none means open. |
| POST | `/road-blocks` | Block a road until a time. |
| DELETE | `/road-blocks/{blockId}` | Open a road again. |
| GET | `/launch-room` | Whether a launch may start, why not, and the jobs and browsers running. |
| PATCH | `/launch-room` | Record that launches are held, and why. |

A block is a resource with an id: its selection — `provider::model` — the moment it opens again in epoch
milliseconds and the reason it was closed. A list returns the blocks whose moment is still ahead, narrowed to
the roads a named model or a role's agents would take, and a deletion by that id opens the road again
(`docs/provider-order.md`, 「A road that fails」). Agency writes a block itself as a job's send leaves its
road for its provider's failure, for the span the failure's kind holds or until the moment its words name, its reason
naming the kind and the failure's words; a block written by the route and one written by a walk are one
resource, listed and opened alike.

The launch room answers `held`, every reason it is held, the jobs at work and, of those, the ones whose place
runs a browser. The launcher's own notice is kept beside the machine's reasons and read back with them; a
notice that holds nothing is withdrawn.

### gate kinds

| Method | Path | Does |
|---|---|---|
| GET | `/gate-kinds` | The gate kinds the gate declared, each with the part of a send it stands in and its step there. |
| PUT | `/gate-kinds` | The gate declares its kinds and their order, over the declaration standing. |

- **The gate declares its kinds; agency keeps no copy of the gate order.** A gate kind is a judgement the
  gate service runs on its own, and its order — which of them stand before a reply, which after it and which
  outside any send — is the gate's own policy; agency runs no gate and holds no row for one. The agency reads `GET /gates` from the gate
  as it starts and once a minute after, and keeps what the gate answers; `PUT /gate-kinds` is the route the
  gate declares through when it has more to say than that page carries. The declaration is written over
  the one standing whole: a kind the gate no longer names is no kind of a send.
- **What a send reads.** A supervisor's gate switches (`GET /supervisors/{supervisorName}`) are read from the
  declared kinds. Every supervisor's send passes the declared kinds; agency keeps no subset of its own.
- **A declaration names its gates,** each as the gate publishes it: `gateName`, `part` (`pre`, `post` or
  `apart`), `step`, `condition` or null, `switchable`, `layaProbe`, `defaultLayaMode` and `answerTokens`.
  An empty declaration, or one whose kind stands in no send part, is refused 400 `bad-request`.
- **What a read keeps.** An empty order the gate answers through `GET /gates` is kept as one, so no kind
  stands and no supervisor shows a gate switch. A deployment that names no gate address, and a gate the
  address does not answer, leave the declaration already kept as it stands.

### pull request reviews

| Method | Path | Does |
|---|---|---|
| POST | `/github/deliveries` | One GitHub delivery of a `pull_request` event, its body as GitHub sent it, handed on by the console's gateway with its `X-GitHub-Event` and `X-Hub-Signature-256` headers; answers 202 `{taken}` at once and acts after (`docs/pull-request-reviews.md`). |

- **Signed or refused:** the signature is checked against the deployment's webhook secret
  (`BMO_GITHUB_WEBHOOK_SECRET` or `BMO_GITHUB_WEBHOOK_SECRET_FILE`); one that does not match is 401
  `bad-signature`, and a deployment naming no secret answers 503 `no-webhook-secret`. An event or an action it
  does not act on is answered 202 as well.
- **Judged by a relation:** a signed delivery is taken only where `service:github` holds `editor` on
  `agency/route:github`; else 403 `forbidden`, and 503 `access-unchecked` where the account service does not answer.
- **What it does after:** an open pull request on a repository agency holds is filed once as a review item in the job service,
  in the unattended lane only where its author is the repository's `OWNER` or a `MEMBER` and its head stands in
  the same repository, and otherwise as a draft that waits for approval and is never merged by the
  review; a push is told on that item; a merge opens the held items labelled with the same pull request, and a close is
  told on them.

### translations

| Method | Path | Does |
|---|---|---|
| POST | `/translation-runs` | Translate one text on the `translate` road: `purpose` (`document`, `worker`, `record` or `aloud`), `language` (the target's name as the instructions ask for it), `text`, an optional `note` and optional `terms`; answers 200 with `text`, the translation whole, and the `provider` and `model` it went out on. |

- **One text, one run** (`docs/launch-lines.md`, 「Translate runner」): no session is kept, nothing is
  queued and nothing is cached here; the caller cuts a long text into parts, keeps the translations it
  wants kept, and bounds how many parts it has out at once.
- **A caller that stops waiting** ends its translation there, as one that failed: the card the
  translations out on a registration share stays with the others still out and is given back once none
  is, whether its demand was granted yet or not (`docs/own-llm.md`, 「An engine the card master stands」).
- **`aloud`** answers the text as the sentences a person would speak in `language`, run as the narrator role
  (`docs/agent-roles.md`, 「The narrator role」) under its prompt alone; the prompt keeps the text's speech
  level, its figures and item numbers and its content, and how else the words are written for the ear is the
  caller's `note`. Its input is the line `Say it in <language>.` and the text, and `terms` are not read.
- **A note** is the caller's word on this one part — what an earlier answer for it got wrong, or that a
  one-line title is wanted — carried in the run's system prompt after the role's own, as an
  instruction the model reads and does not render; the input is the language line and the text, and the
  terms where the caller names any, since a translation model renders every line of its input.
- **Terms** are the words of this one part the translation renders as the caller says: each a `source`, as
  the text writes it, and a `target`, how the translation writes it, the source itself where none is
  named, so a name, a figure with its unit, code, an address or a fixed heading the caller lists stays as
  written. They stand at the head of the input as the translation model's own reference translations, one
  line each, and the instruction after them asks for the translation alone (`docs/launch-lines.md`,
  「Translate runner」). An empty list, or none, asks with the language line alone.
- **Refusals:** 400 `bad-request` for a purpose it does not know or an empty text or language; 413 `too-large` where the
  model refused the part as longer than its window takes, so the caller cuts it smaller; 502 `no-answer`
  where the road answered with nothing or failed otherwise, naming why. A translation none of whose role's agents has
  quota left waits, as every run does (`docs/provider-order.md`, 「Whether a road can answer」).

### agent-functions

| Method | Path | Does |
|---|---|---|
| GET | `/agent-functions` | Every feature an agent is picked for: `name`, `role`, `agent` (a name, `off` or null), `provider` and `model` that would take it now or the `code` and `why` it rests by, and `passed`; beside them `wanting`. |
| PUT | `/agent-functions/{name}` | `{"agent": <name, "off" or null>}` picks, switches off or leaves the default; answers the feature as above. |

- **`provider` and `model` are what answers:** for a feature asked as a model, the roads the model gateway keeps
  from the agent's owner and those the last question on them failed on are passed over, until such a road answers
  again. A feature a service runs itself takes the first of its roads that is open.
- **`passed`** lists the roads ahead of that one, each with `provider`, `model`, `why`, `at` (when it failed, null
  where it was not tried) and `code`: `not-owner`, `closed`, `refused` (a limit or an access) or `failed`.
- **`wanting`** lists each role with no model that can do its work: `role`, `label` and the `models` looked at,
  each with `provider`, `model` and `code` (`docs/agent-roles.md`, 「A role's first road」).
- **The platform's own call or an administrator's alone,** any other person refused 403 `forbidden`; a feature no
  policy names is 404 `not-found`, an agent no agent holds 422 `unknown-agent`.

### agent-answers

| Method | Path | Does |
|---|---|---|
| POST | `/agent-answers` | One OpenAI chat completion whose `model` is `agent:<name>`, answered by that agent; 200 with a chat completion, or its stream where `stream` is true, else an error in the OpenAI shape. |
| GET | `/agent-answers/{name}` | The `provider` and `model` that agent would answer on now, else the refusal it would answer a question with. |

- **A caller asks the gateway, not these routes:** the gateway's front sends a chat completion on to the first and
  `GET /v1/models/agent:<name>` to the second (`docs/own-llm.md`, 「An agent answers as a model」).
- **The headers:** `x-bmo-background: 1` marks the question background work, `x-bmo-watch` a watch of a screen,
  and `x-bmo-own-engine` keeps it off every provider whose declaration says what is asked leaves for a hosted
  service, on both routes, so the second never answers ready for a question the first would refuse for it. An answer
  off a gateway road carries the `x-bmo-waited-ms` and `x-bmo-beside` the gateway said of it.
- **The refusals:** 400 `bad-request` or `text-only` (on Claude Code, anything but words and `data:` pictures),
  404 `unknown-agent`, 409 `agent-off`, `no-road` or `function-off`, 503 `road-closed`, 502 `no-answer`.

### greetings

| Method | Path | Does |
|---|---|---|
| POST | `/greeting-runs` | One sentence a supervisor about to be registered would greet with: `label`, `provider`, `model`, an optional `effort`, `persona` and `personaItem`, and `language`; answers 200 with `text` and the `provider` and `model` it went out on. |

- **The platform's own call or the administrator's alone,** any other caller refused 403 `forbidden`. A road on
  a provider that holds logins walks those of the person the call names, so a call naming none finds none there.
- **`personaItem`** names a persona installed for the person the call names, greeted in over `persona`.
- **Nothing of a supervisor is written:** no registration, room or brain (`docs/launch-lines.md`, 「The greeting」).
- **Refusals:** 400 `bad-request` with `field` for a missing name or language, a persona longer than a settings
  save takes or a road as a registration refuses it; 404 `not-found` for a
  `personaItem` the person holds no persona of; 503 `no-login-open` where no road can answer; 502
  `no-answer` where the road answered with nothing or failed.

### accounts, rest and usage

| Method | Path | Does |
|---|---|---|
| GET | `/accounts` | Accounts: held, kind, home, usage window, rest. |
| PATCH | `/accounts/{accountId}` | Record an account's usage and its rest. |
| GET | `/rest` | Whether the deployment rests, until when, of what kind. |
| PATCH | `/rest` | Set the rest, or clear a rest that has passed. |
| DELETE | `/rest` | End the rest by hand. |
| GET | `/usage` | Usage by model, checkout, repository, holder, room, round, account or supply source over a span, with session contexts. |
| GET | `/personal-supply` | A person's own gateway keys, or each person's roads for the administrator. |
| POST | `/personal-supply` | Add a key of the signed-in person's for a gateway road. |
| PATCH | `/personal-supply/{supplyId}` | Change one of the person's keys: its place, its secret or its switch. |
| DELETE | `/personal-supply/{supplyId}` | Remove one of the person's keys. |
| GET | `/usage-sources` | The signed-in person's own usage sources with their last readings. |
| POST | `/usage-sources` | Add a usage source of the signed-in person's. |
| PATCH | `/usage-sources/{sourceId}` | Change one of the person's usage sources: its name, address, key or switch. |
| DELETE | `/usage-sources/{sourceId}` | Remove one of the person's usage sources. |
| GET | `/personal-models` | The signed-in person's own local AIs, and whether their chain lets them add one. |
| PUT | `/personal-models/{name}` | Add or change a local AI of the signed-in person's own. |
| PATCH | `/personal-models/{name}` | Turn one of the person's local AIs on or off. |
| DELETE | `/personal-models/{name}` | Remove one of the person's local AIs. |
| GET | `/organisation-supply/{unit}` | An organisation unit's own keys and Claude accounts, and whether its supply stands open. |
| POST | `/organisation-supply/{unit}` | Add a key of the unit's for a gateway road, or an Anthropic API key. |
| PATCH | `/organisation-supply/{unit}/{supplyId}` | Turn one of the unit's keys or accounts on or off, or rename an account. |
| DELETE | `/organisation-supply/{unit}/{supplyId}` | Remove one of the unit's keys or accounts. |
| GET | `/credentials` | Every Claude account and gateway key the caller's rows, or a unit's declarations, may name on a road. |
| GET | `/supply-sources` | The supply sources the order the signed-in person's runs walk holds. |
| GET | `/withheld-models` | The models of every provider the chain withholds for a unit or a person. |
| POST | `/withheld-models/judge` | Judge one provider's list of withheld models, which the console then writes on its chain. |
| POST | `/supply-test` | Test whether a supply source of a road answers now: the person's own, or the platform's. |
| POST | `/people/{user}/off-boarding` | Switch a person's supply off and revoke their call key. |

An account is reached one of four ways: a directory holding a login, a token file, an endpoint — an
Anthropic-compatible base URL with a key file and an optional map from the `opus`, `sonnet` and `haiku`
family words to the endpoint's model ids — or an Anthropic API key, `api-key`, its secret under the data
root's `env/`. Each carries `userId`, the person it belongs to or null for the platform's, `unitId`, the
organisation unit it belongs to where a unit owns it, `node`, the node a
person's login stands on or null; no account is lent (`docs/supply.md`, 「Who owns a login」). `update-account`
takes `unitId` from the administrator and the deployment's own call alone, a unit's number giving an account of no
person's to that organisation (`docs/supply.md`, 「Organisation supply」), null giving it back to the platform, a
person's account refused 422 `persons-own`. It may also name a base prompt that a worker-line run on it opens
with. The list reports each account's kind, its home and, for an endpoint account, its base URL, key-file
path and model map; a key's content is never reported. Each directory and token account carries its
two headline windows, `session` and `week`, as the usage-window store holds them under the account
for the login answering for it — none read at or before the account's unread mark or its mark of waiting
for a person, and none read before its home was pointed elsewhere (`docs/usage-windows.md`, 「What reads
the windows」): each a window's `name`, `utilization` (0 to 1), `resetsAt` and `seenAt` in
epoch seconds, `durationMinutes` and `limitName`, or null where the account holds no such window; an
endpoint account holds none. An endpoint account whose endpoint is a provider's that offers a balance
carries `balance`, what it has left as its balance reader last read it (`docs/usage-windows.md`,
「Balances」): `amount`, `currency`, `seenAt` in epoch seconds and `requests`, the request allowance read
with it or null, or null where none has been read; a directory or token account's is null. `window` is the usage a report named, answered by the report's
change and null on the list. A report's usage rests its login only where a window of it reads full,
`utilization` or `weeklyUtilization` at 1: until the five-hour window's `resetsAt`, or the week's
`weeklyResetsAt`, or the rest policy's fallback from now where the week names none; the answer's
`restUntil` is that moment, or null where no window reads full. Accounts are added and changed through
`PATCH /fallback`'s `add-account` and `update-account` actions, and with `bmo-agency agent --account-add`, which
names the owner with `--owner`, and `--account-set`.

The deployment rests while the service's own outage rest stands, or while every enabled Claude account a person
or an organisation unit owns (`docs/supply.md`, 「Who owns a login」) is closed for its limit — a rest written
under it, a limit's or a refusal's, or a window of its own read full — until the soonest of them reopens. A
login that names no owner carries no run and neither holds the rest nor lifts it. `GET /rest` answers `resting`, `until` in epoch seconds and `kind`, `outage` where the
service's own rest stands and `limit` otherwise, both null where it does not rest. `PATCH /rest` with `until`
in epoch seconds, `kind` (`limit` or `outage`) and `account` writes a rest as a run's failure would, and
answers what then stands: `resting`, whether the deployment rests now; `until`, the moment the rest it wrote
or found stands until, `kind` and `accountId`, the login it stands under, null for the outage; `written`,
false where a rest already standing there was left as it stood; and `silenced`, whether it was the rest that
silenced the deployment. `PATCH /rest` with `clearPassed` clears every rest whose moment has passed and
answers `kind`, the kind of the silence that has just ended, once: the silence told as it began where one was,
else one the passed rests held; null while the deployment still rests or where no silence ended.

A moment is kept in epoch seconds, wherever it comes from: one written in milliseconds — a figure past the
seconds of any date the deployment can meet — is read and kept as the second it names, so a reset reported in
milliseconds never rests a login for ever. That holds for a rest written through either route, for a usage
report's reset moments and for a rest already kept.

`DELETE /rest` is the administrator's end of the rest, for a quota the owner knows has come back before the
moment kept for it: it clears the service's outage, every rest written under the owned logins, a
limit's or a refusal's, and every model's rest on them, and sets aside the full windows kept for those logins
until their reader reads them again (`docs/cache-fallback.md`, 「The account judgement」); a login whose
next reading finds its usage credits paying stays open past its full window (`docs/usage-windows.md`,
「What reads the windows」). It answers
`ended`, whether the deployment rested before it, with `resting`, `until` and `kind` as the deployment stands
after it: a login whose next reading finds its window still full closes again, and the silence it makes is
told again as any silence is. The end is answered once to whoever clears the passed rests, as a rest that
passed on its own is.

The silence is published once as it begins, as `rest.changed` (「Events」) with `account`, the login whose
limit closed it or null, `kind`, `until` and `notice`, the rest policy's words: by whatever writes the limit's
rest or the outage that closes the last open login, and otherwise on the rest policy's clock
(`lift_check_seconds`), where the outage or a window read full closed it with nothing written. A silence held
by refusals alone is never published as a limit; the login notice tells it.

Usage groups the jobs whose sends started in the span by the key `groupBy` names, `model` where it names
none: the model the job's send went out on (`model`), the checkout it ran in (`agent`), the repository that
checkout belongs to (`repository`), the job's holder (`user`), its room (`room`), or, over the runs of the
ledger instead, the person a run was for, `none` for the deployment's own (`account`), or the supply source it
went out on (`supply`). Another word is refused 400. Every group carries `costUsd`, what its jobs or runs cost,
or null where none reported a cost. A checkout belongs to the repository whose name it is, or whose name it carries before `-w<n>` for a
support checkout or before `@<node>` for a node checkout (`docs/worker-slots.md`), so a repository's group
sums its base, support and node checkouts; a checkout no repository holds now is a group of its own under
its own name. Each group carries `tokens`, what the jobs' models spent; `jobs`, how many jobs are behind the
figure; `firstAt` and `lastAt`, the span they cover; `inputTokens`, `outputTokens`, `cacheReadTokens` and
`cacheWriteTokens`, the spend apart summed over the jobs whose sends reported it apart, each null
where no job of the group reported that kind; `unsplitJobs` and `unsplitTokens`, the jobs that spent tokens
without reporting any kind apart and the `tokens` those jobs spent, a job that spent nothing counting in neither; and
`contextTokens`, the tokens the roles' sessions answered in the span carry. A `model` group's are those of
the sessions on its model; an `agent` group's those of the sessions opened in the directory its checkout
stands at now (`docs/worker-slots.md`); a `repository` group's the sum over the distinct directories of
every checkout of it standing now. A session records its directory and not its machine, so a node checkout
standing at the same directory as another checkout carries the same sessions, and its repository counts
that directory once. It is null where no such session answered in the span, for a checkout that
stands nowhere now, and for every `user` and `room` group, since a session records neither the holder nor
the room of the jobs it served. `round` groups the
chat sends' runs instead, those started in the span that name a round and report any kind apart, by that
round: each group's `tokens` is what its sends spent, `sends` how many there were, a field only a round's
group carries, the four kinds the spend apart, and `firstAt` and `lastAt` the span they cover; its `jobs`,
`unsplitJobs` and `unsplitTokens` are 0 and its `contextTokens` null. Every group has the `UsageGroup` shape
of `docs/openapi.json`. The span is two moments in epoch milliseconds, yesterday to now where none is given.

A signed-in member's usage stands over the work they reach: for the ledger's groupings, the runs filed under
their own account and under the units they head, and for the job's, the jobs whose run is so filed — a job
standing on no run by its holder's filing. The platform's own work, filed under neither owner, stands in no
member's figures, and a member's read answers no `contextTokens`, whose sessions are summed over every
reader's work (「Who a caller acts for」).

**Personal supply** (`docs/supply.md`, 「What a person brings」) is a person's own keys for the gateway's roads.
`GET /personal-supply` answers, for a person's call, `items`, each key's `id`, `road` (`codex`, `deepseek` or
`openrouter`), `secret`, `place`, `enabled`, `refusedAt` and `addedAt`; and for the administrator's or the
deployment's own, `people`, each person's `user` and the `roads` their keys serve, and no key's secret. `POST`
takes `road` and `secret`, one plain file name in the person's secret space (`docs/tools.md`, 「Whose secret space」), and answers 201 with
the key, last of that person's keys of the road; a key the person already holds for the road is refused 409
`conflict`, a road no gateway member serves 422 `unknown-road`,
a secret that is not one plain name 400 with `field`, and a call naming no person 403 `forbidden`. `PATCH`
takes any of `place`, `secret` and `enabled`; a `secret` is held to `POST`'s name rule and duplicate refusal, and
turning a refused key on or giving it another secret clears `refusedAt`. `DELETE` answers 204. A key of another
person is 404 `unknown-supply`.

**Usage sources** (`docs/usage-sources.md`) are a person's own addresses answering usage figures, the
administrator's own among them. `GET /usage-sources` answers the caller's own `items`, each `id`, `name`, `url`,
`secret` (a name or null), `enabled`, `addedAt`, the last reading's `meters` (each `name`, `used`, `limit`,
`remaining`, `unit` and `resetsAt` in epoch seconds) and `readAt`, and `failure` and `failedAt` where the last read
failed. `POST` takes `name`, `url` and an optional `secret` and answers 201 with the source, read at once. `PATCH`
takes any of `name`, `url`, `secret` (an empty name takes the key away) and `enabled`. `DELETE` answers 204. A
name, address or secret that is not one is refused 400 with `field`; an address off the internet named by a
person other than the administrator 422 `private-address`; an eleventh source 409 `too-many-sources`; a call of no
person 403 `forbidden`; and a source of another person 404 `unknown-source`.

**Organisation supply** (`docs/supply.md`, 「Organisation supply」) is a unit's own keys and Claude accounts,
for a head of the unit and the owner: a person is taken as a head where the delegation chain answers them the
unit's link of `supply.organisation`, anyone else refused 403 `forbidden`, and a check the account service did
not answer 503 `access-unchecked`. `GET /organisation-supply/{unit}` answers `unit`, `open`, whether
organisation supply stands open for the unit on the chain, and `items`, each `id` (`key-<n>` for a gateway key,
`account-<id>` for a Claude account), `road`, `secret`, `name` for an account, `enabled` and `refusedAt` (null for an account
whose login a token backs). `POST`
takes `road` and `secret`, one plain file name in the unit's `units/<unit>/` space: a gateway road adds a key
last of the unit's keys of that road, `claude-code` an `api-key` Claude account of the unit's with a
configuration home of its own under the data root; it answers 201 with the item, and is refused 409
`organisation-supply-closed` while the unit's supply stands closed, 409 `conflict` for a secret the unit holds
already as a key of the road, and 422 `unknown-road` as a person's is. `PATCH` takes `enabled`, an account's
`name`, or both, and answers the page, refused 400 with `field` `name` for a name given to a gateway key; turning a refused key on clears `refusedAt`. `DELETE` answers 204. An item of no such unit's is 404
`unknown-supply`. `GET /supply-sources` answers a person's call `personal`, `organisation`,
`organisationSupply`, `personalOnly`, `ownSupply`, `localAi` (`docs/supply.md`, 「The sources a run walks」) and
`providers`, every provider the build carries as the person's chain and the owner's switch leave it — each
`provider` with `off`, `owner` for the owner's switch or `chain` for the chain's
`provider.<code>.offered`, null while its sources stand open, and `from`, the link that said so, where the chain
closed it (「A closed provider is
read as closed, not as absent」 in `docs/supply.md`); a
call naming no person is refused 403.

**The credentials a road may name** (`docs/supply.md`, 「A road naming a credential」): `GET /credentials` answers
the caller's rows — a person's own, or the platform's for the platform's and the administrator's call — or, with
`account`, that person's rows, for the platform's or the administrator's call and refused 403 for another person's,
or, with `unit`, that unit's declarations, its head's or the platform's call, refused 403 otherwise; naming both is
refused 422. It answers `holder`
(`none` for the deployment's own rows, `person` or `unit`), `account`, `unit`, `units`, the units whose credentials it may name, `order`, the
sources a person's supply order holds now, and `items`: every Claude account and gateway key it may name, each
`reference` a road names it by, `provider`, `kind`, `name`, `place`, `state` (`open`, `off`, `refused`
or `needs-login`, which an account whose login a token for the work nodes backs is not), `owner` — `person` with
`ownerAccount`, `unit` with `ownerUnit`, or `none` for one no one owns,
which the deployment's own rows alone name — and `closed`, the sentence a person's run on it is
closed with where their order does not hold its source, null otherwise. No secret is answered.

**Withheld models** (`docs/supply.md`, 「The sources a run walks」) are the chain's
`provider.<code>.withheld-models`, a value agency judges and the console writes. `GET /withheld-models` names a
unit with `unit` or a person with `person`, one of them, and answers `subject`, the link read (`unit:<n>` or
`person:<n>`), and `providers`, every provider the build carries in the build's order, each `provider`, `label`
and `models`: every model the provider lists now, each `id`, `withheld`, whether a link of the subject's chain
names it, and `from`, the outermost link naming it, null where none does. A provider whose list cannot be read
now answers no models; a chain that does not answer is refused 503 `access-unchecked`, no model read as open.
Naming neither or both is refused 400.
`POST /withheld-models/judge` takes `provider` and `value`, `{ "withheld": [<model id>, …] }` or null to follow
the links above, and answers `value` as it would stand: each model once, in the provider's own order, null for
null. A provider the build does not carry is refused 422 `unknown-provider`, a model the provider does not list
404 `unknown-model` naming it, and any other value 422 `bad-value`. Agency writes nothing on the chain itself.

**A person's local AI** (`docs/supply.md`, 「A person's local AI」) is a registration they own, served on their own
PC, through the person's own headers alone; a call naming no person is refused 403 `forbidden`. `GET
/personal-models` answers `allowed`, whether the chain's `supply.personal-local-ai` lets them add one, and `items`,
each local AI's `name` as they gave it, `model`, the registration's key on the registry's provider (`registered::<the
registration's name>`), `url`, `modelName`, the model the server serves, `keyName`, the name of their secret or
null, `contextTokens`, `enabled` and `addedAt`. `PUT /personal-models/{name}` takes `url`, an `http` chat
completions address, `modelName`, `keyName`, one plain name in their secret space or null, and
`contextTokens` where they name one, and answers 201 for one made and 200 for one changed; refused 403
`personal-local-ai-withheld` where the chain forbids it, 409 `no-pc` where the person holds no PC of their own, 400
with `field` for a name, an address, a model, a key's name or a window out of their rules, and 503
`access-unchecked` where the account service did not answer. `PATCH` takes `enabled`; `DELETE` answers 204 and is
refused as the registry refuses the removal of a registration something names. A name of no local AI of theirs
is 404 `unknown-model`.

**A supply test** (`POST /supply-test`, `docs/supply.md`, 「Testing a source」) takes `road`, one of `claude-code`,
`codex`, `deepseek`, `openrouter` and `registered`, `model`, the registration to test on `registered`, by its name
or its key, and for a person's call on `registered`, `local` in place of `model`, a local AI not saved yet, its
`url`, `modelName` and `keyName`; it
answers 200 with `road`, `ok`, whether the source answers now, and where it does not `reasonCode`, its kebab-case
code, and `reason`, the English sentence, both null where it does: `off` where the owner switched the road's
provider off, `no-source` where no credential of the road is on (a person's call on `registered` among them),
`login-needed` where Claude logins are on and none of them is signed in, `not-ready` where the gateway does not
serve the key's member yet and the test is worth asking again in a few seconds, `refused` where the provider
refused the key, and `failed` where the test reached no answer; a person's local AI answers besides `withheld`
where their chain forbids it, `no-pc` where they hold no PC of their own, and `unreachable` where their PC or the
address on it could not be reached. A person's call tests their own supply, the
administrator's and the deployment's own the platform's. A road that is none of these is refused 400 with the
`field` `road`; on `registered`, a platform's call that names no model, or one that is no registration, 400 with
the `field` `model`.

**Off-boarding** (`POST /people/{user}/off-boarding`) is the account service's, the deployment's own call: it
turns off each Claude account, key, local AI and usage source of the person, revokes their call key and answers
`{accounts, keys, localAis, usageSources}`, how many it turned off. A person's own call is refused 403 `forbidden`.

**A person's sign-in** (`POST /claude-logins` from a person's call) starts on the person's isolation node on this
machine, whatever nodes their records name. One with no ready workplace there yet is refused 409 `node-not-ready`, the
node's setup started where none runs; one whose workplace is ready and whose link is not heard now 409
`node-not-attached`; and one whose workplace holds no Claude Code of its own yet 409 `no-cli`, the node's setup started
to install it (`docs/supply.md`, 「Signing a person's login in」). It takes `account` or `name`, not both, 400 `account-or-name`:
- `account` signs the person's own login in again in its directory on their node, and the code's answer lifts its
  mark of a login waiting for its person (`docs/supply.md`, 「Signing a person's login in」). An account that is not
  the person's own, or not there, is 404 `unknown-account`; an `api-key` account 422 `not-a-directory`; and a login
  that stands on another node than the person's now 409 `login-elsewhere`.
- `name` names a new login, and may be left out: agency then names the account `u<account>-claude-NN`, the
  person's account in front and `NN` one past the highest number among that person's own logins so named
  (`docs/supply.md`, 「Signing a person's login in」). A name one of the person's own accounts already holds is
  refused 409 `name-taken`, another owner's holding it refusing nothing, and one that cannot be a name 400,
  each with `field` `name`.

A person's login that stands on a node is signed in again there alone: the owner's sign-in naming it by `account`
is refused 422 `not-a-directory`, as an account that keeps no login here is. The owner's sign-in takes `account` or
`name` as a person's does, 400 `account-or-name` for both, an account not there 404 `unknown-account`, and names a
new login the same way where it names neither, a name another account here holds 409 `name-taken`.

### owners and organisation units removed for good

| Method | Path | Does |
|---|---|---|
| GET | `/owners/{account}/removal` | Count what removing a login account for good would take, changing nothing. |
| DELETE | `/owners/{account}` | Remove everything agency keeps of a login account, for good. |
| GET | `/org-units/{unit}/removal` | Count what removing an organisation unit for good would take, changing nothing. |
| DELETE | `/org-units/{unit}` | Remove everything agency keeps of an organisation unit, for good. |

- **A platform administrator's alone.** Each route takes the control token or a unit's key with an `Owner-Key` naming a person
  the account service's relations answer `admin` on the platform (「Who a caller acts for」), whatever its
  `Owner-Role`; any other caller — a member's key, a role with no key, or the deployment's own caller carrying no
  key — is refused 403 `forbidden` before anything is read, and a check the account service does not answer 503
  `access-unchecked`.
- **The numbers:** `{account}` is a login account's user id, the number `Owner-Key` carries and an owner column
  holds, never a Claude account's id; `{unit}` is an organisation unit's id, and `company`, a query parameter, the
  unit's company where the caller names it. Each is a positive decimal whole number, anything else refused 400
  `bad-request`. Agency keys nothing by a company and reads `company` no further.
- **Agency decides nothing of whether the account or the unit may go:** the console's account service decides that
  and calls these routes in its cascade. Agency removes what is keyed to the number it is handed.
- **A count changes nothing** and answers `{"counts": {<kind>: <n>}}`, exactly what the removal would take now; the
  removal answers `{"removed": {<kind>: <n>}}`. Every kind is present in both, 0 where there is none.
- **An account's own rest hours** (`docs/peak-hours.md`) go with its removal under no kind.
- **An account's kinds:**
  - `supervisors`: the supervisors filed under the account, each removed as `DELETE /supervisors/{supervisorName}`
    removes one with every room read as shared and its brain kept, since the brain's own removal takes it: its
    conversation reset and its sends cut off, its rows, its program, workspace, place and folders, its execution
    rows, its agent host records and lock, and its plugin of attached skills;
  - `slot-requests`: the role slot requests that belong to the account, each still open given back as an owner's
    release gives one back, the role session bound to it ended, and then every row of them;
  - `role-agents`: the role agents seated for the account, with their own plugins of attached skills;
  - `attachments` and `mcp-servers`: the account's rows of each;
  - `skills`: the skills standing in the account's own folder under the data root, taken with the folder;
  - `repositories` and `repository-checkouts`: the repositories filed under the account, as
    `DELETE /repositories/{repositoryName}` removes one at its confirmed second call, the cascade asking no
    confirmation, and their node and support checkouts' rows with them;
  - `custom-providers`: the custom providers the account owns, with the addresses each laid, as
    `DELETE /providers/{name}` removes one, before the registrations; one whose going would leave a model something
    names with no address is refused 409 `conflict`, naming what names it;
  - `registered-models`: the registrations the account owns, its local AIs among them, as the registry removes one;
  - `claude-accounts`: the Claude accounts whose `userId` is the account, with their usage windows, balances,
    rests and marks;
  - `personal-supply`: the account's own keys for the gateway's roads; its secrets stay where the console keeps
    them, for the account service to take;
  - `usage-sources`: the account's own usage sources with their readings;
  - `supply-reservations`: the account's runs' reservations, each still open captured through the supply outbox
    with what it last covered, as an expired one is, then every row of them; the asks owed in the outbox are
    still sent;
  - `call-keys` and `gateway-requests`: the account's gateway call key, revoked with its file and its row taken,
    and the gateway's records of the requests it carried;
  - `paid-call-permits`: the account's permits for paid calls, with their calls and key files;
  - `person-nodes`: the account's node record;
  - `workplaces`: the workplace of the account's isolation node, and of the PC its record names where no other
    account's record names that node, each with its units stopped and its folder under the data root's `nodes/`;
    that PC is also taken off the node service's list (its `DELETE /nodes/{nodeName}`, with no leave), before the
    record goes, so its workspace in herdr and the pane in it end on the next pass over the list
    (`docs/work-nodes.md`, 「In herdr」); a PC whose hub agent is still attached comes back on the node service's
    next pass as a node of no account;
  - `isolation-users`: the system user of the account's isolation node, taken away with its home and its
    firewall table by the isolation node's teardown (`docs/account-isolation.md`, 「Taking it down」).
- **An organisation unit's kinds:**
  - `role-agents`: the declarations filed under the unit, with their own plugins of attached skills; the agents
    given of them stay their people's;
  - `custom-providers`: the custom providers filed under the unit, as above;
  - `registered-models`: the registrations filed under the unit, as the registry removes one;
  - `repositories` and `repository-checkouts`: the repositories the unit owns, as above;
  - `organisation-supply`: the unit's own keys for the gateway's roads;
  - `claude-accounts`: the Claude accounts given to the unit, as above;
  - `supply-reservations`: the reservations naming the unit's supply, each still open captured as above and every
    one of them taken off the unit, since each is a person's run's own.
- **Nothing of no account's and nothing of another account's is touched:** every row is found by the number handed,
  so a row of no account — the platform's — and a row of any other account or unit stand as they stood.
- **Refused 409 `conflict`** while a job holds a checkout of a repository the account or the unit owns, naming
  it, before anything is taken.
- **Again and again alike:** a removal asked twice takes nothing the second time and answers every kind at 0; one
  broken half-way is finished by asking again. Once begun it runs to its end apart from the request.

### settings

| Method | Path | Does |
|---|---|---|
| GET | `/settings` | Agency's own switches: the research supervisor, the downgrade return, the DeepSeek top-up's card and login, the deploy queue's flush minutes, the queue notices' spans and sizes, the subagent cap, the background work's processor and memory shares and spared units, the unswapped units, the public plugin lists, and the overrun switch and limits. |
| PATCH | `/settings` | Change agency's switches. |

- **These switches are agency's own settings rows**, read and written here; the read and the write ask
  nobody. The research supervisor stands for a person too, where the authority resolves one on its chain for
  them (below).
- **`researchSupervisor`** names the supervisor whose brain a run of the search or browse line writes into
  (`docs/agent-roles.md`, 「The voyager and the seeker roles」), and the one whose brain a run of the worker
  line that is no job's send reads and writes its lessons into, a job's send working for the supervisor that
  ordered the job (「The bundles」 there), or null for none. The kind
  `agency.research-supervisor` stands at the platform and at units: for a run, the nearest link of the person
  the run stands for names the supervisor; the read here answers the platform's word. `PATCH /settings` takes a
  supervisor the store holds, or null; another name is refused 400 with `field`. `downgradeReturn` is always
  null.
- **`deepseekCardSecret`** names the console secret, of the kind `card`, the DeepSeek top-up reads its card
  from at each call (`docs/tools.md`, 「The DeepSeek top-up」), or null for none, in which case the tool refuses
  every call. It is the owner's to change at any time, with no code change and no deployment; the kind
  `agency.deepseek.card-secret` stands at the platform alone, the name naming the platform's secret space.
  `PATCH /settings` takes a secret's name, one plain file name with no directory in it, or null; anything else
  is refused 400 with `field`. Agency keeps the name alone and never reads the secret.
- **`deepseekLoginSecret`** names the console secret, of the kind `account-login`, the DeepSeek top-up signs in to
  DeepSeek's platform with where DeepSeek asks a call for a sign-in, or null for none, in which case the tool
  refuses every call. It is the
  owner's to change as `deepseekCardSecret` is, its kind `agency.deepseek.login-secret` standing at the
  platform alone as the card's does, and `PATCH /settings` takes and refuses it the same way, with its own
  `field`. Agency keeps the name alone and never reads the secret.
- **`deployFlushMinutes`** is the minutes between two flushes of the deploy queue in force
  (`docs/agent-control.md`, 「The deploy queue is flushed every hour」): the platform link's word on the kind
  `agency.deploy-flush-minutes`, else the policy's, sixty; the deploy queue is the platform's one, so the kind
  stands at the platform alone. It is the owner's to change at any time, with no code change and no
  deployment, and the next read of the flush's clock takes it. `PATCH /settings` takes a positive whole
  number, or null to return to the policy's; anything else is refused 400 with `field`.
- **`maxSubagents`** is how many subagents a session may run at once, the settings row `max_subagents`, the
  policy's three where no row says one. It is the owner's to change at any time with no deployment; a job's
  program takes it from the next send whose place is written (`docs/launch-lines.md`). `PATCH /settings` takes a
  positive whole number, or null to return to the policy's; anything else is refused 400 with `field`.
- **`backgroundProcessorPercent`** is the share of the machine's physical cores the work running in the
  background is bound to, in percent, the settings row `background_processor_percent`, the policy's fifty where
  no row says one; 100 or more is every processor. `PATCH /settings` takes a positive whole number, or null to
  return to the policy's; anything else is refused 400 with `field`.
- **`backgroundMemoryPercent`** is the share of the machine's memory the work running in the background is
  capped at while the machine's memory is short (`docs/agent-control.md`, 「The background work's memory」), in
  percent, the settings row `background_memory_percent`, the policy's forty
  (`policy/background-memory.toml`) where no row says one; 100 or more is no cap. `PATCH /settings` takes a
  positive whole number, or null to return to the policy's; anything else is refused 400 with `field`.
- **`sessionTempKeepHours`** is how many hours an ended session's temporary folder stays past the latest change
  in it (`docs/sessions.md`, 「A session's temporary folders」), the settings row `session_temp_keep_hours`, the
  policy's (`policy/session-temps.toml`) where no row says one. `PATCH /settings` takes a positive whole number,
  or null to return to the policy's; anything else is refused 400 with `field`.
- **`sessionTempLargeGb`** is the size in GB past which such a folder is told to the owner, the settings row
  `session_temp_large_gb`, read and written the same way.
- **`backgroundSparedUnits`** lists systemd unit name patterns left out of the background work's bounds, of
  processors, of memory and of disk writes, beside those `policy/background-processors.toml` names, each matching a whole unit
  name, suffix included; the settings row `background_spared_units`, none where no row says any.
  `PATCH /settings` takes a list of patterns, or null for none; anything else is refused 400 with `field`.
- **`unswappedUnits`** lists systemd unit name patterns never swapped out, adding to those
  `policy/background-memory.toml` names, which the read does not answer; the settings row `unswapped_units`, none
  where no row says any. `PATCH /settings` takes and refuses it as it does `backgroundSparedUnits`.
- **`overrunWatch`** says whether a job or a deployment running past its target time is watched, the settings
  row `overrun_watch`, false where no row says one. `PATCH /settings` takes true or false; anything else is
  refused 400 with `field`.
- **`overrunLimits`** is the target time of each kind of work in minutes, the settings row `overrun_limits`. The
  kinds, the command words each is known by and their defaults are `policy/overruns.toml`'s. A target time is no
  ceiling: passing it stops and returns nothing. A `target` kind is the time a stage of a job's pipeline is meant to
  take, named by the node's key; it warns nobody and the job's report measures the stage against it. The read answers a list of every kind, each `kind`,
  `defaultMinutes`, `minutes`, the owner's or null, and `repositories`, minutes by repository name. A
  repository's minutes stand before the kind's, and the kind's before the default; names are compared without a
  leading `bmo-`. `PATCH /settings` takes such a list, which replaces what was set, `defaultMinutes` being
  ignored, or null to return to the policy's. A kind the policy does not name or named twice, minutes that are
  no whole number of at least 1, two names of one repository and an unknown field are refused 400 with `field`.
- **`liveReview`** says whether a supervisor looks back over a live talk once it ends, the settings row
  `live_review`, false where no row says one. It is one switch for the installation and holds for the platform's
  supervisors, which have no owner, and those an administrator owns; `GET /supervisors/{supervisorName}/live-review`
  answers it for one. `PATCH /settings` takes true or false; anything else is refused 400 with `field`.
- **`catalogueIndexes`** is the public plugin lists the installation reads and what it leaves out of them,
  `{lists: [{address, on}], blocked: []}`, the settings row `catalogue_indexes`; `policy/catalogue.toml`'s where no row
  says any. An `address` is a GitHub repository's, `https://github.com/<owner>/<name>`, whose list is read from its
  Pages at `index.json`, or an `https` address ending in `.json`, with no user, port or fragment; at most ten, each
  named once. `blocked` holds owners and `<owner>/<name>` repositories, compared with no regard to case.
  `PATCH /settings` takes the whole value, or null to return to the policy's; anything else is refused 400 with
  `field`.
- **The queue notices' spans and sizes** (`docs/agent-control.md`, 「An item's change is told to its orderer」)
  stand at the platform alone, each a settings row of its own name in snake case, read from the store at each use,
  so a change holds from the next notice with no restart and no deployment. The read answers each as it is in
  force, the policy's default where no row says one; `PATCH /settings` takes a positive whole number for each, no
  smaller than its least, or null to return to its default; anything else is refused 400 with `field`.
  - `noticeRetellSeconds`: how long a standing notice waits after it was last told before it is told again, five
    minutes by default; its least is the sender's pass. A retelling is owed only while the condition that owes the notice
    holds.
  - `noticeOweGraceSeconds`: how long after a job's end, a check of its review coming due or its wait beginning the
    sender waits before it owes a notice not owed yet, two minutes by default; its least is one second past the
    receiver's answer wait.
  - `waitRetellSeconds` and `waitRaiseSeconds`: how long a waiting job waits before it is first told, fifteen
    minutes by default (it is told again at twice, four times and eight times that, then every two hours), and
    before the owner is told as well, an hour by default.
  - `reviewRetellSeconds`, `reviewRaiseSeconds` and `reviewParkSeconds`: how long a job stands under review with
    no send running before its orderer is told again, ten minutes by default; before the owner's room is told as
    well, thirty minutes by default; and before it gives its checkout and its agent's seat up, an hour by
    default.
  - `startingSeconds`: how long a job stands starting before it is told once more, fifteen minutes by default.
  - `deployStaleMinutes`: how long a commit that may deploy waits for its batch deployment before it is told as not going live,
    six hours by default.

### repositories, prefix-checks and room-holdings

| Method | Path | Does |
|---|---|---|
| GET | `/repositories` | Every repository the caller reaches. |
| POST | `/repositories` | Add a repository. |
| GET | `/repositories/{repositoryName}` | One repository the caller reaches: checkouts, node, prefix documents, preamble, rules, pin, jobs. |
| PATCH | `/repositories/{repositoryName}` | Change a repository: fields, checkouts, node placement, pin, sampling, ready its bench, and file it anew under `ownerAccount` or `ownerUnit`. |
| DELETE | `/repositories/{repositoryName}` | Remove a repository no job holds a checkout of, in two calls: what goes and a token, then the removal naming it. |
| GET | `/repositories/{repositoryName}/definition` | The definitions a run there is handed: trailer and handoff. |
| GET | `/repositories/{repositoryName}/workbench` | The repository's workbench and scratch folders. |
| DELETE | `/repositories/{repositoryName}/servers` | Take down what the ended runs in the checkout left running (`docs/run-groups.md`). |
| POST | `/repositories/{repositoryName}/words` | Say words to the worker at a repository's checkout, into its job's send or a send of its own. |
| POST | `/prefix-checks` | Which of these files are in the prefix of a run at a repository's path. |
| GET | `/room-holdings/{roomId}` | What the agency holds of a room. |
| DELETE | `/room-holdings/{roomId}` | Let a room's data go; `dryRun` says what would go. |
| POST | `/room-moves` | Move what names a room to another room's number, its messages' numbers with it. |

- **Every repository is a row** (`docs/repositories.md`, 「What a repository row holds」): `name`, `label`,
  `ownerAccount`, `path`, `nodeName`, `prefixDocuments`, `preamble`, `rules`, `devCommand`,
  `pin` — `{provider, model}` or null — `umbrella`, `host`, `downgradeHeal`, and `sampling`, the sampling a run
  on a pinned registration is sent: each setting it holds by name, a number or a switch.
- **`umbrella`** is true for a folder holding other repositories' checkouts below it, whose own tree its jobs
  never write (`docs/worker-slots.md`, 「An umbrella repository」), false where an add names none. An umbrella
  takes no node checkouts: an add or a change that would leave an umbrella with node checkouts is refused 400
  `umbrella`.
- **`host`** is true for the one repository host work goes to, an item naming no repository
  (`docs/worker-slots.md`, 「Host work」), false where an add names none. At most one row holds it: an add or a
  change setting it true takes it off the row that held it, in the same write.
- **A repository answers its sampling's settings,** `samplingSettings`, every setting its sampling may hold,
  each `name` and either `switch`, true for an on-or-off setting, or its bounds — `min`, `max`, `aboveMin`, true
  where the least value itself is refused, and `whole`, true where only whole numbers are taken. A setting
  left out of `sampling` is the engine's own default, which agency neither sets nor reads, so no default value
  is answered: a screen shows a setting the repository leaves out as the default.
- **A repository holds no count of checkouts** (`docs/worker-slots.md`, 「A checkout for every launch」): a
  `supportCount` in an add or a change is read as no field.
- **A repository answers its checkouts,** `checkouts`, each `name`, `path`, `nodeName`, the node it stands on or
  null, `kind` — `base`, `support` or `node` — and `job`, the job holding it, `{jobId, itemId, role}`, or null, so
  a screen reads which of its checkouts are free. The support checkouts listed are the ones its launches have made
  and keep.
- **A repository keeps no log of its own.** What ran in it is its jobs': `GET /jobs?repositoryName=…` lists
  them newest first, and a job's run is read by the job's own log; a screen shows the log of the job going in
  the repository, else of its latest.
- **An add names its path,** the base checkout's directory, and is refused 400 `path` without one: agency makes
  no checkout and no directory for a repository. It may name `ownerAccount`, the account it is filed under, or
  `ownerUnit`, the unit it stands under, neither being the platform's; a member named on the call adds and
  changes the repositories of their own account and those filed under the units they head (「Who a caller
  acts for」, `docs/repositories.md`, 「An organisation's repository」), and removes none.
- **A repository takes the work of its own side alone.** A side is one account; a repository an organisation unit
  owns, `ownerUnit`, takes the work of the people of that unit's path alone (`docs/repositories.md`, 「An
  organisation's repository」). Work stands on a repository only where its holder — the supervisor that files or
  holds it, or the role agent's seat, by its `ownerAccount` — is one the account service's relations answer
  `editor` on it, which they give its owner by the owner relation agency writes (`docs/account-isolation.md`,
  「Relations」) and a platform administrator on every one, so a member's supervisor works on its account's
  repositories alone. Work of no account stands on none, and a repository no one owns takes no work. An item filing, an assignment, a launch with every repository it lends, and a
  borrowing that cross the sides are refused 403 `foreign-repository` (「assignments and jobs」).
- **`prefixDocuments`** is the paths of the documents a run's prefix carries at the repository's path, in order
  (`docs/worker-bench.md`, 「Prefix documents」); the add and the change take the list whole, an empty list
  clearing it, and refuse an empty path or one that climbs with `..`.
- **A pin** names a provider agency carries and a model it holds, judged as an order's entry is
  (「supervisors」); null clears it. A changed pin reaches the repository's next
  job; a job already going finishes where it went out.
- **A change that names a node other than the one the repository stands on places it there,** and one that
  names none brings it back: the node must be one the node service keeps and that takes jobs (「nodes」), refused
  400 `nodeName` otherwise, and the path is written as the node reads it. The checkout this machine reads the
  repository through follows the placement. A repository standing on a node leaves it only while no job holds a
  checkout of it, refused 409 `conflict` otherwise, since a job there is told by that node
  (`docs/person-nodes.md`, 「Who reaches a node」).
- **A change may name `nodeCheckouts`,** the repository's checkouts on the work nodes, the list whole, each
  `nodeName` and `path`, a path written from the node's home or absolute, or null for the default beside the
  base's folder (`docs/worker-slots.md`, 「Checkouts on the nodes」). A node the list adds must be one that takes
  jobs, and the repository's base must stand on this machine; one it leaves out is removed, refused 409
  `conflict` while a job holds it, and its checkout on the node stays on the node. An empty list removes every
  one; a body naming none leaves them as they stand.
- **A change is judged whole before anything is written:** its fields, its placement, its node checkouts and its
  sampling each judged first, and a refusal of any of them leaves the repository as it stood.
- **A run's session token adds a repository** only where its holder is a supervisor of an account, else 403
  `addition-withheld` (`docs/repositories.md`, 「Who may add and change a repository」). The call acts for that
  account, the run judged as `editor` of its supervisor (403 `run-ended` or `run-not-acting`) and the account
  by `repositories.manage`. Its body names `name`, `path`, `label` and `umbrella` alone, any other field refused
  400 with that field's name. Its path is stored with links followed and must stand in one of the account's
  ground folders, else 403 `path-outside-ground`, unless the account is a platform administrator's.
- **A run's session token changes a repository** as its supervisor's account does in the console, so another
  account's row is refused 403 `forbidden`. Its body names `path`, `label`, `umbrella`, `preamble` and `rules`
  alone, any other field refused 400 with that field's name, and a path it names is judged and stored as the
  add's.
- **A removal is the owner's alone** (`docs/repositories.md`, 「Removing a repository」): the control token's or a
  unit key's call carrying no `Owner-Key` or one whose `Owner-Key` names a person the relations answer `admin` on the
  platform (「Who a caller acts for」), whatever its `Owner-Role`, or a run's session token whose holder holds the capability
  `repositories.remove`, which the route takes beside the control token (「The control port」). The holder holds it
  where its record does, or where a record issued for it now would: a record keeps what was true when it was
  issued, so an owner's supervisor whose program started before the capability reached it removes all the same,
  and the shell verb `bmo repository remove`, which an agent's shell runs with its session token since it holds no
  control token, is let in. Any other run, and any other person's call, is refused 403 `removal-withheld`, with `whoMay` and `next`. An
  administrator's call is judged on the row as any change of it is, on the relations, which give a platform
  administrator every account's rows; one of a unit they do not head is refused 403 `forbidden` before the removal
  is weighed; the deployment's own
  call and the owner's supervisors remove any.
- **A removal takes two calls.** A call naming no `confirmation` removes nothing and answers 428
  `confirmation-required`, its body `RepositoryRemoval`: `code`, `error`, `next`, `repositoryName`, `checkouts`,
  each as the repository answers them, `confirmation`, the token, `sk-bmo-` followed by 64 hex characters,
  and `expiresAt`, when it lapses. The call naming it as the query's `confirmation` removes the repository,
  its node checkouts' rows and its support checkouts' with it, and answers 204. A token is used once, and one
  that is unknown, lapsed, another repository's or another caller's, or whose checkouts have changed since, is
  refused 409
  `confirmation-mismatch`; a caller is told apart by its token's holder and its `Owner-Key`.
- **Either call** is refused 409 `conflict` while a job holds one of its checkouts, and 404 for a repository
  the store does not hold. The owner's and the unit's removal for good takes its repositories without the two
  calls (「owners and organisation units removed for good」).

**A room moved to another number.** `POST /room-moves` is called by the consumer that owns the rooms, once it has
moved the room itself. Its body is `fromRoomId`, `toRoomId` and `messages`, a list of `{from, to}` saying how the
room's message numbers changed, a number not listed keeping its value; it answers 200 and `{moved}`, the rows
changed by table, a table that had none counted as 0.

- **It moves what names the room, never a person,** who may go by the same number, and no free text:
  - every column naming a room, read off the database's own schema within the tables the store makes: one named as
    the forgetting reads it (`chat_id` and its kin), or `room` or `room_id`; and a message's number beside it
    (`message_id` and its kin) by `messages`, each number mapped once;
  - every session id of the form `<agent>@<room>` in a `session_id` column, exactly so ended;
  - the settings kept by a room or by a room's session: `room_handoff_owed:*`, `handoff_asked:*`, `handoff_lost:*`,
    `session_holder:*` and `send_end:*` (`docs/store.md`, 「The settings table」);
  - the notices owed to the room: the body's `room`, and the row's key and the body's `kind` where they name it.
- **What stays under the old number:** the run log (`docs/run-records.md`), the names of runs, rounds and slot
  requests, which other services hold too, the paths of the documents a session has loaded, and what is kept only
  as a record of what happened (the event stream, executions, the prefix changes, what started a run).
- **An agent that already has a session in the new room keeps that one.** Its session in the old room stays under
  the old number, with its sends, its reset asks, its loads and its settings. A settings row, a load or a notice whose
  new key is taken stays under its old key, the notice told in the new room all the same.
- **It is one transaction,** so a call that fails moves nothing. A call made again finds nothing to move and
  answers zeros, and the call with the rooms swapped and each pair inverted puts the move back where the new room
  held nothing of its own.
- **A send going in either room refuses the move,** 409 `conflict`, with nothing moved, as does a session there
  being handed over or another move of the room; the caller asks again once it has ended. A send into either
  room while the move goes is refused 409 `session-busy`. A job's or a role's run that only names the room does not
  hold the move, and what it writes after the move under the number it started with stays there.
- **Refused 400 `bad-request`:** `fromRoomId` equal to `toRoomId`, a room numbered 0, and a `messages` that names one
  `from` twice.

**Words said to the worker at a repository's checkout.** `POST /repositories/{repositoryName}/words` hands a paragraph, and
any files with it, to the worker of a repository (`docs/agent-control.md`, 「Words said to a worker」). Its
body is `WordsAsk`, and `worker` may name one of the repository's checkouts; the answer is
the same `WordsSent`, its `said` `started` where a send of the worker's own was begun rather than taken.

- **The owner's alone:** any `by` but `owner`, or none, is refused 403 `not-the-sender`.
- **A job starting, running or reviewing in one of the repository's checkouts** takes the words by the job's
  road (「assignments and jobs」, 「Words and notes for a running job」): into the send it works now, or kept for
  its next send; the answer names its `sessionId` and `run` where a send took them, and its `jobId`, and its
  report and log keep them. A checkout's job whose send works is chosen before one whose send does not.
- **Where no job runs there** the words are carried in a send of the worker's own on the session its role
  keeps at the checkout, under the checkout's own lock and the clock `policy/worker-words.toml` names, and the
  answer is `started` before that send ends; its answer, or what ended it, stands under the word's run in the
  worker's log.
- **The checkout the words go to** is `worker` where it names one of the repository's, else the checkout of the
  job going in the repository, else its base. A checkout on a work node is refused 409 `worker-on-node` where
  no send of its own can stand here; a send already working at it makes the words wait, answered `refused`.
- **A repository the store does not hold** answers 404 `unknown-repository`, and a worker no checkout of it
  is 422 `unknown-worker`. A file over the bound in `policy/worker-words.toml` is refused 413 `too-large`.

`bmo-agency run say <target> --words <text> [--file <path>]… [--by <name>]` reaches these roads and a job's
(「assignments and jobs」) from a shell, its target `session:<sessionId>`, `job:<jobId>`, `repository:<name>` or
`worker:<checkout>`; its `by` is `BMO_RUN_AGENT`
where the shell stands in an agent's program, else the owner.

### nodes

| Method | Path | Does |
|---|---|---|
| GET | `/nodes` | The nodes the node service keeps, each with whether it takes jobs. |

- **The nodes are the node service's,** read afresh and handed on in the node list's order: each `name`,
  `label`, `kind` — `ssh`, or `hub` for a node reached through a hub — `role`, the services the node service
  reserves it for or null, `state` and `checkedAt` in epoch seconds or null.
- **Whether a node takes jobs is agency's,** `takesJobs`, with `jobsRefusal`, the English sentence saying why
  not, or null where it takes them (`docs/work-nodes.md`, 「Which nodes take jobs」). A repository's placement and
  its node checkouts name only a node that takes jobs (「repositories, prefix-checks and room-holdings」).
- **A node service that cannot answer** is 502 `upstream-failed`.

### person-ground

| Method | Path | Does |
|---|---|---|
| GET | `/person-ground/{ownerAccount}` | `account` and `folders`: the account's own ground as agency keeps it, the home its isolation node runs as and the work folder kept for every agent whose owner account it is. |

- **These are the folders agency's own word names** (`docs/account-isolation.md`, 「A hosted entry's path」): the
  home stands where the isolation policy's base and user prefix put it (`policy/account-isolation.toml`), and an
  agent's work folder is the scratch workspace under the data root its runs work in
  (`docs/agent-control.md`, 「Asking a worker directly」), named as the tool that makes it names it, so the folder
  an agent is set to work in and the folder answered as its ground are never two different places. The home is
  answered whether or not that node has been stood up yet: the ground says where an account's work may stand, not
  that a folder already does.
- **What the account's rooms hold is not answered here.** Those folders are the receiving unit's own, and it
  answers them beside these, so a unit opening a path a caller names is handed the whole ground by one asking
  (the receiver's `docs/api.md`, 「Supervisors」).
- **Who may ask:** a caller acting for a person asks their own account alone, and the deployment's own hand asks
  any account; another person's account is refused 403.

### run-ground

| Method | Path | Does |
|---|---|---|
| GET | `/run-ground/{worker}` | `worker`, `job`, `item`, `account` and `folders`: the ground the job running now on the worker stands on. |

- **The account is the one the job's run acts for:** the owner account of the supervisor that ordered the job's
  item, else of its holder where the holder is itself a supervisor, which the run holds as `BMO_OWNER_ACCOUNT` (`docs/agent-ownership.md`, 「What the
  supervisor's row carries」). An orderer filed under no account, or no supervisor at all, is refused 422
  `no-owner`: the run acts for nobody.
- **The folders are that account's ground, then the worker's own:** the folders 「person-ground」 answers for the
  account, the worker's own work folder named as an agent's is, and its workbench folder (`docs/worker-bench.md`,
  「Workbench folder」), each once, in that order.
- **A worker no job runs on now** (`starting`, `running` or `reviewing`) is 404 `no-running-job`.
- **Who may ask:** a caller acting for a person asks a run acting for their own account alone, and the
  deployment's own hand asks any; another account's run is refused 403.

### unit-ground

| Method | Path | Does |
|---|---|---|
| GET | `/unit-ground/{unit}` | `unit` and `folders`: an organisation unit's own ground as agency keeps it, the work folder kept for every agent filed under the unit. |

- **The folders are its agents' work folders,** each role agent whose owner unit it is, named as 「person-ground」
  names an agent's, in name order. A unit holding no agent, or one agency does not know, is answered no folder.
- **Who may ask:** the deployment's own hand; a caller acting for a person is refused 403 `forbidden`. A unit
  that is not a whole number is 400 `bad-request`.

### person-nodes

| Method | Path | Does |
|---|---|---|
| GET | `/person-nodes` | Every account's nodes, one row a node. |
| PUT | `/person-nodes/{ownerAccount}` | One node an account stands on set, beside the ones its other records name: `node`, `coOwned`, `own` and `default`, each false where left out. |
| DELETE | `/person-nodes/{ownerAccount}` | An account's node records, all of them, taken away; `?node=` takes one away. |
| GET | `/nodes/{nodeName}/access` | Whose a node is and whether a caller reaches it: its owners, whether it is shared, the units holding it, the caller's account and the administrator's grant. |
| GET | `/nodes/reach` | The node names one account reaches, `?account=`: its records' nodes, plus the platform's shared nodes where it is the administrator's account. |

- **An account's nodes are the owned nodes it is an owner of** (`docs/person-nodes.md`, 「Shared nodes and owned
  nodes」 and 「Which node is a person's」): an account holds one record a node — its **own node**, the machine bound
  to it, marked `own` and one, and any number of designations, many accounts a node and many nodes an account —
  each row `ownerAccount`, `node`, `coOwned`, whether the node is co-owned with other accounts for the account,
  `own`, whether it is the account's own machine, `default`, whether it is the account's default node, one an
  account at most, `setAt` in epoch milliseconds, and `linked`, whether the node's link is up now: connected and
  heard from in the last twenty seconds (`docs/work-nodes.md`, 「The link」), the judgement a run of the account
  waits on before it starts. The default node is the account's PC, its own node where it marks none, its
  newest designation where it has neither; a job's run stands on its agent's home node or at its worker,
  whatever its agent's account (`docs/worker-slots.md`, 「Names and places」). Every account's runs, the
  administrator's among them, stand on its isolation node (`docs/account-isolation.md`, 「The scope」), but a
  supervisor serving the platform's, which stand on this machine (`docs/supervisors.md`, 「Serving the platform」),
  and the administrator's records say which nodes it owns.
  The service that binds an account to a machine sets its record once the machine is proven, and again when the
  account is bound to another; setting one node leaves the account's other records standing, and setting one
  `default` clears the mark on the account's others.
- **A record is keyed by the account and the node,** the node by its key, the node service's `name`, never the
  label it is shown by (`docs/person-nodes.md`, 「Working an account's records」). The default node is chosen by
  setting a record `default`: a PUT carries every mark, so a caller changing one mark reads the record from the
  listing and sends the others as they stand, as `bmo-agency node person set` and agency's person-node tools do
  (`docs/tools.md`, 「The person-node tools」).
- **A body may name `coOwned` as `shared`,** the mark's older name, read the same; a body naming both with
  different values is 400.
- **The node is any node the node service keeps that it reserves for no service,** a hub node or one reached over
  SSH alike, as `docs/person-nodes.md` 「Shared nodes and owned nodes」 tells it. A node the service reserves for a
  service is a platform administrator's account's alone to hold. A record naming a node no hub link reaches lends
  its account its reach and is no PC of its, so it carries neither `own` nor `default` unless the account is a
  platform administrator's, whose own machine is this one. A record naming anything else is
  422 `not-a-hub-node`, and a node service that cannot answer is 502 `upstream-failed`. Taking away a record no
  account holds is 404 `not-found`.
- **Who may set a record is the node's** (`docs/person-nodes.md`, 「An organisation's nodes」). The caller is the
  person `Owner-Key` names, judged as that person here and as the administrator where the relations answer them
  `admin` on the platform (「Who a caller acts for」), whatever its `Owner-Role`; a call naming a role and no key
  is refused 403 `forbidden`; a call naming neither is the deployment's own:
  - a node a unit holds takes only an account standing in a holding unit or a unit under it, as the
    chain's path of the account names its units, else 403 `not-in-unit`; and only on the deployment's own call or a person's who
    heads a holding unit, else 403 `forbidden`;
  - a node no unit holds and some account owns takes another account on the deployment's own call or an owner's,
    a person's own machine on its own owner's alone, else 403 `forbidden`;
  - a node no record names takes its first owner on the deployment's own call or the administrator's, else 403
    `forbidden`;
  - an account's own record on a node it already stands on is changed on its own call as well; a call naming an
    account no record of the node names yet is judged as the node's owners' alone.
- **Who may take a record away:** the deployment's own call, the account's own, the owner of the node's own
  machine, and a head of a unit holding the node, the administrator judged as the person it is; every record of an
  account at once, on the deployment's own call or the account's own. Any other is 403 `forbidden`.
  An authority that cannot be asked is 503 `access-unchecked`.
- **A node another account holds as its own machine is 409 `node-taken` as `own` to every other account, and a
  further account comes onto it only co-owned;** two records naming one node without both co-owned are 409
  `node-taken` (`docs/person-nodes.md`, 「Several accounts on one node」). An account whose record is co-owned works
  on the node under a workplace root of its own, `<node root>/accounts/<account>`.
- **These records, the unit-nodes and the session records agency issues are what the node service's tool judges
  a caller by** before it runs a command on a node (`docs/person-nodes.md`, 「Who reaches a node」), through the
  access read below. The node's owners are the accounts whose record names it, and the owner of an isolation node,
  `account-<id>`, is the account it is named for (`docs/account-isolation.md`); a node no account's record and no
  unit's names is shared. The account a caller acts for is the `ownerAccount` of the supervisor its record is held
  under, on `GET /supervisors/{supervisorName}`, else of the role agent of that name, on `GET /role-agents`; a
  caller neither names an account of is the deployment's own.
- **`GET /nodes/{nodeName}/access` answers the judgement in one read.** The caller is named as its tool session's
  record names it: `agent`, the record's holder, and `role` and `checkout`, the record's labels, where it holds
  them. The answer is `node`; `owners`, the accounts whose record names the node or whose isolation node it is;
  `shared`, true where no account's record and no unit's names the node; `units`, the units holding it, by id;
  `agent`; `account`, the account the caller acts for, null for the deployment's own, read off the seat at its
  role and folder as well; `administrator`, whether it holds the administrator's grant, which a supervisor of an
  account the relations answer `admin` on the platform holds and no other caller does, a supervisor of no account
  and a check unanswered holding none, so where it is true `account` names that account;
  `reaches`, true where the caller's account is among the owners or where it holds the grant and the node is
  shared, false on every other node, the administrator's included; and `root`, the node path of the workplace
  root of the caller's account where that account's record names the node co-owned and the node's workplace is
  set up, null otherwise, which the node service's tool runs that caller's
  command inside; and `machineOwner`, the account the machine belongs to, whose person approves what changes it:
  the owner whose record marks the node its own, else the node's one owner, null on a shared node and on one
  owned together with no owner marking it its own. The node is not asked of the node service: a node it does not keep is answered as one no record
  names. `agent` may stand out, and the node service's owners' read leaves it out: the answer then holds no
  caller — `account` and `agent` null, `administrator` and `reaches` false — and the `owners` alone say whose the
  node is.
- **`GET /nodes/reach?account=` answers the whole reach of one account in one read,** for a service above that must
  judge what an account reaches without restating the rule (`docs/person-nodes.md`, 「Who reaches a node」).
  `account` is the account's decimal id, and the answer is `account`, that id, and `nodes`, the names of the nodes
  the account reaches: every node of the node service's list the account's records name and, where the account is
  the administrator's, the platform's shared nodes besides, a node no record and no unit names, the nodes the
  platform's own services stand on among them. They come in the node service's own order, and one it keeps no
  longer is left out of them. The route answers on the control token or a unit's key as every other route here, for any account
  named, and judges no caller of its own beyond the door; it answers nothing else about the account. An `account` that is no
  positive whole number, or none, is 400 `bad-request`, and a node service that cannot answer 502
  `upstream-failed`.
- **The administrator's grant is written into the records agency issues** (`docs/tools.md`, 「The session record」):
  a record held under the name of a supervisor of a platform administrator's account holds each grant
  `policy/person-nodes.toml` names, `node.admin`, which marks the holder the platform's operator and reaches the
  shared nodes, and `platform.payment`, which agency's DeepSeek top-up declares (`docs/tools.md`, 「The DeepSeek
  top-up」), and every other record holds none: another account's supervisor's, a role agent's, a seat's run's and
  a job's alike, judged as the access read judges. The node tool reads the reach off the access read alone.

### unit-nodes

| Method | Path | Does |
|---|---|---|
| GET | `/unit-nodes` | Every unit's nodes, one row a unit and a node. |
| PUT | `/unit-nodes/{unit}` | A node given to a unit, beside the ones it holds: `node`. |
| DELETE | `/unit-nodes/{unit}` | A node taken from a unit, `?node=`, required. |

- **An organisation unit holds nodes, many units a node and many nodes a unit** (`docs/person-nodes.md`, 「An
  organisation's nodes」): each row `unit`, the unit's id, `node` and `setAt` in epoch milliseconds. A node a unit
  holds is owned: only an account of the unit's subtree is designated onto it, on its heads' call.
- **Who may give and take one:** the deployment's own call and the administrator's give any node the node service
  keeps reserved for no service and no account holds as its own; a person heading the unit and heading a unit that
  holds the node already delegates it down, a head of a unit heading the units below it as the chain answers
  (「Who a caller acts for」). Any other caller is 403 `forbidden`, an authority that cannot be asked 503
  `access-unchecked`.
- **A node that is an account's own machine is 409 `node-taken`;** a node the node service does not keep or
  reserves for a service is 422 `not-a-hub-node`; a unit id that is no positive whole number is 400; taking away a
  pair that does not stand is 404 `not-found`. A unit losing a node leaves the designations onto it standing.

### personal-apps

| Method | Path | Does |
|---|---|---|
| GET | `/personal-apps/{ownerAccount}` | An account's personal apps, as the tool host holds them and the PC keeps their versions. |
| POST | `/personal-apps/{ownerAccount}/{name}/put` | The app's folder on the account's PC built into a new version, put at home and pointed at. |
| POST | `/personal-apps/{ownerAccount}/{name}/back` | The app sent back to a version its PC keeps: `version`, the newest older than the current where left out. |
| DELETE | `/personal-apps/{ownerAccount}/{name}` | The app taken out at home and on the PC. |
| POST | `/personal-apps/{ownerAccount}/screen-session` | A short-lived tool session acting for the account, which a console reads and calls the account's personal screens under. |

- **What each does is `docs/person-nodes.md`, 「Personal apps」:** the runner the account's records name is asked
  over its passage, and the tool host's registry through `bmo-pocket`, the binary `BMO_POCKET_BIN` names in agency's
  environment, else `bmo-pocket` on the path.
- **A caller naming a person with `Owner-Key` acts on that person's account alone;** another account in the path is
  403 `forbidden`. A caller of the deployment's own names the account, as the console does for the person signed in
  and agency's app put does for the account its record names.
- **The listing** answers `items`, one per app: `name`; `kind`, `mcp` for an MCP server (`docs/person-nodes.md`, 「MCP
  servers」) and `app` for every other; `version`, `putAt` in epoch milliseconds, `entries`, each
  `{name, title, description}` by its full name, `permissions`, `{network, secrets}`, and `kept`, the versions its
  PC keeps older than the current, newest first, null where the PC was not reached; and `reached`, whether it was.
- **The screen session** is issued at the tool host for the account and nothing else (`docs/person-nodes.md`,
  「Personal screens」): its record names the namespace `my` alone, no capability and no grant, the account as
  `ownerAccount`, the runner its records name and the file of the apps the person does not reach, lasting
  `SCREEN_SESSION_MS`, ten minutes. It answers 201 `{token, expiresAt}`, the token the tool host issued and when it
  lapses in epoch milliseconds; the body is empty. An account with no runner is 409 `no-runner`, and a tool host that
  does not issue it 503.
- **A put, a going back and a removal** answer `name`, `version`, the version now in place (null after a removal),
  `entries` and `said`, the lines the tool host and the build said.
- **Refusals:** an account with no runner, one other than the administrator's whose PC is shared or absent, is 409
  `no-runner`; a PC that cannot be reached is 502 `runner-unreached`; the runner's refusal, a build that failed or
  the tool host's refusal is 422
  `app-refused` with its words; a person whose chain does not let them put an app is 403 `personal-apps-withheld`,
  and one whose app asks for a permission their chain leaves off is 403 `permission-withheld`, naming it; an
  account service that cannot be asked is 503 `access-unchecked`; going back with no older version kept is 409
  `no-older-version`; an app the account holds none of is 404 `not-found`; a name outside an app's alphabet is 400;
  an MCP server asking for a secret the account's secret space holds no file of is 409 `secret-missing`, naming it.

### catalogue

| Method | Path | Does |
|---|---|---|
| GET | `/catalogue/{ownerAccount}` | The apps of the account's company's catalogue the account sees, what each lets it do, its notices and its share ceiling; `company` names the company for the administrator. |
| GET | `/catalogue/{ownerAccount}/apps/{appId}/source` | The newest version's source, checked against its hash, for a reader who sees the app; `version` names another. |
| GET | `/catalogue/{ownerAccount}/apps/{appId}/pictures/{sha256}` | One picture of the app's listing, for a reader who sees the app (「Pictures」). |
| GET | `/catalogue/{ownerAccount}/public/pictures/{sha256}` | A picture kept of what was read off a repository (「Pictures」). |
| POST | `/catalogue/{ownerAccount}/apps` | Share a plugin of the account's items: `name`, `parts` (each `kind` and `name`), `targets`, `language` and `listing`; with no `parts`, the one item of `name` and `kind`. A `persona` part carries `text` and may carry `title` and `description`; a `voice` part names a voice of the account's own and may carry the two. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/install` | Install the app's newest version for the account. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/update` | Move the account's copy onto the newest version, confirming what it asks for. |
| DELETE | `/catalogue/{ownerAccount}/apps/{appId}/install` | Drop the account's copy. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/clone` | Adopt the account's copy as its own personal app. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/units/{unit}` | Turn the app on or off for a unit the account heads: `on`, and `lock`. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/recall` | Recall the app at a unit the account heads, `unit`, or at the platform for the administrator. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/withdraw` | Withdraw the app, for its owner or maker. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/approve` | Approve a version, `version`, for a head of the maker's home unit. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/promote` | Ask for the app to be made a platform app, with a `note`. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/listing` | Set the plugin's listing, with no new version, for its owner: `language`, `title`, `description`, `details`, `category`, `icon`, `pictures`, `links` and `developer`; a key left out stays, `null` takes away. A new picture is sent as `data` in base64, one that stays as its `sha256`, and `pictures` is the whole list in order. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/text` | Set one locale's text, `locale`, `title` and `description`, or clear it with both null, for the owner. |
| POST | `/catalogue/{ownerAccount}/apps/{appId}/translate` | Fill each locale holding no text by the translator role, for the maker, the owner or a head of the maker's home unit. |
| POST | `/catalogue/{ownerAccount}/github/preview` | Read an item of a GitHub repository and show it, keeping nothing: its kind, name, texts, publisher, icon, categories, what it contributes and asks for, the commit it would pin to, its README. |
| POST | `/catalogue/{ownerAccount}/github/install` | Install an item of a GitHub repository: shared into the company's catalogue aimed at the account alone, offered at its home unit, installed, pinned to its commit (`commit`, where given, is the one shown) and reviewed; one a public list names is installed only past the review, and the answer waits it out. |
| GET | `/catalogue/{ownerAccount}/public` | The plugins the public lists name (「The public plugin lists」). |
| GET | `/catalogue/{ownerAccount}/registries` | The outside skill registries attached for the account: `items`, each `id`, `title` and `site`. |
| GET | `/catalogue/{ownerAccount}/registries/{registry}/search` | A registry's skills for `q`, or its most downloaded ones for none, a page at a time by `cursor`. |
| POST | `/catalogue/{ownerAccount}/registries/{registry}/preview` | Read a registry's skill, `publisher`, `slug` and optionally `version`, and show it with the source hash and the registry's verdict, keeping nothing. |
| POST | `/catalogue/{ownerAccount}/registries/{registry}/install` | Install a registry's skill at the `publisher`, `version` and `sourceHash` shown, once it passes the gates; the answer waits out the review. |
| POST | `/catalogue/{ownerAccount}/builtins/{name}` | Switch a built-in extension off or on: for the account itself, or for a unit it heads with `unit`. |
| POST | `/catalogue/{ownerAccount}/seen` | Keep that the account has looked at what was shared with it. |
| GET | `/catalogue-promotions` | Every company's requests to make an app a platform app, for the administrator. |

- **Pictures** are a listing's PNG or JPEG icon and its introduction pictures (the tool host's `docs/catalogue.md`,
  「The listing」). A repository's PNG and JPEG files of up to 2 MiB are read with it. Previewing a repository keeps
  the bytes its listing names under `agency/catalogue/pictures/` in the data root, bounded by `kept_bytes` of
  `policy/catalogue.toml`, the longest unread dropped first. A public list's icon not yet kept is fetched by the
  public route from its repository at the listed commit (`BMO_CATALOGUE_PICTURE_BASE` naming another address, read
  at `<base>/raw.githubusercontent.com/<owner>/<name>/<commit>/<path>`), with no redirect, within the icon's size,
  and kept only where its SHA-256 is the listed one; a failed fetch is not tried again for ten minutes. Both picture routes take the SHA-256 as 64 lower-case hex
  digits and answer the bytes under the recorded type with `nosniff`, a content security policy that runs nothing and
  a year's private caching.
- **A refused picture** is answered 422 as `picture-unreadable`, `picture-too-large`, `picture-too-many` or
  `picture-missing`, its message naming the file and the limit.
- **What each does is `docs/person-nodes.md`, 「Shared apps」:** the company's catalogue through `bmo-pocket
  catalogue`, the account service's delegation chain in the account's name, and the runner its records name.
- **Who acts:** as for 「personal-apps」, a caller naming a person with `Owner-Key` acts for that person's account
  alone; a caller of the deployment's own names the account, as the console does for the person signed in. The
  administrator's account reads any company's catalogue by `company`, an empty one where it names none, and recalls
  at the platform; in the company its home unit stands in it is a member as well, installing, updating, dropping and
  adopting a copy there as any member does, and in any other company it holds no copy, 403 `forbidden`;
  `GET /catalogue-promotions` answers the administrator's account and the deployment's own callers
  alone, 403 otherwise.
- **The listing** answers `company`; `ceiling`, the targets the account may share with; `apps`, the items of the
  company's catalogue the reader sees with the platform's built-in extensions after them, each `id`, `kind` (`app`,
  `skill`, `mcp`, `persona`, `system-prompt` or `memory-pack`), `key`, `name`, `title` and `description` (the maker's language's), `language` (the
  maker's, or null), `titles` and `descriptions` (by locale, each locale written), `machine` (the locales a
  translation wrote), `server` (for an MCP server, how it is reached, read off its newest version's `mcp.toml`:
  `transport`, `local` or `remote`, and `url`, `auth`, `header`, `secret` for a remote one or `command` for a local
  one, each null where it names none; null for any other kind), `extension` (the newest version's extension manifest as
  the tool host read it, its texts standing as the entry's own: `publisher`, `version`, `iconSvg`, `iconName`,
  `categories`, `repository`, `engines`, `dependencies`, `contributes`, by contribution point, and `about`, what
  each contributed thing is by point and then by name as the tool host read it off the item's own files; null where
  it carries none), `builtIn` (whether the entry is one of the platform's own built-in extensions), `on` (for a built-in,
  whether its app stands on for the reader; null for any other entry, whose standing is told by its `installed`
  copy),
  `maker`, `owner`, `targets`, `version` (the newest), `versions` (each `version`,
  `sharedAt`, `sourceHash`, `permissions`, `memories` and `review`), `permissions`, `memories` and `review` of the
  newest, `memories` being the version's memory pack as the tool host kept it, each lesson `key`, `type` (`tip` or
  `check`), `text`, `situations`, `matters`, `always` and `importance` (null where the maker gave none), empty where it carries none
  (the tool host's `docs/catalogue.md`, 「Kinds」), `approval`
  (`required`, `approved`), `installs` (how many), `withdrawn`, `promotion`, `installed` (the account's copy,
  `version` and `how`, or null), `origin` (where the store installed the entry from a GitHub repository: `repository`,
  `gitRef`, the `commit` it is pinned to, the `upstream` commit the store last saw, and whether that makes an update
  `waiting`; null for an item a person shared), `registryOrigin` (where the store installed the entry from an outside registry: `registry`, `publisher`, `slug`, the `version` and `sourceHash` it is pinned to, the registry's `verdict`, the `upstream` version the store last saw, and whether that makes an update `waiting`; null otherwise), `updateWaiting` (a newer version stands), `permissionsGrown` (it asks
  for more than the copy's), and `may`, what the account may do with it — `install`, `update`, `uninstall`, `clone`, `withdraw`,
  `approve`, `promote`, `text` (set a locale's text), `translate` (fill the other languages), `recall` and `turnOn`, the last two the units it heads on the account's path, or `platform`
  for the administrator, and `turnOnOwn` (whether the account switches it off and on for itself, which a built-in
  answers true and a shared item false); `notices`, each `kind` (`shared`, `update` or `approval`), `app` and `at`, an
  update told both for a shared version whose asks grew and for an installed repository the store has seen move past
  its pinned commit; and `seenAt`.
- **A registry** is read and installed as `docs/person-nodes.md`, 「Installing from a registry」 tells; one that is
  not attached for the account is 403 `forbidden`, one the build carries no adapter for 404 `not-found`, and a
  registry refusing more calls 429 `rate-limited`. A `malicious` verdict or a review that refuses is 403
  `forbidden`; a file off its hash, past the bounds or not text, a source hash that differs from the one shown,
  and a review that does not come back are 400.
- **A GitHub install** names the `url` and, where the item gives none, the `language` its plain text is written in.
  The preview answers `repository`, `gitRef`, `commit`, `fileCount`, `readme`, `kind`, `name`, `title`, `description`,
  `language`, `permissions`, `memories` and `extension`, the texts standing as the item writes them — one string, or
  the text of each locale. The install answers the entry as the listing answers it. It may name `reviewRoad`, a
  `provider`, `model` and optional `effort`, which reviews it where no registered supervisor can; the platform's own
  call or the administrator's alone names one, any other being 403 `forbidden`. Every later read of the store
  looks at the repository again in the background when the look has fallen behind, never on the reader's wait.
- **A persona of an entry's `parts`** carries `piece`, the name a supervisor's choice, a greeting and a registration
  take once it is installed; a preview names none.
- **A built-in switch** names `on` and, for a unit, `unit`; it answers the entry as it then stands. A reader who heads
  no such unit is refused `forbidden`, and a lock above the link is refused `locked`.
- **A share** names the item by `name`, and `kind`: `app` where left out, and for an app or an MCP server the
  folder of 'my apps' its PC places, the kind read off its source; `skill` for one of the account's own skills at
  home. `language`, one of `ko`, `en`, `ja` and `zh-CN`, names the language its plain text is written in, `en` where
  left out. Nothing is translated at share. It answers the app's entry as the listing answers it; each target is `{"team": true}`, `{"heads":
  true}`, `{"company": true}`, `{"person": <user>}`, `{"group": <id>}` or `{"unit": <id>}`, and none given shares
  with `team` and `heads`.
- **The source** answers `version`, `sourceHash` and `files`, by path.
- **Every change** answers the app's entry as it then stands; a removal of a copy answers it too.
- **The text** sets `locale`'s `title` and `description` with no machine mark, or clears the locale where both are
  null. **The translation** translates the maker's title and description into each of `ko`, `en`, `ja` and `zh-CN`
  whose title the item does not hold, on the translator role's road as a document's part is (「translations」), and
  writes each with the machine mark; it answers once every locale is written, and a locale whose translation failed
  is left out and the rest written.
- **Refusals:** a target the ceiling leaves out is 403 `scope-withheld`, and one of another company 403
  `other-company`; a person who may not make personal apps is 403 `personal-apps-withheld`, and one who may not
  install received apps 403 `install-withheld`; an app the account does not see is 404 `not-found`; installing a
  withdrawn app is 409 `withdrawn`, one waiting for a head's approval 409 `awaiting-approval`, one not offered to
  the account 403 `not-offered`, and over an app of the account's own of the same name 409 `name-taken`; dropping or
  adopting a copy a lock above keeps on, or turning an app on where a lock above holds it, is 409 `locked`; a unit
  the account does not head is 403 `forbidden`; text or a translation asked by anyone the route does not name is 403
  `forbidden`, and a locale outside the four is 400; installing a skill over one of the account's own of the same
  name is 409 `name-taken`; a share of a voice still being fetched or failed is 409 `voice-not-ready`, of a voice where nothing speaks 409 `no-speech`;
  a share, a repository or registry install, or an update that would offer again an app recalled at
  the platform is 409 `recalled`, and one whose offer the account service refuses the person 403 `forbidden`;
  and the personal apps' own refusals (「personal-apps」) stand as they are.
- **A repository's refusals** (`docs/person-nodes.md`, 「Installing from a repository」): one that `catalogueIndexes`
  or a list it names blocks is 403 `repository-blocked` at preview, install and update; an install naming a `commit`
  its ref no longer stands on is 409 `repository-moved`; a listed one the review refuses is 403 `review-refused`,
  and one no review came back for 502 `review-unavailable`.

#### The public plugin lists

- **`GET /catalogue/{ownerAccount}/public`** searches the lists `catalogueIndexes` names (「settings」), each a file in
  the tool host's public index format, and answers `items`, `total`, `nextCursor` and `sources`, 24 items a page.
  `q`'s words must each stand in the name, a title or description of any locale, the repository or the developer;
  `category` is a listing category, `other` also taking a plugin that names none; `contents` is one item kind;
  `sort` is `popular` (by the repository's stars, the default), `newest` or `name`; `adult`, false by default,
  answers the plugins marked for adults too; `cursor` is the page's before. A bad `sort`, `contents`, `adult` or
  `cursor` is refused 400 with `field`.
- **A repository several lists name is the first one's,** adult where any says so. One that any list read blocks, or
  the installation's `blocked`, is left out.
- **Each file is kept as last read** (`catalogue_index`), so the search goes on while a list cannot be reached. A list
  is looked at again only when someone searches, or previews, installs or updates a repository's item: after six hours behind the answer, five minutes where it was never
  read, and waited for only the first time. The look sends the kept `ETag`, follows no redirect, takes at most 30
  seconds and 16 MiB unpacked, and a file that is not the format leaves the kept one standing.
- **`sources`** holds each list read: `address`, which an item's `source` names, `title`, `site`, `report` and `topic`
  where a file was read, `readAt` and `failure`.
- **`BMO_CATALOGUE_INDEX_BASE`** names another address the files are read at, each at `<base>/<host>/<path>`.

### personal-voices

| Method | Path | Does |
|---|---|---|
| GET | `/personal-voices/{ownerAccount}` | The voices the account added, each with its name at the speech service, what was said of it and its state; `speech` says whether that service answered, is unfilled or did not answer. |
| PUT | `/personal-voices/{ownerAccount}/{name}` | Add or change one: `address`, `adapter` where there is one, `title`, `speaks`, `referenceWords`, `source`, `license` and `licenseUrl`. |
| DELETE | `/personal-voices/{ownerAccount}/{name}` | Remove one and every choice of it. |
| GET | `/personal-personas/{ownerAccount}` | The personas the account's supervisors wear of their own, each with its supervisor. |

- **What each does is `docs/person-nodes.md`, 「Own voices and personas」;** who acts is as for 「personal-apps」.
- **A save** pins each address's ref to its commit and hands the speech service the files to fetch; the same body
  again changes nothing there. It asks `personal-apps.make`, as a skill's save does.
- **Refusals:** 400 an address that is not a `github.com` file of its kind, an adapter in another repository or
  commit, or what the speech service refuses, in its words; 409 `no-speech` where nothing speaks; 502
  `upstream-failed` where the speech service does not answer; 404 removing a voice the account does not hold.

### installed items

The service that keeps the plugin catalogue (bmo-pocket) has a plugin's items placed for an account and taken away
here, under its own key; a call naming a person is refused 403. `docs/person-nodes.md`, 「Installed items」.

| Method | Path | What it does |
| --- | --- | --- |
| POST | `/installed-items/{ownerAccount}/{appId}/check` | Whether `parts` could be placed: no name taken and the computer they need connected. |
| POST | `.../place` | The account's copy moved onto `version`; a `first` copy that fails is taken back. |
| POST | `.../remove` | The account's copy taken away. |
| POST | `.../adopt` | The copy's items made the account's own. |
| POST | `.../settle` | The `lessons` and voices held for the account set to the installed copy. |
| GET | `/own-items/{ownerAccount}/{kind}/{name}` | The files of an `app`, `mcp`, `skill` or `voice` of the account's own. |
| POST | `/review-runs` | One `input` reviewed by the maker's reviewer, on `road` where neither stands; answers `report`. |

### personal-skills

| Method | Path | Does |
|---|---|---|
| GET | `/personal-skills/{ownerAccount}` | The account's skills at home, its own and its installed copies. |
| GET | `/personal-skills/{ownerAccount}/{name}` | One skill's files. |
| PUT | `/personal-skills/{ownerAccount}/{name}` | Save one of the account's own skills whole: `files`, each file by its path as text. |
| DELETE | `/personal-skills/{ownerAccount}/{name}` | Remove one of the account's own skills and every attachment of it. |

- **What each does is `docs/person-nodes.md`, 「Skills at home」;** who acts is as for 「personal-apps」.
- **The listing** answers `skills`, each `name`; `description`; `title` and `summary`, its front matter's text in its
  own language, else null; `titles` and `summaries`, by locale; `language`, or null; `version`; `origin`, `own` or
  `installed`; `app`, the catalogue id an installed copy is of, else null; and `attachedTo`, the names of the holders
  it is attached to.
- **One skill** answers `name`, `version`, `origin` and `files`, by path. **A save** answers the skill as the listing
  answers it; **a removal** answers `{name}`.
- **Refusals:** a name outside a skill's alphabet, a `SKILL.md` that does not read, holds no `description` or names
  another name, a path that climbs out or names a mark, a file that is not text and a whole larger than the bundle
  size are 400; saving over an installed copy is 409 `name-taken`, and removing one is 409 `installed-copy`, since a
  copy is dropped through the catalogue; a person whose chain does not let them make personal apps is 403
  `personal-apps-withheld`; a skill the account holds none of is 404 `not-found`.

### platform items

| Method | Path | Does |
|---|---|---|
| GET | `/platform-items` | Every app, tool and skill the platform holds, each with `kind`, `name`, its texts, `app`, `source`, `maker`, `repository`, `plugin`, `holds`, `system`, `users`, the roles, supervisors and agents the caller reaches that use it, and `supervisors`; narrowed as the other lists are by `ownerAccount`, `unit`, `unitSubtree` and `platform`; 503 `tool-host-unread` where the tool host or a record of it does not read, and `apps-unread` where the apps off for a holder's account could not be asked. |

- **The items are the same however the call is narrowed;** the narrowing picks the users. The skills and MCP
  servers of one account's own stand beside them where `ownerAccount` names it, or else for the signed-in person
  on a call narrowed to no unit and not to the platform.
- **An app** is a built-in extension: `plugin` is its marketplace id and `holds` the skills and MCP servers it
  names. **A skill** stands once however many places carry it; the `maker` of one a service offers
  (`docs/launch-lines.md`, 「What plugs into a line」) is that service.
- **A holder uses a tool** where its record would be shown it: the line's namespaces, its capabilities or one of
  the entry's bundle forms, and the app neither held off nor off for its account. An agent stands as a user only
  where its role does not. A role an account owns is no user.
- **`supervisors`** is judged over every supervisor, by capabilities alone: `all` where one of anyone's has the
  item, `administrator` where the administrator's alone have it, null where none has.
- **A list narrowed to `unit`** tells the agents filed under the unit; a supervisor and an account's own agent are
  filed under no unit. `platform=true` tells the holders filed under no account and no unit.
- **A built-in extension's skill has no users of its own:** agency hands it to no holder.

### attachments

| Method | Path | Does |
|---|---|---|
| GET | `/attachments/{ownerAccount}` | The account's holders, what each line takes, the built-ins each is handed (`builtIn`, each with `on`) and whether a declaration holds them (`builtInFixed`), what is attached to each, the skills and MCP servers that may be, and `may`, whether the person may change them and the link that said so. |
| PUT | `/attachments/{ownerAccount}/{holderKind}/{holder}` | Set one holder's attached skills and MCP servers whole: `skills` and `mcp`, each a list of names, and where `builtIn` stands, the built-ins it uses, its `skills` and `mcp` each a list of names; refused 403 `agent-extensions-withheld` where the chain withholds the change. |

- **What it keeps is `docs/person-nodes.md`, 「Attaching skills and MCP servers」;** who acts is as for
  「personal-apps」.
- **The listing** answers `holders`, each `kind` (`supervisor` or `agent`), `name`, `label`, `role` (an agent's role,
  null for a supervisor), `line`, `takes` (`{skills, mcp}`, whether its line takes attached items of each kind),
  `skills` and `mcp`, the names attached to it; supervisors first, the oldest first, then agents by name. `skills`
  and `mcp` list what may be attached, each `name`, `title` (or null), `titles` by locale and `origin`, `own` or
  `installed`.
- **A change** answers the holder as the listing answers it.
- **Refusals:** a non-empty list of a kind the holder's line takes none of is 409 `line-takes-none`, naming the kind;
  a holder or an item the account does not hold is 404 `not-found`; a holder of another account is 403 `forbidden`;
  a holder kind other than `supervisor` and `agent` is 400.

### assignments and jobs

| Method | Path | Does |
|---|---|---|
| GET | `/assignments` | Assignments, by holder, repository or state. |
| POST | `/assignments` | Assign an item to a repository and the role it runs as, for the harness holding it, and hold it until its job starts and ends, the harness releases it, or the session its holder names ends; no clock ends a hold. |
| GET | `/assignments/{assignmentId}` | One assignment. |
| PATCH | `/assignments/{assignmentId}` | Release an assignment. |
| POST | `/borrowings` | Lend a running job a checkout of another repository on its own machine, put on the job's branch and held in the job's name until the job gives its checkout up; with `wait`, wait for one to come free. |
| POST | `/work-done` | Say, from a running job, that the step its send works is done, naming the checks owed once the change is live and, from the investigation, the parts the work divides into: kept with where each checkout the job holds stands for the send's end to take, and refused while a checkout holds files no commit took. |
| GET | `/jobs` | Jobs newest first: by state or running, by item, room, repository, role or holder. |
| POST | `/jobs` | Run an item in its repository: the harness hands over the item's content and the lease it holds, and agency launches the first stage, as the scout, once a seat of that role, a checkout and a checkout of every other repository its `repositories` label names are free; each later stage takes its own role's seat as its send goes out, and the job is never refused for quota, it waits. With `resume` it takes the item's job that stopped past its first stage up again from the stage it stopped at, as the supervisor's own call. |
| GET | `/jobs/{jobId}` | One job and what its send spent, `usage`. |
| PATCH | `/jobs/{jobId}` | End a job with its outcome, or stop it, its send asked to end first; its assignment is released and its slot given back. |
| GET | `/jobs/{jobId}/prompt` | The prompt the job was launched with. |
| GET | `/jobs/{jobId}/carried` | `carried`, whether the job pipeline carries a send of the job now. |
| POST | `/job-hooks` | Ask the job pipeline at one of its hook points, `point` with its `ask`; answered `answer`. Refused `not-found` for a point the pipeline does not answer and `service-unavailable` where the process holds no pipeline. |
| POST | `/jobs/{jobId}/words` | Say words to a job that is starting, running or reviewing: into the send it works now, or kept for its next send. |
| POST | `/item-filings` | File an item in the job service as a supervisor asks: its goal and where it says one its background, the messages the request names as the item's conversation, the room it was asked in as the item's `scope` unless a queue's owner answers a queue and scope of its own, the repository it names as its `assigneeName`, `ordered-by` its own name where it is a supervisor, the account its supervisor is filed under as its `account`, and raised as that person's own word, so it opens at once. |
| POST | `/item-rewrites` | Put a further instruction on an item filed already: its background and goal rewritten, the messages the request names added to its conversation, and the steps the work has not begun written again, in one save of the job service's; answers what the item says now and what the orderer owes itself as a judgement. |
| POST | `/job-stops` | Stop a job, by its id or by its item, as a supervisor asks. |
| POST | `/job-moves` | Change the seat one stage of a starting, running or reviewing job runs on, by the job's id or by its item, as a supervisor asks. |
| POST | `/job-reviews` | Examine a job's report under review, as a supervisor asks: ask the worker, send the work back, pass the check due, or put the work to the owner. |
| POST | `/overrun-closings` | Close an overrun a supervisor was warned of: what it found, the cause, what it did and the evidence. |
| POST | `/jobs/{jobId}/owner-pass` | The owner passes the stage of a job under review himself, from the console, as its orderer would; a pass at the last stage hands the job its close. |
| GET | `/items/{itemId}/workspace` | An item's workspace: its job branch in every repository it stands in, the item's jobs, its branch's clashes with main and its overlaps with other live items (`docs/worker-slots.md`, 「An item's workspace」). |
| POST | `/items/{itemId}/workspace/clean` | Clean an item's workspace once no job of it is at work; refused `job-at-work` before. |
| GET | `/workspace-overlaps` | The files two live items change alike in one repository, with those whose merge would clash, and each branch's clash with main. |
| POST | `/pane-deaths` | A head pane died: `agent` is the key its head stands under (`docs/agent-control.md`, 「A place's key」); where it is a checkout's, every job that checkout is running ends failed with the exit `code` and the `last` stderr line as its report, and a supervisor's head ends no job. |

The list answers the newest jobs first, `limit` of them (50 where it names none, at most 500), and pages by a
job's id as the runs' list does: with `before`, the jobs before that id; with `after`, the jobs after it nearest
to it; `more` says whether more lie beyond the page in the direction it was asked. It narrows by `state`, one
state or several comma-separated; by `running`, `true` the jobs starting, running or reviewing and `false` every other;
by `itemId`; by `roomId`; by `repositoryName`, the jobs in any checkout of that repository; by `workerName`,
the jobs in that one checkout; by `roleName`; and by `holderName`, every filter named holding at once. A query
naming anything else, or a value that does not read as its filter's kind, is refused 400.

- **A job names why its send last ended short** as `endCause`, a code: the engine's error kind its send ended on
  (`rate_limit`, `overloaded`, `billing_error`, `authentication_error` and the like, as the engine names it), or
  `loop` for a job stopped for making the same call again and again (`docs/agent-control.md`, 「A call made again
  and again is told in the send」); none where its sends ended as they should. The job's end tells it to the
  orderer in a line of its own.
- **A job names the supervisor that ordered it** as `orderedBy`: the one its item's `ordered-by` label names,
  else the supervisor of the item's account (`docs/agent-control.md`, 「Words for a running job」); none where
  neither yields one.
- **A job names the job it took up again** as `resumedFrom`, the id of the job a launch with `resume` went on
  from (「A supervisor resumes a stopped job」 below); none for a job launched from its first
  stage.
- **A job's `state` is one of five,** and every route that answers a job — the list, one job, a launch, a
  change, a stop and a review — answers whichever it stands in: `starting`, launched and its send not yet
  going; `running`, a send of its work going; `reviewing`, its send answered and its report under the
  orderer's review (`docs/job-review.md`); `ended`, finished with its outcome; and `stopped`, cut short by a stop,
  a bound or the loss of what ran it. `PATCH /jobs/{jobId}` takes only the two that end a job, `ended` and
  `stopped`, and refuses any other 400.

- **A job names the agent that does its work** as `agentName`, the agent the stage under way runs on: the one
  the item's `agent-<stage>` or `agent` label names, or the one its launch or stage took for its `model-<stage>`
  or `model` label, or a free agent of the stage's role where the item names neither; none for a job launched
  before items named one. Its log's lines stand under the checkout the send runs in, and each stage's report
  names the agent it ran on (`docs/run-records.md`, 「Agent log」).
- **A job and an assignment name where they run twice:** `workerName`, the checkout — the repository's base,
  a support checkout or a checkout on a node — and `repositoryName`, the repository that checkout is of, or
  null for a checkout no repository holds any longer. `GET /assignments` narrows by `repositoryName` and by
  `workerName` alike.

- **`POST /assignments` names the repository by its `assigneeName`,** exactly as `GET /repositories` lists it,
  or a checkout of one: an assignee no repository holds a checkout by is refused 422 `unknown-repository`,
  naming the assignee and, where they are few, the repositories' names, else pointing at `GET /repositories`;
  a repository of another side than its holder's — the account of the supervisor or the seat the holder is
  (「repositories」, 「A repository takes the work of its own side alone」) — is refused 403
  `foreign-repository`, nothing held. A repository on this machine answers 201 with a support checkout nothing
  holds — the holder's own last free slot of it, else its lowest-numbered free one — recorded where it was not
  (`docs/worker-slots.md`, 「A checkout for every launch」), and refuses only 422 `machine-room-held` where the
  machine has no room — its own readings beside any launcher's notice of launches held, the one reading the queue
  asks the same question of — its sentence naming each reason, and refuses 422 `test-line-held` where the testbed's
  line or the gap between starts holds new jobs (`docs/agent-control.md`, 「A launch waits for the test line」; a
  `GET /launch-room` judges neither); an item whose sent labels carry `start-now=true` is held by memory and disk
  alone; which
  agent carries the job is the launch's to judge (`POST /jobs`). An assignee naming one
  checkout takes that one, and a repository whose base stands on a work node the first of its free checkouts,
  each refused 422 `checkout-held` where nothing is free, naming what it holds. A checkout is held now while
  an assignment of it is `held` or `running` or a job is in it, `starting`, `running` or `reviewing`; the
  queue's standing and the ordered take count a checkout free by the same
  reading (`docs/agent-control.md`, 「A free seat asks for the top item of its place」).
- **An assignment naming no `assigneeName` goes where its item goes,** never to a checkout of another
  repository: the `assigneeName` of the `item` it hands over, else the item's `assigneeName` as the job
  service answers it by `itemId`, and the repository marked `host` for an item naming no repository. A job
  service that cannot be read is 502 `upstream-failed`, and nothing is held; an item naming no repository
  where no repository is marked `host` adds the policy's host repository with no directory, marks it and files it
  under the holder's account (`docs/worker-slots.md`, 「Host work」), and is refused 422 `no-host-repository`, its
  sentence naming the change that marks one, only where that name stands on an unmarked row or the holder is of no
  account.
- **A repository's earlier name answers as its name** (`docs/policy.md`, 「The renames」): an assignee, an item's
  `assigneeName`, a `{repositoryName}` or the `repositoryName` or `workerName` a list of assignments or jobs is
  narrowed by, naming the name a repository or its checkout stood under before a rename, is taken as the name
  it has now, so an item, a job or a call made before the rename still reaches it. A name a repository or a
  checkout stands under now is always taken as itself.
- **An ask for the same item by the same holder answers its standing hold,** 200 with that assignment
  instead of a second checkout, so a lost answer asked again holds nothing more. An ask naming another worker
  or role releases the standing hold first. A hold the harness will not run is released by
  `PATCH /assignments/{assignmentId}` with `state` `released`, which is the harness's `release_worker`.
- **An item is held on one checkout at a time.** An ask for an item releases first every `held` assignment of
  it another holder left, and a `held` assignment of an item that a newer assignment of the same item follows,
  under any holder, is released before anything reads the assignments, so a hold left under a name no session
  ends with goes once its item is asked for again. A job's own loan, below, is no assignment of its item in
  this sense, on either side.
- **A hold named for a session ends with it.** An assignment held under a session's id, or under the agent's
  own name where it keeps one session across its rooms, is released when that session ends — by its end
  route, by a supervisor reset that takes it, or by a send its guard cut — unless a `starting` or `running`
  job owns it. So a hold a send took and never started its job for does not outlive the session. An
  assignment a job runs on is the job's: its end releases it.
- **A job's own loan of a checkout is an assignment held in its name,** its `holderName` `job:<jobId>`
  (`docs/worker-slots.md`, 「A checkout lent to a job」). No job starts on it. Once that job gives its checkout
  up — ended, stopped, failed, or its review paused — any read of the assignments gives the loan back: parked
  onto the job's branch first on this machine, reading held until it is released (`docs/worker-slots.md`,
  「Loans across a job's review」).
- **A launch lends the repositories its item names.** `POST /jobs` reads the `item`'s label `repositories`,
  repository names comma-separated, and keeps the names other than the job's own repository on the job; they
  are held fixed on the lease with the launch's other labels (below). It refuses, nothing written: a name no
  repository holds 422 `unknown-repository`; a repository with no checkout on the machine the job's checkout
  stands on 422 `no-checkout-here`; more checkouts than `job_checkouts_most` (`policy/workers.toml`), the
  job's own among them, 422 `too-many-checkouts`; and a repository, the job's own or one it lends, of another
  side than its holder's 403 `foreign-repository`. Before the job's first send a checkout of each is lent
  together, the job waiting `starting` with its `heldFor` naming them while any has none to give, and its
  prompt opens with each lent repository, its path and its branch (`docs/worker-slots.md`, 「A checkout lent
  to a job」). A checkout that cannot be put on the job's branch fails the job with what git said.
- **`POST /borrowings` lends a job a checkout,** the route under `bmo job borrow` (`docs/worker-slots.md`,
  「A job writes only in its own checkout」). Its body names the job by `runName`, the run it works in, the
  repository by `repositoryName`, and `wait`, true to wait for a checkout rather than be refused for none.
  - **Who may ask:** the control token's holder or a unit's key the door takes, for any running job, or the job's own program by its session
    token: a record whose holder is not the checkout the job runs in is refused 403 `not-this-job`.
  - **What it takes:** a checkout of the repository on the machine the job's own checkout stands on, chosen as
    every loan is — the one standing on the job's branch where one does, else the lowest-numbered support
    checkout nothing holds, recorded where it was not and bounded by the machine's room alone, or for a
    repository whose base stands on a work node a free checkout there — held as the assignment `job:<jobId>` for
    the job's item. A support checkout not made yet is made before the answer, as a launch makes it; one that cannot be made lets the loan go and is
    refused 500 `checkout-not-made`, saying why. The checkout is then put on the job's branch; one that cannot
    be is given back and refused 500 `checkout-not-placed`, with what git said. It answers 201 with
    `workerName`, `cwd` and the assignment's `assignmentId`, or 200 with the loan the job already holds, asked
    again.
  - **What it refuses:** a run no starting or running job works in 404 `no-job`; a repository of another side
    than the job's holder's 403 `foreign-repository`; the job's own repository 422 `own-repository`; a
    repository with no checkout on that machine 422 `no-checkout-here`; a loan that would
    take the job past `job_checkouts_most` 422 `too-many-checkouts`; 422 `machine-room-held` where the
    machine's room holds it, naming each reason; and 422 `checkout-held` where every checkout of a
    repository on a work node there is at work, or the checkout standing on the job's branch is, naming them.
  - **With `wait`,** a repository with no checkout to give holds the ask, looking again whenever a job or an
    assignment changes, for at most `borrow_wait_seconds` (`policy/workers.toml`), and answers 201 once one is
    lent, or 202 with `still-waiting` as its `code` and the sentence naming what holds every checkout, for the
    verb to ask again. Every other refusal stands as above.
- **`POST /work-done` keeps a running job's word that the step its send works is done,** the route under `bmo job
  done` (`docs/job-review.md`, 「The worker's word that the work is done」). Its body names the job by `runName`, the
  run it works in, `liveChecks`, the checks owed once the change is live, each a sentence, at most
  `live_checks_most` of at most `live_check_chars` characters (`policy/job-review.toml`), and `parts`, the parts
  the investigation divides the work into, each a sentence, at most `parts_most` of at most `part_chars`
  characters, `partRepositories`, the repository each part is meant for in the order of `parts`, empty or as many as
  `parts` and each one a repository agency knows, else 400 `bad-request`, and `blocked`, the word that work is left which only the supervisor can unblock, naming what blocks
  it and the answer needed, given with no check, no part and no result and never empty, else 400 `bad-request`, `results`, the files made for whoever asked for the work, each its `path` on the job's machine, its `name` and its `sha256`, at most `results_most` of them, and `didPart`, the number counted from 1 of the part the send carried out, which a send handed one part of several must name, else 409 `not-this-part`, and a send handed none must not, else 409 `no-part` (`docs/job-review.md`, 「Parts」), and `changes`, the code files an investigation's steps change, each its `repository` and its `path` from that repository's root. The answer's `changes` holds what was kept of an investigation's word, empty where it named none, and is absent for any other word. Files named at any other stage are refused 409 `not-investigation`, a repository agency does not know 400 `bad-request`, and an investigation naming none is not refused: it is noted once on the item.
- **A job waits for an earlier job that changes the same files.** An item's files are the ones its investigation
  named beside the ones its branch changes, without the paths the settings row `same_files_passed` (else the
  policy's) passes over; an item planned from another's investigation (`plan-from`) that named none takes that
  one's. Before its first implementation a job waits for every job at work, or merge still open, that began its own
  and shares a file, and for those waiting beside it that stand before it in the queue's order, until their change
  is merged. It does not wait for a job that waits for it, and an item labelled `start-now=true` waits for nothing.
  The job holds no seat meanwhile, and as the wait ends its checkouts are brought forward to their main. A
  `plan-from` item is not launched while it would wait: `POST /jobs` refuses it 409 `same-files`, and the queue
  asks about it once it is free. A value that cannot be read holds nothing as a job comes to its implementation; a wait already standing that
  cannot be judged anew stands until a later pass. The queue's minute pass judges every
  wait anew, and tells the testbed (`bmo-testbed ahead`) the checkouts of the jobs that are waited for.
  - **Who may say it:** the control token's holder or a unit's key the door takes, for any running job, or the job's own program by its session
    token: a record whose holder is not the checkout the job runs in is refused 403 `not-this-job`, and a run no
    starting or running job works in 404 `no-job`. The run's owner must edit the job's holder, or the agent its
    send works on where the holder is no longer registered (`docs/account-isolation.md`, 「Relations」).
  - **What it keeps:** where each checkout the job holds stands, beside the checks, for the send's end to take; a
    checkout holding files no commit took refuses it 409 `uncommitted`, naming them, a work check that fails
    refuses it 409 `checks-failed` with the words of each failed check and one whose main or record cannot be read
    503 `checks-unread` (`docs/job-review.md`, 「The worker's word that the work is done」), and a check named in the
    close's send 422 `close-names-no-check`. The checks go under the words wherever they are told to the orderer;
    where the stage ran on unexamined or agency's own review passed the words, they are kept on the job, each
    stage's latest whole word standing, ride its final report and are named on its end's order
    (`docs/job-review.md`, 「A stage that is not examined runs on」). The parts are the
    investigation's alone: a word naming them at any other stage is refused 409 `not-investigation`, and an
    empty part or a part named twice 400 `bad-request`. `blocked` is taken at every stage, a part's with
    no `didPart`; the send's end then puts a question to the supervisor, and the job waits for the answer
    (`docs/job-review.md`, 「Stages」 and 「The owner's word」).
  - **Changed files:** `changes` is the investigation's alone: a word naming them at any other stage is refused
    409 `not-investigation`, and a repository agency does not know 400 `bad-request`. A word naming none is kept.
  - **Result files:** each `sha256` is 64 hexadecimal digits, else 400 `bad-request`, and each `path` stands inside a
    checkout the job holds or inside the item's folder of one of those checkouts' workbenches, else 422
    `result-outside`. The name and SHA-256 are kept on the job once the word is kept, added to those of earlier words,
    each content once; `GET /jobs` answers them as `results`.
    It answers 201 with `jobId`, `heads`, each checkout's repository and commit, `liveChecks`, `parts` and `results`. On the
    verification stage the word is the verifier's ruling that the result passes; leaving it unsaid fails the stage
    and hands the implementation of that part the work again (`docs/job-review.md`, 「Stages」 and 「Parts」).
- **An assignment's role names the seat that offers its item.** `POST /assignments` takes `roleName`, a role the
  store holds, `worker` where it names none, and refuses another 422 `unknown-role`; an assignment answers it as
  `roleName`. A job's stages run as the plan's roles, the scout, the coder and the verifier
  (`policy/job-review.toml`), and its own `roleName` is the role of the stage under way; where the investigation
  divided the work, each part's implementation runs as the coder and the one verification after them as the
  verifier (`docs/job-review.md`, 「Parts」). Each stage's run holds a
  slot of that role keyed by the checkout, goes out on the stage's model, the repository's pin or the road of an
  agent of that role (「A job goes out on the road of an agent of its role」 below), in a session of that role's
  started for each send and ended with it, and resumes the session the role keeps at that checkout on that
  provider and model where it keeps one (「sessions」 above; `docs/role-slots.md`, 「The line」).

A job's `itemId` and `leaseId` are the harness's references, kept as given. The harness reads the job's
progress, questions and outcome from its fields and events, and reports and closes the item in the job
service.

- **A running job keeps its item's lease, whoever launched it.** While a job is `starting`, `running` or
  `reviewing`,
  agency renews its item's lease in the job service on the harness's behalf on its own clock
  (`policy/job-leases.toml`), so the lease holds however long the job runs and whether or not the harness
  that took it still stands — its session replaced, its plugin restarted, agency itself restarted under the
  job. A lease the job service no longer holds, run out before a renewal reached it, is taken again on the
  same item for the same holder and assignee, and the job keeps the new lease's id, which its end keeps or
  gives back as below. An item another holder leased meanwhile, or one no longer open — held, dropped or
  merged — is left as it stands, said in agency's log and told once to the item's orderer
  (`item-moved-under-job`, `docs/agent-control.md`, 「An item's change is told to its orderer」). The harness
  may renew the lease as well; a renewal of either holds it. Agency keeps no job store; the calls it makes
  there are the ones a job's end states below, the filing of an item, and the reads 「Calls agency makes」
  names.
- **A running job's lease holds fixed what its launch read** (`docs/repositories.md`, 「An agent an item
  names」): as the job is written, and with every renewal and every lease taken again while it is `starting`,
  `running` or `reviewing`, agency sets the lease's `frozen` in the job service to the item's labels `agent`,
  `role`, `model` and `repositories` and its fields `assigneeName` and `scope`, with the reason naming the job and the agent it
  runs on, so the job service refuses a change of any of them while the job runs. A renewal of a lease whose
  job has ended sets `frozen` to null, so what the item's next launch reads is changed freely. A lease the
  job service could not be asked to hold is said in agency's log, and the next pass asks again. The owner's move
  of a stage's seat (`POST /job-moves`) is the one change it lets through: for that write the renewal leaves that
  stage's `agent-<stage>` and `model-<stage>` out of `frozen`, the item's labels are merged with `PATCH /items`,
  and the lease is renewed again with every key held.


- **The room and the messages a filing or a rewrite speaks of are read off the calling program's own run record.**
  `POST /item-filings` and `POST /item-rewrites` each take, beside the `agentName`, a `room` and `messages`: the room
  of the turn that calls and the numbers of the messages the call answers, which the calling tool reads off the
  run standing in the place its program stands in, from the messages the run holds, those it started on and those
  pushed into it since: the ones the model names in `answering`, earlier messages among them (a filing's may be
  another room's, all of one room), else the run's one, or none where the call says `answersNone`. A filing also takes the `session` that files, read off that
  run, `named`, true where the model named the messages itself, `askedIn`, the room the model names as the one the
  item was asked in, and `separate`, the filer's word that the work is
  other than what was filed already. A room's own program and the supervisor's main program each
  stand in a place of their own (`docs/supervisors.md`, 「A room with a program of its own」), so the turn's room one sends
  is its own, and a run that answers no room carries neither. The stops, moves and reviews and a
  `POST /jobs` with `resume` ask nothing of what the program is handling now.

- **The label `start-now=true` is a supervisor's to set:** a filing that carries it under an `agentName` naming no
  supervisor is refused 403 `start-now-supervisors`, nothing raised, so no job labels what it files.
- **An item a supervisor files goes through agency,** `POST /item-filings`, so what the item says of where it
  was asked and who asked is agency's reading of the messages the request names rather than anything the model
  writes. It takes the
  `agentName` its harness plugin was started for — never one the model names — and the item's `title`, its `goal`
  and, where there is more to the work than the goal holds, its `background`, what the filer already `found` of
  the work, with its `queueName`, and where they
  apply `repository`, `project`, `priority`, `assigneeName`, `requesterName` and `labels`, and raises it in the job service
  (`POST /items`) on the chat's own caller token where the deployment names one:
  - **an item says three things of itself, and agency writes the one of them the request names.** `goal` is what the
    work is to reach, in the language the person who asked wrote in, and is required; `background` says what stands
    around that work; `conversation` holds the words the item was asked in, each with who said it and when
    (bmo-job's `docs/api.md`, Items, 「Its three texts」). Where the call names no conversation, agency writes the
    messages the request names: the numbers `messages` carries are read at the receiver
    (`GET /rooms/{roomId}/messages/{messageId}`, on the receiver address and token the outbox is sent at, `docs/agent-control.md`, 「An item's change is told to its orderer」) and each becomes one
    piece `messageId`, `speakerName` (the agent an answer stands under where the receiver archived it itself, else
    the sender's own name), `at` and `text`, in the order they were said; a message whose words the record cleared
    carries no piece. Nothing writes an item's `brief` any more, and a filing naming one is refused 400 with the
    goal's name, so a filer on the old shape is told what to write rather than filing words no worker reads. What
    the goal is not is said once, in the steps: a goal holds no step, no file name and no repository;
  - **the room an item was asked in is the one that holds its words,** not the room of the turn that files. Where
    the filing names `messages` or `askedIn`, the receiver says which rooms hold them
    (`GET /supervisors/{supervisorName}/asked-rooms`): one room is the room asked in; none is 422
    `unknown-message`, or `unknown-room` for an `askedIn` with no message; several are 422 `room-ambiguous`,
    naming them for `askedIn`; a receiver that is not there or does not answer is 502 `upstream-failed`. Each
    refusal raises nothing. A filing naming neither was asked in no room, save that a supervisor bound to one
    room files for that room. A filing asked in no room that names no repository and no `project`, from a turn
    whose room's owner has a queue, is 422 `project-unnamed`, naming `project`;
  - **words agency could not read are said, and the filing goes on.** Where the request names no messages,
    or the receiver does not answer them, the item is raised with an empty conversation, the answer
    says why (`wordsRefused`) and shows the one piece the item was raised from — the filing itself, under the
    filing supervisor's name at the moment of the filing (`raisedFrom`) — so what stands behind the empty list is
    seen; none of that piece is written into the item. `conversation` answers the pieces as the item now holds them;
  - **a number the model named is one the room holds.** Where `named` is true and the receiver holds no such message
    in the room asked in, the call is refused 422 `unknown-message` and nothing is raised; a message the run held
    and the model did not name is passed over;
  - **one request is filed once.** The route writes the labels `asked-messages`, the room asked in and the message
    numbers as `<room>:<number>,…` on an item of a room, and `asked-session`, the session that filed, and drops a caller's
    values of both. Under one lock held until the item is raised, it reads the unfinished items (`draft`, `open`,
    `leased`, `held`) the filing supervisor ordered and refuses 409 `already-filed`, naming the item's number and
    title, where one of the same room answers a message the request answers, or, for a request answering none, one
    was filed for that room by another session within the last two hours; for a request asked in no room, one
    another session filed within those two hours with the same `queueName` and `assigneeName`. `separate` true files it all the same.
    Items that cannot be read are 502 `upstream-failed`, nothing raised;
  - **an item placed in another room's queue carries no words of the room it was asked in.** Where the queue's
    owner answers `placed` (「Hook points」, `room-queue`), the messages named and a `conversation` handed over
    are neither read nor written, since the queue's readers need not be that room's: `wordsRefused` says why,
    `placed` answers the owner's sentence, and the item carries the label `asked-in`, the room asked in.
    Where the owner also answers `toldWhereAsked`, the item carries the label `told-in` with the same room, and is
    told there rather than in its queue's room. The filing route alone writes these labels, and a caller's values
    of them are dropped. `project`, a project's id or
    `none`, chooses the queue's owner. An item asked in no room carries none of `asked-messages`, `asked-in` and
    `told-in`;
  - its `scope` is the room asked in, none where no room asked, unless a queue's owner answers a queue and
    scope of its own (「Hook points」, `room-queue`), which then stand in place of the call's `queueName` and the
    room;
  - `repository` names the repository the work is in, one the store holds (`GET /repositories`), and is
    written as the item's `assigneeName`, the one field a launch reads for where an item goes
    (`POST /assignments`), so the item is taken only in that repository's checkout; a repository the store
    does not hold is 422 `unknown-repository`, and a call naming an `assigneeName` other than its
    `repository` is 400 `bad-request`. An item for work in no repository, host work, names none and goes to
    whichever worker its launch names;
  - a label `repositories` names the repositories a change reaching two or more of them is lent at its launch
    (「A launch lends the repositories its item names」 above), each one the store holds, refused 422
    `unknown-repository` otherwise, and no more than `job_checkouts_most` with the item's own repository among
    them, refused 422 `too-many-checkouts`;
  - the repository and every repository the label names stand on the filing supervisor's side
    (「repositories」, 「A repository takes the work of its own side alone」); one of another side is refused
    403 `foreign-repository`, nothing filed;
  - it is the item of the account the filing supervisor is filed under, where it is filed under one: the job
    service's `account`, whose `owner` relation the job service writes in the account service, and the label
    `account` beside it, any `account` the call names let go, so a person's console reads the items their own
    supervisors filed as theirs (bmo-web's `docs/web.md`, the TODO panel's section); an item of a supervisor of the
    platform's carries neither;
  - it is raised as that person's own word, `Acting-Account` naming the account the supervisor is filed under
    (bmo-job's `docs/api.md`, 「Access」), so the job service opens it at once;
  - its labels gain `ordered-by`, the name of the supervisor that filed it, and lose any `ordered-by` the call
    names; an item filed by an agent that is no supervisor carries none. So the item itself says whose work it
    is: a notice told of the item, in the room several supervisors answer, is spoken by the one that ordered the
    work (bmo-job's `docs/cli.md`, 「`bmo-job job ask`」);
  - **it names its agent, or a model and a role** (`docs/repositories.md`, 「An agent an item names」): a call
    whose `agent` and `model` labels are both missing, empty or `auto` is refused 409 `agent-unnamed`, nothing
    filed, its sentence listing the agents of the role it would run as — its `role` label's, else the role a
    job runs as —, each with its road and whether it is free or carries a run, and asking the supervisor to
    name one from what it has learned; an agent the agency does not register, by its key or by a label among the
    seats the filing supervisor's launch may take, is refused 422 `unknown-agent`, one on a seat that launch may
    not take 422 `seat-refused`, and a label two of those seats read alike 422 `agent-ambiguous`;
    a call naming a model and no agent is filed only where that role holds an agent switched on, of the
    filing supervisor's account, whose road runs the model, and is otherwise refused 422 `no-candidate`,
    nothing filed, its sentence naming the role, the model and the role's agents with their roads, and the
    agents on the model it may not take with why (`docs/repositories.md`, 「An agent an item names」);
  It answers 201 with the item's `id`, `state`, `scope` and `labels`, as the job service answered them, with its
  `conversation` as written, the `raisedFrom` piece and the `wordsRefused` sentence above. The
  job service's refusal of the item itself, a 4xx, keeps its status and its code with its sentence, a label
  naming what agency does not hold among them (422 `label_value_unknown`, `docs/agent-control.md`, 「A label
  agency does not hold is refused as it is set」); any other refusal of the job service's is 502
  `upstream-failed` with its sentence.

- **A further instruction on an item filed already is one rewrite,** `POST /item-rewrites` (bmo-job's `docs/api.md`,
  Items, 「Its three texts」). It takes the `agentName` its harness plugin was started for, never one the model
  names; `itemId`; `room` and `messages` as a filing gives them; `background`, `goal` and `found` where the
  instruction moves them; `conversation`, the pieces this
  instruction adds, each as a filing gives them; `removing`, the entries it takes out of the conversation that
  stood, each `{messageId, at?}`, handed to the job service as named; and `named`, true where the model named the
  messages itself. A field the call leaves out stands as it stands, and a call naming
  no word of its own and no entry to take out is 400 `bad-request`, which would change nothing.
  - **a number the model named is one the room holds,** as for a filing: 422 `unknown-message`, nothing saved;
  - **the words the instruction was said in are added as they were said.** Where the call names no conversation, the
    messages the request names are read as a filing reads them and stand behind the conversation that stood;
  - **a message the model did not name is added only from the item's own room.** Where `named` is not true, the
    request's `room` must be the item's (`roomId`, else the room its `scope` names) or a room linked to it (the
    receiver's `GET /rooms/{roomId}/program-room`). Otherwise, for an item with no room and where the link cannot be
    read too, the messages are not added, the rest is saved and `wordsRefused` says why, telling the model to name a
    message in `answering` where it is the one that asked;
  - **one save writes the words.** agency asks the job service once (`POST /items/{itemId}/rewrites`). A background, goal or found the rewrite
    writes over becomes one row of its rewrites there, answered at that route alone and on no read a job is launched
    from: no work is ever told the goal it worked before this one. The entries `removing` takes out are kept nowhere;
  - **the answer is what the item says now, and the judgement its orderer owes itself.** `item`, `title`, `goal`,
    `background`, `found` and `conversation` answer the item as the save left it, `plan` is `ItemPlanned` as it now stands
    and `runningWork` is `run-to-end` where the item stood leased before the save, which is the save saying it
    stopped nothing. `owes` is the rule read before anything else is moved: the stage under way stands and is
    carried to its end unless the instruction makes that stage's own step wrong, and only then is the job stopped
    (`agency/stop_job`); work the instruction adds beyond the step under
    way is written behind the work as steps, or is its own item; and where the goal as it now stands cannot hold
    what was asked without turning it into a different work, that work is filed as a new item rather than folded
    into a longer goal;
  - the job service is asked as the supervisors' caller, as a plan is (agency's key, the token
    `BMO_JOB_CHAT_TOKEN` behind it), and its refusal
    keeps its status, its code and its sentence with nothing moved: 400 `bad-request` for a word left blank or a
    plan naming no step for its mark, 403 `steps-supervisor` where the item's work runs and the caller does not
    supervise it, 409 `conflict` for an item that has ended or a step the work reached, and any other failure 502
    `upstream-failed`.

- **A supervisor stops a job,** `POST /job-stops`. It takes the `agentName` its harness
  plugin was started for, never one the model names; exactly one of `jobId`, the job, and `itemId`, the item
  whose `starting` or `running` job it stops; and `reason`, a short line that becomes the job's report:
  - an item with no job `starting` or `running` is 404 `no-job`, and a job already ended or stopped 409.
  The stop is the one below, and its answer is that stop's.

- **A supervisor moves a job's stage to another seat,** `POST /job-moves`. It takes the
  `agentName` its harness plugin was started for; exactly one of `jobId` and `itemId`, the item whose `starting`,
  `running` or `reviewing` job it moves; `stage`, a key of the job's plan (`investigation`, `implementation` or
  `verification`), the stage under way where left out; and exactly one of `agent`, a key or label of an agent, and
  `model`. No failure of a seat or
  road moves a stage; a seat that is gone, an agent deleted or switched off, does, and so does the wait of a stage
  that is not pinned for an agent another job holds (`docs/job-review.md`, 「A stage moved to another seat」).
  - an item with no live job is 404 `no-job`, a job already ended 409, and a job that kept no stage seats from its
    launch, or whose kept seats cannot be read, 409 `no-seats`;
  - a job whose branches are running (`docs/job-review.md`, 「Stages」) is 409 `branches-under-way` until they join;
  - a stage the job has passed, or any stage once it stands at its final report, is 409 `stage-passed`; the
    `implementation` key stands for the implementation of every part, so it is taken while any part's is still
    to run;
  - the seat is judged as a launch judges one for the job's own account and place and the role the stage runs as
    (`docs/role-agents.md`, 「Which agent a run takes」): 422 `unknown-agent`, `seat-refused` or `agent-ambiguous`
    as a launch's; 422 `wrong-role` for an agent of another role than the stage's; 422 `agent-names-no-road` for
    an agent that follows a supervisor's road where the supervisor that ordered the job names none; 422
    `agent-elsewhere` for an agent standing on another node than the job's checkout; 422 `no-candidate` for a
    model no agent of the role that stands on the checkout's node runs; the job is left as it stood;
  - the job's record of its stages' seats is rewritten for that stage, and the item's `agent-<stage>` and
    `model-<stage>` labels with it, through the job service on the lease the job holds: the lease lets those two
    keys go for the write and holds them fixed again after it. The job service's refusal or failure of the write is
    502 `upstream-failed`, with the job as it stood. A deployment naming no job service writes the job alone;
  - it answers 200 with `JobMoved`: the job, the item, the stage's `stage` key and `role`, the `agent` or `model`
    it names now, the `previousAgent` and `previousModel` it named, and `underWay`, whether the stage is the one
    under way, and `runningWork`, `graceful-resume` where a send carrying the stage was cut at once. The call
    does not wait for that send: it answers as the send is cut, and the send's end hands the same stage back on
    the new seat (`docs/job-review.md`, 「A stage moved to another seat」, `docs/change-branches.md`). A stage not
    yet under way is asked on the new seat when it comes.

- **A supervisor resumes a stopped job,** `POST /jobs` with `resume` true, after the lease and
  `assign_worker` as any launch, so nothing resumes by itself: the queue's own take sends no `resume`. The call takes
  the `holderName` its harness plugin was started for:
  - the job taken up is the item's newest job that stopped, or ended without an answer, past its first stage, or
    that is past its verification without its close, whether it ended, stopped or failed there, with no job that
    ended with an answer after it; a job that stopped in the first stage is none, since launching from
    the first stage is no resume. An item with none is 409 `nothing-to-resume`, and nothing is written: the
    assignment stays `held`;
  - the launch is the same as any other, but its seat is the one the item's labels name now for the stage the
    job taken up stood at (the verification for one past it), so changing `agent-<stage>` or `model-<stage>` before the call moves the stage to
    another seat; the job's `resumedFrom` is that job's id and its review opens at that stage with the plan,
    the parts, the finding and the live checks that job kept; the stage's first send is given, under the words
    that it goes on, the sendings back the jobs it is resumed from left unmended — none to the stage the
    verifier rules on (`docs/job-review.md`, 「A stopped job resumed」).
  The answer is the new job's, 201.

- **A supervisor examines a job's report,** `POST /job-reviews` (`docs/job-review.md`). A job's send that
  ends answered does not end the job: its report is written onto the item's review in the job service, and where
  its stage is examined by the orderer the job stands `reviewing` and its orderer is told the check due now
  (`job-review`); with `ordererExamines` off agency examines the report itself (`docs/job-review.md`,
  「The checks」). Where the stage's step is not examined, its send ended with the mark that stage is asked for,
  and what its checkouts hold is that step's own committed work, no check comes due: the report stands on the
  record with no verdict beside it, the stage's task is `done`, and the next stage's send goes out in a new session
  of its own, or in the session of the part before it for a part directly after another, with nothing told to the
  orderer (`docs/job-review.md`, 「A stage that is not examined runs on」). The
  investigation and the implementation name no examiner, so a coder's report runs on to the verification with its
  own words and the change's diff beside it, and the orderer reads no report of the work's stages. The
  verification stage is ruled on by the verifier itself: a pass hands the close over, and a fail sends the
  implementation the work again, so no check on it reaches the orderer except at the review's ceiling. The call
  takes the `agentName` its harness plugin was started for, never one the model names; `jobId`; `action`, one of
  `ask`, `reject`, `pass` and `escalate`; `text`, the words the action hands on, required for every action but
  `pass`. A rejection sends the stage under way back whole.
  - a job that is not `reviewing` is 409 `not-reviewing`, and one naming no job 404 `no-job`;
  - `escalate` while the job's work was sent back fewer times than the review policy's ceiling is 409
    `escalation-early`, and every action while the owner's question on it waits is 409 `awaits-owner`;
  - a `pass` of the stage that holds the plan's last step, where the plan stands `open`, is 409 `plan-open`: its
    next steps are to be written, or the plan ended, and nothing of the review moves (`docs/job-review.md`,
    「Stages」);
  - the instruction a report check is told with carries the **bundle**: every step of the plan since the last one
    examined, each by its number with the report that step ended on and the commits standing in the repository it
    changes, one verdict settling them all; where the bundle is one step, its report is told alone, as it was
    before any step ran unexamined (`docs/job-review.md`, 「A bundle and its one verdict」); the entry a
    `pass` writes names the steps it let go;
  - a `pass` whose item's plan cannot be read, asked again as at the launch, is 502 `upstream-failed`, with
    nothing of the review moved — a plan that cannot be read is never read as the work's end;
  - it answers 200 with the move it made (`JobReviewed`): its `id`, `itemId` and the state the move left the job
    in, and `review`, its review's position as that one writing put it — `stage`, `stages` (how many there are),
    `round`, `check`, `rejections` and `question` as below — and nothing of its report, its steps or its spend,
    which the review's instruction told or a read of the job answers; a send the move asks for runs apart from the
    answer, as a launch does, so what that send brings back, or an end it came to, is told by the next instruction
    or by the job's own end and moves nothing of the answer already given.
  Every job answers `review`: `stages`, the steps it runs in order as its plan last stood, read again as each
  stage passes, a part's implementation and verification among them, empty for a job of one stage; `stageSeats`,
  each of those steps in the same order, each with the `role` it runs as and the `agent`, `provider` and `model`
  its own send went out on — `taken` says whether that send has settled its seat, and where the investigation
  divided the work `parts` says how many parts there are, and on each part's implementation `part` names the one
  it works and `partIndex` its place among them (`docs/job-review.md`, 「Stages」); a
  stage the job has not reached answers with the role its plan names and `taken` false, and the array is empty
  for a job of one stage; `stage`, the stage under way counted from 1, or null for the final report; `round`;
  `check`, the check due now, kept while a question of it is out and null while a work send runs or its
  examination has passed;
  `rejections`; `question`, the owner's question while the work waits on it, else null; and `parked`, whether
  the job gave its checkout up while that question waited.
- **A supervisor closes an overrun,** `POST /overrun-closings`, once it has read the records the warning
  names. It takes the `agentName` its harness plugin was started for; `overrunId`, the number the warning names;
  `found`, what was checked and found; `cause`, why the time went; `done`, one of `optimised`, `fixed`,
  `told-job`, `filed` and `left`; `evidence`, the records, times and counts that rests on; and for `filed`,
  `fixItem`, the item that mends it, with `separate` where needed.
  - an empty `found`, `cause` or `evidence`, another word in `done`, or `filed` naming no item that stands and
    is not finished, is 400 `bad-request`;
  - only a supervisor the overrun was told to and the platform owner's close it, another is 403 `forbidden`, and
    a supervisor bound to a room closes only what that room was told;
  - a number naming no overrun is 404 `no-overrun`, and one closed already 409 `conflict`;
  - `filed` while a fix for the same kind of overrun on the same repository is open under another number is 409
    `fix-already-filed`, naming that item, and is taken with `separate` for another cause.
  It answers 200 with `OverrunClosed`: `overrunId`, `done`, `fixItem` and `closedAt`.
- **A job is stopped by cutting its send at once.** `PATCH /jobs/{jobId}` with `state` `stopped` and
  `POST /job-stops` stop a job alike:
  - the reason, the `report` the stop names, is kept as the job's stop mark, and the job's run is cancelled:
    the cancellation the send's door reads in the run's program cuts the send at once with the surface's
    interrupt, working or resting, a send picked up across a restart included; no stop's words go in. An answer
    the send had finished before the stop landed (its closing line written, nothing of its round still going or
    coming) is the job's handoff, otherwise the handoff is written from the job's own record; either is noted on
    its item as above. A tool call blocked on a read or
    a write is stopped on the stop, and a send that has not ended within the stop's bound is likewise cut;
  - the answer waits for that send to end. The send's end writes the job
    `stopped`, outcome `stopped`, with the reason as its report, releases its assignment, gives its slot
    back, returns its lease and tells its room, so its slot and its checkout take the next launch as soon as
    the stop answers;
  - a job no send carries is written so at once, its assignment released and its slot given back alike, its
    handoff written from its run log.
  A job's end never writes over a job already ended or stopped.

- **A job that ends keeps its item's lease for the item's close.** A job written `ended` — its run
  finishing or failing, or the harness ending it — gives no lease back: the lease it held stands, and agency
  goes on renewing it on the same clock as a running job's, until the job service holds it no more. The
  item stays `leased` from the job's start through its close, never `open` between them: the requester
  writes the final report and moves the item to `done`, which ends the lease (the job service's 「States and
  moves」), or, where the item is not to close, gives that lease back itself, and the next renewal finds it
  gone and stops. A lease the job service no longer holds is not taken again for an ended job. An item the
  lease pass still finds leased `close_wait_seconds` (`policy/job-notices.toml`) after the pass that first found its job
  ended is owed to its orderer once for that lease and kept until the lease ends (`job-awaits-close`); while its
  commit waits for its repository's batch deployment, which the notice of that commit tells instead, the span is
  counted afresh, so it runs from the moment the commit goes live. Once a later job of the item is written,
  whatever its state, the lease is that job's: the earlier one's is neither renewed nor given back for it, its
  kept lease is let go, and its notice is taken back.
- **An item whose commit waits to go live stays leased while it waits.** Where the job's close handed a commit
  over, the item's labels say so (the job service's `docs/cli.md`, 「`bmo-job job close`」), and the requester
  does not move it to `done` at the job's end: it puts the commit live, and closes the item once the deployment
  ended live. A deployment that fails closes nothing and files nothing. Where a run that carried the commit ended
  without going live, the next lease pass gives the lease back and writes `deploy-failed` under the item's
  `wait-reason` label, so the item is open again and a free seat then asks about it as about any other open item
  (`docs/agent-control.md`, 「A free seat asks for the top item of its place」); its record of closes keeps the waiting
  entry. A run carried the commit where it is the repository's last one and was made at that commit or at one
  holding it; a run refused or not ended yet, a progress record that cannot be read and a repository with no
  checkout on this machine count as no failure.
- **A job's end takes back the merge permission it left unused.** Before its lease is kept or given back, the end
  reads the item's record of closes and moves every entry still `open` or `testing` out of it with one `POST
  /items/{itemId}/closes` per entry, under agency's ordinary job-service caller; an entry waiting for its batch
  deployment is left. A refused move is said in the job's log and never fails the end (`docs/job-review.md`,
  「The job's end」).
- **A job that is stopped gives its lease back.** A stop — the harness's or the owner's, or the pass below
  ending a job whose process went away — returns the item's lease to the job service as the end is written,
  so the item is open again for a rerun. Where a later job of the item is written, the lease is that job's
  and is not given back.
- **A job's end tells its item why it waits.** As the end is written, the reason is kept on the item under
  its `wait-reason` label, at this moment, on either road the end takes: `close-wait` where the job ended and
  the item is not closed, its close ending it, and `job-stopped` where the job ended any other way and the
  item went back to the queue for a rerun. The lease pass keeps `deploy-failed` there as it gives back the lease
  of an item whose deployment failed (above), and the console keeps `hold-released` when it takes an item off its
  hold. `GET /item-states` answers it as the `waitReason` of an item in the queue with
  no job of it under way, deriving the same reason of the item's last ended job where no label stands
  (「item states」 above).
- **A job's end reaches the room.** A job's answered send ends it only once its review has taken the
  work (`docs/job-review.md`, 「The job's end」); however a job ends, agency queues the job's report
  for the item's orderer through the receiver's `POST /instructions`: an order under the sort `job`
  in the orderer's room, naming the supervisor that ordered the item the orderer was found on, and
  carrying the item, the repository, the role, the outcome and the report, under the kind
  `job-ended:<item>` and the event `job-ended:#<item>`; an ended job's order names the lease that
  still stands on the item, which the close ends. The report goes whole only where no review
  examined it — a job stopped, failed or blocked; a job that ended `ended`, whose report its review
  passed and so told the orderer already, has its order name that report and the item it stands on
  instead, and the checks owed once its change is live where the job keeps any (`docs/job-review.md`,
  「The job's end」). Agency owes it in its outbox until the receiver
  takes it, and owes the end of a job whose notice a restart of agency cut off once the policy's
  grace has passed (`docs/agent-control.md`, 「An item's change is told to its orderer」); the
  receiver keeps the instruction until a send takes it, so a chat session being replaced when the
  job ended loses nothing. The supervisor reads the report and relays the job's end in a few lines
  in that room, as its own manual says, the report itself staying whole on the item. The orderer is
  the room the item is told in, its `told-in` label before its own room, else its parent's up the chain it was raised from, read from the job service
  (`docs/agent-control.md`, 「An item's change is told to its orderer」); where the job service cannot
  be read or the chain finds no room, the job's own `roomId` from the launch, which is the room bound
  to the item's scope, its `roomId`, else the one the harness hands over as the item's `scope`; and where none is found, the owner's private room, which is the
  room the receiver gives an instruction that names none. Where the item names no orderer or could not be read,
  the notice is spoken by the job's `orderedBy`. A job that ends `failed` or `blocked` in a room other than the private room of the account
  owning the ordering supervisor, and not bound to the item's scope, is also queued as an instruction in that
  account's private room, under the kind `job-failed:<item>`.

- **A job whose send goes on across agency's restart ends as its send does.** Its send is kept in flight
  while it goes, and the server that starts next picks it up (「sessions」 above): a send whose program's
  record holds its end, or comes to hold it, ends the job `ended` with the send's answer as its report,
  as its launch would have, its run closed, its assignment released, its slot given back, its lease kept for
  the item's close and its end told to the room. The pass below leaves a job whose send is kept in flight to
  it.
- **A job whose send had not gone out when agency restarted is launched again.** A job keeps the words of
  the send it carries until that send comes back from its session: its first prompt once it is composed, a send its review asks for as the review asks it, and the words a send carried onto the next road goes out
  with. A server that starts, after it has picked up the sends in flight and before the
  pass below, launches again every job this process does not carry and no send kept in flight names that is
  still `starting`, or that keeps the words of a send while it is `running` — waiting for a road or a slot, or
  between one road and the next — or `reviewing` with its review's send still taking its checkout back. Each goes out as its launch would have, on the road its walk answers
  now, from the words it keeps; a first prompt not yet composed is composed again, its review opened only
  once. Its slot request still waiting in the line is taken up again rather than asked anew, so the job
  keeps its place, and a seat it was let in on stays its own; a request asked on another road than the one
  the job now takes is cancelled and the job asks again. A job's send the pickup finds no program took is
  one such, its kept send let go. So is a job's send whose program the pickup finds gone with its round still
  open: it goes out again as a send its review asks for does, on the session that program was working in,
  its words behind the resume words (`docs/sessions.md`, 「A restart hands the session over」). A `running`
  job whose checkout stands on another machine is not launched again, since a send that went out there is no
  record this machine keeps.
- **A job left running with no live execution ends as stopped on the pass.** The process that ran it can
  go away with agency's own restart before the run writes its end, on a program that keeps no record the
  next server can read it from. On start, after the sends in flight are picked up, and on the reconcile
  pass that keeps the execution rows, a job still `starting` or `running` whose send is not kept in flight
  and that the start did not launch again is read against the records the store already keeps: an open execution row of its run's on its role's line begun at the job's start is a live
  execution, and an open run in the ledger is a live run. A job with neither — or whose run is already
  closed — ends as `stopped` with a report saying the process that ran it went away, its open run is closed,
  its assignment released, its slot given back, and its lease returned and its report told to the room
  through the same delivery as any other end. A job younger than the launch window is left for the next pass, and one whose checkout
  stands on another machine is left, since its execution is no record this machine keeps. A job with a live
  execution is left running, and so is one this process is still carrying — waiting for a road, or between
  one road and the next.
- **A job may carry an instruction,** `instruction`, beside its item or inside it — `repository`,
  `documents`, `sentences` and `checks`, every one required and none empty (`docs/worker-bench.md`, 「A
  small-model instruction」); one that lacks a field is refused 400 naming it. The job keeps it, answers
  it, and its prompt renders it under the item's title.
- **A job's prompt names its item under its title,** the item's number in one line that says to name it wherever a
  verb asks for the item, the close's `--item` and `bmo job stop-here` among them, so a job launched with no instruction
  still closes onto its item.
- **A job's prompt carries the item's goal,** under a heading of its own (`policy/job-prompt.toml`, `[texts]`):
  what its work is to reach, or the one text of an item raised before a goal was one of its fields. The
  investigation stage's send carries two words more of the item, each under its own heading: what stands around
  its work, and the words it was asked in. The stages after it are given the goal and the report of the stage
  before — each part's implementation the investigation's report, and the verification the last implementation's
  report with the investigation's report as the plan — and the verification the change's diff as well; the item's background and conversation reach no other
  stage (`docs/job-review.md`, 「The sends the review asks for」 and 「Parts」). No work order is written into a prompt, and the
  item's rewrites and notes reach no launch. A note the item gains while its job runs is carried to the job by the
  road below, never by its prompt; the report trailer every job is held to is no part of the prompt and stands in
  the run's cached prefix (`docs/launch-lines.md`).
- **Words and notes for a running job.** A job that is `starting`, `running` or `reviewing` takes words from
  outside it, and no word for it is lost (`docs/agent-control.md`, 「Words for a running job」):
  - **Who may say:** the owner, `by` naming `owner` or nothing, and the supervisor that asked for the run, the
    `askedBy` of the slot it runs on; for a job, the supervisor that ordered its item, whoever launched the job —
    a launch the ordered take carried out names its seat as the job's holder, and the seat ordered nothing
    (`docs/agent-control.md`, 「An item's change is told to its orderer」). A job whose item names no orderer stands
    as its holder. A run started with no slot is its caller's, whose sends that caller composes whole, so the
    owner alone may say words to it, whatever supervisor its start names as `askedBy`. Any other name is refused
    403 `not-the-sender`; the control port's own bearer is what stands behind a name.
  - **They are said to the job,** `POST /jobs/{jobId}/words`: it takes `WordsAsk`, answers
    `WordsSent` and holds the rules of who may say. A job that has ended answers 410 `run-ended`, and a job no row holds 404
    `unknown-job`.
  - **A note added to the job's item while it runs is one of them.** Agency reads the job service's
    `note.created` events in its minute pass (`docs/agent-control.md`, 「An item's change is told to its
    orderer」) and hands each note on the item of a job that runs to that job, behind a line naming it a
    note of the item and saying who added it (`policy/worker-words.toml`, `[job]`); what a note does not widen
    stands in the worker's rules. A note the job's own send wrote, the job service's own record, a note the item held before the job launched (「assignments and
    jobs」 above) and a handoff note, which the send that goes on opens with already (below), are left out.
  - **Each is kept on the job before it is offered,** in the store's `job_words`, so a word survives the send
    it was said into ending, a review between stages and agency's own restart.
  - **The send the job works now takes them at its next look,** where its provider takes words mid-send,
    whether this process started that send or picked it up across a restart; the answer is `delivered`, or
    `waiting` where the run waits on a person's answer.
  - **Where no send of the job takes them** — it is starting, waits for its seat or its road, stands under
    review between stages, or its provider takes no words mid-send — the answer is `kept`, and the job's next send carries every word kept for it behind its own prompt: the first send, a stage handed over, a
    question of its review or a rework. A send that goes out on another road because its own stopped
    answering carries them again.
  - **The job's report ends with them,** as with any word said into its send (「sessions」 above).
- **A job's prompt opens on its item's handoff,** where the item holds one: the newest note the job service
  answers for the item labelled `kind` `handoff`, unless a job of the item ended answered after it was written,
  stands under the item's title, after the preamble bundle and the checkouts lent to the job where the prompt
  carries them (`docs/worker-bench.md`, 「Preamble」), ahead of its instruction and of the item's own words, under a
  heading that says it is the last session's own handoff (`docs/sessions.md`, 「The handoff a job's session
  leaves」). It is read from the job service as the job is written, so a relaunch of the item on any agent or model
  opens where the last session left off, and it is no note carried to the job (above).
- **A job's work that moves to another session leaves a handoff note on its item:** `POST
  /items/{itemId}/notes` of the job service with `text`, the handoff, `actorName` `agency`, and `labels`
  `kind` `handoff`, `job`, the job's id, and `source`, `session` where the session wrote it or `log` where it
  was written from the job's run log. A send of the job's review that goes out on another road, a send whose
  road stopped answering and went out on the next, a stop and a session handed over as the job ends each
  leave one, and the send that goes on opens with it; a note the job service does not take is said in the
  job's log and stops nothing.
- **A job's first prompt carries what the gate's reading attaches to a send.** As the job is launched, while the
  supervisor it works for — the one that ordered its item, whose account the item is filed under: an account's own
  supervisor for its jobs, the owner's supervisor for the owner's — stands with both the reference and the brain
  switch on (`docs/supervisors.md`, 「Its settings」), an envelope is handed to the gate's send reading
  (`POST /reference/selected` of the gate) with no room, no situation and `agent` naming that supervisor. The
  gate picks nothing: what it answers is what attaches to a send with no pick (the gate's
  `docs/reference-selection.md`, 「What a send is given」). The job takes it, the org sheet and any due or woken
  rows of that brain among it, under a `## Reference` heading, but never `holders/sheet.md`, the sheet of the rows
  the services of the deployment left standing in that brain; where nothing else came there is no heading.
  The instruction's own lines ride in the envelope and choose nothing, so a job with no instruction takes
  what attaches just as a lineless round does. A job naming no such supervisor, one whose supervisor's
  switches close the reading, or a gate that answers nothing stands on its own words; beyond what the
  reading hands at its start, a job's run reads that brain itself through its memory tools.
- **A job goes out on the road of the agent its item names, or its launch takes for its item's model**
  (`docs/repositories.md`, 「An agent an item names」), let in on that agent alone. The item's `agent`, `model`
  and `role` labels are read off the item `POST /jobs` is handed, its `labels`. The run's place is the
  `queueName` of the item as the job service answers it; the `queueName` the call's `item` carries is used only
  where there is no job service or it answers that it holds no such item. A launch takes no seat of another
  place, and one naming neither an agent nor a model whose project queue holds no seat of the role is refused 422
  `no-seat-in-place` (`docs/role-agents.md`, 「The place a seat belongs to」). An item naming a model and no
  agent takes the first agent by name of its role, switched on, of the holder's account, whose road runs the
  model, free and able to work (`docs/role-agents.md`, 「A seat at rest」), chosen in the same transaction that
  writes the job with every candidate's row held, so two launches at once take two different agents; an item of
  a project's queue naming neither takes a seat of its role the same way. Where no candidate can take it the
  launch is refused 409 `agent-busy`, its sentence naming each candidate with what it carries, or as resting or
  unusable now, and the rule, one run at work for each agent, and where none exists 422 `no-candidate`, its
  sentence naming the role, the model and the role's agents with their roads, and the agents on the model the
  launch may not take with why, told to the item's orderer
  (`item-no-candidate`). An item of the global queue that names neither an agent nor a model, or names `auto`,
  refuses the launch where no seat of the role is one it may take, 422 `agent-unnamed`, the sentence
  naming the role it would run as and listing that role's agents, each with its road and whether it is free,
  so the supervisor names one and launches again; the `agent` label names the agent by its key, or by its label
  among the seats the launch may take; an agent the agency does not register so refuses it 422
  `unknown-agent`, a label two of those seats read alike 422 `agent-ambiguous`, naming each by its key, one that
  names no road 422 `agent-names-no-road`, and one on a seat the launch may not take
  422 `seat-refused`, its sentence naming the agent and whose seat it is, or the other place its seat is of, a
  key of another place's seat being read as its copy in the run's place: the seats a launch may take are the
  same whether the item names its agent or a model (`docs/role-agents.md`, 「Which agent a run takes」). A refusal writes nothing and leaves
  the assignment held; the item's orderer is told once for that label (`item-unlaunchable`,
  `docs/agent-control.md`, 「An item's change is told to its orderer」), and the mark is let go as a job of the
  item is launched. A launch naming an agent that is busy (`docs/role-agents.md`, 「When an agent is busy」) is
  refused 409 `agent-busy` at once, its sentence naming the agent, the job or run it carries at work and the
  rule with its limit, one run at work for each agent, an agent whose every job waits, under review or
  marked resting, being free, as the queue's standing and its notices read it: nothing is written,
  the assignment stays held, and no request waits to start it later. The orderer is told once the agent is
  free (`item-awaits-launch`), and launches it then. An item's `model` label beside an `agent` label is not
  read. The job answers `chosenBy` `item`, its agent having
  chosen its provider and model; a job row that holds `forced`, `pin` or `order` answers it as it stands, and
  no job is given one now.
- **A launch of an item stops the item's earlier live jobs.** Every job of the item still `starting`,
  `running` or `reviewing` when a new one launches is stopped with the reason that the launch went over it,
  each ending told as any stop's is: one job of an item works at a time, so a loop or a stalled job is
  never left running beside the job launched over it (docs/agent-control.md, 「A new job of an item ends the
  item's earlier live jobs」).
- **A job is never refused for quota:** where its agent's road has no quota or cannot answer, `POST /jobs` takes the job all the same and answers 201. The job
  is written `starting`, holds its assignment, its checkout and its item's lease, and waits, answering
  `heldFor`, its sentence naming every provider's reason — the owner's switch, a spent balance or quota,
  each Claude login's own, with the moment the first of them reopens — and what a person must do for the
  first provider a person can reopen, a sign-in command or where a balance is topped up. It asks its road
  again as each usage reading, account change, rest or road fact comes in and on the policy's clock
  (`policy/roads.toml`, `[job]`), and goes out on the first road that can answer, `heldFor` then null. It
  holds no slot while it waits for a road (`docs/provider-order.md`, 「Whether a road can answer」): its slot
  is asked as its first send goes out, and once let in it keeps that seat through every later send and its
  review until the job ends (`docs/role-agents.md`, 「Which agent a run takes」). A job's send not let in at its first ask for a slot of its role names that
  wait as its `heldFor` — the role, the agent it asks for and that agent's `Job#` where another job holds it, else the
  role's slot — until it is let
  in, so a job with a `heldFor` — still `starting`, or `running` toward a send its review asked for — waits for its
  send and works on nothing meanwhile. A job taking a seat again after a pause, or whose send that settles no stage
  lost its seat, waits under a `seat` hold, its `heldFor` ending `; waits for a free seat on the model <model>`
  where a model is sought (`docs/job-review.md`, 「The owner's word」). The slot of a job whose item named an agent
  belongs to that agent's account and asks that agent alone (`docs/role-slots.md`, 「Accounts」); where that agent has
  left the register, stands under another role, or moved to an account the ask cannot belong to, the line can never
  open the seat and the job is ended `failed` at once, its report naming the agent and what became of it — a job is
  never left waiting in `starting` on an impossible seat. A job's send waiting for its card names that wait as its
  `heldFor` until the card is granted (`docs/own-llm.md`, 「An engine the card master stands」). A job held so — for a
  road, for its card — or not let in at its first ask for a slot of its role, is told to its item's orderer
  (`job-waiting`) when `docs/agent-control.md`, 「A job's wait is told as it begins only where no end is in sight」,
  says.
- **A job whose send makes no progress is told.** A running job's send that has made no progress for the stall
  span while it still works — no new line of the model's, no output grown with a new line, no processor time
  above the idle share — is told to its item's orderer once a stall through the receiver's `POST
  /instructions`, under the kind `job-stalled:<item>` and the event `job-stalled:#<item>`, naming what it waits
  on; the instruction is withdrawn once the send moves again or ends (`docs/agent-control.md`, 「A run's tool
  calls are held to a clock」).
- **A job woken to take up its own background notice is told.** A running job's program that rests on a
  background task's notice which never goes into a send of its own is woken with agency's own words, and its
  orderer is told so through the receiver's `POST /instructions`, under the kind `job-woken:<item>` and the
  event `job-woken:#<item>`, naming how long it rested and what its record counted; where the session writes
  nothing after that wake it is told again under the same kind, the program ended and the send handed back as
  one that did not end. The instruction is withdrawn once the send ends (`docs/agent-control.md`, 「What a round
  owes, read off the record」).
- **A resting job whose background run keeps failing is told.** A running job whose round rests on a background
  command, and whose own log reports failures while that run goes, is told to its item's orderer once a command
  through the receiver's `POST /instructions`, under the kind `job-run-failing:<item>:<task>` and the event
  `job-run-failing:#<item>`, naming the command, how long it has run, which log says so and when it last grew, its
  last lines and what the runner counted; the resting program is put the same facts, while the run goes on until the
  orderer or the job itself ends it. The instruction is withdrawn once the send ends
  (`docs/agent-control.md`, 「A command the round rests on is held to the same clock」).
- **A job that makes no progress says so.** Beside `jobWaiting`, every read of a live job and the item's state answer
  `jobStalled` and `jobLooping`, each null where none stands. `jobStalled` is `{ since }`: the epoch milliseconds
  the send's progress stopped, which its orderer was told as `job-stalled`; it clears once the send moves or ends.
  `jobLooping` marks a job whose send holds its seat over one check failing again while no checkout it holds
  changed (`docs/agent-control.md`, 「A check run again over a checkout that did not change」): `command`, the
  check's command line before its first pipe; `runs`, how many failed runs of it stand together; `failed`, the
  cases the last of them counted failed, null where its runner counts none; `since`, when the first of those runs
  began; and `changedAt`, when a checkout last changed. Its orderer is told the standing notice `job-looping:<item>`
  with the event `job-looping:#<item>`; the mark and the notice clear once a checkout changes, the check passes or
  the send ends, and the job is never stopped for it.
- **A job that will wait is written waiting.** `POST /jobs` judges, as it writes the job, the wait its first send will begin with, and writes that wait as its `heldFor` in the same write, so the `201` answer, the
  `job.created` event and every read of the job carry it from the start: where no road of its walk answers,
  the road's sentence; where its road answers but its first ask for a slot of its role would not be let in,
  the agent it waits for. The ask is judged by the line's own rule (`docs/role-slots.md`, 「The line」) and
  not made, so the job holds no place in the line before its first send asks. Where the line has moved by
  the time the send asks and lets it in, its `heldFor` is cleared as the send goes out.
- **A job says what it waits on, as a kind and its facts.** Beside its `heldFor` sentence, which stays what the
  job's log and its orderer's notice carry and is never something a consumer reads a kind out of, every read of a
  job — the list, one job, the `POST /jobs` answer, and the `job.created` and `job.changed` events alike —
  answers `jobWaiting`: `for`, the kind of wait;
  `since`, the epoch milliseconds it began, where this server keeps a moment for that kind; the kind's own value
  under the key that names it; and `waits`, each
  thing it stands on. A hold's kind is written by whoever opens the hold, each naming its own: `seat` (the agent
  its item named, else its role, under `seat`, a role's beside `place`, the queue whose seat of it is waited for),
  `road`, `card` (the card service under `service`), `supply`, `checkout` (the repository under `checkout`) and `room`
  (a checkout the job borrows that the machine has no room for); its `since` is the moment the hold was written,
  where no wait stood. A review that gave its checkout up waits under a `checkout` hold too while its next send
  takes the checkout again, so a rejected job never reads as a review while it waits for a place. Two more kinds are
  read of what resting holds rather than of a hold: `background-work`, its round resting on the shell
  commands its own program left running, read off the round's record by the watch that holds them to the call
  clock, and `command`, its send standing in shell commands. Each answers `resting` (`true` for the round at
  rest, `false` for the send's own commands) and its `waits`, each with the `id` and `kind` of the task or command, its `description` in the words the program
  gave it, its `command`, its own `since`, and, where the run says them, how far it has come (`passed` and
  `failed`, counted off the summary lines the lab's own runners print: a run that prints none is no run with
  nothing failing) and when its log last grew (`lastWroteAt`). A rest whose record names no command (a subagent,
  a workflow) answers no `waits` and the moment this server first read it resting as its `since`. A command is no
  wait until it has stood as long as `command_wait_seconds` (`policy/resting.toml`) asks, and a job whose
  send goes out on the model answers `jobWaiting` null; no other live job does, and none answers a null `since`.
  A `review` wait whose close a merge wait holds says what it waits for under `said` (`docs/job-review.md`,
  「The close's send」). A `seat` wait of a stage says why under `reason` and `said` (below), and carries the question
  under `question` while that stage's own ask is open. `answer` is the one a person owes: the question under `question`, `parked` where the
  job gave its checkout up while that question waits, and `since` the moment the question was put. `review` is a
  report standing before its orderer, or a send the review owes of its own: the check under `check` and the supervisor
  that ordered the item under `orderer`, or, where no check is due, the send owed under `owes` (`close` or `live`);
  its `since` is the moment the check came due or the send became owed, and `parked` tells whether the job gave its
  checkout up meanwhile. A job under review waits on its orderer's examination, which its `review` object says with
  `waits`: `close` where the examination reached the close and the close's send is owed, `live` where a stage that
  works on the live system waits for its deployment, null at any other moment of the review (`docs/job-review.md`,
  「The close's send」).
- **A wait for a seat or for room says why.** `reason` is one code telling why a stage waiting for its supervisor
  to give it a seat still waits, and `said` the words that go with it. The code is the first of these that holds:
  1. `supervisor-answer`, the stage's own ask is open.
  2. `seat-wait`, the supervisor answered `wait` with a reason; `said` is that reason.
  3. `launch-refused`, the stage's answer was refused, or its question taken back
     unanswered, less than `ask_again_seconds` ago.
  4. `take-failed`, the take's last look could not put the stage's ask.
  5. `supervisor-answer`, another ask is open under the job's item.
  6. `no-seat-of-place`, no switched-on seat may take it.
  7. `could_start`, a seat is ready for it, neither promised to other work nor holding an open ask.
  8. `agents_asking`, every ready seat holds another ask open.
  9. `server-concurrency`, the engine of every seat that may take it serves all of its runs at once.
  10. `agents_peak_resting`, every such seat rests for its peak hours; else `agents_resting`, every one rests.
  11. `agents_unusable`, a seat that neither rests nor works cannot be used now.
  12. `agents_busy`, otherwise: the seats are at work, promised, or waiting for their own work to end.

  A stage waiting for an earlier job that changes the same files answers `same-files` ahead of all of these, and
  `said` names that job and the files.

  Where none of these has been read yet, a stage waiting for a seat answers `could_start`, and one still in a busy
  agent's line answers a null `reason`. `reason` is null as well on a `seat` wait no stage waits under and on every
  other kind. A `room` wait answers a null `reason` and, under `said`, the refusal with each figure. Besides these
  and a `review` wait a merge wait holds, `said` is null.
- **A job never moves to another road.** A send that fails for its provider's availability — its quota,
  window, balance or credential refused, its last login closing under it, or its road found unable to answer
  as the send ends, a provider that answers it cannot serve now (a 5xx such as a service bench's 503, or a
  refused connection) among them — holds the job waiting for its agent's road with the reason while the road
  cannot answer, and is launched again on it once it can: the same job, item, lease and checkout, its prompt
  opened with a line saying it continues work already in the checkout; where the road answers again at once,
  the job ends as that send ended, but a provider that answered it cannot serve now is waited for, its
  sentence in the job's `heldFor`, until the block that answer wrote opens, however long that takes, and the
  job goes out again on that road, its session kept across the wait where it had one
  (`docs/sessions.md`, 「The warm/cold criterion」).
  A job answers `roads`, every road its sends went out on in
  order — each `provider`, `model`, `account` (null off a provider that holds logins), `at` in epoch
  milliseconds and `reason`, why the road before it was left, null on the first — and its report ends
  saying where it ran and why it moved. A send that went on on the next road of its agent's list because the
  account before refused it (`docs/cache-fallback.md`, 「The Claude Code provider's accounts」) adds that road,
  its `reason` the refused account and its own words. Where none of its role's agents has quota, the job stays `running`
  and answers `heldFor`, the reason it waits; it goes out again as soon as a provider has quota, and
  `heldFor` is null whenever a send is out and not waiting for its card. A job on its item's model or
  a pinned model never moves: it waits for that one. A failure of the work itself moves nothing. A job
  whose send every Claude account refused, with no other provider to take it, ends `failed` on that login
  failure, naming each account a person must sign in to, rather than waiting.
- **A job ends by itself as its send ends.** A send that answered ends the job `ended` with its answer as
  the report: the answer of the last send its round spanned, so the words a send ended on while the job's own
  background work still ran, before that work's notice woke it, are no part of it. An answer that is a tool call written as text instead of a call made — tool-call markup or a
  model's control token outside the answer's quoted code, or a lone JSON object shaped like a call, as
  docs/agent-control.md 「What a resident send reads」 judges it — is no report: the call never ran, so the
  job ends `ended`, outcome `failed`, with a report saying the send stopped on a tool call written as text. A send
  that did not answer ends it `ended` with its outcome (`failed`, `blocked`, `stopped`
  or `reprepared`) and the reason the send gave as the report. A send cut at the job's own bound — the
  backstop for a send its tool clock cannot see — ends it `stopped`, outcome `stopped`, with the bound's
  reason as the report, and its lease is given back so the item is open for a rerun. A launch that never
  reached its send — no session, no line, no herdr — ends it `stopped`, outcome `failed`, with why as the
  report. Every end that is not an answer is also written as a note into the job's log, so the job's lines
  say why it ended.
- **A job's send is a run of the ledger.** As the send goes out, the job's runner opens a run under the
  job's run name, its role, its repository and its room, and the job carries it as `runId`; as the send
  ends the run is closed with how it ended, the tokens its context held and what it spent. A job answers
  `usage`, what its sends spent: `inputTokens`, `outputTokens`, `cacheReadTokens` and `cacheWriteTokens`,
  each summed over the models that answered them and null where none of them reported that kind, and
  `tokenCount`, the kinds reported together. `usage` is null, and `tokenCount` 0, until a send ends and where
  its road reported no figures.
- **A job's end releases its assignment, its slot and its checkout,** whichever way it ended, so the next
  job can take them. Its slot is every request asked under the job's owner, `job-<id>`, given back as that
  owner's release gives it back, whatever its lease is bound to (`docs/role-slots.md`, 「The line」); no
  write of a job's end leaves it standing. A `running` assignment whose job has ended is released as the
  assignments are next read.

### queue

| Method | Path | Does |
|---|---|---|
| GET | `/queue/standing` | The queue as the last look at it read it, each subject with why it does not start. |

`GET /queue/standing` answers `readAt`, the epoch milliseconds the look read it at, or null before any look, and
`reasons`, every row of the store's `queue_reasons` by kind and subject: `subject` (`item:<number>` or
`agent:<name>`), `kind` (`item`, `agent` for a free agent that is not idle, or `idle` for an idle agent), `code`,
`reason`, `source` (`system` or `orderer`) and `since` (`docs/agent-control.md`, 「The queue's standing, and which
notices carry it」).

`code` is the reason as one word, for a screen that has fixed words for it: `supervisor-answer`, an item an open
ask holds; `launch-refused`, an item whose `start` answer could not be carried out or whose ask's question was taken
back unanswered, which keeps its place in the
order and is asked about again once the span an unanswered ask is told of over has passed; `machine-room-held`, a
seat held from asking about an item, or an item whose kept answer waits, while the machine has no room for a launch, each reason
with its figure; `test-line-held`, the same where the testbed's line or the gap between starts holds it, with the
line's counts, the limit and the label that starts it now; `same-files`, a job or a launch waiting for an earlier job that changes the same files to be merged; `checkout-held`, an item whose kept answer waits for a checkout of its repository to free;
`start-kept`, an item whose kept answer is being carried out on this very look; `seat-wait`, an item whose `wait`
answer has not come; `server-concurrency`, a seat or a job held because its engine serves all of its runs at once;
`no-seat-of-place`, an item whose place holds no seat that could
take it, by its role or model; `agents_resting`, an item whose every seat that could take it is at rest, which is the owner's
switch and no lack of room; `take-failed`, an item the ordered take could not work, whose `reason` is what the
service said of it and which stands before every other reason of that item's own
(`docs/agent-control.md`, 「A take that cannot work an item says so」); and, beside these, `paused`,
`unlaunchable`, `role_unknown`, `agent_refused`, `no_checkout`, `could_start`, `agents_unusable`,
`agents_busy`, `unusable`, `idle-for`, `at-rest` and `nothing-to-take`; and `job-resting`, a free seat holding a
job of its own that stands resting, whose `reason` names that job, its item and what it waits on
(`docs/agent-control.md`, 「When an agent is idle with a job of its own resting」). A consumer never matches on
`reason`, whose words are agency's sentence, and always on `code`.

### item states

| Method | Path | Does |
|---|---|---|
| GET | `/item-states` | Where each item named stands on its whole road: one code, and the facts of that state. |

A screen that shows an item shows one word for it, and `GET /item-states` is that word's one source, so a
consumer never works an item's place out again. Agency reads what it already reads of the item — its state,
its record of closes, the hold on it, the label that says a hold was made only until its change goes live,
the two labels that say what it was set to wait on and why, the `merge-after` label,
and the label that says why it waits, as the job service holds them; the job of it under way, its state, its
review's stage, what that review waits on, and the
state of its last ended job, from agency's own store; the stage of its plan that first works on the live
system; and, in the deployment's own record, whether a run carries the commit that waits
(`docs/job-review.md`, 「The close's send」 and 「A stage that works on the live system」)
— and answers one code per item, beside the facts that code needs. It answers no sentence of a person's
language: as with a queue reason above, a consumer matches on the code and makes its own words, and the
same answer serves the list, an item's page and a job's page, so the three cannot say different things
about one item.

An item whose labels name no thing it waits for costs no read beyond the item itself, and a call reads each item
some other item's wait names once, however many of its rows wait on that one. A named item the job service does
not hold is gone, which the take reads as its wait having come; a read that failed leaves what it named untold
rather than gone.

The query `itemIds` names the items, a comma between each two; a call naming none is refused 400
`item-ids-unsaid`, one naming more than the 500 a page of the queue holds is refused 400 `too-many-items`,
a name that is not an item's number is refused 400 `item-ids-not-numbers`, and a query this answer is not
narrowed by is refused 400 `unknown-query`. Every item named is answered once, in the order asked for; one the
job service does not answer stands as `unread` rather than being left out, so a screen says it read nothing
instead of inventing a word. The same holds where agency's own store did not answer for the jobs: every item of
the call whose place a job of it would decide stands `unread`, and only an item whose place the item itself
tells — a dropped one, one carried by another, a draft, or one whose change stands in its record of closes —
keeps a word.
The answer carries `readAt`, the epoch milliseconds this read was made at, and
`items`, each row naming its item under `item` beside its `state` and the facts below, every fact null where
the state names none.

`goalWait` says why a merged commit of the item does not deploy yet where its goal holds it
(`docs/agent-control.md`, 「The deploy queue is flushed every hour」): `goal`, the goal's id; `title`, its title;
`repository`, the repository that waits; and `items`, the numbers of the items of that goal with work left on it.
Where several repositories of the item wait, it names the first in the order its record of closes lists them, which is
no deploy order. It is null
where no commit of the item waits for a goal, while a deployment run carries one of the item's commits, and where
the goals could not be read, which is logged.

`state` is the one place the item is at, and the table reads in the order the judgement asks: whether the item
has ended, whether it is carried by another item, whether it is set aside, whether it is still a draft, where
its own change stands, and last what a job of it is doing. The change's place comes before the job because a
close's commit is merged while the examination that follows the close is still going
(`docs/job-review.md`, 「The close's send」). It is one word for where the item stands, and it stays that word while
a job of it waits: a job resting on its own background work, standing in a command, or held by a wait no place
names is `working`, its report
under examination is `reviewing`, and what each of those waits on is `jobWaiting` beside it, so a screen says the
wait without the item's place turning into something else. Where a job cannot go out at all, the place names what
is missing from the two codes that say so, `waiting-seat` and `waiting-model`, and `jobWaiting` says which wait
stands behind either:

| Code | The item |
|---|---|
| `unread` | the job service did not answer for it, so nothing of it was read |
| `dropped` | ended as dropped: finished, but never done |
| `merged` | carried by the item it names, which holds its work |
| `reporting` | ended as done in the job service while its job still goes, its report on its way out |
| `done` | ended as done, no job of it going |
| `stopping` | held, and the job of it has yet to end |
| `held` | set aside, nothing of it going |
| `awaiting-approval` | a draft, waiting on whoever approves it |
| `closing` | its close is under way: its examination passed and permitted the commit, or the close stands in its checks |
| `awaiting-deploy` | its commit stands on its repository's main and waits for that repository's batch deployment, no run that carried it having ended without going live |
| `deploying` | a deployment run carrying that commit is under way |
| `waiting-seat` | its job waits for the seat it runs on, for a checkout of a repository its item lends, or for the machine's room to lend one |
| `waiting-model` | its job waits for the engine its send runs on: a road, the supply that road runs on, its card |
| `starting` | its job is being launched |
| `reviewing` | its report stands under its orderer's examination |
| `working` | its job's send goes on |
| `waiting` | in the queue with no job of it under way |

An item carried by another is `merged` while its carrier still works and `done` once the carrier has ended.
The read reaches the carriers themselves, beyond the items a call named; a chain it cannot follow, because a
carrier the job service does not answer for or because it comes back on itself, says `done` rather than holding
an item open forever.

An item held only until its own change goes live is not `held`: its change's place is said, as it is for every
other item, since that hold ends with the deployment. Such a hold is the console's own, carried on the item as
its label `hold-after-deploy`, and agency reads that label and no word of the hold's reason.

Where a run that carried one of an item's waiting commits ended without going live (「assignments and jobs」), and
no run carrying one is under way, the item is not `awaiting-deploy` and its `hold-after-deploy` label ends no
hold: a held item is `held` or `stopping`, and an open or leased one reads as its job stands, `waiting` where
none is going, with `waitingCommits` still listing the commit.

The facts beside the code:

- `job`, the job of the item under way, and none where no job of it is going;
- `stage` and `stages`, the stage of the item's plan that job stands in, counted from 1, and how many stages
  the plan holds — both null where the job runs no plan of stages;
- `reviewWaits`, what a review under way waits on: `close` where the examination has reached the close and the
  close's send is owed, `live` where the stage that works on the live system waits for the deployment, and
  null at any other moment of the review;
- `repository` and `commit`, where a close or a deployment stands: the repository the entry names, or the one
  the item is assigned to where its record names none, and the commit that state stands on;
- `waitingCommits`, every commit of the item's change that is not live yet, each with its `repository`, in the
  order the item's record of closes lists them, which is no deploy order (`docs/agent-control.md`, 「The deploy queue
  is flushed every hour」) — empty where nothing of it waits;
- `wait`, what the item waits on where whoever ordered it set it waiting: `named`, the thing a `wait` answer
  named, and `reason`, the words the orderer or the supervisor left for why. Both are the orderer's own words,
  which agency carries unchanged and never rewrites, and each is null where none was written; the fact itself
  is null where the item waits on nothing. `parts` is that named thing read part by part, in the order the label
  wrote it, and is empty where its words name no part and where nothing was written at all. Each part answers its
  `kind` — `item-end`, `item-deploy`, `seat`, `moment`, `item-merge`, `merge-release`, or `unknown` for words
  naming nothing agency can tell —
  with the value of that kind under the key that names it (`item`, `seat` or `at`) and nothing else beside, its
  own `raw` words as the label holds them, and whether it has `come`: true where the thing named has come or can
  never come, false where it has yet to, and null where the read could not tell, where the kind is unknown, or
  where the seat whose own ask carried the wait could not be read. Whether a part has come is judged by the take's
  own rule and no other (`docs/agent-control.md`, 「A seat asks for an item and is answered」), so a screen never
  reads the difference out of `named` again. Where a job of the item waits for a seat and its stage's `wait` answer
  carries a reason, that reason, its conditions and the seat asked are what `wait` answers, ahead of the labels, judged
  from the moment the answer was given. A consumer words a wait off these parts and of the orderer's own
  words, and never of the item's labels. Where nothing else is waited for and the item's `merge-after` label has
  not come about (`docs/job-review.md`, 「The close's send」), `named` is that label and its parts are
  `item-merge`, the item under `item`, `merge-release`, or `unknown`; an `item-merge` part has `come` only once
  that item's change is merged, and `merge-release` not while the label stands. Where a job or a launch of the item
  waits for an earlier job's files, `wait` answers that ahead of everything else: `named` the items waited for,
  `reason` null, and an `item-merge` part an item;
- `waitReason`, the reason an item in the queue with no job of it under way waits, answered beside `waiting`
  alone: one code, each screen having fixed words of its own for it. The code stands on the item under the
  `wait-reason` label, kept there at the moment the event that put the item in the queue happened: the job
  service keeps its own codes at the roads that open an item or end its lease (its docs/api.md, "Its waiting
  reason"), agency keeps `close-wait` where a job ended and the item is not closed, `job-stopped` where a job
  ended any other way and `deploy-failed` where the lease of an item whose deployment failed was given back, and
  the console keeps `hold-released` at its release. Where no label stands, the
  reason is derived of the item's last ended job — a reading of the items that stood in the queue before their
  reason was kept, never the guarantee. An item the queue's last look found held from starting answers
  `test-line-held`, `machine-room-held` or `same-files` ahead of its label. The label's words are carried unchanged and never rewritten, and the
  fact is null at every other place and where nothing of the item holds a reason;
- `jobWaiting`, what the job of it under way waits on, and null where it waits on nothing or where its row names no
  kind of hold. It is the same object `GET /jobs` answers under the same key (「assignments and jobs」 below): the
  kind under `for`, the moment the wait began under `since`, the kind's own value under the key that names it, and
  each thing it stands on under `waits`. The kinds are `background-work`, its round resting on work its own
  program left running; `command`, its send holding nothing open but shell commands, told only once the oldest of
  them has stood as long as `command_wait_seconds` (`policy/resting.toml`) asks, since a short command is a
  step of the work going on and no wait; `answer`, the answer its own question or the owner's word still owes it;
  `seat`, `road`, `card`, `supply`, `checkout` and `room`, the six waits written before a send goes out; and `review`,
  a report before its orderer or a send the review owes (`check`, `orderer` and `owes` stand beside the key
  of the other kinds; `reason` and `said` of a `seat` or `room` wait are read as 「assignments and jobs」 says). A job
  that stands under review with no send going out never answers null. The
  facts of a resting run are read of agency's watches, so a wait held of a place on a node,
  or of a mark no watch of agency's names, is answered with its kind alone and no items;
- `jobStalled` and `jobLooping`, the two marks of the job of it under way that makes no progress, the same objects
  `GET /jobs` answers under the same keys (「assignments and jobs」 above) and null where none stands;
- `heldBy`, the caller who holds it, named by the job service;
- `at`, the moment the state was reached where agency reads one — an ended item's end, or a hold's moment —
  else the moment the item last moved, as the job service answers it, in epoch milliseconds.

### session-work and session-loads

| Method | Path | Does |
|---|---|---|
| GET | `/session-work/{sessionId}` | The item and results a role's session holds. |
| PATCH | `/session-work/{sessionId}` | Record the item a session serves. |
| PUT | `/session-work/{sessionId}/results/{resultKey}` | Record a result sent into a session. |
| DELETE | `/session-work/{sessionId}/results` | Forget a session's results as it folds. |
| GET | `/session-loads/{sessionId}` | The documents loaded into a session. |
| PUT | `/session-loads/{sessionId}` | Keep a session's loads. |
| DELETE | `/session-loads/{sessionId}` | Forget a session's loads. |

## Events

Agency publishes one stream, `GET /events`. The kinds are:

`supervisor.changed`, `role.changed`, `session.created`, `session.changed`, `session.folded`, `session.deleted`,
`question.created`, `run.created`, `run.changed`, `run.stopped`, `execution.changed`, `slot-request.changed`,
`reservation.changed`, `repository.changed`, `repository.deleted`, `worker.changed`,
`prompt-document.changed`, `document-move.created`, `overtime-request.created`,
`overtime-request.changed`, `rest.changed`, `account.changed`, `usage.changed`,
`road.changed`, `launch-room.changed`, `supervisor-reset.created`, `place.changed`, `assignment.created`,
`assignment.changed`, `job.created`, `job.changed`, `job.ended`, `job.moment`, `road-walked`,
`supply.changed`, `background-work.created`, `background-work.ended`, `turn.unrecorded`.

A kind agency keeps to its own processes does not cross the stream. `events.missed` is the stream's own
notice to a reader resuming too late (「events」 above), never published as an event and never kept.

- **`turn.unrecorded`** carries a turn the stop hook let go after its most holds with no record of the work it
  moved: `agent`, `since` in epoch milliseconds and `tools`. Agency writes one warning line of it to its journal.
- **`slot-request.changed`** carries one slot request's change (「slots, reservations and places」 above) as
  one object: `token`, `source` and `state` — `waiting`, `reserved`, `active`, `released` or `cancelled`;
  `role` and `owner`; `askedBy` and `title` where the ask named them; `provider`, `model`, `childId`,
  `agentName` and `outcome` as far as they are set; and `enqueuedAt`, with `leasedAt` and `endedAt` once
  they are set. It is published when an ask opens a waiting request, when the line lets a request in, raises
  a reserved slot or binds a lease to its run, when a request is given back by its holder, its owner, a job's
  end or the line on evidence its run ended, and when a reservation's seats are raised or given back.
- **`account.changed`** carries a login's end the watch found (`docs/cache-fallback.md`, 「A login that is about
  to end」): `account`, the account's id, and `name`; `login`, `here` or `node-token`; `stands`, `gone`, `ending`
  or `missing`; and `leftMs`, or null where nothing says. The console is its consumer:
  it notifies the platform administrators and
  lists the notice with the command off the account list.
- **`usage.changed`** comes in two shapes:
  - `mode`, a provider, says that its usage windows or balances may have moved, and carries no figure. It is
    published once when the windows of a send's answer are kept, and after each pass of a usage reader
    (`docs/usage-windows.md`, 「Where readings come from」).
  - `agent`, `run` or null, `at` in epoch seconds and `rows` say what a run spent: one row for each model that
    spent tokens, with the `account` it is filed against, empty where the provider holds no logins of agency's.
- **`supervisor-reset.created`** carries a supervisor's reset (`docs/supervisors.md`, 「Starting it afresh」) in
  two shapes: each move of its reset point, `agent` and `point` in epoch milliseconds, so the rooms' owner lets
  go what waited for its sends; and the reset once agency's part is taken, `agent`, `ranges`, `alone` and
  `shared`, the rooms, `runs`, the runs its own log lines went under, `by` and `at` in epoch seconds, so each
  unit takes its own rows.
- **`background-work.created`** and **`background-work.ended`** carry one task of a supervisor's background
  work as `GET /background-work` answers it (「background-work」 above). The watch over the background records
  publishes `created` on the look that first reads the task running, a server started afresh reading it again,
  and `ended` once, on the look that finds it over, its `status` then the word its ending is told by: the word
  its notice ended on (`completed`, `failed`, `killed` or `stopped`), `stopped` where a stop of the send ended
  it, `lost` where its program went without a notice, or `gone` where its program dropped it with none.
- **`session.changed`** carries a send's change (「sessions」 above): `session`, the session; `run`, the run the
  send carries; `at`, when it happened in epoch milliseconds; and, where one stands or the send ended,
  `waiting`, what the run waits for, or `end`, the send's end as `SendEnd`. It is published when a send begins,
  when its wait begins, changes or clears, and when it ends.
- **`road.changed`** carries one fact of a role's road (`docs/provider-order.md`, 「The facts told」),
  published once per move, after the system has acted, and named in its `fact`; it names its row as `role`,
  and `supervisor` is null, since a supervisor's road never moves:
  - `road-moved`: `from` and `to` — each a road, its `provider`, `model` and `account`, the
    account null off a provider that holds logins — and `reasons`, why each provider passed could not
    answer, each a `provider` and its `reason`;
  - `road-returned`: `from`, the road it had moved to, and `to`, the head of its walk it is back on,
    published once a run on it has answered, never as a run only goes out there;
  - `road-closed`: `head`, the road at the head of the walk that closed, since a role's runs walk different
    roads and each walk's facts are told apart, `reasons`, every provider's reason, and `command`, what a person does to reopen
    the first road a person can reopen — the sign-in command with the account's own configuration
    directory, or where a spent balance is topped up — or null where every road only waits for a reset,
    with `reopensAt`, the epoch second the first of them reopens, or null.

  Telling the owner is the consumer's: the moved road as what the system switched to, the closed road
  with its command passed over verbatim. No fact is the end of the matter, and none is said twice.
- **`supply.changed`** carries one fact of a person's run and its supply (`docs/supply.md`, 「The facts
  told」), published once, after agency has acted, named in its `fact`, with `run`, `account`, `job` or null,
  `supervisor` or null, `provider` and `model`:
  - `supply-moved`: `from` and `to`, each a source, and `reason`, why the source left could not go on;
  - `supply-closed`: `source`, the last source tried, `why`, the reason none is left as `docs/supply.md`,
    「Why none is left」, words it, `reason`, `reopensAt`, the epoch millisecond the hook named or null, and
    `sentence`, the one sentence the person is told.
- **`road-walked`** carries the road a send on a supervisor's line walked (`docs/run-records.md`, 「The roads a send walked」), published once as the send ends: `stage`, `chatId`, `run`, `provider`, `model`, `outcome`,
  `answered` or `error`, `ms`, `inputTokens`, `outputTokens`, `cacheReadTokens` and `cacheWriteTokens`, each
  null where the road reported none, and `contextRatio`, or null. The unit that keeps the road records writes
  each one with its event number, reading on from the last number it wrote.
- **`job.moment`** carries one moment of a job's send that changes the job's state, `{ job, moment }`, published
  where the job pipeline does not stand in agency's own process (「Hook points」): `moment` is one of `stall`
  (`{ "stalled": { since, at, waits } }` or `"resumed"`), `runFailing`, `woken`, `killed`, `looped`, `waits`
  (`hold`, `begins`), `waitsNoMore`, `ended`, `resumes` (`worked`, `words`) and `pickedUpEnded` (`worked`, `end`,
  the send's end as `session.changed` carries it, and `prefix`, the key of the command it went out under).
- **`worker.changed`** carries a job's run that answered on a lesser model than it went out on
  (`docs/cache-fallback.md`, 「Healing differs for a job」): `worker`, the checkout it ran in; `repository`, the
  repository that checkout is of, or null; `role`, the
  role it ran as; `launched`, the model it went out on; `answeredOn`, the models it answered on; `dropped`,
  whether the session its role kept there was dropped, false where the repository's heal is off; and `job`,
  the job, or null.

## Hook points

- **`typed-line`**: asked as the program's submit hook hands a person's line typed into its pane to agency
  (「typed-line-contexts」), its answer the round context the line goes on with, or null to leave the line as typed.
  Each ask is `{ "point": "typed-line", "ask": { "text", "sessionId" } }`, the answer read from `answer`.
  The receiver owns it: its registration stands again as agency starts, since the line's round is the
  receiver's.
- **`supply`**: asked as a person's run starts and as it spends (`docs/supply.md`, 「The supply hook」). Each ask
  is `{ "point": "supply", "ask": { "op", … } }`, the answer read from `answer`; amounts are US dollars, times
  epoch milliseconds, and `key` the idempotency key `<run>:<step>:<op>`. `run` is the run's supply key, a
  string: its kind (`job` or `send`), its number and the moment it chose its source in epoch milliseconds, joined
  by hyphens, so no two runs share one across kinds or restarts. `account`, `step`, `job` and `room` are numbers.

  | `op` | Ask | Answer |
  |---|---|---|
  | `order` | `run`, `account`, `provider`, `model`, `kind` (`job` or `send`), `job`, `supervisor`, `room` | `sources`: in order, each `personal` or `organisation`; agency passes any other word over |
  | `reserve` | `run`, `step`, `account`, `source`, `key` | `accepted`, `reservation`, `amountUsd`, `expiresAt`, and `reopensAt` where it refuses |
  | `extend` | `run`, `step`, `account`, `source`, `reservation`, `spentUsd`, `key` | `accepted`, `amountUsd` (the whole), `expiresAt` |
  | `capture` | `run`, `step`, `account`, `source`, `reservation`, `costUsd`, `key` | `taken` |
  | `release` | `run`, `step`, `account`, `source`, `reservation`, `key` | `taken` |

  Nobody registered: `order` answers no order, so a person's run takes personal supply alone, and nothing else
  is asked. Registered and not answering, or answering what does not read: `order`
  answers personal supply alone, `reserve` and `extend` are refused, and `capture` and `release` stay owed in
  the supply outbox until they are taken. A capture may exceed its reservation, and one whose reservation the
  consumer let go at its expiry is taken as a charge of that amount.
- **`room-queue`**: asked as an item is filed (「assignments and jobs」), after agency's own checks and before the
  item is raised. Each ask is `{ "point": "room-queue", "ask": { "room", "turnRoom", "account", "repository",
  "repositories", "byRepository", "project", "boundRoom", "messages" } }`: `room` the chat id of the room the item
  was asked in, or null where no room asked, `turnRoom` that of the room of the turn that files, or null, `account` the account the filing supervisor is filed
  under or null, `repository` the one the item goes to or null, `repositories` those its label `repositories`
  names, `byRepository` true where the filer takes an answer chosen by those repositories for a room that is
  nobody's, `project` the owner the filing chose by its id, `none` for no owner's, or null, and `boundRoom` the one
  room the filing supervisor is bound to, or null, and `messages` the numbers of the messages the filing answers.
  The answer, read from `answer`, is
  `{ "queueName", "scope", "placed", "toldWhereAsked" }` where an owner's queue takes the item, `placed` the sentence telling the
  filer where it went when the room asked in, if any, is not that queue's own, else null or left out, `toldWhereAsked`
  true where who asked cannot see the queue's room, else false or left out,
  `{ "code", "error", "next" }` where the owner refuses the filing, answered to the filer 422 under that `code`
  and `next`, or null where no owner's queue takes it. Nobody registered: null. Registered and not answering, or
  answering what does not read: the filing is refused 502 `upstream-failed` and nothing is raised.
- **The job pipeline's points** (`agency_server::job_listener`) are answered in agency's own process while the pipeline
  stands there: an address registered at one of them, or a call to take it away, is refused `409` then, and a kept
  address is not registered again as the server starts. Each ask is `{ "point", "ask" }` in the boundary's camelCase,
  the answer read from `answer`. With the pipeline in a process of its own, a moment that changes a job's state is
  published as `job.moment` (「Events」), stored before the send goes on, and only `runFinished` is posted.

  | Point | Ask | Answer | Unanswered |
  |---|---|---|---|
  | `job-moment` | `[job, { "runFinished": { command, startedAt, at, rested, errored, counts } }]`, the one moment posted | the mark of a check going round in a loop, `{ words, note }`, or null | null: the send goes on as one whose moments nobody follows |
  | `job-road-left` | `{ job, from, to, why, prompt }` | the prompt the send goes out with on `to` | the carried prompt opened with the line saying it continues the work |
  | `job-session-handed-over` | the session's id | `true` | the hand-over is refused 503 `job-pipeline-unanswered` |
  | `agents-changed` | nothing | nothing | nothing |

  A consumer in a process of its own reads `GET /events?kinds=job.moment` and resumes with `Last-Event-ID`, so
  it takes in order what was published while it was away. Past the newest 50,000 events kept it is told
  `events.missed` and reads the job's state afresh, getting the send's end by repeating its keyed send.

## Tables a consumer shares

- **`room_windows`** is the receiver's: the rooms' listening windows, and agency keeps none.
- **`run_records`** is the receiver's too: what a send wrote down beside its run, and agency keeps
  none.
- **`runs`, `agent_log`, `agent_executions`** carry a run's ledger, its log lines and the executions
  agency recorded.

## The command

`bmo-agency` is agency's unit command (bmo-cli's `docs/api.md`, 「The unit command」). Asked `nouns`, it prints
the nouns `bmo` dispatches to it, one a line, each marked `home` after a tab where its commands act on the
operations machine. It answers with nothing of the machine read: no settings, no data root and no standard
input, so `bmo` finds it from any directory.

| Noun | Takes | Calls |
|---|---|---|
| `agent` (`agents`) | the agent flags `--help` prints: the providers' switches, the accounts and their kinds, an account's endpoint, key file, model map and base prompt, the registered models, the supervisors, roles and repositories with their orders, and a supervisor's gates | the store at the data root, and the service for what it must be told |
| `agent status` (`agent-status`) | `status`, `stop`, `failure`, `submit`, `start` or `shell`, `--place <dir>`, `--hold-tasks`, `--hold-text-tool-call`, `--hold-wording`, `--hold-unrecorded`, `--compose-typed`, `--carry-background`, `--refuse-claude` or `--guard-job`; `shell` alone needs no place and answers a shell call rewritten to close its standard input, refused where `--refuse-claude` is given and the command starts Claude Code, and where `--guard-job` is given and the job guard refuses it (`docs/live-claude-guard.md`), which reads agency's store, asks the testbed's `classify` verb and, for a write of `STRUCTURE.md`, reads the job's item from the job service; with `--guard-job` it also answers a call of the file tools that write, refused where the file lies in another worker's checkout or is `STRUCTURE.md` the job's item does not open, and let through as it came otherwise; with `--carry-background` a stop writes the background tasks it names running into the place's background record, and a submit the notice it is handed (`docs/agent-control.md`, 「Background work on a line that carries it apart」) | the agent's place, and the service for a typed line |
| `model` (`models`) | `add`, `set`, `remove`, `use` or `run-use`, with an entry's file, bytes, hash, engine, registration and settings; `--entry` and `--placed` for an installer; `--json` | the store's model catalogue |
| `session fold` | `--role <role>`, `--path <path>`, `--model <model>`, `--all` or `--dry-run` | the roles' kept sessions, and the store |
| `reload` | `--path <file>`, repeatable, and `--now` | the store, the checkouts and the deploy tree, and the service for the documents moved |
| `node work` (`work-node`) | `setup <node> [--root <dir>] [--install]`, `check`, `sync`, `runs <node> on\|off`, `remove <node>` or `teardown <node>`, the last an account's isolation node alone (`docs/account-isolation.md`, 「Taking it down」); no step lists the workplaces | the store, the node service, herdr, and for a teardown this machine's users, units and firewall |
| `node claude-token` | `<account>`, and `--paste` to take a token from standard input | the store, and the account's program on this machine |
| `node person` | `list [<account>]`, every record or one account's; `show <account> <node>`; `add <account> <node> [--own] [--co-owned] [--default]`, a record the account does not hold yet; `set <account> <node> [--own true\|false] [--co-owned true\|false] [--default true\|false]`, the marks named changed on a record that stands, the others kept; `remove <account> <node>`, or `remove <account> --all` for every record of the account (`docs/person-nodes.md`, 「Working an account's records」) | the store, and the node service for the node an add names |
| `node pane` (`node-pane`) | `<node>` | the node service, and the login its pane starts |
| `dev-server` | `start`, `restart` or `stop <checkout>`; `list [--sweep]`, the checkouts' dev servers and the runs' records; `pane <checkout>` | the repository's workbench and the checkout's dev-server pane, the runs' records, and the store |
| `dev-pane` | `<checkout>` | the checkout's dev-server pane, and the store |
| `run-group` | `<run> --record <file> -- <program…>`, the launcher a run's pane starts on; not a verb a person runs | the machine's control groups and proc files, and the run's record |
| `supervisor reset` | `<supervisor>`, `--conversation`, `--person`, `--dry-run`, `--alone <rooms>` and `--shared <rooms>` | the service's `/supervisors/{supervisorName}/resets` route |
| `supervisor add` | `[<name>]`, `--label`, `--provider`, `--model`, `--effort`, `--persona-file`, `--persona-item` and `--owner` (`docs/cli.md`, 「A supervisor added from the shell」) | the receiver's `POST /supervisors`, and the account service's `POST /relations/subjects` where no owner is named |
| `supervisor greet` | `--label`, `--provider`, `--model`, `--effort`, `--persona-file`, `--persona-item`, `--language` and `--owner` | the service's `/greeting-runs` route |
| `supervisor persona list`, `show` and `add` | `docs/cli.md`, 「A persona from the public lists」 | the service's `/catalogue/{ownerAccount}/public` and `/github/preview` and `/github/install` routes; `add` also the account service's chain, for the owner's company |
| `claude batch` | `--model`, `--effort`, `--config-dir`, `--system-file` and `--title`, with the batch on standard input; the run lasts until it ends | the provider's program on this machine |
| `live-claude` | `--purpose <what it measures and why>`, or `--list` | the store's run ledger |
| `paid-calls` | `--ask`, `--grant <permit>`, `--close <permit>` or `--list` (`docs/paid-calls.md`) | the store, the gateway's members and the data root's `env/` |
| `saved-keys` | the path of a saved file under `env/`; prints its key names and never a value (`docs/live-claude-guard.md`) | the data root's `env/` |
| `job borrow` | `<repository> [--wait]`, run inside a job, which names it by `BMO_RUN_NAME`; where the process holds the control token it calls under agency's key with that token behind it (`docs/account-isolation.md`, 「A unit's key」), and otherwise with the job's session token `BMO_MCP_TOKEN`; it is refused where it holds neither; on the port `AGENCY_CONTROL_PORT` names, else the one the data root's `env/agency.env` names (「The control port」); `--wait` asks with `wait` and asks again on each `still-waiting`, printing what it waits for | the service's `POST /borrowings` route (`docs/worker-slots.md`, 「A job writes only in its own checkout」) |
| `job done` | `[--live-check <what>]… [--result <path>]… [--part <steps>]… [--part-in <repository>]… [--did-part <number>] [--changes <repository>:<path>]… [--blocked <what>]`, run inside a job, which names it by `BMO_RUN_NAME`; where the process holds the control token it calls under agency's key with that token behind it (`docs/account-isolation.md`, 「A unit's key」), and otherwise with the job's session token `BMO_MCP_TOKEN`; it is refused where it holds neither; it reads each `--result` file, links followed, and names it to the server by its SHA-256, refusing what is no file; it prints the job, where each checkout stood, the checks it named and the results kept | the service's `POST /work-done` route (`docs/job-review.md`, 「The worker's word that the work is done」) |
| `repository` | `list`, `show <name>`, `set <name> --set field=value …`, `add <name> --path <base checkout> [--label <label>] [--umbrella]`, or `remove <name> [--confirm <token>]`: without `--confirm` it prints what the removal would take and the token, and with it removes the repository; where the process holds the control token it calls under agency's key with that token behind it, and otherwise with the run's session token `BMO_MCP_TOKEN`; it is refused where it holds neither | the service's `/repositories` and `/repositories/{repositoryName}` routes, a removal refused while a job holds one of its checkouts and to anyone but the owner |
| `run list` | `--json`, or `--full` for every row whole | the store, herdr, and the machine's proc files |
| `run say` | `<kind>:<id>` — `session:`, `job:`, `repository:` or `worker:` — `--words <text>`, `--file <path>` repeated, `--by <name>` | the server's words routes |
| `run slept` | `--from <time>`, `--to <time>` (RFC 3339 with seconds), `--json`: how long the foreground Bash calls of the jobs' sessions under the workbench waited in the span, by plain sleeps, loops on a condition and `bmo wait`, the timers put in the background, what went on after the awaited run had ended, and all foreground Bash, each with its calls | the store's accounts and the session records under their configuration directories |
| `run stop` | `<kind>:<id>` — `unit:`, `execution:` or `item:` — `--why <reason>` for an item, `--all`, or no target to list what is running | the store, herdr and systemd |
| `machine memory` | `--runtime <runtime>` and `--unit <unit>`, each repeatable, and `--json` | the machine's proc root |

- **Every noun prints English** and ends with 0, with 1 where its work failed, and with 2 where its words
  are wrong; `--help` prints a noun's whole usage.
- **`agent status` and `agent-status` are one noun:** the two-word spelling is read as the command's own
  `agent-status`, and both reach the same hooks and shell guard.
- **`quiet` is the deployment's, not a noun `bmo` dispatches** (`docs/sessions.md`, 「A restart hands the
  session over」): it asks the running server's `GET /quiet` under agency's key, with the control token behind
  it, on the port and with the token the environment names, else the data root's `env/agency.env`, and ends with 0 where the server holds no work its restart
  would cut, no server listens, or the server's build answers no such route (404), with 1 and a line for each
  piece of work where it holds some, and with 2 where it could not tell: no token, another refusal, or an
  answer that does not read.

## The harness plugin

The service publishes `bmo-agency` beside its client: `bmo-agency mcp` serves the MCP server, and each
tool is a thin call of one route through the agency's own client. A tool answers the route's JSON as the server
gave it, read into no type of the plugin's build: the plugin lives as long as the harness session that started it,
so a server deployed since answers a shape the plugin's build may not read, and a save it made is never answered
as a failure. The jobs tool on a node answers the same way.

- `file_item` calls `POST /item-filings`, naming the agent its server was started for (`bmo-agency mcp
  --agent <name>`); it is the chat line's one road for filing an item: the job plugin is started without its own
  item creation on every program, and no prompt names it. Its description tells the agent to name the
  repository the work is in, none for host work, and to file one change that reaches two or more repositories
  as one item, its repository the one it runs in, an umbrella where it has no home of its own, and its label
  `repositories` naming every repository it reaches, and that an answer's `placed` is told in the room in one
  line, the item's later news and questions being handled only in the room their notices come to. It and `rewrite_item` answer the messages their run holds,
  those it started on and those pushed into it since (`pushed.json` in the place); their `answering` names the
  ones the call answers, earlier messages among them (for `file_item` also another room's, all of one room), which
  the filing checks, and left out it takes
  the run's one message, and is refused where the run holds several. `file_item`'s `askedIn` names the room the
  item was asked in, sent beside the run's room. `answersNone` true says the call answers no
  message: none is sent, however many the run holds, and it is refused beside an `answering` that names one. A
  `rewrite_item` call whose one change is `removing`, naming no `answering`, is taken the same way, so the words
  asking for an entry to be taken out are not added to the item. A filing also carries the id of the run's session
  and, where the call says so, `separate`: that the work is other than what was filed already.
- `stop_job` calls `POST /job-stops` the same way, naming the agent its server was started for, and is
  listed beside `file_item` only where the server was started for one.
- `move_job` calls `POST /job-moves` the same way, and is listed beside them on the same terms.
- `review_job` calls `POST /job-reviews` the same way, and is listed beside them on the same terms. Its
  description names the four actions and that `escalate` is refused before the review policy's ceiling.
- `close_overrun` calls `POST /overrun-closings` the same way, and is listed beside them on the same terms.
- `assign_worker` calls `POST /assignments`, naming the repository and the role.
- `release_worker` calls `PATCH /assignments/{assignmentId}` with `state` `released`, giving back a hold the
  harness will not run.
- `run_job` calls `POST /jobs`; its `resume` takes up again the item's job that stopped past its first stage, or is
  past its verification without its close, and the server fills in the `place` the call is judged for.
- Where the server was started for an agent, `assign_worker` and `run_job` name that agent as `holderName`,
  whatever the call names: a supervisor's tools hold and launch as that supervisor alone, so its launches
  take only its own seats (`docs/role-agents.md`, 「Which agent a run takes」).
- `agent_road_add`, `agent_road_set`, `agent_road_remove` and `agent_road_move` call `POST
  /role-agents/{agentName}/roads`, `PATCH /role-agents/{agentName}/roads/{position}`, `DELETE
  /role-agents/{agentName}/roads/{position}` and `POST .../roads/{position}/move`, each naming the agent, and answer
  the agent with its `roads` as they then stand (`docs/role-agents.md`, 「An agent's roads」).
- `supervisor_account_list`, `supervisor_account_add`, `supervisor_account_set` and `supervisor_account_remove`
  call `GET /supervisors/{supervisorName}/accounts`, `PUT /supervisors/{supervisorName}/accounts/{service}`,
  `PATCH` and `DELETE` of that same address, each naming the `supervisor` and, but for the list, the chat
  `service`; the add takes `number` and `secret` both, the change either, `secret` the saved secret's name and
  never its value. They answer as the routes answer (「supervisors」 above; `docs/supervisors.md`, 「Its accounts
  on chat services」).
- **Installing the package.** `bun pm pack` in `packages/client` writes `agency-client-<version>.tgz`, and a
  downstream checkout names that file in its dependencies as a `file:` address. The pack carries the
  manifest, the entry point and the generated types; `openapi-fetch` comes with it as the package's one
  dependency.
- **Version and types.** The package carries the repository's version, and a test fails where the
  committed types differ from what `docs/openapi.json` generates.

## Calls agency makes

Agency reaches upstreams through what their repositories publish (the machines and the master of cards through
the slots they fill, below): brain,
pocket, testbed, gate and chat through their clients.
The tool host that serves the marketplace is registered with agency's loopback address as the receiver of installed
items (`PUT /item-receiver`) as the server of the machine's own data root stands and every
`copies_seconds` after, and then handed the origins of the installs and the kept list setting
(`PUT /catalogue-handover`); a host with no such route is left be. Each skill registry the store is attached to is read over its public HTTP API
(`docs/person-nodes.md`, 「Installing from a registry」). The job service's bodies and answers are the same kind of published thing: agency
sends and reads the types `bmo-job-client` holds, so a body is shaped by the contract it is handed to rather than by
a copy of it kept here, and a body the route cannot read is never written by accident. These routes below it are
called: as a job is written, and with each renewal
while it runs, the job service's lease is set to hold fixed what its launch read, and as the owner moves a stage's
seat the lease is renewed without that stage's two label keys and the item's labels are merged with `PATCH /items`
before it is held again; as a job is stopped, the
job service's lease is given back, and while an ended job's lease stands for its item's close, the item is read
with `GET /items/{itemId}` and the lease renewed, or, where the run carrying its commit failed, given back and the
item's `wait-reason` label merged with `PATCH /items`; as a
job is written, its item's `GET /items/{itemId}/notes` is read for its handoff, and as a job's work moves to
another session, `POST /items/{itemId}/notes` is handed the handoff the old session left; as an item is filed, the
receiver's `GET /supervisors/{supervisorName}/asked-rooms` says which room the filing was asked in, the messages the
filing names are read at the receiver's `GET /rooms/{roomId}/messages/{messageId}` and the item is raised
with the job service's `POST /items`; as the job pipeline writes an investigation's send, the receiver's `POST /spoken-lines` says, for agency's outbox, what was said in the voice messages of the item's conversation; as a further instruction is put on an item filed already, the item's own
words, the words that instruction was said in and the plan behind the work are saved in one ask of the job
service's `POST /items/{itemId}/rewrites`; as a job's review puts
its work to the owner, the job service's `GET /questions` by `itemId` is read for a question asking the same that
still waits, and `POST /questions` asks it only where none does (`docs/job-review.md`, 「The owner's word」); as a job's tool
call gone silent and idle is handed over, the same read by `itemId` says whether a question of the job's item still waits,
which holds the ask (`docs/agent-control.md`, 「A run's tool calls are held to a clock」); as a job ends, the
receiver's `POST /instructions` is handed the report for the room's supervisor; as a job's question naming the
account that answers it is told, the receiver's `GET /accounts/{account}/private-room` gives that account's
private room (`docs/agent-control.md`, 「An item's change is told to its orderer」); as a further instruction brings messages the model did not name from a room that is not the item's, the receiver's `GET /rooms/{roomId}/program-room` says whether that room is linked to it; as a supervisor's prompt is composed, the receiver's `GET /owner` names the deployment's owner by every sender number his messages carry, its `senders`, one for each messenger account of his, which the prompt tells after the chat's page, and a receiver that cannot say leaves the prompt composed without that paragraph; as a supervisor's background work
ends or is lost, that same route is handed, through the outbox, an order for the supervisor in the room the work
was launched in, under the sort `background` (`docs/agent-control.md`, 「Background work on a line that carries it
apart」); after a
chat program's first send, that same route is handed one fact for each of the session's servers its
program did not attach (`docs/agent-control.md`, 「dsh's providers: OpenRouter and DeepSeek」); and before a supervisor's send opens a fresh
session in place of one it had, the receiver's `POST /handoffs/{sessionId}` is asked for the old session's
handoff — the supervisor's name for its one session across rooms, `<supervisor>@own-<room>` for the session of
a room with a program of its own — with `reason` and `room` where the send names one, while agency still names the session, and
waited on (`docs/sessions.md`, 「A restart hands the session over」); and every minute the job service's `GET /queues`, `GET /items` with `state`
`open`, `GET /items` with `state` `draft`, `GET /items` with `state` `held` and, for the item scratch sweep
(`docs/worker-bench.md`, 「An item's scratch」), `GET /items` with `state` `draft,open,leased,held` are read, and its events as a page, `GET /events` with `Accept:
application/json` past the cursor agency keeps, narrowed to `item.created`, `item.changed`, `item.wait-ended`, `note.created`,
`question.created`, `question.due` and `reply.created`, an item's title asked of the gate as the item is raised or
changed (`docs/worker-language.md`, 「What agency translates on the way in」), a note on the item of a job that runs
handed to that job (「assignments and
jobs」, 「Words and notes for a running job」); an idle agent, and every change of an item or a job that calls
for a judgement, is told to the item's orderer through the receiver's `POST /instructions`, as an order of one
line under the sort `job` with a kind of its own, carrying `publisher` where the kind's tag is not its first word
(`policy/job-notices.toml`, `[tags]`), and a job failed in another room to the private room of the ordering
supervisor's account the same
way, each owed in agency's outbox and sent again until the receiver takes it, a standing one told
again under its kind while its condition holds; and an instruction for a question a settling reply answered,
or for a standing notice whose condition ended, is withdrawn with `DELETE /instructions/{id}` (`docs/agent-control.md`, 「An item's change is told to its orderer」, which tables every
kind, event and code); the question a reply settled on its recommendation is read with `GET
/questions/{questionId}` for its item; the items a held item waits on are read with `GET /items/{itemId}`; the orderer is found by reading the item and the items it was raised from with `GET
/items/{itemId}`, by their `raisedBy` field, else their `raised-by` label, up the chain; and for pull request reviews the job service's `GET /items` by the `pr` label,
`POST /items`, `POST /items/{itemId}/notes` and `PATCH /items/{itemId}`; every few seconds, for the jobs whose
item's close merged its commit (`docs/role-agents.md`, 「When an agent is busy」), the job service's `GET /items`
with `close` `waiting-batch` and every state not ended; every few seconds, for a deployment that did not go live
(`docs/agent-control.md`, 「A deployment's end is told」), the progress record under the deploy
root of every repository agency holds on this machine, the user manager's `systemctl --user is-active` for a
run's unit, and that unit's journal through `journalctl --user`, the testbed's event line
for an event no hook took, and, for a run that went live, the deployment record `deployed.json` beside it; at
each flush of the deploy queue (`docs/agent-control.md`, 「The deploy queue is flushed every hour」), the job
service's `GET /items` with `close` `waiting-batch` (the states not ended for what is deployed, the ended ones too
for the entries to take back once their commit is live), and, in the base checkout of each repository with a commit
waiting, `git ls-remote` for its remote's `main` and the testbed's verb `bmo-testbed deploy --commit <commit>
--message <why>` (the testbed's `docs/boundary.md`, 「`deploy`」), which starts the deployment in a unit of its
own and returns; as a checkout is put on a job's branch where its repository names no setup script, the testbed's
verb `bmo-testbed setup` in that checkout (the testbed's `docs/boundary.md`, 「`setup`」, and `docs/worker-slots.md`,
「A job's own branch」); when a screen asks where items stand (`docs/api.md`, 「item states」), the job service's
`GET /items` with `ids`, once for the items asked for and once more for the items carrying any of them that was
merged, beside that progress record of every repository with one of that item's commits waiting; and once an hour GitHub's search through
`gh api graphql`, a search for the owner's login (`user:`) (`docs/pull-request-reviews.md`). What the organisation says is
asked of the authority when a judgement needs it and kept nowhere (「Who a caller acts for」 above): in a BMO
deployment the web's account service, reached at `WEB_ADDRESS` with `WEB_TOKEN`, or the file `WEB_TOKEN_FILE`
names, else from the web unit's `env/web.env` under the data root where the process's environment names neither.
It asks the chain's routes through the base library `bmo-chain` (bmo-chat's `docs/chain.md`), as agency the unit
that declares its kinds. Where none is named, agency stands alone: no account heads any unit, and every chained setting says nothing, so
its default stands. Whether a person heads a unit is the chain's answer of who writes the unit's link of the
resource's kind, `GET /chain/kinds/{key}/links/unit:<id>` in the person's name answered with `writable` true, and the units under a unit are
`GET /units/{unit}/subtree` in the reader's name. Who may see, change or use a row, and whether a person is a
platform administrator, are the account service's relations (`docs/account-isolation.md`, 「Relations」), asked on
the service's own token as a call or a run is judged: `POST /relations/check` with `subject`, `relation` and
`object`, answered `allowed`, and `POST /relations/checks` with `checks`, a list of them, answered `allowed`, a list
in the order asked; a platform administrator is one answered true for `admin` on `platform:root`, and `supervisor add` naming no
owner asks `POST /relations/subjects` with that relation and object for the `user:<id>` who hold it. The owner
relations of the rows agency files under an account or a unit are written with `PUT /relations` and removed with
`DELETE /relations`, each one tuple and idempotent, after each change a route made, on a beat and as the server
starts. The authority is asked, as a record is issued for a person's account and as a resident program's send begins, for the
declared kinds with `GET /chain/kinds` and for each app's two settings for that person with `GET
/chain/kinds/{key}/resolve?person=` (`docs/tools.md`, 「The apps a person reaches」). As its server stands, and
again where a resolution finds one undeclared, it declares the settings its prompt layers read with `PUT
/chain/kinds/{key}`, `agency.org-instructions`, `agency.persona`, `agency.personal-instructions`,
`agency.personal-instructions.text` and `agency.maintainer`, and as a prompt of an agent of an account is composed it asks them for that
person with `GET /chain/kinds/{key}/resolve?person=` (`docs/prompt-layers.md`, 「The settings agency declares」).
Each is the
documented route of the unit that holds what must reach it; agency keeps no client of these units and no
store of their rows. A consumer registered at the `supply` hook is asked at the address it registered and never
at one agency knows of itself (「Hook points」); as a person's run moves to another supply source or finds none
left, the receiver's `POST /instructions` is handed, through the outbox, one fact for the supervisor in the
room the run answers, marked `ridesForGood` so it opens no send, no source left carrying the fixed line
`supply-closed` as its `line` for the room to hear at once, and no source left is withdrawn with `DELETE
/instructions/{instructionId}` once a run of that supervisor there goes out again (`docs/supply.md`, 「The facts
told」).
Of the brain it asks an agent's own brain made as the agent is registered, found by the agent's key,
let go whole or only found for a preview, the pieces apps declare for the agents' prompts, and the
base layer of the agent's persona that prompt ends with; and for a supervisor's sleep (`docs/sleep.md`), the
newest summary of its sleeps (`GET /brains/{brainId}/memories` by the type `reflection` and the label `sleep`),
the tending started and read before a sleep (`POST` and `GET /brains/{brainId}/tending`),
the consolidation state since it (`GET /brains/{brainId}/consolidation` with `since`), and the summary written
(`POST /brains/{brainId}/memories`). For the same sleep it reads the arbiter master's picture (`GET /cluster`) for a
card under a claim, and hands the receiver's `POST /lines/{agentName}` the record-only line `slept`. For a
notice of an item's job it reads what the orderer's brain holds about the item (`GET /brains/{brainId}/subjects`
by the type `item` and the item's number, then `GET /brains/{brainId}/memories` by that `subjectId` and the
status `active`). Of the brain's health (`GET /health`) it reads how the last quarter hour's recalls went
(`docs/agent-control.md`, 「A recall that falls behind is told to the owner」). Of the tool host it asks, on its control socket
with the issuer token, a session token for each program and run that holds a capability, which it takes
back, the asynchronous calls still running (`GET /uses`, `state=running`) before it takes back a token a
supervisor's replaced program carried, a namespace's facts, the paragraph on finding and using tools that a chat launch's
system prompt carries, and, after a chat program's first send, the servers its session token's clients
reached (`GET /tool-sessions/{token}`, its `connected`), where a host that saw none says nothing; and through
`bmo-pocket`'s owner verbs it puts, takes and lists an account's personal tools (「personal-apps」). Of the gate it asks
what the send reading attaches for a job's first prompt, read over the brain of the supervisor the call names
in its `agent`, and attaches the entries it answers to that prompt, the services' sheet apart; it asks
`POST /translations` for the English of what a person wrote for a job's worker, the owner's part of its
preamble and the words handed to a running job, waiting for the answer no longer
than its own bound (`docs/worker-language.md`, 「What agency translates on the way in」); and it
reads the gate kinds and their order as the gate publishes them, so no copy of the gate order stands here. Of the
mail service the DeepSeek top-up asks, while DeepSeek's sign-in waits on a code or a link it mails, `GET
/accounts` for the account carrying the DeepSeek login's address, then `GET /accounts/{accountName}/messages` with
`q` naming DeepSeek's sender and `after` the moment the sign-in began, and `GET
/accounts/{accountName}/messages/{messageId}` for each message's bodies (`docs/tools.md`, 「Where a person is
asked」). It reaches the service filling the
`web/mail` slot under agency's key, acting for the owner key `BMO_MAIL_OWNER` names, else the mail unit's
`accounts.administrator` in `env/mail.toml` under the data root, with the role `administrator`.

- **A supervisor added from the shell** is the receiver's `POST /supervisors` (`docs/cli.md`), asked under agency's
  key with no `Owner-Key`.

- **Whom a call to the receiver acts for.** Every receiver route above, the instructions, the handoffs and the kept
  lines, is the deployment's own delivery to the agent or room it names, made under agency's key, the receiver's
  token behind it, with no `Owner-Key`, the receiver's grant for the platform's own calls. No call agency makes to the receiver or to the
  artifact service acts for an agent; an agent's own reach of the artifact service is its MCP server's and its
  archive verb's, under the account or the unit its program holds (`docs/agent-ownership.md`, 「What the
  supervisor's row carries」).

- **The slots agency reads.** `agency/machines` and `agency/cards` are the core's contracts for a service of
  machines and a master of cards: whatever fills a slot (the account service's attachments, read under agency's key
  through `env/web.env` of the data root and kept a minute) is called at its attached address with agency's key as
  the bearer. A failure answers `{code, error}`. With a slot unfilled, this machine is the only one and no card is
  asked; a filler that does not answer is a fault, never an empty answer.
- **`agency/machines`.** Times are epoch milliseconds; fields not named here are ignored.
  - `GET /nodes?after={name}` answers `{items, more}` in the list's order, each node `{name, label, kind, state,
    role, detail, checkedAt, up}`: `kind` `ssh`, any other word a node reached through a hub; `state` a word;
    `up` whether its link stands.
  - `GET /nodes/{name}` answers one node, 404 for none. `DELETE /nodes/{name}` takes it off the list, 404 for
    none.
  - `GET /nodes/{name}/target` answers `{host, port, user, keyPath, shell, sshArgs, hubAddress, hubTokenFile,
    agentName, hubVariables}`: an ssh node's login, `sshArgs` the `ssh` arguments of a batch login ahead of the command, empty
    for a hub node, whose hub's control address, control token file and agent name stand instead, and `hubVariables`
    `{key, credential, port, streamPorts}`: the names of the hub's control key, scoped credential, control port and
    stream ports variables. A hub node answered without all four is not reached.
  - `GET /machines/local` answers `{name, label, kind, standing}` for the filler's own machine, `standing`
    `{reading, alerts, browsers, scopes, largest}` or null: `reading` `{at, load1, threads, memTotalGb,
    memAvailableGb, swapTotalGb, swapFreeGb, diskFreeGb, memory, cpu}`, each pressure `{some, full}` of
    `{avg10, avg60, avg300}`; each alert `{cause: "memory", fullPct, alertPct, minutes}` or
    `{cause: "disk", freeGb, limitGb}`; each scope `{scope, megabytes, browsers}`; each largest process
    `{pid, name, megabytes, scope}`.
  - `GET /events?kinds=machine.changed&machineName=local` is a stream of server-sent events, each data
    `{kind, data}`, `data` of a `machine.changed` the machine as above.
- **`agency/cards`.** A run on a registration naming a card service asks the filler `POST /demands` for one card,
  reads `GET /demands/{demandId}` with its answer held open, and gives the demand back with `DELETE
  /demands/{demandId}`; health reads `GET /cluster`, and the gateway's launcher reads it on its beat for each
  service's standing instances (`docs/own-llm.md`, 「An engine the card master stands」). With the slot unfilled, no
  demand is asked and a run on such a registration is refused. The demand and cluster bodies are the filler's
  `docs/api.md`, 「Demands」 and 「The cluster」, the fields read in `crates/harness-machine/src/card_master.rs`.
- **The gateway's door asks the master too.** The gateway's front, for a request on a registration naming
  a card service with no instance standing, asks `POST /demands` for one card with the door as its `ref`,
  reads `GET /demands/{demandId}` with `waitMs` until it is granted, and gives it back with `DELETE
  /demands/{demandId}` once the last request waiting on it has ended; as it first finds the slot filled it reads
  `GET /demands` and gives back every demand under the door's reference (`docs/own-llm.md`, 「The gateway」).
- **`receiver/speech`.** The speech service keeps each account's own voices, called under agency's key with the
  account in `Owner-Key`: `GET /voices?after={name}` answers `{items, more}`, each at least `{name}`; `PUT
  /voices/{name}` writes one, the same body again changing nothing; `DELETE /voices/{name}` removes it, 404 for
  none. The bodies are the filler's `docs/boundary-api.md`, 「Account voices」. With the slot unfilled no voice is
  written or removed; a filler that does not answer holds up no install or removal, and the next settling asks
  again (`docs/person-nodes.md`, 「Keeping the copies」).
- **Where the gate is.** `BMO_GATE_URL` names its address and `BMO_GATE_TOKEN_FILE` the path of the file
  its token stands in. With no address, no reference is asked and a job carries only its own
  words.
- **Where the brain is.** `AGENCY_BRAIN_URL` names its address and `AGENCY_BRAIN_TOKEN` the token it is
  called with, or `AGENCY_BRAIN_TOKEN_FILE` the file it stands in. With no address, no agent has a brain: nothing is made, counted or let go.
- **A person's PC's hub.** The node service's target of a hub node names its hub's control address, the hub's
  settings file, and the agent; for a PC's workplace and link agency asks that hub itself — `GET
  /status`, `POST /exec`, `POST /upload` and `POST /listen` — and runs the hub's
  executable `AGENCY_MACHINE_HUB` names in its `connect` mode for each byte stream, each with a control credential
  scoped to that agent alone, made from the hub's control key and never the control token
  (`docs/person-nodes.md`, 「Who reaches a node」).
- **The account a brain is filed under.** The brain keeps one brain per agent, keyed by an account key
  and the agent's key, and never makes one by itself. A brain agency makes is of the kind `agent`, and an
  agent's brain is found by its key among the brains of that kind alone, so a unit's org brain filed under
  the same key never answers for an agent. A brain agency makes carries, as the account key,
  the id of the login account owning the agent; as the agent's key, the agent's registered name — the key the brain tool
  and the gate look a brain up by. The brain reads no meaning into the account key. With no account to
  file it under, agency makes no brain and logs that it made none.
- **The base persona.** At a chat launch the agent's brain, found by its key, is asked for its persona
  rendered of the layer named `persona` alone; a brain that holds no such layer gives none.
- **The persona's values.** A persona piece keeps placeholders: two opening braces, a key of lowercase ASCII
  letters, digits and hyphens joined by dots, and two closing braces, such as `{{owner.name}}`. The
  deployment keeps their values outside every repository, in a TOML file whose path
  `AGENCY_PERSONA_VALUES` names; a key's dots walk the file's tables to a string, so `owner.name` is the
  `name` of its `[owner]` table, and nothing else of the file is read. With no file named, a file that does
  not read, or a key it holds no string for, the placeholder stays unfilled and the brain's persona is not
  used.
- **Making an agent's brain.** As a supervisor is registered (「supervisors」), the brain is asked for the agent's key first; where it answers one, nothing is made. A brain
  that cannot be reached, or refuses, leaves the agent registered and the failure logged.
- **The apps' pieces.** As a prompt of the `chat` or `worker` line is composed, both lines' pieces are read
  (`GET /prompts?line=`) and fill the places agency's texts hold for them (`{{app:<part>}}`), each held to the
  talk duty and the role it names; a text with no line for a place of its own takes that place's pieces at its
  end. The answer is kept in `agency/app-guidance.json` under the data folder and stands in while the brain does
  not answer; with neither, the composition is refused with the reason. A deployment with no brain composes with
  none.

Each surface is a crate of its own repository, declared in the workspace manifest and allowed by
the declaration's `base_libraries`, which the testbed's `dependencies` check holds; every other crate of another repository, a downstream's client among them,
stays outside the boundary.

It calls no downstream but the job service's lease, item and event routes and the receiver's instruction
and owner-notice routes: the lease renewed or, for a stopped job, returned; the items, queues and events
read; the report handed over as a job ends, an orderer told of each change of its items and jobs and the
owner of what only he can act on, a chat session told of a server it lacks, and a room's supervisor told of
background work it launched there that ended or was lost. The gate and the receiver
reach it through the hook point above for everything else.

- **A test's ground reaches no peer.** A server a test stands is handed an environment built for it, with
  no deployment's peer address or token inherited from the worker that runs the suite; it names a peer
  only where the test itself names one, and it marks itself a test's. Every call in this section — the
  job service's lease, the receiver's instruction, notice and handoff, the job service's queue, item and event reads — is then not made, and the line saying so is logged. A test
  that wants a stand-in calls the call itself with a map of its own, never through a test server's
  ground.

## Not on this boundary

- **No agent rows, worker rows or tiers stand behind this boundary,** so these are no routes of it: `/agents`
  and `/agents/{agentName}` (a supervisor is `/supervisors`, a role `/roles`); `/agent-roles` (`/roles`);
  `/workers` and every route under it (`/repositories`); `/seat-requests` (`/slot-requests`); the pool's
  `GET /pool`, `GET /roles` of the pool's roles and `PATCH /pool/limits` (how many of a role's runs go at once
  is the count of its agents);
  `/tiers`, `/work-keys`, `/fold-ratios` and `/pin-checks` (an order's entries and a row's compaction
  threshold); and the route table, a supervisor's provider order and the per-key choices of `/fallback`, which
  keeps the Claude accounts alone; and `/stand-in`, since nothing stands in for a supervisor's road.
- **No warming route:** agency's settings carry no keepalive switch; a supervisor's warming is a field of its
  row.

`GET/POST /digests`, `GET/POST /searches`, `GET /searches/{searchId}` and `GET/PATCH /research-settings`,
with the tools `browse`, `remote_browser`, `research_branch`, `unread_pages`, `song` and `news_due`, are
gone: each only wrapped a call into an upstream the caller reaches directly. A digest, a research, a
browse and the morning news are ordinary sessions started with `POST /sessions` and the instructions
their caller hands in, and the session calls the upstreams it needs through their own MCP servers.

The agency's job client and its lease taking are gone; the harness takes the lease and hands the item's
content to `POST /jobs`. The hooks the job service and the brain registered here are gone; agency calls
the brain's client itself. The chat's procedure documents, the tool that served them and the platform's
operations rulebook are retired: what a supervisor needs at the moment it acts comes as a notice's next step and as
a tool's manual handed with its first call.
