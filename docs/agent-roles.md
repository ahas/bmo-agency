# Roles

A role is the executing axis of agency (`docs/agents.md`, 「Two axes」): what a run is for, which decides
the prompt it opens on, the tools it is given, the providers and models it runs on, how many of its runs go
at once and whether its runs keep their sessions. This document is the canonical statement of roles and
their bundles. How a role's runs are let in is `docs/role-slots.md`; how a run gets its provider is
`docs/provider-order.md`.

## What a role is

- **Every run holds one role,** the one the work names (「Which role a run holds」 below). A role is a preset —
  a prompt, tools, skills, a line and how its sessions are kept — that every run of it reads as it starts; the
  seats its runs take, each on one road, are its agents (`docs/role-agents.md`).
- **A role gives function bundles, never a run by its name.** Every reader takes the role a run holds and
  reads its row, so a role added as a row is given everything its row says from its first run, with no
  change anywhere else.
- **A bundle is a capability of the tool host** (`mcp-host.md`, 「Namespaces and capabilities」): a named set
  of tools a session is shown once its record holds it, and the right the tools' own refusals read.
- **The workers, the coder, the scout, the verifier, the producer, the voyager, the seeker, the translator,
  the note assistant, the narrator and the reviewer are roles alike.** Nothing tells one role from another
  but what its row says.

## What a role row holds

- **Kept in agency's store,** the `roles` table (`docs/store.md`), one row a role:
  - **its name,** its key, kebab-case as the policy's pattern says, which a screen shows the role by, and
    **its label**, the English words a log keeps of it (「A role's label」 below);
  - **its prompt,** written in English, which every run of the role opens with after the platform's harness
    opening; a role carrying none gives none;
  - **its description,** one sentence saying what the role is for, which a screen shows of it;
  - **its provider prompts,** each a text a run of the role is given beside its prompt where its program
    stands on that provider, kept by the role and the provider (「A role's provider prompts」 below);
  - **its bundles,** the function bundles its runs are given, each one the policy declares;
  - **its skills,** the names of the skills its runs carry on the worker line, or none set, which leaves its
    runs the whole plugin the release places for the role (`docs/role-agents.md`, 「What a run reads off its
    agent」);
  - **its line,** the launch line its runs go out on — the worker line, the search line, the browse line, the
    plain line or the translate line (`docs/launch-lines.md`);
- **A role carries its line's declaration and its own row, and nothing else:** what its line's program carries
  — the pieces of its system prompt, its setting sources, where its skills come from, its own commands and the
  program's subagent types it keeps (`docs/launch-lines.md`, 「What a line carries」) — filled with the role's
  prompt, provider prompts, bundles and skills. A test per seeded role holds the launch composed for it to that.
- **A role holds no road, no cap, no sessions setting and no compaction threshold.** Whether a run keeps its
  session and the share at which that session is folded are each its agent's (`docs/role-agents.md`, 「What an
  agent row holds」).
- **A role holds no road and no cap.** The roads its runs go out on are its agents', one each, and how many
  of its runs go at once is the number of its agents that are switched on (`docs/role-agents.md`). A role
  with no agent runs nothing.
- **A role whose agents name no road follows the supervisor that asks it.** A run of such a role a
  supervisor asks goes out on that supervisor's own provider, model and effort as they stand when it is
  asked; one no supervisor asks is refused with why (`docs/role-slots.md`, 「A role that follows its
  supervisor」). The role's
  row answers `followsSupervisor` true while each of its agents names no road or follows its asker
  (`docs/api.md`, 「roles」).
- **A role may have its agents follow their asker while they name roads of their own,** `followsAsker` on the
  role, each agent's own setting standing over it: a run a supervisor asks goes out on that supervisor's road,
  and the agent's own road is its fallback where none asked or that road cannot answer now
  (`docs/role-agents.md`, 「An agent that follows its asker」).
- **An agent may lay its own prompt, bundles and skills over its role's,** each standing in place of the
  role's for that agent's runs alone (`docs/role-agents.md`, 「What an agent row holds」).
- **The owner adds, changes and removes roles on the control port** (「Changing the roles」 below), and every
  reader takes a change at its next read, with no deployment and no restart.

## The bundles

- **The policy keeps what is not a role's own,** `policy/roles.toml`, read by the server: the bundles a role may give, `[[bundles]]`, each with its label; the supervisor bundles every
  supervisor holds (`docs/supervisors.md`, 「The bundles a supervisor holds」); the role a job runs as where
  its item names none, `worker`; the bundle that opens
  sending; and the shape of a role's name.
- **A role gives only bundles the policy declares,** and the control port refuses a role naming another.
- **`brain.lessons` reads the brain of the supervisor a run works for and writes the run's lessons there:**
  the brain's `brain_list`, `brain_similar` and `brain_learn` in the narrower form that bundle holds (the
  brain's `docs/boundary-api.md`, 「Its tool」), reached with `bmo use`. The run's record names that
  supervisor as `BMO_BRAIN_AGENT` — for a send of a job, the supervisor that ordered its item, whoever launched
  the job, found by the run's name, where that orderer is a supervisor the store holds (a job whose item names
  no orderer stands as the seat that took it, and a seat keeps no brain); else the one agency's `researchSupervisor` setting names (`docs/api.md`,
  「settings」); none where neither names one, which the brain's tool then refuses plainly — while the send's agent stays the run's own, so every other tool it calls acts as the run. Every role on the worker
  line holds it.
- **The policy names the capabilities through which a session reaches a brain,** `brain`: `room.chat`,
  `gate.reference` and `brain.lessons`. A supervisor whose brain switch is off holds none of them on its own sends (`docs/supervisors.md`, 「Its settings」).
- **The policy names the capabilities through which a session reaches the gate's reading of a brain,**
  `reference`: `gate.reference`. A supervisor whose reference switch is off holds none of them on its own sends
  and keeps the rest of the brain's (`docs/supervisors.md`, 「Its settings」).
- **A role may list the tool entries its runs are shown by name,** by full name in its `shown` list; every
  other entry its record holds is reached with `bmo use`. No role lists any now: each line's declaration
  lists what its sessions are shown.
- **A screen is handed each role and bundle with its kebab-case code beside the label** (`docs/api.md`,
  「roles」): it shows a role by its name (「A role's label」 below) and words a bundle by its code; the label
  is the English a log keeps.

## A role's label

- **A role's label is its row's,** never empty: every seeded role is given the label the policy declares
  for it, and an add or a change refuses an empty one. It is the English word a log keeps of the role, and
  agency's API answers it with the row.
- **A screen shows a role by its name alone,** the kebab-case key agency holds it under — `worker`,
  `coder`, `voyager`, `seeker`, `producer` and every other — on every screen that names
  one: never the row's label and never a word translated from the name. A role the owner adds is shown by
  its name from its first listing.

## The roles the policy seeds

- **The policy seeds them,** `policy/roles.toml`: every role it declares under `[[roles]]` is given to the
  store once by its name, the first time the store is settled with it, with the prompt and the description
  its declaration gives. A role naming a prompt file under `prompts/roles/` takes that file's text as its
  prompt and the one sentence its declaration states as its description; a role naming none takes no
  prompt. Every seeded role carries a description. Its label, bundles, description, line, sessions setting,
  threshold, order and cap are given with it once and left to the owner after, and one the owner removed
  stays removed.
- **A role's prompt follows the release.** As the store is settled, the text of the file the declaration
  names is written over the role's row whenever the row follows the release, and a role whose row already
  holds that text is not written at all. A row stops following the release the moment a `PATCH
  /roles/{roleName}` changes its prompt: the change marks the row the person's own, and from then on no
  settling overwrites it, however the file moves on. The mark is the row's own column, so a followed prompt
  is never told from a person's by comparing texts as the server starts. The console and the API say of each
  row whether it follows the release and whether its text differs from the release's, and a marked row can be
  put back to following, which writes the release's text into it at once. A prompt the owner emptied stays
  empty, and a role he removed stays removed: an emptied prompt is a change of its own, and no seed is given
  again to a name already recorded as given (`docs/store.md`, 「Its seeds」).
- **A start writes the text; a run reads it.** A run composes its prompt from the row when it starts, so a run
  already let in finishes under the row it began under and the change holds from the next run. A role that
  keeps its sessions resumes one only on the prefix it was opened on, so the first run after a prompt moved
  opens a fresh session and pays that prefill once, and no running job is cut (`docs/sessions.md`, 「A role's
  session」).
- **A provider prompt follows the release the same way,** marked on its own row, so one role's Claude Code
  prompt can be the release's while another provider's is a person's own.
- **The seeded roles:**

  | Role | Label | Line | Bundles | Agents | Prompt | Provider prompts | Description | Sessions |
  |---|---|---|---|---|---|---|---|---|
  | `worker` | Worker | worker | `queue.read`, `web.read`, `brain.lessons` | 3 | none | none | policy | keep |
  | `coder` | Coder | worker | `queue.read`, `web.read`, `brain.lessons` | 3 | `coder.md` | `claude-code`: `coder-claude-code.md` | policy | keep |
  | `scout` | Scout | worker | `queue.read`, `web.read`, `brain.lessons` | 1 | `scout.md` | none | policy | keep |
  | `verifier` | Verifier | worker | `queue.read`, `web.read`, `brain.lessons` | 1 | `verifier.md` | none | policy | keep |
  | `producer` | Producer | worker | `queue.read`, `web.read`, `room.send`, `brain.lessons` | 2 | `producer.md` | none | policy | keep |
  | `voyager` | Voyager | search | `web.read`, `web.sites`, `web.branches`, `web.rulebooks` | 4 | none | none | policy | fresh |
  | `seeker` | Seeker | browse | `web.read`, `web.sites`, `web.branches`, `web.rulebooks` | 4 | none | none | policy | fresh |
  | `translator` | Translator | translate | none | 1 | `translator.md` | none | policy | fresh |
  | `note-assistant` | Note assistant | plain | none | 1 | none | none | policy | fresh |
  | `narrator` | Narrator | translate | none | 1 | `narrator.md` | none | policy | fresh |
  | `reviewer` | Reviewer | translate | none | 1 | none | none | policy | fresh |
  | `picture-reader` | Picture reader | translate | none | 1 | none | none | policy | fresh |
  | `challenge-reader` | Challenge reader | translate | none | 1 | none | none | policy | fresh |
  | `screen-watcher` | Screen watcher | translate | none | 1 | none | none | policy | fresh |
  | `talk-listener` | Talk listener | translate | none | 1 | none | none | policy | fresh |
  | `speech-mender` | Speech mender | translate | none | 1 | none | none | policy | fresh |
  | `research-reviewer` | Research reviewer | search | `web.read`, `web.sites`, `web.branches`, `web.rulebooks` | 1 | none | none | policy | fresh |

  A prompt and a provider prompt named by file are files under `prompts/roles/`. A `policy` description is
  the sentence the role's declaration states.

- **Each seeded role's agents are the policy's,** given with the row: as many agents as its declaration's count,
  with the sessions setting and the compaction threshold the declaration states (`docs/role-agents.md`, 「The roles
  the policy seeds」), changed by the owner afterwards like any agent. No seeded role names a provider or a model,
  since which are registered is the deployment's: a role declaring a first road is given one (「A role's first
  road」 below), and the agents of the others follow the supervisor that asks them until the owner sets a road.
- **Whatever role writes it, a result written for a person is written in the language of the person who
  asked** (`docs/agent-documents.md`): a job's report and the documents it files, in the language the item's
  goal names for its requester, else its room; a voyager's result, in its question's language. What
  roles read of each other stays English.

## The worker role

- **The role a job runs as where its item names none.** Its run works in a repository's checkout, on what
  the repository hands it — its prefix documents, the prompt that stands before the job's and its rules
  (`docs/repositories.md`) — under the worker line's standing rules.
- **It keeps the job whole:** its item's goal, the checkout and the
  branch, the checks the repository declares, the close and the report. The coding passes are not its own
  (「The coder role」 below).
- **It carries no prompt:** a job's run opens on the harness opening and the worker line's rules, with
  what its repository hands it after them.
- **Its bundles:** `queue.read`, the worker's own namespace, the queue's two reading verbs
  (`docs/worker-mcp.md`); `web.read`, web search and page fetch; and `brain.lessons`, the
  brain it reads before the work and writes its lessons into once the work is done. The site tools are the
  voyager's and the seeker's alone. Beside them every run of the worker line, whatever its role, holds what
  the placed tools state for the line (`docs/launch-lines.md`, 「What plugs into a line」).
- **A job's stages run as the plan's roles,** the scout, the coder and the verifier, and each holds its role's
  prompt and bundles, on one of that role's agents, in the same repository's checkout. An item may name another
  agent or model for a stage, and that stage runs as the named agent's role (`docs/repositories.md`, 「A job」).

## The coder role

- **The role a coding job runs as.** Its run works in the same repository's checkout, on what the
  repository hands it, and holds the coding work the item asks for: the code, its design, its tests, the
  documents that cover it, and the commit. The item, the close and the report stay the job's, as on the
  worker line.
- **Its line is the worker line,** and its prompt, seeded from `prompts/roles/coder.md`, stands first in
  every run after the harness opening, before the line's standing rules and the repository's own.
- **Its coding skills are its own bundle's,** the `coder` bundle placed at `prompts/agents/coder/plugin/`:
  `bmo-code-design-patterns` first where a structure is under question, `bmo-code-refactoring` second,
  `bmo-code-clean` third and last, `bmo-code-test-writing` before a test is written or changed,
  `bmo-docs-git` and `bmo-docs-conventions` for the documents and the commit, and `bmo-ux-design-rules`
  for a screen. Its prompt names them; the worker's run carries the `worker` bundle, which holds none of
  them, and its plugin is handed `bmo-code-clean` and `bmo-code-test-writing` singly, since the worker's
  change rules name them.
- **Its plugin holds the worker bundle's skills as well,** the ones every job needs whatever its work, placed beside
  its own. The producer's plugin holds all of them; the coder's holds two, `bmo-docs-plain-writing` and
  `bmo-tools-researching-and-benching`. The scout's plugin holds those two and the verifier's three,
  `bmo-code-clean`, `bmo-code-test-writing` and `bmo-docs-plain-writing`, placed from the worker bundle's
  manifest, so their listings carry none of the rest; those stay readable as files under the worker plugin and
  under the folders services offer, which the rules name. A run of these roles also holds the skills services
  offer to its bundle (`docs/launch-lines.md`, 「What plugs into a line」), an app's own skills among them.
- **Its bundles are the worker's:** `queue.read`, `web.read` and `brain.lessons`.
- **Its agents are seeded on no road,** so a run of it a supervisor asks goes out on that supervisor's own
  provider, model and effort until the owner sets an agent a road of its own.
- **It is seeded with three agents, as the worker is,** so a repository's coding jobs run as many at once as
  its jobs did.
- **Which jobs name it:** every job's implementation stage runs as the coder unless the item names another
  agent or model for that stage. An item naming nothing for its stages runs the investigation as the scout and
  the verification as the verifier. A job already launched keeps the seats its launch read, unless the owner moves a stage with a supervisor's
  `move_job` (`docs/api.md`, 「assignments and jobs」); a new launch reads
  the plan's roles (`docs/repositories.md`, 「A job」).

## The scout and verifier roles

- **Each stage hands the next only what it made.** The supervisor writes the goal; the scout turns it into the
  plan, what is to be done; the coder carries the plan out and reports what it did; the verifier checks that
  what was done is what the plan says. No role does again what the one before it did.
- **The scout settles the plan.** Seeded from `prompts/roles/scout.md`, it settles where and how the work is done
  — a fault traced to its cause, something new placed and shaped as the code around it is — reading until that is
  settled and no further, and leaves the to-do list the coder carries out: each step naming what changes, where,
  and, for behaviour whose break would hurt, the test that shows it holds: a fast one, or a browser test only for a
  flow whose break does serious harm (login, rights, secrets, sending, saving, deleting). A step that only changes
  a screen's looks names none. Each step names its ground — the file and line, or the document and its
  section. What shapes the change — the approach, the place, what moves with it, the structure it follows — is
  decided in the plan or put to the supervisor, never left open; a value, a wording or a test's scaffolding is the
  coder's. A job goes live as one, so the work is the list's steps within it, checked once by the verifier after
  the last of it; a list longer than one coder send carries well is handed to the coder in parts, one coder send
  each, and a piece that has to be live before the rest is put to the supervisor as an item of its own. A search too wide to read itself goes to subagents on a cheaper model, and its
  report is the plan alone. It runs
  every job's investigation stage unless the item names another agent or model for it. Its line is the worker
  line, and its bundles are the worker's: `queue.read`, `web.read` and `brain.lessons`.
- **The verifier checks the work against the plan and rules on it.** Seeded from `prompts/roles/verifier.md`, it
  reads the plan the investigation left, handed to it with the coder's report, against the diff (in the instruction, or as files it reads to their last line where the change is large), and confirms each
  step was carried out as written with the test it owes.
  It runs, writes and investigates nothing: the tests are the coder's, and a test the plan names that is missing
  is a fail, except a browser test of a screen outside the serious-harm flows and a test that only pins looks,
  wording or inner structure or repeats another; for a screen step the coder's look at both widths is the proof.
  The results of the configured checks are handed to it and taken as they stand, never searched for. It rules on every step of the plan, so the verdict alone lets the next
  verification of that work check only what the verdict left and what changed after it (`docs/job-review.md`,
  「Stages」). It runs every job's verification stage, once over the whole work
  after the last part where the investigation divided it, unless the item names another agent or model for it;
  its pass hands the close over, and its fail hands the last implementation the work again. It changes nothing and
  commits nothing: its rules for changing things are its own short file,
  `prompts/agents/verifier/change-rules.md`, which keeps only the close the review hands over in its session,
  when to read the coding skills and the function length rule it judges on every change, asked by the plan or
  not. Its line and bundles are the scout's.
- **Each is seeded with one agent, on no road,** so a run of it a supervisor asks goes out on that supervisor's
  own provider, model and effort until the owner sets the agent a road (「A role whose agents name no road
  follows the supervisor that asks it」). A job's stage is asked by the supervisor that ordered it, so a stage
  of either role follows that supervisor's road where the agent names none. The owner may add further agents to
  either; with one agent each, a repository's jobs take their investigation and verification one at a time.

## The producer role

- **The producer is a role whose items make videos.** Its runs work in the video repository's checkout,
  where its projects and its studio live; its line is the worker line, and its role prompt, seeded from
  `prompts/roles/producer.md`, stands first in every run: what the studio is (the video-shotcraft
  skill bundle driving Remotion, rendering on the card in its turn), how an item is made, how the file goes out and the studio's
  licence rules. The worker plugin's `bmo-video-shotcraft` skill carries the setup, the render and the
  checks.
- **Its bundles:** `queue.read` for its items, `web.read` for the pages and assets an item names, and
  `room.send` for the finished file, which goes into the item's room through the receiver's file send tool
  as a job's own material (the receiver's `docs/room-files.md`, 「A job's sends」); and `brain.lessons`, as every
  role of the worker line.

## The voyager and the seeker roles

- **`web.read`, `web.sites`, `web.branches` and `web.rulebooks` — the whole of the web namespace:** search
  and fetch, the site tools, the branch tool and the rulebooks, the rulebook reader standing in the research
  unit's namespace. The look at a picture is the eye service's `eye/see`, which the search and browse lines
  hold through their `eye` namespace (`policy/run-lines.toml`).
- **The voyager runs on the search line, the seeker on the browse line.** A session's caller names the
  role and narrows the bundles (`docs/api.md`, 「sessions」): an apart session keeps only the capabilities
  its start's `toolsAllowed` names, so the research unit decides whether a search, a browse, a round or a
  branch holds the branch tool and the rulebooks.
- **Neither carries a prompt:** a run on the search or the browse line opens on the harness opening and
  the instructions its caller hands in, and no role prompt is read there (`docs/launch-lines.md`, 「Search
  runner」). The voyager answers a question by searching; the seeker visits and reads the sites and pages it
  is named.
- **The search and browse lines hold the shared brain's writing tools** (`docs/launch-lines.md`, 「Search
  runner」): `brain_learn` and `brain_similar` of the `bmo` namespace, on a supervisor's brain: the brain of the
  supervisor agency's `researchSupervisor` setting names (`docs/api.md`, 「settings」), none where it names none. The
  line's session record names that supervisor as the send the brain tools run for, so a run writes what it
  establishes into the same brain the supervisor reads, while the run itself stays the role's.

## The translator role

- **The translator is asked on demand** — a document's part, a text a job reads, a record the owner reads
  — and goes out on the translate line (`docs/launch-lines.md`, 「Translate runner」). Its prompt, seeded
  from `prompts/roles/translator.md`, stands before the instructions of the purpose it is asked for. It holds
  no bundle: no web, no tool.

## The narrator role

- **The narrator puts one text into the words it is said in,** asked as the translation purpose `aloud` on the
  translate line (`docs/api.md`, 「translations」). Its prompt, seeded from `prompts/roles/narrator.md`, is the
  whole of the run's instructions, the caller's note after it. It holds no bundle.

## The reviewer role

- **The reviewer is the agent a memory's review is asked of** where none is named, as the model `agent:reviewer`
  (`docs/own-llm.md`, 「An agent answers as a model」). It lends its road alone.
- **Its seat is given a road once** (「A role's first road」), a light model.

## A role's first road

- **A role may declare `first_road`:** `light` or `main`, whether the agent is filed under who registered the
  provider, the trial a model passes, and the effort and thinking asked. Each minute, until given, the role's first
  agent holding no road takes the first registered provider that can answer, of those that are the platform's or an
  administrator's, on the newest model that provider's declaration calls of that tier, else another it offers,
  that passes. The role's declaration takes the same road where it holds none. From then on the agent is the
  owner's to change.
- **`reviewer`, `picture-reader`, `challenge-reader`, `screen-watcher`, `talk-listener` and `speech-mender`
  take a light model** filed under whose registration it is; `narrator` a light one and `voyager`, `seeker`, `translator` and
  `note-assistant` a main one, filed under no one, since other units copy them.
- **A model on the gateway is tried on the role's own kind of work** (`policy/role-trials.toml`): `judgement`, a
  decision answered in a schema, for the roles whose callers send one (`reviewer`, `talk-listener`, `speech-mender`); `verdict`,
  the same decision answered as a JSON object, for the others that decide; `tool`, a tool called where the answer
  needs it (`voyager`, `seeker`); `translation` (`translator`). A program's own models are not tried. A
  `translate` role filed under no one (`translator`, `narrator`) is asked under the gateway's key, which its
  questions go out under, any other under the registrant's; a model the gateway keeps from that key is not asked.
- **What a trial found is kept** in a settings row named by the trial's words, so a change of them asks again. An
  engine that refuses the question's shape has failed; a question nothing answered keeps nothing and ends the pass
  for that registration. One pass tries at most three models of a registration anew.
- **A role whose feature carries pictures takes a model that reads them:** by its provider's declaration, else, for
  a registered model, by one question about a small picture of letters, whose answer is kept in a settings row. A
  question nothing answered is asked again. `screen-watcher` and `talk-listener` take a road of the
  model gateway alone.
- **A role no model can take stays empty,** and `<role>_road_wanting` holds each model looked at with why:
  `wrong-answer`, `no-pictures`, `no-answer`, `not-owner` or `closed` (`docs/api.md`, 「agent-functions」).
- **A road given before models were tried is judged once.** Where the first agent, the role's declaration or an
  agent given of it stands on the one road the role's rule gave untried, every setting as given, and that model
  fails the trial, the road is taken away and the first agent given one anew. An agent with anything changed is a
  person's and stays.

## A feature's agent

- **A feature an agent is picked for** is declared under `[[functions]]`: `picture-reader`, `challenge-reader`,
  `screen-watcher`, `talk-listener`, `speech-mender`, `research` and `research-review`, each with the role whose agent takes it where
  none is picked.
- **A platform administrator picks an agent, switches the feature off or leaves the default** (`docs/api.md`,
  「agent-functions」). A picked agent that is gone, switched off or with no road rests the feature, and no other
  agent stands in. A refusal of a resting feature says why and where its agent is picked.
- **A feature asked as a model** is `agent:<feature>` (`docs/own-llm.md`, 「An agent answers as a model」).
  `research` and `research-review` are a service's own runs, told with the `voyager` role's read: whether each is
  on, why it rests and its roads in order. A research nobody picked for lists none; its review lists those of the
  `research-reviewer` role's agent, none where that holds none.

## The note-assistant role

- **The note unit's Agent** (the note's `docs/design.md`, 「Agent」): one passage of a note, or the whole note,
  worked for the person asking — rewritten, translated, summarized, continued or answered over — and handed back
  in the note's own line grammar for the person to place.
- **Its line is the plain line, and it carries no prompt:** the note unit starts each session naming the
  instructions it opens on, `systemPrompt`, and the run's system prompt is the notices piece and those instructions
  — no harness opening and no persona (`docs/launch-lines.md`, 「Plain runner」). Its runs
  are shown no tool and no MCP server and read no CLAUDE.md, memory, setting or skill, so a run reads the passage
  it is handed and nothing else (`docs/api.md`, 「sessions」). It holds no bundle.
- **Its runs stand under the person's account.** The note unit asks its slot under the person's own supervisor,
  their BMO, so a run is let in on an agent of that account alone (`docs/role-slots.md`, 「Accounts」), and the
  platform administrator's under no supervisor, on the deployment's own agents; an account that holds no agent
  of the role is given one by the note unit with `POST /role-agents`, on the road of the role's agent of no
  account.
- **Its road is the one the deployment's default answerer stands on as the owner set it:** the policy seeds two
  agents of no account on Claude Code's Opus 5.5 at medium effort with thinking on, changed afterwards like any
  agent's road. They name their road and do not follow their asker, so an ask under no supervisor is let in.
- **Its agents are seeded `fresh`, and agency resumes none of their sessions by itself:** one agent carries the
  asks of every note and every talk of its account, so a session kept for the agent would carry one note's talk
  into another's. The caller names the session a run continues instead (`docs/api.md`, 「sessions」, `continues`):
  the note unit names, for a talk's next round, the session that talk's last round answered on, and hands the
  round's whole words beside it for where that session can no longer be resumed (the note's `docs/design.md`,
  「The talk panel」). An ask over a passage opens a session of its own.

## A role's provider prompts

- **A role may give its runs a text beside its prompt by the provider their program stands on:** a run of
  the role whose program is that provider's carries the text after the role's prompt (or the agent's own
  prompt where it lays one over the role's, and an agent's own text for that provider in place of the role's,
  `docs/role-agents.md`, 「What an agent row holds」), on every line that composes the role's prompt into the run's
  system prompt; a run on any other provider carries none of it. It is how one provider's way of working is
  told to the runs on that provider alone: the coder's Claude Code runs are told when and how the program's
  own subagents are used and when they are not, which a run on another provider has no use for.
- **Kept by the role and the provider,** the `role_provider_prompts` table (`docs/store.md`), each read at the
  run's start, so a change holds from the next run; set and taken away through `PATCH /roles/{roleName}`'s
  `providerPrompts`, a provider of this build each, and taken away with the role.
- **The policy gives each one,** its declaration's `provider_prompts` naming a file under
  `prompts/roles/` by provider: given the first time the store is settled with it, to a role the store
  already holds as much as to one seeded then, and from then on written again whenever the release's text
  differs, for as long as the row follows the release (`docs/store.md`, 「Its seeds」). The owner's change of
  one marks its row his own and it stands as he left it; one he took away stays away, since a name recorded as
  given is never given again.

## Subagents

- **A run's program may open subagents of its own,** a provider's own facility such as Claude Code's agent
  tool: they stand inside the run, on its road, and are no role's runs. Agency hands no subagent definition,
  takes no slot for one and holds no record of one beyond what the run's own log says; whether and how a run
  opens them is the run's own judgement about reaching its work's goal, within what the role's prompt sets.

## A role's sessions

- **Whether a run goes on in the session an earlier run left is its agent's setting,** the agent row's
  `sessions`: `keep` or `fresh`. Nothing reads a line's name or a run's caller to decide it; a run whose
  agent cannot be told keeps none. The setting holds for the sends that name no session of their own: a send's own `resume` word stands over it, in either direction (`docs/sessions.md`, 「A role's session」).
- **`keep`: a run resumes the session its own agent's last answered run left at the same path, on the same
  provider and model, while that session is valid** — inside the cache lifetime the provider declares
  for the model, and on the prefix it was opened on — and opens a new one otherwise (`docs/sessions.md`,
  「A role's session」).
- **`fresh`: every run opens a session of its own,** which no later run resumes.
- **A changed setting holds from the next run;** a run already going keeps the session it started on.

## Which role a run holds

- **A job's run:** the role its item names, `worker` where it names none (`docs/repositories.md`, 「A job」);
  an item whose work changes a repository's code names `coder` (「The coder role」).
- **A worker ask:** `worker` (`docs/tools.md`, 「The worker ask」).
- **A question asked of an agent as a model** (`docs/own-llm.md`, 「An agent answers as a model」): the role its name
  reads as, `reviewer` for a memory's review; it opens no session.
- **A session a caller starts:** the role the start names (`docs/api.md`, 「sessions」): the research unit
  names `voyager` or `seeker`, a translation's caller `translator`, or
  `narrator` for a text asked aloud, the note unit `note-assistant`.
- **A shared app's review** holds no role: it goes out as a supervisor (`docs/launch-lines.md`, 「The app review」).
- **A run standing for no one's work** holds no role: the usage reader's renewal send and the gate's batch run go
  out under their own line's name, on the model their provider's declaration names, as a role no store holds,
  so each opens a fresh session and is seated on no agent.
- **A role the store does not hold gives nothing,** and every one of these refuses it with the name.

## Where the role is read

- **The session record.** Every record is issued for the run and holds its line's capabilities with the
  bundles its role gives, read from the store as the record is issued (`mcp-host.md`, 「The session
  record」). A run names its role among its send's variables, which a standing program's own environment
  does not hold, so the record of a program standing in a place for a run is issued from the program's
  environment with the run's variables laid over it.
- **The catalogue a call is served.** The system's own MCP server serves a record the whole catalogue where
  it holds `room.tools`, and otherwise the catalogue's tools whose bundles it holds.
- **The send guard,** for every sending tool and script.
- **The slot,** the agents of the run's role, read from the store as every run asks to be let in: the run
  is let in on one of them, which is its seat and its road (`docs/role-agents.md`, 「Which agent a run
  takes」).
- **The launch,** which reads the role's prompt from the store as it composes the run's prompt.
- **The console's role tab,** which lists, adds, changes and removes the roles, and shows each role's
  session history (`docs/api.md`, 「roles」).

## A role a unit declares

- **A unit that brings a kind of work declares the role it runs as,** rather than the policy seeding it. It adds
  the role as it starts where the store does not hold it, naming itself as `declaredBy`, and brings the role's
  fields and its agent of no account to what it ships each time it starts after;
  a role the store already holds that no unit declared is taken over the same way, its `declaredBy` set.
- **The role is the unit's while the unit stands.** Its view names `declaredBy`; the platform still changes its
  agents' roads and switches, and the role leaves with its unit.
- **A unit removed takes its roles:** the testbed's `remove` runs the unit's own step for its removal (the
  testbed's `docs/deploy.md`, 「Taking a repository off: `deploy remove`」), which asks
  `DELETE /roles?declaredBy=<unit>`. That removes every role the unit declared, with its agents, as a role's own
  removal does, and is refused 409 while a run of any of them goes or waits, nothing removed. A role no unit
  declared is never taken this way.

## A person's own roles

- **A person makes roles of their own, and lays their own changes over the platform's.** A role of theirs is a row
  of `roles` with `owner_account`, its key the name they gave it marked `-u<account>`, so two people may use one
  name; it comes with one agent of it that follows its asker, and only its owner's agents take its runs. A person
  holds at most the policy's number of them (`policy/organisation.toml`, `[own_roles]`).
- **A change over a role of the platform's is a layer,** one row of `role_layers` a role and an account: its prompt,
  description, bundles and skills, and whether it is off. A field left out of the layer follows the role, whatever
  the platform later makes it. A run reads the agent's own value, then its owner's layer, then the role's
  (「Where the role is read」).
- **A role a person switched off takes none of their runs** and no new agent of theirs. The seats the declarations
  supply stay theirs, so switching it on again finds them. The role a job runs as where its item names none, and
  each role a stage of the job pipeline names, is not switched off.
- **Whether they may is one setting of the delegation chain,** `agency.own-roles`, a flag, `nearest`, allowed by
  default. Putting a role back as it stands on the platform, and removing a role of their own, is open whatever it
  says.
- **An organisation's hold on a role holds against its people:** a role a declaration above them locks takes no
  change of theirs, and a field of a group a standing declaration holds fixed, its instructions or its extensions,
  takes none. Both are judged as a change is asked; a layer already written stays.
- **The routes** are `docs/api.md`, 「own-roles」.

## Changing the roles

- **`GET /roles`** lists every role the store holds, in the order a screen lists them, each with every field
  of its row, how many of its runs go now and how many wait; beside them, every bundle a role may give and
  every line a role may name (`docs/api.md`, 「roles」).
- **`POST /roles`** adds a role, and refuses a name out of the pattern or already taken, a bundle the policy
  does not declare, a line agency does not carry, and an
  order, a cap, a forced provider, a sessions setting, a compaction threshold or a callability, none of
  which a role holds. A role added holds no agent, so it runs
  nothing until one is added (`docs/role-agents.md`, 「Changing the agents」).
- **`PATCH /roles/{roleName}`** changes any field of the row, each judged as the add judges it.
- **`POST /roles/{roleName}/move`** moves one role to `to`, a position counted from 0 in the order `GET /roles`
  lists, the others keeping their order around it; a position past the last is refused, naming the bounds.
- **The shell holds the same steps** as `bmo role list`, `show`, `add`, `set`, `remove` and `move <name> <to>`
  (`docs/cli.md`, 「One grammar for every noun」).
- **`DELETE /roles/{roleName}`** removes a role with its agents, and is refused while a run of it goes or
  waits, and for the role the policy names as a default, `worker`.
- **A role added or changed is read at its next use;** nothing running is stopped for it, and a run already
  let in finishes under the row it began under.
