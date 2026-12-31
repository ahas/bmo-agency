# An account's isolation

This machine is the owner's. Who may act on it, and how far, is the owner's decision alone, and this document is
its canonical statement: which runs keep the whole machine, where every account's runs stand, what they may read
and write there, and how that is held. A person's PC is `docs/person-nodes.md`; the workplace and the link
every node shares are `docs/work-nodes.md`.

## The scope

- **An agent's session stands on this machine; its work stands on its owner's node.** The session — the
  conversation, its context, the road it answers on — is kept here. What the agent does with its own tools — a file
  written, a command run, a program started, a processor, a card or a local AI used — goes to a node its owner owns:
  this machine itself only for an agent of no account and a supervisor serving the platform, the account's PC
  through jake for any other agent of an account (`docs/person-nodes.md`, 「A person's PC」). What it asks a
  platform service for — a file put on the drive, an artifact made, a mail sent — is not its own work: the service
  keeps it where its own rule says. The test for anything new is one question: does the agent do it with its own
  tools, or ask a service for it.
- **Only the deployment's own runs have the whole machine:** every job, run and send of no account, and a
  supervisor serving the platform, whichever account it is filed under (`docs/supervisors.md`, 「Serving the
  platform」). They run as the owner's user, with what that user holds — its sudo, its docker, its home, the data
  root, the hub's settings file.
- **Every account works inside its own isolation node on this machine alone** (「The isolation node」 below), the
  platform administrators' accounts among them, whatever nodes its records name, its supervisors serving the
  platform aside: a person's PC is a resource its programs reach through jake, its commands and its files, and holds none of
  its sessions (`docs/person-nodes.md`, 「A person's PC」). Nothing else of it runs as the owner's user, on another
  account's node, or on a work node of the deployment's.
- **On this machine an account reads and writes inside its isolation space alone:** the home of the system user its
  isolation node runs as. A read or a write of anything outside it — the owner's home, the data root, the hub's
  settings file, another account's home, the system's own files — is refused. What the operating system's own
  tree holds for every user to read (its programs and libraries) is read; nothing outside the home is written.
- **That fence stands around the account's own programs, and an entry of the tool host is not one of them.** A
  hosted entry runs on this machine as the deployment's own user, so a path a supervisor hands it is read or written
  with the entry's rights, not the caller's. Such an entry is held to the account's own ground instead, and
  「A hosted entry's path」 below is where that rule stands.
- **A platform administrator** is a person the account service's relations answer `admin` on the platform
  (「Relations」 below); there may be several, and no setting of agency's names one. It is an authority, never
  another way of running: a supervisor of such an account holds the administrator's grant (「Who reaches a node」
  in `docs/person-nodes.md`), and its runs stand on its isolation node as every account's do; a supervisor of it
  stands on this machine only by serving the platform, as one of any account would.

## Relations

- **Who may see, change or use a row is the account service's relation tuples' word,** never a record of agency's
  own: a check names a subject, `user:<id>` or `unit:<id>`, a relation, and an object, `agency/<kind>:<id>` for the
  kinds `supervisor`, `agent`, `claude-login`, `key`, `model`, `repository`, `node`, `plugin` and `memory`
  (`docs/api.md`, 「Calls agency makes」). An owner holds `editor` and `viewer` beside `owner`, and a unit's relation reaches the unit's
  members. A platform administrator stands `admin` on `platform:root`.
- **One client module asks them,** `tool_call::relations`: one check, a batch of checks answered in order, and the
  idempotent write and removal of a tuple, each on the account service's own token. The server reaches it through
  `crate::relations`, which turns a check the service did not answer into a 503 `access-unchecked`: nothing is
  allowed on an unanswered check, and in console mode a person's call where no account service is named is refused
  so (「The platform mode」). A call that names no person is the calling service's, judged at the front by its
  credential (「A unit's key」).
- **A row is never the administrator's by being ownerless.** A row filed under no account and no unit is owned by
  `system:root`, which `relations::reconcile` writes as the row's `owner`; a person reaches it by standing `admin` on
  the platform, and no seed or route files it under an account.
- **Agency writes the owner relation of every row it files under an account or a unit,** and removes the ones it
  wrote once the row is gone or moved: `relations::reconcile` sets the service right against the store after each
  change a route made, on a beat of `policy/organisation.toml`'s `relations.reconcile_seconds` and once as the
  server starts, which is the backfill of the rows a store already holds. The tuples it wrote stand in the store's
  `relation_writes` (`docs/store.md`), so it removes only its own. A write the service does not take is tried on the
  next pass.
- **A shared pair of supervisors holds each other's memory:** `(agency/supervisor:<a>, viewer, agency/memory:<b>)`
  and the reverse, written and removed by `relations::reconcile` as the pair is made and taken off
  (`docs/supervisors.md`, 「Sharing memories」).
- **A run acts for its owner as long as it is open:** `(agency/run:<id>, act_for, agency/user:<owner>)` is written as
  the run opens (`run_ledger::start`) for a run whose agent is filed under an account and taken away as it closes
  (`run_ledger::end`); the beat of `relations.run_seconds` is the backfill of a run opened before the tuple was
  written and the repair of one the account service did not take. A run of no account has no tuple.
- **A run's token is judged by that tuple** on the routes that take it, `POST /borrowings`, `POST /work-done` and
  `DELETE /repositories/{name}`: the run must be open, its tuple must stand, and its owner must hold what the route
  needs (`editor` on the repository, `editor` on the job's holder, or on the agent its send works on where the holder is
  no longer registered, `admin` on the platform for a removal). The run of
  an agent no account owns stands for the platform instead, which must own the object as `system:root`. A run that
  has ended is refused 403, an account service that does not answer or, in console mode, is not named 503; standalone
  mode, which judges no permission, takes the token as it always did.
- **The platform's own supply and secret space are rows of their own,** `agency/supply:platform` and
  `agency/secret-space:platform`. A run of no account goes out on the supply only where the key that asks holds
  `viewer` on the first, and what no account and no unit owns reads the secret space only for a key that holds it on
  the second; agency's own processes ask under their key, which `relations.toml` gives both, and a unit calling under
  its own key under that one. A key that holds neither is refused 403, an account service that does not answer 503,
  and no caller that names no one reads either by default. A person reads the platform's secret space beside their
  own where they hold `viewer` on it, which a platform administrator does.

## A unit's key

- **Agency calls under one key, `service:agency`,** the file `env/identity/agency.token` of the data root, which the
  deploy step `identity` makes before the flip. Every process of agency (the server, the harness, the tools, the tool
  hosts' MCP servers) sends it as `Caller-Key` on a call to the account service and as the bearer to the units that
  take a key; where the file stands not, the token the deployment names is what a call carries.
- **A unit still on its old release is asked again under its old token.** A call to the node service, the brain, the
  gate, the arbiter's master, the receiver, the job service, the mail service or a hook's consumer on this machine
  that the unit refuses 401 or 403 under the key is made once more, the same request, under the token the deployment names for that unit, and the second answer stands; a
  refusal of both, or of the key where no token is named, is reported as before, and there is never a third try. The
  same holds for an agency process calling agency's server, the verbs and the pane head's report among them, the
  control token being the old token there, and for a
  one-shot send such as a handoff `tell`, a pull request's filing or an item's filing. The retry is made by the
  `credential` crate, in the one layer each callee's requests are sent through; the node service, brain and gate are
  asked through a client for each credential. A call to the account service carries `Caller-Key` beside its token
  and is never asked again. The refusal is said once for each callee in a process, with neither credential in it.
- **`relations.toml` is agency's design as relations,** compiled into the server and declared to the account service
  under the key as the server starts, again after a pause until the service answers; a refusal is said once and the
  declaration stops. Each line names its subject, relation, object and why, and every object stands in `agency/`; what
  agency allows another unit to do in that unit's namespace is the other unit's file.
- **A key is judged by the door of the route,** the first segment of its path: `agency/route:<segment>`, `viewer` for a
  read and `editor` for any other method, and, where the call names a person with `Owner-Key`, `act_for` on
  `agency/user:<id>`. A key the account service holds nothing for is refused 403, a bearer with no account service
  named 401, and a service that does not answer 503. The control token stays accepted beside the keys.
- **A change of a node record by a service** asks `editor` on `agency/node:<name>` as well, the route's door being
  only the way in.
- **A notice about a row goes to its owner's room:** a job's report to the room its item names, else the private
  room of the account owning the supervisor that ordered it; a model's or a node's availability change to its
  owning account's room (`docs/agent-control.md`, 「An item's change is told to its orderer」). A notice of the
  platform's names no room and is placed by its receiver.

## The platform mode

- **One start setting decides how permissions are judged:** the platform mode the install keeps at the data root's
  `env/platform-mode`, the bare word `standalone` or `console`. The server reads it once as its ground stands, a
  verb or a tool as it starts, and keeps it. Nothing else decides it, never whether the account service is named.
  A file missing, unreadable or empty, or holding another word, is console mode, said in one line naming the file.
  Each deployment writes the input's default, `console`, there before the flip where the file holds no word (the
  `platform-mode` deploy step), and leaves a word standing there as it is.
- **The mode stands in the relation client alone,** `tool_call::relations`, beside the account service's settings
  it is read with (`tool_call::account_service`); every check, write and removal goes through it.
- **Standalone mode judges nothing:** every relation check is allowed and every platform administrator check
  answers yes, with no account service asked; no relation is written or removed, and `reconcile` passes over. A
  delegation chain setting no account service is named for says nothing, so its default stands.
- **Console mode allows only what an explicit relation tuple says.** A check where no account service is named,
  where it does not answer, answers other than 2xx, answers unreadably or answers a batch with the wrong count
  allows nothing; a delegation chain setting asked where no account service is named, or which it does not
  answer, lets nothing through either, its default never standing in for it; no answer is kept past a failed read.
- **The deployment's own call is judged by its token in both modes:** the control token admits it, and an empty
  configured token matches nothing.

## A hosted entry's path

- **Every entry that takes a path of this machine takes one rule,** whatever it does with the path: a file or a
  picture sent, a sound written, a picture or a document looked at, a checkpoint or a reference picture named, a
  text published, a video or a subtitle filed, a folder a worker is set to work in, a secret or a key named by its
  file. An entry that reads or writes a path of this machine by another road leaves the rule unheld, and a new
  entry takes this one and holds it whole. An entry standing under a capability that operates the platform, such
  as `nodes.manage` or `agents.manage`, is reached only by a supervisor of a platform administrator's account,
  who keeps any path there (`docs/tools.md`, 「The role agent tools」, 「The person-node tools」); it takes
  this rule directly the day that capability list widens.
- **The caller is read off its own record, never off the call,** the way a node's reach is read: the account of the
  supervisor the run stands for, else of the role agent of that name, else of the seat its run holds; a caller none
  of these names an account of is the deployment's own hand (`docs/person-nodes.md`, 「Who reaches a node」). For a
  room's verb this is the account the receiver answers as the acting one, where a supervisor with no owner account
  is refused rather than handed an account to act as (the receiver's `docs/verbs.md`, 「Who may act」). No
  argument of a call names an account and no entry takes one.
- **A platform administrator's account and the deployment's own hand keep any path:** either reads and writes any
  path, in any folder, through a hosted entry.
- **Every other account reaches its own ground, and its ground is these folders alone:**
  - **its isolation home,** the home of the system user its isolation node runs as, with the workplace, the
    logins, the scratch folder and everything else that stands in it (「The isolation node」 below);
  - **what the deployment keeps for the rooms it stands in:** the folders of the message-file store, the picture
    store and the outboxes that those rooms' ids name, and the picture a room of its own wears;
  - **the work folders of its own agents:** the workspace kept under the data root for every supervisor and role
    agent whose owner account it is, where its runs work (`docs/agent-control.md`, 「Asking a worker directly」).
  Everything else is outside an account's ground: the owner's home, every folder of the data root but those,
  another account's home, another room's kept files, the stores' tokens and keys, and the system's own files.
- **A job's run stands on the ground of the account it acts for, and on its own two folders beside it:** the
  account its orderer's row hands the run (`docs/agent-ownership.md`, 「What the supervisor's row carries」), the
  work folder of the worker it runs on, and that worker's workbench folder (`docs/worker-bench.md`, 「Workbench
  folder」). A hosted entry holds a job's run to these folders: it is never the deployment's own hand there.
- **A unit's ground is the work folders of the agents filed under it,** as an account's is of its own agents.
- **The ground is answered by the units that keep its folders:** the isolation home and each agent's work folder
  by agency (`GET /person-ground/{ownerAccount}`), the same for a running job's account with its worker's two
  folders after them (`GET /run-ground/{worker}`) and a unit's agents' work folders (`GET /unit-ground/{unit}`),
  the kept files of the rooms by the unit holding the rooms, which hands the whole to the opening. No entry
  gathers folders of its own, and no unit adds a folder to another's answer.
- **A path outside the ground is refused in one sentence that tells nothing of the file.** The same refusal answers
  a path that climbs out, a folder that is not the caller's, a file that stands and a file that does not, so no
  refusal ever tells a caller whether what it named is there.
- **The opening holds the rule, not the name.** A ground folder is opened and held, and the path is walked from
  that handle with every step kept beneath it — the system's own resolve-beneath opening, `openat2` with
  `RESOLVE_BENEATH` — and the file opened there is the file judged and read. A path is never resolved to a name
  first and opened after: `..` climbs nothing, a link is never followed out of the ground, and a link laid between
  the ground's top and its file is refused as surely as one that reaches out of it. A file written is made beneath
  the ground the same way and never through a link.
- **What an entry makes for a send is laid on the caller's own ground.** A picture drawn or a sound made for a send
  stands in that send's room's outbox, or in the caller's own work folder where the call stands in no room, before
  the caller is told where it stands. A place the caller did not name is written nowhere else on this machine, so
  what an account made a moment ago stays a path it may send on.
- **An entry's own keeping is no part of the ground and needs none of it.** An entry that stores what it was given
  — a document published to the archive, a video filed into the theater, a room's picture filed where the receiver
  keeps a room's picture — reads the path the caller named under this rule and writes where its own store keeps its
  things. The rule binds the path a caller names; it decides nothing of where an entry files what it took in.
- **A name the caller gives for a folder a service keeps itself is opened beneath that folder alone.** A
  checkpoint named for the models folder, a saved secret named for the data root's secret folder: the argument is a
  name within one folder the service owns, never a path of this machine, so it is opened beneath that folder, and a
  name carrying a path or climbing out is refused with the one sentence. A saved secret of the platform's reaches
  only the account whose own secret it is, a caller of no account alone where the secret is the platform's.
- **The rule stands in one place.** One function of the base library, which every service that takes a path calls,
  opens it: given whether the caller's account stands as a platform administrator and which folders are that account's ground, it
  opens beneath one of them and answers the one refusal for every path outside. The receiver answers whose account a
  call acts as and what folders that account's ground holds. An entry names how far of that ground a call may reach
  and holds no judgement of its own.
- **The ground is widened on the owner's direct word alone,** as 「Who may change it」 says of the scope: no
  setting, route, verb or tool argument opens a further folder to an account's calls.

## Who may change it

- **The scope changes on the owner's direct word alone.** Who keeps the whole machine, what an isolated account
  may read or write, and which privileges its user holds are widened only on words the owner himself gives for
  that change: never on a room's rule, a member's request, an item, an agent's own
  judgement or a supervisor's relay of somebody else's words.
- **Nothing in agency widens it at run time.** No setting, route, verb or tool argument lets a run of an account
  go out as the owner's user, onto a node not its own, or outside its home; a change to that is a change to this
  document and to the code beside it, made on the owner's word.

## The isolation node

- **Each isolated account has one,** named `account-<id>` by the policy's prefix (`policy/account-isolation.toml`),
  the id the account's login id. Agency names it itself; the node service keeps no row of it, and it takes no job
  of the deployment's.
- **It runs as a system user of the account's own,** `bmo-account-<id>`, with its own group and no other: not
  `sudo`, not `docker`, not `adm`, nor any group the owner's user is in, and no rule of sudo names it. Its home,
  under the policy's base, is its isolation space, readable and writable by that user and by the owner's user alone:
  the owner's user reaches it through the access list its folders and its shared files carry, since a hosted entry
  runs as the owner's user and reads and writes the account's ground there (「A hosted entry's path」). A file whose
  mode keeps it to its owner alone, such as a key or a login's credentials, stays so, and a file
  the owner's user lays in the home is the account's user's to read and write. No other user reaches it, and
  nothing of the access list lets the account's user reach outside its home.
- **Its home holds everything of it:**
  - the workplace, at the default workplace root under the home (`docs/work-nodes.md`, 「The workplace on a node」):
    the deploy tree's copy, the node's own binaries built there, its data root and its herdr session;
  - its logins' configuration, at the paths this machine's roots read as under the home;
  - its scratch folder, which is the `/tmp` and `/var/tmp` every program of it sees;
  - the link's folder, `link`, owned by the owner's user and shared with the account's group alone, where the
    link's two sockets stand.
- **Every program of it runs in a sandbox the system manager stands:** a transient unit of the system's, started
  with `sudo` by the owner's user, running as the account's user with
  - the whole file tree read-only, the home the one place written;
  - every other home, `/root` and every user's runtime directory hidden under empty read-only folders;
  - its scratch folder in place of `/tmp` and `/var/tmp`, and a shared-memory folder of its own;
  - no new privileges, so no `sudo` or other set-user program gains any;
  - every other user's processes hidden: `/proc` shows the account's own processes alone, and none of the
    kernel's other files there;
  - a network that reaches the world and nothing of this machine's but the tool host and the model gateway: a
    connection the account's user makes to any address of this machine, its loopback and its own address on every
    interface, or to a private, shared, link-local or multicast address, is refused at once, but for the tool
    host's port and the gateway's port on the loopback and the system's stub resolver.

  The unit's words are the policy's. A command line reaches its program as it is written: the system manager is told
  to put none of its own variables in place of what a shell line or a program in it names. A program the sandbox started leaves it only by ending: the far end, the
  herdr session and the agent host it starts, and every program in a pane of that session run inside it.
- **The network rule is a firewall table of the account's own,** named after its user and keyed on that user, so
  it holds for every program the user runs, one left standing after the command that started it among them. The
  sandbox stands the table afresh, as root, before its program starts, with the tool host's port and the model
  gateway's port this machine's runs reach, the same ports for the setup's sandbox and the link's, since the one
  table holds for every program of the user, and a sandbox whose table does not stand runs nothing. The gateway's
  port is left open only where the gateway's address is on this machine's loopback. The node's own programs therefore speak to one
  another through sockets in the filesystem alone: a server the account starts on the loopback is reached by none
  of its programs either.
- **What stands for the account on the owner's side** runs no command the account names beyond what a PC may ask,
  a platform administrator's isolation node as every other: the link's near end, the home bridge, which runs the policy's
  verbs alone for a node an account owns (「Who reaches a node」 in `docs/person-nodes.md`), the tool host, which
  the node reaches over this machine's loopback with the run's own tool token, and the model gateway, which a
  program of the node on a gateway road reaches there with the account's own call key (`docs/own-llm.md`, 「The
  keys」): the two ports there its network rule leaves it.

## Standing it up

- **The setup is the workplace's own** (`docs/work-nodes.md`, 「The workplace on a node」), its door the account's
  user: `bmo-agency node work setup account-<id>` stands it, and agency's server starts that setup by itself as a
  unit for an account placed on an isolation node that has no workplace yet, and again, once the policy's while has
  passed, for one whose last setup left something missing.
  - **The user first:** made where it is not, with its home, its scratch folder and the link's folder, its home's
    mode leaving it to the user, and only passage through it to the owner's user. The programs that make it are
    run as root by the paths the policy names for them, never by a name a search path resolves, as is the
    firewall's program the sandbox stands the network rule with; a machine where
    one of them does not stand at its path, or whose system manager is not systemd, which the sandbox needs, is
    refused before any step runs, the answer naming each program missing and the path it was looked for at.
  - **The home is opened to the owner's user by the account's own user:** each setup and sync that may write runs,
    in the sandbox as the account's user and over what that user owns, one pass over the home's access lists. Every
    folder gives the owner's user reading, writing and passing through, and names it and the account's user in its
    default, so what is made in it later is opened as it is made, the folder's default standing in for the umask;
    every file some user other than its owner could already read gives the owner's user reading, and a file whose
    mode keeps it to its owner alone, as one made or changed to mode `600`, is left so, its mode bits unchanged,
    since programs refuse a key or a credentials file whose mode opens it. The account's user changes its
    own files alone, so nothing running as root writes inside the home for it. A folder the link's far end makes is
    opened the same way as it is made (`docs/person-nodes.md`, 「Which node is a person's」), and a sync after each
    deployment opens again what was made closed since. What the pass could not open is said in the setup's answer,
    and the node stands all the same.
  - **No other node's table holds the user:** the firewall keeps the user a table is keyed on by its numeric
    id, and the system hands a freed id to the next system user made, so a table left standing by a user taken
    away would hold a later user given its id to the old user's ports. Each setup and sync that may write
    therefore takes away, once the user stands, every table of the policy's prefix but the user's own that is keyed
    on the user's id; a table it cannot read or take away leaves the setup refused, said.
  - **It runs this machine's own builds:** the node stands on this machine, so the deploy tree's own binaries and
    this machine's Claude Code are copied into its workplace as they are, and nothing is built, no Rust toolchain
    installed and no Claude Code fetched there (`docs/work-nodes.md`, 「The workplace on a node」), which keeps a new
    account's first setup to the copies and the runtime's install.
  - **Then every step of a node's setup,** each command run in the sandbox as the account's user: the tools
    installed into its home, the code copied, the binaries built, the herdr session stood.
  - **A copy is written by the account's user alone:** the owner's user reads the tree and streams it, and the
    account's user writes it into its home, so once the user and its fresh home are made nothing running as root
    writes inside the home, where a link the account's user laid could lead it elsewhere. A copy whose writing side
    ends before the stream does, a sandbox that runs nothing among them, fails at once with what that side said.
  - **The logins checked are the account's own,** the logins whose user is the account; the owner's are never
    offered to it, and its run goes out on its own login's token for the work nodes, carried by the link. A login not
    signed in there is said and leaves the node ready: its person signs in on the node itself, through the link only a
    ready node has (`docs/supply.md`, 「Signing a person's login in」).
- **The setup refuses an account's user that holds more:** a user that is a member of any group but its own, or a
  link folder that is not the owner's own folder, leaves the node missing that, said, and nothing launched on it.
- **A deployment syncs it** as it syncs every node whose copy is behind the deployed commit.

## Taking it down

- **The teardown is the setup's inverse,** `bmo-agency node work teardown account-<id>`, and an account's removal for
  good runs it for the account's isolation node (`docs/api.md`, 「owners and organisation units removed for good」).
  It takes, in this order:
  - the node out of the links watch's hands first: its workplace row marked as being taken down, so the watch, which
    stands the link of a ready workplace whose link does not run and stands up again a workplace of an account still
    placed, does neither while the teardown goes, and stops the link where it runs;
  - the units this machine's user keeps for the node: its link, its setup, its check and its sync;
  - where the account's user stands: every system unit a program of the user runs in stopped and every process of
    the user still left killed;
  - the user's firewall table, where this machine can stand an isolation node, taken before the user so that no
    table outlives the user whose id it is keyed on;
  - the user taken away with its home — its workplace, its logins, its scratch folder and the link's folder in it —
    and a home left standing after its user, by a removal broken half-way, taken away by itself;
  - what this machine keeps of the node: its folder under the data root's `nodes/`, its setup record and its
    link's spec and state among it, and its workplace row.
- **A part already gone is nothing to do,** never a failure: a user, a table, a unit, a folder or a row that does not
  stand is passed over, so a teardown broken half-way is finished by running it again, and one run twice finds
  nothing the second time.
- **Its programs are run as root by the paths the policy names,** as the setup's are, never by a name a search path
  resolves; where the account's user stands on a machine that lacks one of them, nothing is taken and the answer
  names each program missing.
- **It refuses every node that is not an isolation node,** a name other than the policy's prefix and an account's
  digits, so the user it takes is always an isolation node's own, never the owner's or another user of the system.
- **A test's server stands no user:** a removal asked of a server whose ground names a test's home takes the node's
  folder and its row alone, and touches no user, unit or firewall table of this machine; the teardown itself is
  checked on a throwaway user (「Where it is checked」).

## The link

- **The link to an isolation node is a third transport beside SSH and the hub** (`docs/work-nodes.md`, 「The
  link」): the near end starts the far end itself, in the sandbox, and speaks the mirror over its standard input and
  output. There is no SSH login and no hub.
- **Its two sockets stand in the link's folder:** the home bridge's, which the near end binds there and the
  node's programs reach as their bridge, and the far end's way to the node's herdr session, which the near end
  joins to the node's herdr socket here. No port is forwarded: the node reaches the tool host and the model
  gateway over this machine's loopback as they are.
- **It carries what a PC's link carries and nothing more:** the run's own variables, its place and its tool token
  go to the node, and for a program on a gateway road the road's variables and the account's call key file its key
  helper reads, written in the home readable by the account's user alone (`docs/work-nodes.md`, 「The model gateway on a
  node」); its running record and its transcripts come back. No other token of the deployment's goes, and nothing
  else of the data root's credential folder is sent.

## A room's files on the node

A person's file reaches the receiver's room store on this machine, under the data root, and a supervisor on an
isolation node cannot read the data root. So the send that hands the file over lays it on the node first.

- **The caller names the files.** A send and the words pushed into a working send carry the paths their words name
  as `files` (`docs/api.md`, 「sessions」); agency lays nothing a person merely typed.
- **Each is laid at the path the link reads it at:** the node's link record maps this machine's roots to the
  node's, so a file under the data root lands at the same place under the node's data root.
- **Only what the link would send goes:** a regular file that stands under a root the link sends a program's files
  from, the data root among them, never one under the data root's credential directory. Anything else is left as
  the words name it, save the handoff file below.
- **The account's own user writes it,** in the sandbox the link runs in, with the file streamed into it; nothing
  of the owner's user writes into the home, where a link the account's user laid could lead it elsewhere. A file
  already standing there at the same length is not written again.
- **The words name the node's path once it is laid,** and the path as it was where the laying failed or ran past
  its bound (`policy/account-isolation.toml`); the send goes on either way.
- **On any other node nothing is laid,** since only an isolation node stands on this machine to be written
  before the send goes, and the words go as they are.
- **A handoff send also names the file the session is to write,** which stands nowhere yet. Only a handoff send
  of a session across rooms or of a room's own is looked at, and of its `files` only those absent here that the
  link would send and that stand at `handoffs/<folder>/<digits>.md` under the data root, so no other file is ever
  written here from the node. Once the session has taken the send, the account's own user makes the file's folder on
  the node and removes a file left at the path before, and the words name the node's path; no file is made, so the
  session writes a new one and nothing older comes back as its handoff.
- **What was written there is brought back before the send ends,** whether or not the send succeeded, since the
  caller reads the file as the send ends. The account's own user reads it: read as the owner's user, a link the
  account laid there could hand it a file of the owner's.
- **Nothing comes back of an empty file, one past 1 MiB or one not read within the bound** of
  `policy/account-isolation.toml`, nor where the path could not be readied on the node, the words then naming the
  file as they did, nor where the server goes down during the send; the fresh session then opens without the
  handoff.

## Where it is checked

- **The isolation itself is a test of the repository's,** each with a real user made by the setup's own first step
  and taken away after. It proves the isolation on a machine that can stand an isolation node: its user holds
  passwordless sudo, as the deployment's does here, the setup's programs stand at the policy's paths and systemd is
  its system manager. A machine that lacks any of these, as a placed machine the suite runs on may, makes no user
  and proves nothing there; the test says on a line what the machine lacks and passes. The isolation is proven on
  this machine, where agency stands isolation nodes:
  - a program run in the sandbox the policy describes is refused a read of the owner's files, the owner's home,
    the hub's settings file, the data root's tokens and the system's secrets, and a write into the owner's folder,
    the system, beside the homes and into `/root`, as well as `sudo` and docker, a connection to a port on any
    address of this machine's loopback, and a sight of another user's process; it reads and writes its own home,
    reaches the tool host's port, its temporary folders are its scratch folder, and a command line reaches it as it is
    written; while a program of the owner's
    user still runs `sudo`, reaches the ports the account was refused and reads and writes what the account was
    refused;
  - an isolation node's link starts its far end as the account's user with no new privileges, mirrors a place both
    ways through it, lets a program of the node reach the home bridge in the link's folder for the policy's verbs
    alone, run as the owner's user, and leaves nothing of the account's running once the link ends;
  - a table of another isolation node's user stood keyed on the account's user's id, as one a user taken away
    leaves for the next user given its id, refuses the account its tool host's port until a setup's door is opened
    again, which takes that table away and leaves the account's own, so the account reaches the port.
- **The teardown is a test of its own,** on the same machines: a throwaway account's user made by the setup's first
  step, its sandbox run so its firewall table stands and a process of it left standing, is taken away by the
  teardown with its home, its process and its table, and a second teardown finds nothing to do; a node that is no
  isolation node is refused, and a user that does not stand is nothing to do.
- **Where every run stands is a test of its own:** a supervisor serving no platform or a run of any account, a
  platform administrator's among them, is placed on its isolation node whatever nodes its records name, a PC among them, a
  run of no account stays here as the owner's user, and a supervisor of a platform administrator's account holds
  the administrator's grant.

## What stands and what is left

| Part | Stands | Left |
|---|---|---|
| the scope | the deployment's own runs, of no account, and the supervisors serving the platform as the owner's user; every account's other runs on its own node, a platform administrator's among them | — |
| a hosted entry's path | the caller read off its own record; a platform administrator and the deployment's own hand keeping any path; every other account reaching its isolation home, the kept files of its rooms and its own agents' work folders, opened beneath a held folder handle with no link followed out; one refusal outside it, held by one function every service calls | — |
| an isolation node | named by agency per account, placed for every account, a platform administrator's among them, whatever nodes its records name, a supervisor serving the platform aside; its user, home and sandbox made by its setup, which opens the home to the owner's user; its link the local transport | — |
| the teardown | the setup's inverse, `node work teardown`, run by an account's removal for good: its units, its user's units and processes, its firewall table, its user and home, its folder and its row, each passed over where it does not stand | — |
| the check | the tests above, a real user each | — |
| a check on this machine | a throwaway account's isolation node stood up by the setup verb whole, its tools installed and its binaries built in its home; its link connected, the far end, its herdr session and its agent host each running as the account's user with no new privileges and the homes read-only; and a program in a pane of that session refused the hub's settings file, the owner's home, a write there and `sudo`, while it wrote its own home; a live isolation node's sandbox refused every port of this machine's loopback but the tool host's, this machine's own addresses and the private network, shown no other user's process, while it reached the world and its own programs ran | — |
