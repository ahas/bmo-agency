# Supervisors

A supervisor is the conversational axis of agency (`docs/agents.md`, 「Two axes」): an agent that owns
rooms and talks with people. Every conversational agent is a supervisor, the one a deployment seeds and
every one added on the console alike; no supervisor is of a kind apart. This document states what a
supervisor's row and settings hold, how one runner carries every supervisor's sends, how a supervisor of
the `room` scope keeps a session in each room, how a supervisor is started afresh, and what a supervisor
hands to a role. What each supervisor owns apart from the others is `docs/agent-ownership.md`.

## What a supervisor row holds

- **One row of the `supervisors` table is the supervisor's whole declaration.** Nothing in the code lists
  the supervisors or answers a question about one by its name.
- **Who it is:** its name, the key every reader finds it by; its label; its call names, the words beside its
  label that call it in a room (「Its call names」 below); its owner, the login account it belongs to, never none, since an organisation holds no supervisor; its mark on a screen;
  whether the deployment seeds it; whether it serves the platform (「Serving the platform」 below); and the one
  room it answers, where it answers one alone (「A supervisor of one room」).
- **What it is told:** its own prompt folder, the documents its system prompt is composed from, and its
  brain folder, whose base persona its system prompt ends with (`docs/agent-documents.md`).
- **How it converses:** its session scope and its prompt shape (「One runner」 below).
- **Where it runs — its roads:** a list in the order a person sets, one road at least, each one provider, the
  account where the provider holds logins, one model of it, the effort and the thinking its sends go out with
  there, the advisor its program may consult where the provider takes one (`docs/provider-order.md`, 「The
  advisor」) and, on the registry's provider, the answer ceiling (`docs/provider-order.md`, 「What a road is」).
  Every supervisor holds its own, set on its row as an agent's are set on the agent (`docs/role-agents.md`,
  「An agent's roads」). The first road's fields stand on the row as `provider`, `account`, `model` and the rest,
  a write of them changing the first road, and the list is changed one road at a time through
  `/supervisors/{name}/roads`.
- **Its road in use:** one road of the list is the one it runs on now, the first unless the owner chooses another
  with `POST /supervisors/{name}/roads/{position}/use`. The choice changes no rank. A send tries the road in use
  first and then the others from the top, and goes out on no road the list does not hold. The row marks the road
  by its provider, account and model, so the mark stays on it through a move or a change of that road; removing
  it puts the first road in use again. A supervisor's roads are walked in this order wherever another run
  takes them.
- **Its card rank:** the rank the demands of every run for it are asked at on an engine the card master stands, the
  lower first, or none for the default (`docs/own-llm.md`, 「An engine the card master stands」). What the rank
  means is the arbiter's; which supervisor stands at which is the owner's to set here.
- **The road its researches take:** which road the researches it asks go out on (「The road its researches
  take」 below).
- **Its cache warming, switched per provider:** for each provider, whether its resident
  program's prefix is kept warm while it is idle on that provider (`docs/keepalive-schedule.md`). A
  supervisor is the only thing agency warms.
- **Its compaction threshold:** the share of its model's window its session may fill before the session is
  folded or handed over (`docs/sessions.md`, 「Session compaction」).
- **Its upkeep of a send:** its gate switches, its sampling and its voice, which agency keeps and a send's
  consumer reads; and the repository its TODO items go to (`docs/repositories.md`).
- **Its draft questions** are the receiver's, kept by the receiver and shown on the supervisor's page in the
  console; agency holds none of them and names the supervisor a session is for, so the receiver reads the
  supervisor's own (「What a session's state names」 below).

## The road its researches take

- **A supervisor's row says which road the researches it asks go out on,** the same setting on every supervisor
  of every account: the research agents' own, the default, as their role and seats give it; the supervisor's own
  roads, as its sends walk them; or one road chosen for them, judged as a supervisor's road is.
- **A research names the supervisor whose send asked it as `askedBy`,** and reads its role for that supervisor
  (`docs/api.md`, 「roles」): `askerResearchRoads` holds the roads the setting names, which the research walks first,
  each started naming no seat and that road whole, before the roads its seats follow and then their own; each send
  of a run on such a road goes out on the setting's entry for it where no agent of the role stands on it. A road
  the setting names that cannot take the run now is passed over as any road that cannot is
  (`docs/provider-order.md`, 「Whether a road can answer」), and the walk goes on to the next.
- **A model named for one research outranks the setting,** since such a run goes out on the road it names alone.

## Its call names

- **Its call names are the one list of words beside its label that call it in a room,** kept on its row's
  `aliases` column; no other column holds a word that calls it. The receiver wakes the supervisor on a message
  that holds its label or one of its call names, in either case.
- **They are written by `PATCH /supervisors/{supervisorName}`** as a list (`docs/api.md`, 「supervisors」), the
  whole list each time: at most the supervisors policy's count, each name one to the policy's length of
  characters once trimmed, and none holding a comma (`policy/supervisors.toml`). An empty list or null leaves
  it none. A list outside those bounds is refused whole and nothing is written.
- **They are read as one line,** the names joined by a comma and a space, as `aliases` on `GET /supervisors`
  and `GET /supervisors/{supervisorName}`. Every reader splits that line at its commas, which is why no name
  holds one.
- **A supervisor of the `pieces` shape is told them,** with its label, in its system prompt (「What a send is
  given」 below). A change of either moves that prompt: its next send in each room is sent the prompt as it now
  is, and the session is then replaced while it is quiet (`docs/sessions.md`, 「Session replacement」).

## Its icon

- **A supervisor has an icon of its own,** an icon name of the console's set, which the console draws it by on its
  card and wherever it names it, so two supervisors read apart at a glance. One holding none is drawn by the
  supervisor role's icon; one added from the console starts with the added supervisor's icon the policy names.
- **It is changed with the supervisor's other fields** (`docs/api.md`, 「supervisors」), and null or blank takes it
  back to the role's.

## Its name tag

- **A supervisor may carry a name tag:** the words its answers carry before them where they go out in its
  owner's own account rather than through an account of the supervisor's own, so a reader of the room tells
  them from the owner's. One line of at most forty characters, an emoji in it as its owner writes it, kept and
  answered as written; set and taken back by the supervisor's change (`docs/api.md`, 「supervisors」).
- **None stands for the default,** which the one that sends composes from the supervisor's label: the
  receiver's policy writes it.

## Its accounts on chat services

- **A supervisor holds accounts of its own on chat services,** one supervisor to many: each a chat service's key,
  the account's number on that service (the one a room's member list shows it under) and the name of the saved
  secret its sign-in is kept in, never the secret's value. A Telegram bot is one, the bot's number its token's part
  before the colon. One service holds one account of a supervisor's at most.
- **They are the supervisor's alone:** listed, added, changed and removed by the supervisor's own routes
  (`docs/api.md`, 「supervisors」), the console and the agent's verbs alike, and gone with the supervisor. An agent
  reaches them through agency's MCP tools `supervisor_account_list`, `supervisor_account_add`,
  `supervisor_account_set` and `supervisor_account_remove` (`docs/api.md`, 「The harness plugin」).
- **What they are for:** a room whose member list holds one of a supervisor's accounts is one it answers through
  that account; one holding none is answered in its owner's own account, behind its name tag (「Its name tag」).
  The receiver matches a room's members against them (its `docs/wake.md`, 「Who reaches the session」), and a chat
  service sends a supervisor's words through the account the secret signs in.

## Sharing memories

- **A pair is two supervisors that read each other's memories,** kept in `supervisor_memory_shares` until either
  side takes it off or a supervisor of it is removed. It is not passed on: two partners of one supervisor do not
  read each other.
- **Making a pair** takes `editor` on both supervisors, and each owner `viewer` on the other's supervisor, so that
  no memory reaches another person.
- **A partner is read** while the reader's brain switch is on, the reader holds `viewer` on the partner's memory
  (`docs/account-isolation.md`, 「Relations」) and its owner `viewer` on the partner; where the account service
  does not answer, none is.
- **Taking a pair off** starts both supervisors' sessions afresh through their handover, since they hold what they
  read (`docs/session-resets.md`, 「What a reset is」).

## A supervisor of one room

- **Its row names the room,** `bound_room_id`, set as the row is made and changed by no route; a room's move takes
  it to the new number. A row that names none answers any room it is put in.
- **It is listed only where asked for.** `GET /supervisors` leaves it out unless `bound=all` asks, the single read
  answers it with `boundRoom`, and nothing picks it as an account's supervisor: an account notice's voice, a
  shared item's review, what a person's instruction may name, the agents' listing and the attachments listing.
- **Nothing leads from it elsewhere,** each refused 409 `room-bound`: a relay or a chat from or to it, a memory
  share on either side, an account on a chat service, being the research supervisor and serving the platform.
- **Its brain is left out of the brain's lists,** found by its agent's key alone.
- **It works only an item of its room:** one whose `roomId`, else `scope`, is that room, whatever its `asked-in` or `told-in` label says, never one of another room or of none. Filing from
  elsewhere, and rewriting, assigning, launching, moving, reviewing or stopping any other item, or taking a plan
  from one, is refused 403 `forbidden`; its TODO entries read and change the items of its room alone.
- **It never holds the shell or the files,** whatever its tool limit names (`bound` in the supervisors policy); with
  no limit it holds everything offered but those and what operates the platform. Its program is handed the tool
  host's entries in the place of the servers, as one on a node is.
- **Its records name the entries they reach:** every entry the tool host serves and the entries of the MCP servers
  attached to it, but those that reach past its room: the ones the policy withholds, and the ones whose tool states
  it (`lists.beyond_room` of its `[entry.facts]`). None is issued where either list cannot be read.
- **It is kept through `room-supervisors`** (`docs/api.md`), where only its owner adds to what it is handed.

## Its settings

- **Every supervisor holds settings beside its row,** a row of the `supervisor_settings` table keyed by its
  name, every default standing where it holds none: its reference switch, its brain switch, its step recall
  switch, its tool limit, its persona, its output languages and its generation settings, with who saved them last and when. Its
  thinking and the registration it runs on at the registry's provider are its road's (「What a supervisor row
  holds」 above), and a save of the settings changes them on the road.
- **What a send reads of them is its prompt shape's.** A send of the `pieces` shape is composed with the
  persona its settings hold (「What a send is given」 below) and asked with its generation settings; a send of
  the `window` shape is composed from the chat documents and its brain's persona (`docs/agent-documents.md`,
  「A supervisor of the window shape」), and its settings change nothing of it.
- **The reference switch** says whether the gate's reading of the supervisor's brain reaches its sends — the
  sheets, memories and rows that attach in front of its words with no pick, and the index it reads the brain
  through; the supervisors policy names the default where its settings never held it. Off, every place the gate's
  reading reaches a supervisor's send or run is closed, and the brain's own tools stay, so the supervisor still
  recalls and learns by its own calls and is handed nothing it did not ask for:
  - its session record holds none of the capabilities the roles policy names as the reference's (`reference`:
    `gate.reference`, the gate's reading of the index and its pieces), on its own sends;
  - the receiver, which reads the switch on the settings page beside the brain switch, composes the room's block
    and the send's core as it does for a brain switched off: no brain index, hint or due line in the block, and no
    core asked of the gate;
  - a job launched for that supervisor is handed no entries of the reading either: its first prompt asks the gate
    nothing (`docs/api.md`, 「assignments and jobs」).
  The brain switch off closes all of this whatever the reference switch says.
- **The brain switch** says whether the supervisor's brain reaches its sends, on where its settings never held
  it. Off, every place the brain reaches a supervisor's send is closed, and nothing else changes:
  - its session record holds none of the capabilities the roles policy names as the brain's (`brain`:
    `room.chat`, which every entry of the brain's tool asks; `gate.reference`, the gate's reading of the index
    and its pieces; and `brain.lessons`, the lessons form a run working for it holds), on its own sends;
  - the receiver, which reads the switch on the settings page, carries no brain index, hint or due line in the
    room's block and asks the gate for no core for its sends (the receiver's `docs/drafting.md`, 「A supervisor
    whose brain is off」);
  - a job launched for that supervisor asks the gate nothing for its first prompt, whatever its reference
    switch says, and the job's run is handed no sheet and no row of that brain.
  The base persona a `window`-shaped supervisor's system prompt ends with is its identity, not its memory, and
  stays. The brain's memory tool asks only `room.tools`, which other tools share, so the switch does not take
  its entries away; the tool limit below does, where it leaves `room.tools` out.
- **What a service of the deployment left in that brain reaches a send as the brain's own content does.** A live
  application service declares rows that stand in every agent's brain — what an agent working there must know
  about it, and how it is used — and the gate hands them to a send beside the sheets and the due memories (the
  brain's `docs/design.md`, 「What a holder leaves」; the gate's `docs/reference-selection.md`, 「What a send is
  given」). Agency declares none of them, changes none and withdraws none: the brain lets only the service that
  left a row end it, and that service withdraws its own rows when it is disabled. The brain switch above closes
  these rows with everything else the brain reaches, and a supervisor holding no brain is handed none. A job
  launched for that supervisor is not handed the sheet of these rows: its first prompt leaves it out of what
  the gate's reading answers (`docs/api.md`, 「assignments and jobs」).
- **The step recall switch** (`loopRecallOn`) says whether the supervisor's brain is asked again after each step
  of its sends, on where its settings never held it. Off, a record issued for a run that works for that brain, the
  one `BMO_BRAIN_AGENT` names or else the send's agent, names `BMO_BRAIN_LOOP_RECALL` as `off`, and the brain's
  tool answers a step recall empty.
- **The live talk** (「The live talk」) is set by `liveOn`, `liveAnswer`, `liveRoad`, `liveExchange`, `liveHearing`,
  `liveVoice`, `liveSilenceMs`, `livePatienceMs` and `liveForwardness`. `liveOn` says whether it is on, off by default. `liveAnswer`
  names who answers it: `separate`, a session of the talk's own and also what null stands for, or `working`, the
  supervisor's own. `liveRoad` is the provider and model the separate session takes, null to follow the
  supervisor's. `liveExchange` says whether the two sessions pass words to each other, on where it is null.
  `liveEffort`, `liveThinking` and `liveAdvisor` are the effort, thinking and advisor of the separate session, and
  the supervisor's roads give it none of the three: a null effort is the lowest level its model takes, a null
  thinking is `live_thinking` of `policy/supervisors.toml` and a null advisor is none. Thinking off leaves thinking
  out only on a model that takes it off; another decides for itself at its effort level whether to think. A save naming `liveRoad` or
  one of the three is refused where the model that session takes does not take the effort or the advisor as they
  would stand. The settings read answers what the session takes as `liveTaken`, leaving out what a model the
  supervisor has since moved to does not take.
  `liveRoad`, `liveExchange`, `liveEffort`, `liveThinking` and `liveAdvisor` act on the separate session alone. `liveHearing` and `liveVoice` are the numbers of
  speech-service registrations, which the voice service keeps and judges the use of at each call; none is the
  default hearing and the supervisor's own voice. `liveSilenceMs` and `livePatienceMs` are the silence after
  which a line judged finished or unfinished is sent, within the bounds of `policy/supervisors.toml`, the second
  never shorter than the first. `liveForwardness` says how forward it is in a talk of several: `asked`, also what null stands for,
  speaks when called or being talked with, `pauses` may also add something when nobody speaks on, and `free` after
  any line. A save of any of them starts no session afresh, and `GET /supervisors` states
  all twelve on each supervisor, the defaults filled in for all but the road, the effort, the thinking, the
  advisor and the two registrations.
- **Reviewing a talk once it has ended** is no setting of a supervisor: it is the installation's one
  `liveReview` switch of `PATCH /settings`, off by default, which the console offers to the platform's
  administrators alone, and it holds for the platform's supervisors and those an administrator owns
  (`docs/api.md`, 「settings」).
- **The output languages** (`messageLanguage`, `voiceLanguage`, `briefingLanguage`) each hold one kind of outgoing
  words, its messages, voice messages or voice briefings, to one language of the supervisors policy's list for it.
  Null, the default, holds it to none, so the supervisor answers each person in theirs. A set one comes before the
  language of the person spoken to; an account's language and the installation's choose no words of the
  supervisor's. A save of any of them starts no session afresh, the settings read answers the offered lists as
  `outputLanguages`, and `GET /supervisors` states the three on each supervisor.
- **The tool limit** narrows what the supervisor's sessions hold, in the shape a role's session's
  `toolsAllowed` has (`docs/api.md`, 「sessions」): a list of capabilities, or none for everything, as every
  supervisor holds by default. A list is the whole of what its sessions keep, on its own sends, and it
  never widens them (「What each capability stands for」 below):
  - of the tool host's entries, only those asking a capability it names, since the session record keeps only
    those of the chat line's and the supervisor bundles' capabilities it names;
  - of the servers the chat configuration starts outside the tool host, only those standing under a capability
    it names; every other is not in the supervisor's MCP configuration, which is strict, so no server the
    configuration does not name rides on the program either;
  - of the supervisor's own program's built-in tools, only those standing under a capability it names and the
    one the chat line keeps for every limited supervisor; no other built-in tool of the program is there, a tool
    the map below names and one a later version of the program adds alike. A run it hands off holds its
    role's own (「What each capability stands for」 below).
  A save names only capabilities the supervisor could hold; any other is refused.
- **The persona** is a text of at most the supervisors policy's length, or none, and a persona left empty is
  none.
- **A save is checked whole before anything is written** and overwrites what it changes, marking the
  settings it changed as saved. A field no save names is refused, as is a value outside its setting's bounds.
  A save that changes the reference switch, the brain switch, the step recall switch or the tool limit starts
  every room afresh, as one changing the generation settings does, since each changes what a session is handed
  at its start.

### What each capability stands for

- **What the chat line holds outside the tool host stands under a capability the run-lines policy declares**
  (`policy/run-lines.toml`, the chat line's `held`), and a limit that leaves the capability out leaves all of it
  out:

  | Capability | Servers of the chat configuration | On a node, in their place | At home, beside them | The program's own tools |
  |---|---|---|---|---|
  | `jobs.file` | `job`, `agency` | the tool host's `agency` namespace | none | none |
  | `web.pages` | `explorer` | the tool host's `web` namespace | the tool host's `web` namespace | none |
  | `documents.file` | `artifact` | the tool host's `artifact` namespace | none | none |
  | `program.shell` | none | none | none | `Bash`, `BashOutput`, `KillShell` |
  | `program.files` | none | none | none | `Read`, `Grep`, `Glob`, `LS`, `Write`, `Edit`, `MultiEdit`, `NotebookRead` |

  A supervisor whose program stands on a node is handed, for each capability the limit keeps, the namespace of
  the third column in place of the servers of the second, its record holding the capabilities those entries ask
  (`docs/person-nodes.md`, 「A supervisor's tools on a node」). Where the fourth column names one, the same
  namespace stands beside the servers at home, because the tool host carries entries they do not: the record holds
  the capability its entries ask as well, and a tool under that namespace is reached with `bmo use`. Nothing under
  it is shown by name there, where the server of the second column stands in the configuration and shows the
  line's own search and page reading, so no work is shown twice. A limit leaving the capability out closes the
  namespace and its capability at home as it closes the server.

- **Every other capability stands for the tool host's entries that ask it,** reached through the tool host's
  namespaces in the chat configuration, and its grant lock refuses an entry whose capability the session record
  does not hold. `room.chat` is the brain's tools and the supervisor's records; `room.tools` carries, among
  others, `bmo/worker_ask` and `bmo/app_put`; `web.read` is the tool host's web search and page fetch.
- **The program's own web search and fetch, its subagents and its schedulers stand under no capability.** The
  chat line denies the web tools and the schedulers to every supervisor (`WebSearch`, `WebFetch`, `Monitor`,
  the cron and wake-up tools), and with them `Workflow`, `AskUserQuestion`, `EnterWorktree`, `ExitWorktree` and
  `NotebookEdit`, which no supervisor uses, and leaves it its subagents (`Agent`, `Task`), for reading and searching
  inside its send and for work in its own background that ends within the session (「A supervisor's long
  work」 below). A limited supervisor's program is started with none
  of them, nor with `Workflow`, `SendMessage` or any built-in tool the table does not name.
- **A limited supervisor's program keeps two tools no capability gives** (the chat line's `limited_keeps`):
  `ToolSearch`, which loads the definitions of the MCP tools it holds, and `Skill`, which opens the skills its own
  plugin hands it (「The skills it is handed」 below); neither reaches anything else.
- **How the program is narrowed:** a limited supervisor's program is started with the program's own list of the
  built-in tools it may have, those it keeps and no other, beside the chat line's denied list with every tool
  under a capability the limit leaves out added to it (`docs/launch-lines.md`, 「What a line's program is allowed,
  by road」). A supervisor with no limit is started with no such list, so its line stays the one every
  supervisor's warm prefix stands on.
- **A limited supervisor's send goes out on Claude Code alone,** on its own road or on a gateway road. A rollback
  harness, which takes its own tools whole or not at all rather than by name, refuses the send.
- **A run a supervisor hands off holds its role's tools.** `bmo/worker_ask`, under `room.tools`, starts a run
  of the worker role on the worker line, and that run holds the worker line's own program tools,
  the shell and the file tools among them (`docs/launch-lines.md`). A limit meant to keep a supervisor away from
  files and the shell leaves `room.tools` out with `program.files` and `program.shell`.

### What confines a session allowed files

- **A session holding `program.files` or `program.shell` reads and writes as the user its program runs as,** on
  the machine it runs on, whatever that user may reach; the tool limit narrows nothing below that.
- **A supervisor of an account works on its person's node or its isolation node,** a platform administrator's
  account among them, unless it serves the platform (`docs/account-isolation.md`, 「The scope」): its program runs as that
  node's own user, and on this machine an isolation node reads and writes inside its own home alone, so the data
  root, its `env/` folder with the units' token and settings files, and every other account's home are refused it.
- **A supervisor of no account, and one serving the platform, runs as the owner's own user on this
  machine.** Allowed files or the shell, it reads everything that user reads: the data root, every unit's token
  and settings files under `env/`, every room's files and every account's data; and what it reads goes to the
  provider its road names. Such a supervisor is set on a road whose engine is not the owner's own on the owner's
  word alone, or with a tool limit that leaves `program.files`, `program.shell` and `room.tools` out.
- **Whether a road's engine is the owner's own is its provider's declaration** (`docs/provider-presence.md`),
  answered as `ownersEngine` on the provider (`docs/api.md`, 「providers, models and model files」): the
  registry's own engines and Claude Code under the owner's accounts declare it, every other provider does not.

### Its generation settings

- **The settings an engine reads as it answers,** each by the name the engine reads it under, a number
  within its bounds or a switch, as the generation policy declares them (`policy/generation.toml`): the
  answer ceiling held under the registration's own window where it holds one, and the rest sent as the run's sampling, a setting the
  chat template reads under the template's own field.
- **A setting it leaves out is the engine's own default,** which agency neither sets nor reads.
- **A save that changes how its answers are generated starts every room afresh:** it asks a reset of every
  room session the supervisor holds, each carried out by its handover (「Clearing it」 below), so no
  conversation goes on under settings it was not begun with and none goes without its note.

## A chosen persona and voice

- **Installing changes nothing.** A persona or a voice installed for a supervisor's owner, and a voice the owner
  added themselves, acts on a supervisor only once it is chosen for it, and on that supervisor alone.
- **Its own stay as written.** The persona its settings hold and the voice its row names are never overwritten: a
  choice is read over them, and a save of either writes only its own.
- **A chosen persona is worn as written** in place of its own on both prompt shapes, its placeholders unfilled; a
  chain that leaves the persona out leaves the chosen one out too (`docs/prompt-layers.md`, 「The persona's
  choice」).
- **A chosen voice is the one it speaks in:** a read answers it as `voice`, and its own as `ownVoice`.
- **A choice holds only while its account owns the supervisor** and, for an installed item, while the item's piece
  stands. Removing the item removes the choice, so a later install chooses nothing; removing the supervisor removes
  its choices.
- **`GET /supervisors/{supervisorName}/choices`** answers both kinds: its own (`original`; a null persona is its prompt folder's or its brain's), what is chosen, the owner's installed items
  with their titles, the voices they added, and for each voice its name at the speech service, its state and why it
  failed. `speech` says whether that service answered, is unfilled or did not answer. The read settles the owner's
  installed voices at the service behind its answer. Each persona says by `picture` whether its plugin's icon is an
  SVG, PNG or JPEG.
- **`GET /supervisors/{supervisorName}/choices/persona-picture?item=`** answers that icon's bytes under its type, for
  a persona the owner holds, as an image a browser runs nothing of; nothing is
  copied or changed by the read.
- **`PUT` on the same path** takes `persona`, `voice` or both, each an item or null for its own, and is judged as
  any change of the supervisor. Both are judged before either is written. An item its owner does not hold is
  `not-found`, a voice not yet ready `voice-not-ready`, a voice where nothing speaks `no-speech`, and a speech
  service that does not answer `upstream-failed`; returning to its own needs no speech service.
- **A registration may choose a persona** of its owner's by `personaItem`, written with the supervisor itself.

## The bundles a supervisor holds

- **Every supervisor's session record holds the chat line's capabilities and the supervisor bundles,** the
  same for every supervisor, read from the roles policy's `supervisor` list: `room.chat`, its own records
  and the TODO; `room.send`, sending into the rooms it answers under its own name; and `web.read`, web
  search and page fetch (`docs/agent-roles.md`, 「The bundles」).
- **The chat line itself holds `gate.translate`, `gate.reference` and what plugs into it,** whatever the
  supervisor, as `docs/launch-lines.md` declares.
- **The capabilities that operate the platform are a platform administrator's supervisors' alone:** `deploy`,
  those a placed tool states for the `administrator` line, `agents.manage`, which a role's agents are managed under (`docs/tools.md`, 「The role agent
  tools」), `nodes.manage`, which the nodes an account stands on are managed under (`docs/tools.md`, 「The
  person-node tools」), `accounts.manage`, which the people's accounts and the organisation are worked under
  (bmo-web's `docs/verbs.md`), and `repositories.remove`, which a repository is removed under
  (`docs/repositories.md`, 「Removing a repository」), stand in the record of a supervisor of an account the relations answer
  `admin` on the platform (`docs/account-isolation.md`, 「Relations」), and in no other person's supervisor's (`docs/person-nodes.md`, 「Who reaches a node」).
- **Some shell verbs stay closed to a supervisor's session,** which holds no control token. `bmo run say` speaks
  into any run with no rule per target; a supervisor reaches its jobs through `agency/rewrite_item`,
  `agency/review_job` and `agency/stop_job`, and a room through `bmo/say`. `bmo supervisor reset` is the owner's
  and the console's, and would end the very session that asks. A verb's event relays publish as the deployment,
  and the server catches up on its next pass.
- **Every supervisor's program is handed the same servers,** whatever its scope and shape: the tool host's
  namespaces, the job service's plugin and agency's own, so every supervisor reads the queue, files items,
  assigns a worker and launches an item's job (`docs/launch-lines.md`, 「What a line's program is allowed,
  by road」). A supervisor whose program stands on a node is handed the tool host's entries that carry that work
  in place of the servers that run with this machine's addresses and secrets (`docs/person-nodes.md`, 「A
  supervisor's tools on a node」).
- **Every tool acts as the supervisor whose send calls it:** its memories, notes and reminders are its own,
  a send goes out under its own name into a room it answers and nowhere else, and an item it files goes to
  its own repository. The tool host's grant lock judges an acting call the same way for every supervisor.

## Who a send goes out as

- **A send made in a supervisor's run is that supervisor's.** The send's run names it, and every sending
  tool and script reads it for every call.
- **Three things are asked before anything goes,** each refusing with a status code and one English
  sentence that names the supervisor: it answers the room — the room names it among the supervisors that
  answer in it, or the room names none and the receiver's setting names it as the supervisor that answers
  such rooms; its row holds `room.send`; and the room's road carries the verb.
- **It is filed under the supervisor's own number and name** on a road that speaks for several speakers;
  which supervisor is the road's own voice, naming no speaker, is the receiver's setting.
- **Only a supervisor's own round sends, and no send carries words.** Words reach a room only as a round's
  message, which its instruction stages review: a line, a spoken line, a voice note file or a caption the round
  asks into its own room is refused, and one it asks into another room is handed to that room's supervisor,
  whose round there writes and reviews it.
- **A supervisor asked to say something aloud says its round's message in its own voice.** Its round asks the
  send tool's `speak`, and the message, reviewed as every message is, goes out as a voice note in the voice its
  row names, the voice unit speaking it as the supervisor speaking as itself, which its face plays (the
  receiver's `docs/voiced-notices.md`, 「An answer said aloud」). Any other sound, another voice or words read in
  a voice not its own, it makes with the voice unit's `voice/generate`, reached through the chat line's `voice`
  namespace, and sends as a file: generated media, which no face plays. The `speak` entry's manual and the voice
  skill, handed with a tool's first call, say when each fits and that a voice briefing send takes no tool call. A send anything else asks — a job, a role's run, a person at a shell, a
  script — goes out nowhere: the receiver hands it to the room's supervisor as a quiet instruction, and that
  supervisor says it as its round's message or lets it go (the receiver's `docs/messages.md`, 「Words handed
  to the room's supervisor」).
- **Another supervisor's room stays closed:** a supervisor never sends into a room it does not answer.

## The live talk

- **Who answers is the supervisor's setting:** a session of the talk's own, or the supervisor's own session,
  the one that takes its typed lines. Either is a full session of the supervisor, and no turn waits on an answer.
- **The words go to the answering session as they are said** (`docs/agent-control.md`, 「Words that arrive while
  a send is working」), and the live talk's rules say how each session answers them: the `talk` pieces apps
  declare (`docs/prompt-layers.md`, 「What an app says」), some for every session of a talk and some for the
  talk's own session, a working session that answers the talk, or one beside the talk's session. A saved
  `liveAnswer` changes a working session's prompt: its next send finds the prompt moved and owes the session's
  replacement (「A session in each room」).

### The live talk's own session

- **It is a third lane beside the supervisor's rooms,** one per room, at the scope `live-talk`, on the road
  `liveRoad` names or else the supervisor's own, in the shape of the supervisor's own scope.
- **Its program answers at once.** It takes its model from the road the session opens on, and its effort,
  thinking and advisor from the settings alone (「Its settings」), whatever the road, the row or the room names, so
  a talk whose settings name nothing runs at the lowest level its model takes, with thinking off and no advisor.
  Off leaves thinking out only on a model that takes it off; another decides for itself at that level whether to
  think. The program lists `bmo/speak`, `bmo/talk_report` and `bmo/held_line` by name (`live_shown` in `policy/run-lines.toml`).
- **A start decides whether the talk goes on in the session kept.** It does while the model's cache is warm (an
  hour where its provider declares no lifetime), the road and login are those it opened on, the settings give it
  the model, effort, thinking and advisor it opened with, what its prefix is composed of has not changed and its
  window is under the fold ratio. Otherwise what was kept is cleared and a
  new session opens. The start answers which (`resumed`).
- **A send takes the launch composed ahead of it.** A start and each answered send of a supervisor with one
  session across its rooms compose the next send's launch, so a setting or a tool limit changed mid-talk may
  reach the talk one send late. The model, effort, thinking and advisor are those the session opened with until
  the next talk opens.
- **A send stays on the road its session opened on.** Only the send that opens it goes out on the supervisor's
  road where the chosen one does not answer. A send of a session no start made ready is refused.
- **It does the work it is asked itself:** it files, rewrites and stops items, does short work and runs longer
  work in its own background, whose end is told to the room's talk (`live` on the receiver's instruction).
  `bmo/talk_report` carries to the working session only what that session is already doing and long hands-on
  work that is no item.
- **A talk's end puts it to rest.** The caller asks for the rest (`POST /sessions/{sessionId}/rests`), and once
  `live_rest_after_ms` (`policy/resident-run.toml`) has passed the settle pass takes its program down and closes
  its workspace, the session kept. A talk started in the room before that takes the rest back.
- **It takes no part in the supervisor's replacement, handoff, reset asks, fold or cache warming.** A program idle
  past a room's idle span is taken down and the session kept; a cooled session, an ended one, a reset
  supervisor's and a removed supervisor's are cleared. While its program runs background work it is neither taken
  down for idleness or rest nor cleared for cooling.
- **Its workspace is closed where it stands,** on the supervisor's node as on this machine. One that would not
  close is closed on a later pass, and until then an ended session's place stays in the node's link.

### A talk's first words

- **A small program beside the talk's session says one sentence first.** `POST /sessions/{sessionId}/first-words`
  hands it a system prompt, the words put to it and how long the caller waits; the supervisor's persona, read once
  a talk, follows the system prompt under its header where its layers leave it one. It holds no tools, takes the road the talk's session stands on, at the model's
  lowest effort with thinking off and no advisor, and recalls no memories.
- **It stands in a place of its own** (`first-<room>_<supervisor>`) with the login and supply of the talk's
  settings, and keeps its session from ask to ask until the road, model or system prompt changes, or its context
  passes `session_tokens` (`policy/first-words.toml`), when the program is let go after the answer.
- **The text is answered as soon as it is written,** while the send ends behind it. An ask meets `busy` while the
  one before goes, `not-standing` where no start made the talk's session ready, `late` past its wait and `failed`
  where the send came to no words.
- **It writes nothing of the talk's or the supervisor's own:** no session row, no last answer or road. What it
  spends is published as the supervisor's under a run named `first-words-`.
- **It goes with the talk's session:** cleared when that session is cleared or ended, put to rest with it, and
  let go once idle as a room's own program is.

## One runner

- **One runner carries every supervisor's sends.** A caller (the receiver) hands the words that woke a
  supervisor, and the quiet instructions queued for it, to the runner the same way for every supervisor;
  the runner reads the row for every send and runs it by what the row says.
- **What the runner does the same for every supervisor:**
  - the room's queue: words gathered for the queue's delay, the window that keeps it listening, and quiet
    instructions taken into the next send; in a send of the window shape, a wait the session asks for and
    words said while the send works put into it where its provider takes them;
  - one send at a time in each of the supervisor's programs: its main program, which every room's sends go
    into, and the program of each room that keeps one of its own (「A room with a program of its own」 below);
  - the session the send goes on in, kept by the supervisor's session scope;
  - the send run in the supervisor's resident program, on its road;
  - the answer sent into the room under the supervisor's own identity, and handed back to the receiver as
    any word filed there;
  - the session handed over at its compaction threshold in the way its provider declares (「What a provider
    declares for a conversation」 below).
- **What each row says:**

  | Setting | What it says | A supervisor of one session across its rooms | A supervisor added on the console |
  |---|---|---|---|
  | `session_scope` | `agent`: one session across every room it answers, each send carrying its room's block; `room`: one session in each room | `agent` | `room` |
  | `prompt_shape` | `window`: the chat documents as its system prompt (`bmo-window.md`); `pieces`: the platform's harness opening, the pieces role and its persona as its system prompt (「What a send is given」 below). Either shape's round runs the receiver's draft process, the same questions, review and revision (`drafting.md`) | `window` | `pieces` |

- **The scope and the shape go together:** a send of the window shape goes on in the one session of the
  `agent` scope, and one of the pieces shape in the session of its room.
- **Every supervisor is the same kind.** The scope and the shape are settings of its row, and nothing else
  tells one supervisor from another. Which supervisors answer a room is the room's: the receiver keeps
  each room's list of the supervisors that answer in it, and the supervisor that answers a room whose list
  is empty is a setting of the receiver's; agency holds neither.

### The session's scope

- **A person's supervisor is one to them, however many sessions it runs as.** Sessions are split only so that
  answers stay quick however much work falls on one, and each project's queue stays its own; the split is
  explained only to one who asks. `prompts/agents/chat/system.md`, 「One self」, tells the sessions so.
- **A supervisor of the `agent` scope keeps one session across every room,** each send carrying its room's
  block.
- **A supervisor of the `room` scope keeps one session in each room it answers** (「A session in each room」
  below). Its main program goes on in the session of the room the send is for: a send for another room changes
  the command's session, and the program is started again on it in the same pane.
- **One send at a time per program,** whatever its scope: the main program takes the sends of every room
  but those that keep a program of their own, and each of those takes its own room's sends alone.

### What a provider declares for a conversation

- **How a full session is handed over:** `fold`, the program's own fold put into it as a send (Claude
  Code's `/compact`); or `handoff`, the session asked for a note in one more send and a new generation
  opening with it (「Its limit」 below). The registry's provider hands over; Claude Code's folds.
- **Its default compaction threshold:** the share a supervisor's row is seeded with where it is added on
  that provider and names none. DeepSeek and OpenRouter declare 0.5; a provider declaring none gives the general share `policy/resident-run.toml` names, `fold_ratio` (0.85).
- **The limits that cut a send going nowhere,** where the provider declares them (「A send that goes
  nowhere」 below). The registry's provider declares them.
- **The wait for an engine a job holds:** a send on a registration an open job runs on waits until the job
  ends (「The engine it shares」 below). The registry's provider declares it.
- **Nothing else in a conversation turns on the provider or the model.**

## Where a supervisor's send runs

- **On its road in use where that can take it, else on the first other road of its list that can, judged as the send starts:** that road's provider must have quota left and be able to answer now (`docs/provider-order.md`,
  「Whether a road can answer」). The send goes out on the model, the
  effort and the thinking the road names.
- **A road that cannot take the send fails it plainly.** The send ends failed at once with the sentence that
  says why — the road, its reason, the moment it reopens where a window names one, and what a person does
  where only a person can reopen it — and nothing stands in: no other provider or model answers, and the send
  does not wait. A road that fails under the send for its account — a limit met, a credential or balance
  refused — rests that account (`docs/cache-fallback.md`, 「A run goes out on one road's account」) and ends the send failed with that failure; the supervisor's program standing on that account is taken down, and its next send stands it again on the first road of its walk whose account answers (`docs/provider-order.md`, 「A row's
  roads, in their order」). A road that fails under the send
  otherwise — the provider unable to answer — ends the send failed with that failure in the same way
  (`docs/provider-order.md`, 「A road that fails」). The next send judges the road in use first again, then the list
  from the top.
- **A road the owner changes replaces the supervisor's sessions through their handoff,** whatever its scope:
  - what moves a road: another road chosen as the one in use, the provider, account, model, effort, thinking or
    answer ceiling of the road in use changed on the row's route, a road route or the settings route, a
    registration pinned anew, and a change of the registered models that leaves the
    program standing on a model its road no longer names or on an address its registration no longer holds;
  - the replacement is owed as the change is written and made while the agent is quiet: the one session
    across rooms is asked through the receiver, its handoff send going out on the road the session last
    answered on, each room's own session writes its note in one more send
    on the road it was opened on (「A session in each room」 below), and only then is the session let go and
    the program standing on it taken down, so the next send stands the road the row names now;
  - a send running as the road moves finishes where it went out, and its end makes the replacement; no
    change of a road signals a program a send holds;
  - a fresh session of a supervisor is never opened without the handoff (`docs/sessions.md`, 「A restart
    hands the session over」).
- **No supervisor holds a slot.** A supervisor is not a role and has no cap: its sends are bounded by its
  programs, one send at a time in each.
- **Its home is its own folder under the data root, `supervisor-homes/<name>`,** kept across deployments:
  its shell starts there, the files it makes for itself go there, and on Claude Code its program's records
  are named after that folder's real path (`docs/sessions.md`).

## Serving the platform

- **A supervisor serving the platform is one of the platform's operators,** marked so on its row, whichever
  account it is filed under: it deploys, reads the services' journals and closes items, which take the owner's
  user, its sudo and docker, and the data root.
- **It stands on this machine by that role,** never on its account's isolation node, and runs as the owner's own
  user (`docs/account-isolation.md`, 「The scope」). Every other supervisor of an account, a platform
  administrator's among them, stands on its account's node by the one rule every account's runs follow.
- **Its sends carry the platform's rulebooks** beside its account's organisation's instructions
  (`docs/prompt-layers.md`, 「The platform's rules」).
- **Its runs are its account's toward supply,** as every supervisor's and every job it holds are: that account's
  order chooses their source (`docs/supply.md`), and its requests go out on that account's call key
  (`docs/own-llm.md`, 「The keys」). Its records keep every app but the MCP servers its holder is not attached to
  (`docs/tools.md`, 「The apps a person reaches」).
- **The mark is the platform's word alone:** the platform's own call or a platform administrator's sets it with
  `PATCH /supervisors/{name}` naming `servesPlatform`, or registers the supervisor under the deployment's agent
  name, which writes it marked (`docs/api.md`, 「supervisors」); no seed sets it. A
  platform administrator's authority is a grant and never this mark: a supervisor of such an account the mark does
  not name is placed and limited as any person's.

## A session in each room

- **One session for each supervisor of the `room` scope in each room,** a row of the room sessions table
  keyed by the agent and the room: the harness session its sends there go on in — the id it goes by, the
  provider and model it was opened on and the place it stands on — with its generation and when it opened,
  the last message the agent took, the hash of the system prompt its last send was sent with, when that
  last changed, and what the runs on the words not yet taken have spent (「A send that goes nowhere」
  below).
  - It is a table of its own because such a supervisor holds one session in each room it answers, where a
    supervisor of the `agent` scope keeps one session across every room and a role keeps its sessions by
    role, path, provider and model (`docs/sessions.md`, 「A role's session」).
- **Each send goes on in that session.** The supervisor's program stands on the room's session — the one
  it stood on, or the same program started again on this room's in the same pane where it stood on another
  room's — and the send's prompt is the round the receiver composes: its new words with the room's block, the
  reference and the draft process's question, never the conversation again. The program keeps that, so the send
  goes on from the one before and the engine computes only what is new (「The session's scope」 above).
- **One send at a time in the supervisor's main program.** Sends of two rooms take the main program's lock in
  turn, since they go into one program; a room with a program of its own takes its own lock and waits on no
  other room (「A room with a program of its own」 below).
- **The system prompt is handed to the harness as a file,** composed for each send (「What a send is
  given」 below). It is the same bytes from one send to the next until what it is composed of changes.
- **A changed system prompt is told to the session,** since the program standing in the pane read the old
  prompt when it started and a resume keeps it:
  - the prompt each harness session opened on is written down as its first send answers (`session_prompts`,
    `docs/store.md`);
  - whether it changed is read off the prompt actually composed: its SHA-256 against the hash of the prompt the
    session was last told of — a room's session row, or the supervisor's row where one session serves every
    room. The hash is written once a send has answered, so a send that failed tells its change again;
  - the next send of the session opens on one `[session]` line and the lines that differ from the opening
    prompt, which hold over it, so any number of moves while the session is quiet is told once; where the
    prompt is again the opening one after a change was told, the line says that change holds no longer;
  - a program that compacted the session has the change told again;
  - a handover is owed only where the opening prompt is not known or the difference is past `told_chars`
    (`policy/handoff.toml`): the send goes on in the session, and the handover is made once it has ended
    (`sessions.md`, 「Session replacement」);
  - the receiver's handoff send is told nothing, and a send that only tells publishes no
    `system-prompt-changed`;
  - the send's log carries a line saying the system prompt changed, which the console shows.
- **A cold session is not asked** where its documents, a model or a saved setting replace it: the next
  generation opens with no note (`sessions.md`, 「A restart hands the session over」).
- **A road moved or a reset asked hands a room's session over the same way:**
  - the session writes its note in one more send on the provider, model and place it was opened on, sent
    the system prompt composed for that road, and the generation that opens holds the note ahead of the
    next send's words;
  - the handover is owed for every room whose session holds a harness session as the change is written,
    with why — the documents, the road or a reset — and made at once in a room that carries no send, and
    otherwise as that room's send ends;
  - a send that finds a handover still owed on the session it holds makes it first and opens on the note,
    and so does a send that finds that session on another road than its own with nothing owed, so no
    road move opens a generation without asking a session still warm.
- **A new generation is a new harness session,** opened by the send that finds:
  - no session held in the room yet;
  - a reset of the session asked for in the room and not yet carried out, after the handover that carries
    it out (「Clearing it」 below);
  - a handover owed for its prompt (「A changed system prompt」 above);
  - the held one opened on another provider or model than its road names now, or on a place
    its registration no longer has, after its handover;
  - the held one no longer there to resume: its program keeps no record of it, which the send says in
    the program's own words before anything is stood. That send is asked again once on a fresh session.
- **A generation that opens holds nothing read,** and one that opens because the session it had is gone
  holds no note either: the session it replaced cannot be asked. One whose handoff send failed or wrote no
  note opens all the same, and its session's state says the handoff was lost until a send begun after it
  has answered, so the receiver opens that send on what it keeps of the room's answers (`docs/sessions.md`, 「A
  restart hands the session over」). The documents the ended session had
  loaded are forgotten as the new generation opens, before its first send is composed. They stand under the session
  id the receiver names the session by: the agent's name where one session serves every room, and
  `<agent>@<room>` where the room keeps its own. A session that goes on in the one it held keeps what it
  loaded — a plain send, a return to another room by the one session across rooms, and the same session
  resumed after agency's own restart or a deployment.
- **What each send was given and how it answered is kept in its run's log,** by the run its send opened:
  the user's words exactly as they went out and the answer as the run wrote it. The console reads it there; no run is built from it.
- **A restart loses nothing.** The session row keeps the last message the agent took, so a message
  that woke the agent and was not yet answered when the bot stopped is taken again at the start. What
  the cut run had spent on it is kept with it, so the restart takes the send up within the same net
  rather than afresh.

### Its limit

- **The window is its registration's.** The harness is told the registration's context window — on one
  naming a card service, the window the instance on the send's card opened — and answer ceiling as the run
  starts (`docs/own-llm.md`, 「How requests go」, 「The context window」).
- **A room's own session hands itself over at the handoff mark when its provider hands a full session
  over by a note,** as the registry's provider does (「What a provider declares for a conversation」
  above). This is the session of a supervisor of the `room` scope, which agency carries. A send whose
  context — its last request, as its harness reports it — has reached its compaction threshold
  (`docs/sessions.md`, 「Session compaction」), so with a margin of the window left, is followed by one
  more send of the same session, after its answer has gone out and before the room's next send:
  - the send is the session itself asked for its handoff: its prompt is one `[session]` line
    (`policy/handoff.toml`, `lines`), sent as an ordinary send on the very run the room's sends go out
    as, so the engine reads only the line past what it already holds and the session writes the
    note with the whole conversation in front of it. How to consolidate stands on the chat page
    (`prompts/agents/chat/system.md`) and how to write the note in the frame
    (`prompts/agents/pieces/frame.md`);
  - the line says why the session goes, by the handover's own reason as `policy/handoff.toml` words
    it — its window nearly full at the mark, its documents changed, its road changed or a reset asked — so a
    session handed over for another reason is never told it filled;
  - the session consolidates its brain first, in the same send and with its brain tools: the first of its
    unconsolidated episodes the brain answers, as many as the send can afford and never all, each draft that
    passes the review written with the episodes it rests on as its grounds and every episode read marked
    consolidated, the consolidation the receiver asks of a session before a fold (the receiver's
    `docs/unified-bmo.md`, 「The brain's consolidation」). It calls no `brain_fold`: the receiver reports the
    fold to the brain as it releases the generation that ended. Only then does it write the note, which is the send's answer, so every handover of a room's session — its mark, its documents, its road or a reset —
    lets no session go with its episodes unread;
  - nothing of it goes into the room and no word of the room is taken by it: it is no round of the
    room's, its usage is the supervisor's, its log is a run of its own, `handoff:<room>:<time>`, and the
    instruction and the note are kept as the last send of the generation they close;
  - the note opens the next generation: the room's session opens a new generation with no harness
    session and the note held on it, and the next send opens a fresh harness session whose first prompt
    stands the note at its head; the note is let go once that send answers, and the send is kept with
    it as it went out;
  - an answer that hands nothing over leaves the session as it was, its log says why, and the next send
    that ends at or past the mark asks again.
- **The one session across rooms is the receiver's to replace.** A supervisor of the `agent` scope keeps
  one session every room's sends go on in, and the receiver judges when it is full: where its provider
  hands a full session over by a note, the receiver writes the owner's word to start it afresh with the
  reason `full`, and the session's next send replaces it through the handoff of its own — the same
  handoff note a replacement leaves (`unified-bmo.md`, 「Replacing the session」). Agency runs no handoff
  send of the mark for this session; the session the receiver asks is the one standing in the pane, and
  the note its successor opens with is the receiver's.
- **Why a send and not the harness's fold:** the harness's own `/compact` folds on a request of its
  own shape, which the engine has no saved state for, so the engine would read the whole conversation
  again — on a long session, many minutes — where an ordinary send on the same session reads only its
  new words.
- **The harness's own fold stands past the handoff mark, as a guard.** Claude Code folds a
  conversation unasked only near the end of the window it was told, a margin short of it, on its
  built-in instruction, which no hook or setting of agency's can change. On a wide window that margin
  stands past the mark, so between sends the handoff comes first and the harness's fold is reached only
  by one send that grows past it in its own tool calls. It is left on: switched off, a session that
  once grew to the end is refused as too long on every send after. A window narrow enough that the
  margin reaches below the mark has the harness fold first and the handoff never come.
- **The window is the engine's whole context:** when other work takes a card, the engine waits at
  that card's stage rather than running on fewer cards (`docs/work-nodes.md`), so the window does not
  shrink and a session goes on as it was.
- **A send at the limit fails** with the harness's own line about it (`docs/own-llm.md`, 「A send at
  the input limit」).

### Clearing it

- **A reset of a room's session is an ask, carried out by the session's handover**
  (`docs/session-resets.md`): the session consolidates and writes its note in one more send and the new
  generation opens on it — a clean reset's send, sent the `clean` line of `policy/handoff.toml`, consolidates
  the same way and writes none, and the generation opens on nothing, no handoff lost — at once where the room carries no send and otherwise once its send ends, so a send running when the
  ask comes ends on the session it began on. A room whose session holds no harness session has nothing to
  hand over, and its next send opens the new generation before anything else.
- **The session cleared is kept:** the harness keeps the old session's record under the supervisor's
  home. The new generation starts from the last message the old one took, so nothing said before it is
  replayed.
- **Who asks:**
  - the owner, with the reset control of a room session on the supervisor's settings;
  - a save of the supervisor's generation settings, which asks it of every room it holds a session in
    (「Its generation settings」 above).
- **The program on the session is taken down once the handover is made** (「The program on an ended
  session」 below), so nothing shows or keeps the cleared session after it.
- **The handover that carries it out** settles the ask, and its run's log says why it handed over.
- **The program's model is the one the supervisor answers on:** the model its road names
  (`docs/provider-order.md`, 「Whether a road can answer」) — on the registry's provider resolved to the
  registration its road names and an address that registration holds now — never the row's
  `last_model`. A road changed or a registration that lost the
  address the program stood on hands the session over and then lets the old program go (「Where a
  supervisor's send runs」 above); the next send stands the model the supervisor answers on now.

### The program on an ended session

- **The resident program stands only on a session one of the supervisor's rooms goes on in.** A send
  stands it on its room's session, and between sends it stays standing there, its pane showing that
  conversation.
- **Ending a session takes its program down at once,** rather than leaving it to the next send:
  - a conversation its caller ends, such as a sleep's, for the session its last answered send left and the
    one a send that did not answer stood the program on;
  - a send its guard cut short, for the session the cut ended (「A send that goes nowhere」 below);
  - a reset of a room's session carried out, for the session that room held, once its handover is made
    (「Clearing it」 above);
  - a session its road moved or a prompt replacement was owed on, replaced outside a send (「Session replacement」
    in `docs/sessions.md`): the handoff is asked first where one is had, then the session goes and its program
    with it, and the next send stands the road the row names now;
  - a reset of the supervisor's conversation, for whatever session it stands on, every one of them the
    conversation's (「Starting it afresh」 below), or, where an overtaken send holds it, by that send as
    it ends (「What the reset cuts off」 below).
- **Why at once:** the program holds the ended conversation for as long as it stands. Its pane shows
  it, a person typing there goes on in it, and its loop starts it again on that session if it ends; a
  restart of the service leaves it standing as well. Taken down, the place holds no program, its pane
  serves the host, and the next send in any room stands the program on the session that send goes on
  in.
- **It never cuts a send.** It is done only under the lock of the program it takes down, taken without waiting;
  where a send holds the lock, that send has stood the program on its own session, and nothing is taken
  down.
- **Only a program on an ended session goes:** one standing on another room's session is left as it
  is. The session token the program carried is taken back from the tool host with it.

## A room with a program of its own

- **A room may keep a program of its own for every supervisor that answers in it.** The caller says so as it
  starts the session: the `own-room` scope with the room's id (`docs/api.md`, 「sessions」). Which rooms do is
  the caller's to know; agency keeps no list of them and reads nothing of a room beyond what a start and a send
  hand in.
- **Its session is `<supervisor>@own-<room>`,** whatever the supervisor's scope, so it is told apart from the
  main program's sessions by its id alone: at a restart, when a program is taken down, and when the supervisor
  is removed, no caller is there to say the room stands apart.
- **It keeps the supervisor's own scope's shape.**
  - A supervisor of the `room` scope goes on in the room's session row as in any room (「A session in each
    room」 above), and its handover, its limit and its reset are that row's.
  - A supervisor of the `agent` scope goes on in a session of the window shape of that room alone, kept as a
    lane session row by the session's id: its harness session, the provider and model it was opened on, the
    hash of its system prompt and when that last changed. Its replacement is the receiver's, as the one session
    across rooms is (「Its limit」 above).
- **Its program stands in a place of its own,** keyed `own-<room>_<supervisor>`, which no supervisor's name and
  no checkout's key can be: its own lock, its own folder under
  the agent places, its own workspace and head pane, its own prompt and tool files and its own token from the
  tool host, held by the supervisor. Its home folder, its brain, its roads, its usage and its log target are the
  supervisor's. Two sends, one in that room and one in any other, go out at once and neither waits on the other.
- **The send each program carries is its own.** agency keeps the room send a supervisor carries by the place its
  program stands in, so a send starting or ending in a room's own program leaves the main program's send, and
  every other room's, as it stood. The program's agency server is started with its place (`--place`), and the
  tool host's `agency` namespace reads it off the program's record, so every route that answers for the send a
  call comes from, filing, rewriting, planning, stopping and reviewing, reads the calling program's send
  (`docs/api.md`, 「assignments and jobs」).
- **The main program stays as it is:** its key is the supervisor's name, its files and its command are what
  they are, so no supervisor's main program is stood again because a room of it keeps a program of its own.
- **A room that comes to keep a program of its own** goes on from the session the supervisor held there: a
  room's own session row moves with it, and a supervisor of the `agent` scope opens its lane session on the
  receiver's note, as any replacement of that session does.
- **It stands from the first word and is let go once it has stood idle.**
  - The first send in the room stands the program; the session it went on in is kept when it goes.
  - A program of a room of its own that runs no background work and has carried no send for `own_room_idle_seconds`
    (`policy/supervisor-runner.toml`) is taken down by the settle pass under its own lock, taken without
    waiting, so it never cuts a send, and its workspace is closed, on the node where the program stands on one;
    one that would not close is closed on a later pass. The next send resumes the kept session in a
    workspace stood afresh. One the running process has seen no send of counts as idle from the first pass that
    finds it standing.
  - The keepalive and the cache warmer warm the supervisor's main program alone: a room's own program keeps its
    cache by its own sends and is let go once idle, so no ping of one program ever lands in the other.
  - A program on a registration whose engine serves all of its runs at once waits for a seat at the gateway,
    and its send says so (`docs/api.md`, 「sessions」, `server-concurrency`).
- **Its cooled session is not resumed once long:** it is replaced unasked while the room is quiet, and the
  next send opens a new one (`sessions.md`, 「Session replacement」).
- **A restart picks it up** as any supervisor send is: a send in flight is found by its session's id, which
  names its place.
- **Removing the supervisor** waits on every program of it and takes every place of it away.

## A room's own settings

- **A room may keep instructions, skills, MCP servers, a model and an effort over its supervisor's,** one row a
  supervisor and room (`room_session_settings`). An empty one follows the supervisor's, read at every use.
- **Only the room's own places read them:** the room's own program and its live talk's. The main program, every
  other room and the jobs read the supervisor's row.
- **A live talk reads another room's** where its start names that room (`live_talk_settings_rooms`), one row a
  supervisor and talk's room, until a start names none; a send of another room on an own room's session stands in
  the own room's place, so it reads the own room's.
- **The room's model is the first road,** the supervisor's roads behind it as they are walked. It goes out on the
  login the supervisor's roads name for that provider, and on the room's effort, else the supervisor's; a level
  the model does not take is left to the model's default. Where it cannot answer, the send goes on along the
  supervisor's roads, each with its own effort.
- **A room with a model of its own keeps its supply under its place's name,** so two rooms of one supervisor on
  two providers never read each other's source.
- **The instructions are a layer of the prompt** (`docs/prompt-layers.md`, 「A project's instructions」).
- **Skills and MCP servers are added to and taken from what the supervisor is handed,** built-ins and attached
  ones alike; one added of the account's is the supervisor owner's, and what the organisation withholds stays
  withheld. A room with skills of its own starts its program on a plugin of its place (`room-skills/<place>`),
  and a program standing on other skills is started again on its session before the next send.
- **A live talk under way is not handed over** where the prompt moves; the next talk's start opens a new session
  on any change of the room's settings.
- **It is read and changed on agency's routes** (`docs/api.md`, 「own-room-settings」). A change of the
  instructions, the model or the effort hands the room's session over once its running send has ended, as a moved
  prompt or road does; skills and MCP servers reach the next send of the session as it stands. No other session is
  touched.
- **A supervisor's removal takes its rows.**
- **The row follows its room to a new number,** unless that number holds the supervisor's row already, which then
  stands.

## Starting it afresh

- **A reset of a supervisor takes what it has said, what it remembers, or both, out of the system,**
  so it answers again as on its first day in that respect, under the settings it holds now. It is the
  owner's alone: the supervisor's page and `bmo-agency supervisor reset <supervisor>` ask it, and nothing
  else does.
- **It is a route of agency's server,** `POST /supervisors/{supervisorName}/resets`, a dry-run read of
  what it would take and a write that takes it, so it runs on the store wherever it stands and the verb and
  the console only ask it (`docs/api.md`, 「supervisors」).
- **The caller names the rooms the supervisor answers,** those it answers alone and those it shares
  with other supervisors, since which supervisors answer a room is the room's owner's; agency reads no
  room's list of them, and judges only its own rows by the rooms it is handed.
- **What each range takes of agency's is agency's; the rest is its owners',** told by the reset's
  event as it ends (`docs/api.md`, 「Events」, `supervisor-reset.created`), so each unit takes its own
  rows:
  - the conversation range takes the supervisor's room sessions, its run log lines,
    the run log lines of the rooms it answers alone, its runs in the run ledger and those of the rooms
    it answers alone, the records its harnesses keep of the sessions run in its home and the prompts
    their histories kept of them; the rooms' own records — their messages, judgements, usage and the
    windows they hold open for it — are their owners', and so are the records a send wrote down under
    its run; the event carries the run names, since a chat run's name says its room but not the
    supervisor that ran it;
  - the person range is the brain's: agency asks the brain to let go of the supervisor's own brain whole,
    found by its key, so nothing it remembered comes back (`docs/api.md`, 「Calls agency makes」, the
    brain); agency takes the records its harnesses keep of the sessions run in its brain folder;
  - a harness's records of a session are looked for in every configuration folder its program may have
    run under, since the one a send ran under is the login's or the road's it went out on: for Claude
    Code the machine's own and the home of every Claude account agency holds, and for a road of
    Claude Code every home under the road's folder; the prompts their histories kept are taken out of
    each of those folders' histories alike;
  - what it keeps, whichever range — its supervisor row and road, its settings, its gate
    switches, the rooms themselves, the registry and the engine's placement, and whatever range was not
    named.
- **A dry run reads the same,** agency's rows counted and the brain asked for a preview, nothing
  written.
- **Once begun it runs to its end,** apart from the request that asked it, so a caller that stops
  waiting — the console's request running out, a verb killed — loses only the answer and never leaves
  it cut between the steps.

### What the reset cuts off

- **Nothing of what the reset took is written again after it,** by a send that was running or by words
  that were waiting, whichever range it named.
- **The reset point** is the moment the reset cut the supervisor off, kept in the store's settings under
  its name. One point stands per supervisor; the full read and the read of the point alone both answer it
  from the store (`docs/api.md`, 「supervisors」), and a consumer that reads it on every send it sends reads
  the point alone. The reset moves it to now twice: as it begins, before it takes anything, and again once
  the store holds nothing of what it took, so a send begun while it ran, which may have read what it took,
  is cut off too. Each move is published with the point on `supervisor-reset.created` (`docs/api.md`,
  「Events」).
- **A send begun at or before the point is overtaken.** A send begins as its round takes the words it
  answers; the handoff after a send is a send of its own here, begun as it starts.
  - The reset stands a cancellation over every run of the supervisor going as it cuts it off — the runs
    agency's own `supervisor-run-going` named going and not yet ended — so a run under way stops where it
    stands, as a run its guard cuts does.
  - Every call of its tools and every verb its shell runs is refused whole from then on, and the
    refusal tells it to end the send.
  - It writes nothing of its own: no answer goes into the room, and no kept send, usage, road or
    handoff is written. The run log it wrote under its run is taken back, so the send leaves no
    record of itself, its first line included.
  - A send holds the point off whenever it writes, reading the point again under the hold, so a send
    writing as the reset begins writes whole before the point moves and the reset takes it after, and
    one reading the point after it moved finds itself overtaken and writes nothing.
  - The program it stood goes as it ends, where no room goes on in that session any more: killed where
    it still stands there, and the records its harness keeps of the session in every configuration
    folder they may stand in (「Starting it afresh」), the prompts its history kept of it and every line
    its place's records hold of the session removed after it, since the reset left them to the send
    holding them.
- **What waited for its sends is let go unread,** in every room it answers: the words its rooms'
  queues were gathering, those its conversations held or waited on, and its quiet instructions, whose
  rows are settled as delivered so no send takes them again. Those are the rooms' owner's, which lets
  them go on each move of the point. A run an overtaken send launched answers nothing either: its result
  is dropped where the run began at or before the point or the reset took its row. A round left with
  nothing to answer runs no send.
- **The program standing in its place is taken down where the conversation range is named,** once the
  rows are gone, whatever session it stands on, since every one is the conversation's (「The program on
  an ended session」 above), so the pane no longer holds a conversation whose record was removed. It is
  killed rather than asked to end, and waited on until it is gone, so a program asked to end does not
  write its session's record back after the reset removed it. Where a send holds it, the send is one
  the reset overtook, and takes it down itself as it ends.

## The engine it shares

- **One engine, one slot, many sessions.** A supervisor's registration may be served by the same
  engine jobs run on and other callers ask. The engine itself keeps each session's state apart,
  saving the slot and loading the matching saved state whenever a request does not go on from what the
  slot holds (`docs/work-nodes.md`), so no request reads another's from the start.
- **While a job holds the engine, the supervisor's sends wait,** as every supervisor's sends on a
  registration do, since the registry's provider declares the wait. The engine is held when an open job
  runs on the supervisor's registration. Both are read from rows: the job's from the run it noted, or
  before it noted one from its repository's pin, and the supervisor's from its road; a run, a pin or a road
  resolves to the registration its model names, where the registry holds one.
  - Every room's send of that supervisor waits, looking again every few seconds, until no such job is
    open. Words that come in meanwhile, and quiet instructions of its own, join the waiting send and
    are answered with it.
- **The room shows the wait.** The send's running line in the room says the agent is waiting for its
  engine and which item's job holds it, from the moment it starts waiting until the send begins. The send reports a progress of its own in a waiting phase naming the job and its item, and stands in the
  bot's picture with the job it waits on, so a screen opened mid-wait reads the same line.

## What a send is given

- **A send of the `pieces` shape is given a system prompt of the layers `docs/prompt-layers.md` states, each
  whole, in this order:** the harness, the platform's rules where the supervisor is of no account or serves the
  platform, its organisation's instructions where it has any, the pieces role and the supervisor's
  persona unless the delegation chain chose none, as every supervisor's is. No section of it is chosen or
  ordered per supervisor.
  - **The harness** is the platform's harness opening, `prompts/harness.md`, its values filled in. On
    Claude Code the layers are one whole system prompt in the program's own place; on a program
    that is a harness of its own and carries its sends through its inbox, as dsh does, what is composed —
    every layer after the harness — goes as its persona suffix after its own prompt, and the platform's
    opening is not sent.
  - **The platform's rules** are the platform's rulebooks the supervisors policy names for this shape
    (`policy/supervisors.toml`, `pieces_platform`), for a supervisor of no account or serving the platform alone.
  - **The pieces role** is the same for every supervisor of that shape: the rulebook against destroying
    the system, the absolute rules, the frame with its name and its tools, the chat's one page (`prompts/agents/chat/system.md`, with the owner's
    paragraph after it where the receiver names him, and then the live talk's rules), the rulebook of plain writing and speech,
    and the rulebook on another agent's words, in that order (`policy/supervisors.toml`, `pieces_role`;
    `prompts/agents/pieces/`).
  - **Its name** is filled into the frame: the label it stands as in the rooms, its registration name where
    it holds no label, and the call names a person calls it by, its label where it holds none (「Its call
    names」 above). The frame tells it that this is its own name, to answer and speak of itself by, and that
    BMO is the platform's name. A supervisor of the `window` shape is told who it is by its own documents.
  - **Its folder** is filled into the frame's tools: by its path for a supervisor the platform's rules reach,
    and as the folder its shell starts in for any other (`docs/prompt-layers.md`, 「What every agent is
    told」).
  - **The persona** closes it: the persona its settings hold, else its own prompt folder's `persona.md`;
    none where the delegation chain chose none for the person it serves, so it keeps only its name and its
    picture.
- **Beyond its prompt it is handed four things, and no more:** the memories its brain recalls for the send, each
  tool's manual with its first call of that tool in the session, the next step each notice carries, and its skills
  (「The skills it is handed」 below).
- **Its send** is the round the receiver composes, the same for either shape: its new words, the room's block
  and the draft process's first question, as the session it goes on in keeps the conversation (「A session in
  each room」 above). The round then runs that process to its end — its questions, its review and a revision a
  rejection asks for — as a send of the window shape does; the shape changes the system prompt and the session
  scope, never the rounds (`drafting.md`).

### The skills it is handed

- **Every supervisor is handed agency's own skills:** each folder of the release's `skills/` holding a `SKILL.md`,
  today `skills/bmo-agency`, how a supervisor files, launches, reviews, stops and closes queue work and what it does
  on a notice that a job's background work has stalled or is failing, and `skills/bmo-drawing`, how a picture of a
  subject whose looks are already settled is drawn from references with no part invented. They are agency's, written
  beside its code and changed with it; a skill of the skills repository's bundles reaches the roles that run a job,
  never a supervisor.
- **The way they travel:** the chat line's carries name the sources `own` and `attached` (`docs/launch-lines.md`,
  「What a line carries」). Each launch of a supervisor's program places one plugin of its own under the agents
  root, `supervisor-skills/<supervisor>/plugin`, holding agency's own skills copied from the release, then the
  skills attached to it (`docs/person-nodes.md`, 「Attaching skills and MCP servers」), one attached under the name
  of an own skill left out and said in the log. The folder is written again whenever the release's text of a skill
  or the attached list changed, and the program is started with it as `--plugin-dir`, so it lists each skill by
  its description and opens one with its `Skill` tool. The path stays the same whatever the folder holds, so a
  program already standing reads a changed skill as it next starts on its session. A limited supervisor keeps that tool among the few no
  capability gives (「What each capability stands for」 above).
- **On a road whose program is not Claude Code** — Codex, or OpenRouter and DeepSeek through dsh — no plugin is
  handed, and the skills reach that send by no file; the notice's next step and agency's standing line in every
  agent's brain (`deploy/brain-holder.toml`) still carry its gist. The gist of the drawing skill is carried by the
  drawing tool's manual and its line in every agent's brain, which are bmo-paint's.
- **Where a skill is put:** a skill meant for every supervisor is a folder of `skills/` in this repository, its
  `SKILL.md` opening on the `name` and `description` the program reads; it reaches every supervisor from the first
  launch after the release that carries it.

## What a send shows

- **The same send events every supervisor's send flows,** for the room: the send started, waiting for the
  engine, the answer being written, sent, or failed with its reason. The start and the ending name the
  supervisor as the send's speaker, by its number in the room and its name, so no screen tells one
  supervisor's send apart by anything else.
- **The send stands in the bot's live picture** for as long as it runs or waits, under the same
  speaker, so a screen that opens or reloads in the middle of it still shows it, and a stop of the bot
  waits on a running one. Its run is an execution of the supervisor's own host, which a stop reaches as
  it reaches any agent's.
- **Its own pane shows each send as it goes:** the head pane of the agent's workspace is its program's
  own screen, where a person reads its tool calls and its thinking as the program draws them and can
  type into it (`docs/agent-control.md`, 「One standing pane per supervisor」).
- **A failure says nothing in the supervisor's name,** but for one its engine ended. The send ends
  failed with its reason, which the console shows on the send's line. A send cut short is told to the
  room in the road's own voice (「A send that goes nowhere」 below).
- **A send its engine ended with an error carries that error's kind on its ending,** `engineError` on the send's end in
  `session.changed` (`docs/api.md`, 「Events」), so the consumer holding the room leaves one line there under
  the supervisor's own number, in plain words chosen by the kind. The kind is the one the program's
  record and its `StopFailure` hook carry (`docs/agent-control.md`, 「What a resident send reads」), as
  the program names it, or none where it names none.
  - The words the send took stay untaken, as after any failed run (「A send that goes nowhere」 below),
    and words that came in while it ran follow as the next send.

## A send that goes nowhere

- **A send is watched as its run streams** where its provider declares these limits, as the registry's
  provider does for every supervisor on it (「What a provider declares for a conversation」 above), through
  the tool calls and their results the send's log takes, and cut short at the first of these:
  - **the same tool failing six times in a row;**
  - **eight calls in a row that repeat themselves and learn nothing:** each the same tool as one of the
    eight calls before it, with an input at least 90% alike by its pairs of characters, and each
    failing or answering what that alike call answered;
  - **the last net:** 80 tool calls in the send. Each of its tool calls is held to the call clock, as a
    job's are (「A supervisor's long work」 below), and the send itself to its time bound (「A send's time
    bound」 below).
- **The net bounds the words, not one run of them.** Words a run did not answer stay untaken, and the
  next send in the room asks them again: after a restart cut the run in flight, or after a run that
  failed. Each of those runs is the same send spending again, so what they spend adds up:
  - the room's session row keeps the tally of the words not yet taken: the tool calls made and the
    minutes run, the wait for the engine not counted;
  - a run writes its tally as it goes, at each tool call and each result and once a minute, so a
    restart loses at most a minute of it;
  - a run starts with the tally the runs before it left: its calls count on from there;
  - a send whose words already stand at the net is cut before its run starts, as any cut is;
  - a send that takes its words, answered, skipped or cut, clears the tally;
  - repetition is read within one run alone, since a fresh run's calls are not the ones before it.
- **Repetition is read first and the net last,** since a send going nowhere repeats itself long
  before it reaches it.
- **What a cut does:**
  - the run is stopped, and the send ends failed with the reason, as any failure does;
  - the consumer holding the room tells it in one short line in the road's own voice, naming the
    supervisor and the reason;
  - the words it took stay taken, that line with them: the send is kept on its generation with the
    reason in place of an answer, so neither the room's next send nor a restart asks them again;
  - the room's session opens a new generation, so the next send opens a fresh harness session rather
    than going on in the one that looped, which loops again when resumed;
  - the resident program still standing on the session the cut ended — the one the run went on in, or
    the one the room held where the cut came before any run — is taken down at once (「The program on an
    ended session」 above);
  - the consumer hands a quiet instruction naming the supervisor, its agent name, the room and chat, the
    reason and the send's log to the supervisor its own setting names; what to do with it stands on the
    chat's system page.

## A send's time bound

- **Every supervisor's send on a room's words, or on its own across rooms, is held to a bound:** thirty
  minutes (`policy/supervisor-runner.toml`, `[limits]` `minutes`), whatever its provider declares. It counts
  from the moment the program the send goes into is held for it, so the wait behind another room's send and for
  an engine's card is not counted; the wait for the engine's line at the gateway is. Where the provider declares
  the send guard's limits, the bound holds the words rather than one run of them, as the net does: a run starts
  from the minutes the runs before it on the same words ran.
- **A send past it is cut:** the door is told to stop it on its next look and ends it as a chat round's stop
  ends, the reason naming the bound and saying the words wait for the next send. Words whose earlier runs spent
  the bound already are cut before a run starts.
- **What the cut leaves:**
  - the send ends failed with that reason, and its tally is cleared, so the next send on the words has the
    whole bound again;
  - the room's consumer reads it as any failed send: the words the send took, with those that came in while it
    worked, go back into the room's queue for its next round, and the failure is told as that consumer tells
    one (the receiver's `docs/messages.md`, 「Read marker」), which also lets words go once they have failed its own
    number of times, so words that run past the bound again and again do not hold the room for ever;
  - the session stays the room's, so the next send goes on in it where the cut one stopped.
- **A handoff, a fold and a gate's send** carry no such bound: each has its own end and holds no room's words.
- **A job's send has a bound of its own,** longer, and releases its item for a rerun (`docs/agent-control.md`,
  「A run's tool calls are held to a clock」).

## A supervisor's long work

A supervisor answers every round in its own session, and each of its programs holds one send at a time, so a send that runs long holds every room it answers. Work longer than moments therefore never holds a reply:
the supervisor answers the room first, in a few words saying what it will do, and puts the work behind the
reply, where the result comes back to the same room when it is done. The chat manual says it in a line, and the
receiver's `bmo/wait` manual, handed with the tool's first call, says how; what follows is what agency holds that
rule to.

- **Two roads behind the reply, chosen by how long the work must live.**
  - **A call made apart, for work that must outlive the session.** A hosted tool called with
    `bmo use … --async`, and a command launched apart with its output in a log and `bmo/wait` called with
    `--async` and a `check` on that log, run under the tool host's record of the session token the program
    carried. Their wake is queued for the supervisor and the room it was asked in, never for a session, so it
    reaches the supervisor in that room after the send has ended, after the program folded its conversation and
    after its session was stood afresh: the token is taken back only once no such call under its record still
    runs (`docs/sessions.md`, 「A restart hands the session over」).
  - **The program's own background, for work that ends within the session.** A shell command or a subagent the
    program puts in its own background goes on behind the reply. The send that launched it ends at its stop
    with the work still running, so the round takes its answer as its draft at once and runs its draft process
    on it, and the program takes the process's later sends and other rooms' rounds meanwhile. The work's
    finished notice comes back to the room the send was in as a wake of that room's own: agency hands the
    receiver an order for the supervisor in that room carrying what the notice said, and the round it opens
    answers there. Until then the work stands as running in that room: agency lists it and tells its launch and
    its end on its stream (`docs/api.md`, 「background-work」). The send the program itself opens on the notice is no round's, and nothing of it reaches a
    room (`docs/agent-control.md`, 「Background work on a line that carries it apart」).
- **What lives only inside the program is lost with it.** The program's background work has no record outside
  the program that could carry it on: a session stood afresh, a program ended or stood again on another
  command, and a stop of the supervisor's send end it. Where work a room waits on is lost that way, the room is
  told once, by the same kind of wake, rather than left waiting. So work that must outlive the session is a
  call made apart, and the program's background is for work that ends within it; the `bmo/wait` manual says so.
- **Background work is held to the call clock.** A background shell, or a shell call or background shell of a
  background subagent, whose processes burn no processor time, begin no process and write no output past the
  clock's stall, or that writes no output and stands idle across the silent window — a wait that only
  polls — is cut as a call in the send is, with no ask opened, and the wake carried to its room says it was
  cut and why. A shell that waits on a process by a
  `pgrep -f` pattern its own command line also holds counts itself and never ends; the `bmo/wait` manual tells the
  supervisor to wait on its own command's output file or process id instead.
- **A stop of the supervisor's send ends its program's background work,** within the bound
  `policy/background-work.toml` sets: the subagents by ending the program, which the next send stands again on
  the same session, and the shells by their processes. The stop names what it ended, and every room whose work
  it ended is told once.
- **The session is free for the next round** as soon as a round's answer is handed over, whatever its
  program's background still runs.
- **A subagent inside the send** stays the road for reading and searching whose conclusion the reply needs:
  the chat line leaves the program its subagent tool (「What each capability stands for」 above), and a subagent
  hands back only its conclusion, so what it read stays out of the supervisor's context.
- **Work whose result is code or a document is a job item,** filed with `file_item` and launched with
  `assign_worker` and `run_job`, its report coming back to the supervisor as every job's does.
- **How a send that runs long is noticed.** A prompt line does not keep a model from holding its one
  session on long work, so each tool call of a supervisor's send is held to the call clock's first rule,
  as a job's and a role's run's are (`docs/agent-control.md`, 「A run's tool calls are held to a clock」):
  a call whose processes burn no processor time, begin none and write no output past the call's minimum
  is stopped, a call with no process of its own is cut past the clock's bound, and the program hands the
  model a failed result and the send goes on. No ask is opened on a supervisor's call; a send that keeps
  working is bounded by the send guard (「A send that goes nowhere」 above) and by its time bound (「A send's time
  bound」 above), and its room reads it as thinking while it goes.

## What a supervisor hands to a role

- **A worker ask:** a small coding task as a run of the worker role in a repository's checkout or the
  supervisor's scratch folder (`docs/tools.md`, 「The worker ask」).
- **A TODO item:** filed to the supervisor's repository, naming the role its job runs as, `worker` where it
  names none (`docs/repositories.md`, 「A job」).
- **An unknown role is an error:** an ask naming a role the store does not hold is refused with the name
  and starts nothing.

## What it hands another BMO

- **A line to another person's BMO, and a chat into that person's room** (`docs/relays.md`): a send calls
  `bmo/relay` or `bmo/chat`, and agency carries the line into the receiving BMO's own session as a send.
- **The receiving BMO answers it as another agent's word, never its person's:** the line's prompt names the
  sender and marks it as another BMO's word, and the receiving BMO may refuse it, which is recorded and
  reported to the sender.
- **Both sides read the record:** `GET /relays?agent=<name>` answers the lines the supervisor sent or
  received, and the receiving supervisor's own session keeps the send and its answer.

## The rooms it has spoken in

- **Which rooms a supervisor answers is the receiver's,** which keeps each room's list of the supervisors
  that answer in it; agency holds no list of them (「Who a send goes out as」).
- **Where it has spoken is agency's:** every send it runs is a run of the ledger naming its room
  (`docs/run-records.md`, 「The run ledger」), so agency answers each room its sends went into with its latest
  run there, the run a screen opens the supervisor's log at for that room (`docs/api.md`, 「supervisors」).

## What a session's state names

- **The supervisor it is for,** so a consumer whose own settings are kept per supervisor — the receiver's
  draft questions among them — reads the supervisor the session runs for; and its compaction threshold as
  `foldRatio`, read afresh from the row as the state is read (`docs/sessions.md`, 「Session compaction」).
- **The supervisor's one road,** `provider` and `model`: the road its row names, which every send of it goes
  out on, read afresh as the state is read; a room's session that stands on a harness session reads the road
  that session was opened on, which is the row's road unless the owner changed it since. No other provider or
  model is ever named for a supervisor's session.

## Adding and removing a supervisor

- **A supervisor is seeded by the deployment or added on the console.** A seeded one stands again at
  every start, so it is never removed: its row says `seeded`. One added on the console
  answers the rooms the receiver names it in; the console asks the receiver, which writes the room of the
  console's own, the supervisor's number there and the room's list of the supervisors that answer in it,
  and asks agency's `POST /supervisors` for the supervisor's half (`docs/api.md`, 「supervisors」).
- **`POST /supervisors` writes the supervisor's row,** once every field has passed, in the order the
  console's dialog shows them, nothing written until all have passed:
  - the name follows the supervisors policy's pattern, and no supervisor holds it yet;
  - the label is given;
  - the road names a provider agency carries and a model it holds — on the registry's
    provider, an offered registration — with an effort the model takes (`docs/provider-order.md`, 「What a
    road is」);
  - the repository its items go to, where it names one, is a repository the store holds
    (`docs/repositories.md`);
  - its owner: the unit the body names where the caller heads it, else the account the body names where the
    caller reaches it, else the caller's own account; the deployment's own call, which is no person's, names one
    or is refused (`docs/api.md`, 「supervisors」).
- **The row it writes:** the `room` scope, the `pieces` shape, the label, the
  supervisors policy's mark for one added on the console, the road it is added with, warmed on its
  provider, the repository, its owner, the brain folder `agents/<name>`, no prompt folder and not seeded.
  The owner changes the road on the supervisor's page like any supervisor's. Its gate options
  are the gate's. Nothing is restarted: the runner reads the row and its settings for every send, and its
  place and program are stood by its first send.
- **Then its brain is made.** Once the row is written, the brain is asked whether it keeps a brain
  under the supervisor's name, and to make one where it keeps none, filed under its owner account's id as the
  account key (`docs/api.md`, 「Calls agency makes」). The
  supervisor stands whatever the brain answers: a brain that cannot be reached, or refuses, is logged, and
  no later step makes the brain in its place. A brain made this way holds no memory of its own; only the install's
  first chat agent is given lessons to start from (below). Once a brain is newly made, the owner's copies of shared items are
  kept again in the background, so their memory packs stand in it even where it is the account's first, which no
  holder could reach before (`docs/person-nodes.md`, 「Installed items」).
- **A room forgotten never takes a supervisor.** A supervisor is its owner account's, never a room's, and only
  its own removal below ends it. Its row carries the room its session last ran in, so the
  forgetting of a room (`DELETE /room-holdings/{roomId}`, `docs/api.md`) declares every row of `supervisors`
  as one that stays: the room's sends and runs go, the supervisor answering there does not.
- **`DELETE /supervisors/{supervisorName}` takes everything of its own,** and only of a supervisor the
  deployment does not seed:
  - first a reset of its conversation, every room the caller names read as one it shares, so each keeps
    its record (「Starting it afresh」), and of its person range where the caller lets its brain go;
  - then in one write its settings, its base prompt choice, its session reset asks, its gate switches,
    its sampling, its reset point, the pairs it shares its memories in, what is attached to it and its row;
  - then what stands for it: its program killed, so it writes no record of what the removal took, its
    workspace closed, its place and home folder taken away, its execution rows with their envelopes —
    an open row waited on until it closes, however long that takes, since its collector writes it as it
    ends — the agent host's view and head records of it and its agent lock. What could not go is logged
    and refuses nothing, since the removal is written.
  - **Its brain is data and stays** unless the caller asks it let go.
  - **Every send carried for it ends with it.** A send waiting for its node reads at every ask whether the
    supervisor still stands (`docs/person-nodes.md`, 「Which node is a person's」), and a send queued behind
    another for its one program reads it again once it takes the program; one that finds it gone ends failed,
    said to the receiver as the send's end so its round closes, and stands nothing for it. A send its program
    carries ends as the program is killed. The deployment's quiet counts no send of a supervisor that no longer
    stands (`docs/sessions.md`, 「A restart hands the session over」).
  - Once begun it runs to its end apart from the request, as a reset does.
- **An account removed for good takes every supervisor filed under it** the way this removal takes one, its brain
  kept for the brain's own removal (`docs/api.md`, 「owners and organisation units removed for good」).

### A fresh brain's starting lessons

- **The deployment's first chat agent starts with the lessons agency ships,** `deploy/first-lessons.json`: general
  rules for situations a supervisor meets — how it reports, researches, draws, queues work and tunes models —
  written for any owner, with nothing of one owner's machines, people or projects. Each is a `rule`
  memory with its words and the situation node that calls it, labelled `source` `seed`, about no room and no person.
- **They are written once, as that agent is registered, and only into an empty brain.** Where `POST /supervisors`
  registers the deployment's agent name and the brain made a brain for it, agency writes each lesson through the
  brain's own `POST /brains/{brainId}/learnings` behind the answer, only where the brain holds no memory of any
  status. A failure is logged and the registration stands. A brain kept from an earlier registration is left as
  it is, and so is every brain of another supervisor.
- **What the owner teaches later is the brain's own:** the lessons are rows like any other, confirmed,
  replaced or closed as the supervisor's discipline says; nothing writes them again.
