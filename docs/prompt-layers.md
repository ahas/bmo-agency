# A supervisor's prompt layers

A supervisor's system prompt is made of layers, each whole and in a fixed order, so an agent of any
organisation is composed out of the same documents and told only what is its own. This document is the
canonical statement of the layers, who each one reaches and where the settings that shape them are read.
What each prompt shape composes inside its role is `docs/agent-documents.md` (the window shape) and
`docs/supervisors.md`, 「What a send is given」 (the pieces shape).

## The order

- **Seven layers, each whole.** On the pieces shape they stand in this order, and on the window shape the persona
  stands second, right after the harness, so who the supervisor is and how it talks opens everything it is told:
  1. **the harness** — the base prompt the supervisor chooses, else the platform's harness opening, else none
     on a program whose own prompt is its harness (`docs/base-prompts.md`);
  2. **the platform's rules** — the platform's own operations, for the supervisors of no account and those
     serving the platform alone (「The platform's rules」 below);
  3. **the organisation's instructions** — what the organisations of the person the supervisor serves require
     of it, read off the delegation chain (「The organisation's instructions」 below);
  4. **the role** — the prompt shape's role: on the window shape the chat's documents, rulebooks and disciplines,
     after the role prompt of an agent that holds a role; on the pieces shape the pieces role. Every role
     opens its rulebooks or its pieces with, or carries among them, the rule against destroying the system,
     `prompts/rules/self-preservation.md`, which binds every agent. While overruns are watched (`docs/api.md`,
     「settings」), a supervisor's role also carries `prompts/rules/overruns.md`, after the role's own documents, and
     that of a maintainer's supervisor the same rulebook and the maintainer's guidance (「The maintainer's
     guidance」 below);
  5. **the person's instructions** — what the person the supervisor serves asks of their own agents, where their
     organisation lets them give any (「The person's instructions」 below);
  6. **the project's instructions** — what a room's settings add for the sessions answering in it
     (「A project's instructions」 below);
  7. **the persona** — the supervisor's own, unless the delegation chain chose none for the person it serves
     (「The persona's choice」 below); its header says the rules it opens before stand over it.
- **What comes from whom.** The harness and the platform's rules are the platform's, the organisation's
  instructions are supplied down the delegation chain from the company to each unit, the role is the preset every
  agent of it shares, and the person's instructions are the person's own layer over what their organisation
  supplies: they stand after everything the platform and the organisation set and take none of it away.
- **A layer with nothing to say is left out,** and no layer knows the others. A supervisor of an account still
  has its account's mark lead the whole prompt (`docs/agent-ownership.md`, 「What the supervisor's row
  carries」).
- **On a program that is a harness of its own,** dsh among them, the layers after the harness go as its
  persona suffix, in the same order.

## The platform's rules

- **The platform's rulebooks stand under `prompts/platform/`,** apart from the rulebooks every agent reads
  under `prompts/rules/`:
  - `environment.md` — the platform around the agent: the system the owner runs on his own machines, the
    owner at the keyboard of a bare line, its units with their stores, ports and token files and the shell's
    reach into them, the `bmo` command's verbs, the deploy trees and the checkouts, and the owner's routing of
    models. When an agent changes the platform's source is set by its role or item, a supervisor's in
    `prompts/agents/chat/system.md`;
  - `preservation.md` — the platform's own parts the rule against destroying the system protects in
    particular — its stores and data root, its deploy trees, its checkouts, its services, its configuration
    and key files, the brain repository, the model engines and the gateway — and what is not
    self-destruction on the platform;
- **They reach a supervisor of no account and one serving the platform,** the runs that keep the whole machine
  (`docs/account-isolation.md`, 「The scope」; `docs/supervisors.md`, 「Serving the platform」), and no other: one
  serving the platform carries them beside its account's organisation's instructions. Any other supervisor of an
  account, a platform administrator's among them, is never given them, whatever its organisation's settings say.
- **Any other agent is given its own node's rulebook in their place,** `prompts/rules/own-node.md`: its session is
  kept on this machine and its work done on its own node (`docs/account-isolation.md`, 「The scope」); what it says
  of a machine — its network, its disks and files, its processes, its hardware — it reads on its node and says of its
  node, never of the machine its session is kept on; its owner's own PC, and the OneDrive synced onto it, its shell
  never reads, and it reaches or connects that PC as a recalled memory tells, saying it cannot where none does; and
  a question about any other machine is not its to take.
  The window shape names it in `policy/chat-line.toml` (`[system] account`), the pieces shape in
  `policy/supervisors.toml` (`pieces_account`), and the worker line carries it on a run seated on an agent of any
  account or of a unit.
- **Each prompt shape names the rulebooks it carries,** in its own policy and in its own order: the window
  shape in `policy/chat-line.toml` (`[system] platform`) and the pieces shape in `policy/supervisors.toml`
  (`pieces_platform`), both `environment.md` and `preservation.md`. How the platform's own work is done (putting a
  repository live, a node's command, a secret, a send past its clock) is no rulebook: it comes as a notice's next
  step and as a tool's manual handed with its first call (`docs/agent-control.md`, 「The tool brief」).
- **The worker line carries `environment.md` and `preservation.md` on every run of the platform's own,** after
  the rule against destroying the system, since its standing rules are the platform's own work
  (`docs/launch-lines.md`): a run of no seat, or seated on an agent of no account. A run seated on an agent of any
  account, a platform administrator's among them, or of a unit carries `own-node.md` in their place, except a job in a repository's checkout, which
  carries neither: its work stands in the checkout and the rules for changing things (`change-rules.md`).

## The overruns rulebook

- **It tells a supervisor how to answer an overrun,** a warned one and one it sees for itself, and stands while
  overruns are watched, or for a maintainer's supervisor whether they are or not, once either way. The watch is read
  at each composition, apart from what is kept of an account's layers.
- **Supervisors alone are given it,** on either prompt shape; a worker's run is not.

## What every agent is told

- **Every text an agent of any organisation is given names nothing of the platform's own:** the harness
  opening, the rule against destroying the system and the pieces role name no unit, path, token, store, port,
  repository or machine of the platform's. The harness opening says what any agent's harness is, how words
  reach it, where its memory is and how a hosted tool is found; on Claude Code it also carries that
  program's own general working habits, which a persona, a role prompt, a room block or a rulebook that
  speaks overrides; the platform around it is `environment.md`.
- **A supervisor's own folder** stands under the platform's data root, so its path is told to a supervisor the
  platform's rules reach alone; any other is told it as the folder its shell starts in, in the words of
  `policy/prompt-layers.toml`.
- **The owner still stands in the role** as the authority the rooms mark (the absolute rules and the pieces
  role read his lines by his recorded sender), which every supervisor answering the platform's rooms needs.
- **The base prompt seeded for dsh** follows the platform-neutral core of the harness opening — what the
  harness is, how words reach a session, memory and the environment — without the general working habits
  Claude Code's own prompt adds: neither they nor the platform's environment are part of it.

## The organisation's instructions

- **A setting of the delegation chain** (the account service's 「The delegation chain」), the kind
  `agency.org-instructions`: a text, `layered`, held at the platform's link and at a unit's. A platform
  administrator writes the platform's, and a head of a unit writes that unit's and every unit's below it.
- **Resolved for the person the supervisor serves,** its owner account, as a person: every link's text up
  that person's chain, the outermost first — the platform's, their company's, each unit's down to their home
  unit.
- **Composed as one layer:** the header and end line the policy holds (`policy/prompt-layers.toml`), and
  between them every link's text that says any, in the chain's order. The header says they bind every send,
  whoever asks, and that the role and the persona work within them.
- **A link below never takes away what one above says:** every link above it is read whatever it holds. A
  lock at a link cuts the chain there, so no link below it adds any instruction of its own while the lock
  stands; what they held stays kept and unread, as the chain keeps everything below a lock.
- **One text for every role.** The layer reaches every agent serving the person, whatever its role, and each is
  told its role by the role's own layer after it; so a unit that asks something of one role writes it in its
  instructions naming the role, and no kind of its own holds a role's instructions. A role's prompt stays the
  platform's preset, the same for every organisation.

## The person's instructions

- **A person may give their agents instructions of their own:** one text for every agent of theirs, and one for a
  single agent by its name — their BMO, another supervisor of theirs or one of their role agents. An agent is given
  the text for every agent and then its own, under the header and end line the policy holds
  (`policy/prompt-layers.toml`), which say that they stand within everything before them and that one asking what
  those forbid is not followed.
- **Kept on the person's own link of the delegation chain,** the kind `agency.personal-instructions.text`: a JSON
  object, `{ all, agents }`, held at the person's link alone and written by the person. Agency judges it on its own
  route — each text at most the policy's characters (`policy/organisation.toml`), each name an agent of the
  person's — and writes it in the person's name (`docs/api.md`, 「own-agents」).
- **Whether the person may give them** is the kind `agency.personal-instructions`: a flag, `nearest`, allowed by
  default, held at the platform's link, a unit's and the person's, with rules, a head writing a unit's and a
  person's. A unit that sets it off with a lock decides it for everyone under it. Withheld, what the person wrote is
  kept and given to no agent, and stands again once it is allowed.
- **Never in place of the organisation's:** the organisation's instructions stand before the role whatever the person
  writes, and nothing of the person's removes or edits them.

## A project's instructions

- **A session answering in a room is given what the room's settings add** (`docs/supervisors.md`, 「A room's own
  settings」), after the person's own instructions, under the header and end line the policy holds. Every other
  session is composed without it.
- **Where the organisation withholds the person's own instructions,** the project's are withheld with them.

## A role's agents of an account

- **A run seated on a role's agent of an account** (`docs/role-agents.md`, 「What a run reads off its agent」) on the
  worker line is given the same layers around its role's prompt: the organisation's instructions of the person the
  agent belongs to before it, and that person's instructions for every agent and for that agent after it. Where that
  person is a maintainer, the role's guidance stands between the role's prompt and their instructions. A run on an
  agent of no account keeps its role's prompt alone. Where the account service is named and does not answer, the
  layers this process last read for the account stand; with none read yet, the run is refused with the sentence of
  why.

## The maintainer's guidance

- **One switch of a person's own,** the kind `agency.maintainer`: a flag, off by default, held at the person's own
  link and written by that person alone. It says that the person builds and mends the system itself. It grants no
  permission and moves nobody else's prompts.
- **A maintainer's supervisors are given,** on either prompt shape, the overruns rulebook and then
  `prompts/maintainer/supervisor.md`, after the role's own documents and before the person's instructions. An agent
  that is no supervisor is given neither.
- **A run seated on a maintainer's role agent is given** `prompts/maintainer/roles/<role>.md` where the folder
  holds one for its role, after the role's prompt. A role with no file is composed as it was.
- **And the skills kept for maintainers,** those whose `SKILL.md` front matter names `audience: maintainer`
  (`docs/launch-lines.md`, 「What is fixed」). Every other run's plugin and every other person's list of
  skills leaves them out.
- **More guidance goes into the same places,** a file under `prompts/maintainer/` or an `audience` on a skill, with
  no new setting or screen.
- **A change of the switch reaches** a supervisor with its next send, which tells a standing session what moved in
  its prompt (`docs/supervisors.md`, 「A changed system prompt」), so text it opened on stays in its context until
  the session is replaced, and a role's work with the next run that starts. A run under way is not changed.
- **With no account service named there is no switch,** and nobody is given any of it.

## The persona's choice

- **A setting of the delegation chain,** the kind `agency.persona`: keys out of `own` and `none`, `nearest`,
  `own` by default, held at the platform's link, a unit's and a person's, with rules for a person, a group or
  a unit. A head writes a unit's and a person's; the person writes their own as well.
- **`none` leaves the persona out:** the supervisor keeps its name, which its frame or its own documents tell
  it, and its picture, its mark on a screen, and is given no tone or character instruction at all. `own`
  keeps the supervisor's own persona as its prompt shape reads it.
- **A company holds `none` for everyone under it** by setting it at its link with a lock; nobody below
  changes it then.
- **Resolved for the person the supervisor serves,** as the organisation's instructions are; a supervisor of
  no account keeps its own.

## What an app says

- **One question places a sentence:** is it of no use where one app is not installed? Then it is that app's,
  and agency's texts do not hold it. A sentence that stands whatever is installed, or that speaks of agency's
  own tools, commands and lines, is agency's.
- **An app declares its pieces to the brain,** in the `[[prompt]]` entries of its `deploy/brain-holder.toml`:
  `key`, `line` (`chat` or `worker`), `part`, `order`, the text's `file`, and where it is held to them `when`
  (the talk duty) and `roles`. Its deployment declares them and its removal withdraws them
  (the brain's `docs/boundary-api.md`, 「Declarations and holders」).
- **A place is a line `{{app:<part>}}` in agency's text,** filled with the line's pieces of that part, in their
  order; a place with no piece goes with its blank line, and a text with no line for a place it owns takes the
  pieces at its end. The live talk's rules (`talk`), the tools paragraph's further sentences (`tools`) and what
  follows the chat line's rulebooks (`disciplines`) are placed with no line. The same pieces compose the same
  text, so a session's cached prefix moves only when a piece does.
- **The brain bounds a line's pieces** at 32,000 bytes together.
- **A new instruction of an app's goes in that app's repository,** in a piece where every prompt needs it and in a
  skill the app offers where a task does (`docs/launch-lines.md`, 「What plugs into a line」); a tool's own goes in
  its manual. Agency takes a new place only as a `{{app:<part>}}` line, with its name in the composer.
- **A check holds it:** agency's prompts, skills, tool manuals and tools paragraph name only the tools, commands
  and tags of `policy/app-guidance.toml`, an exception standing there with the words of its line and its reason.
- **The first release with places waits for the pieces.** Where the release serving holds no place, the
  deployment's `app-guidance-ready` step stops unless the brain holds a piece for every place of agency's texts,
  and keeps what the brain answered. It asks by place, not by app, so the apps go live first, in their order.

## The installed pieces

- **A plugin installed from the store can leave instructions with a person,** one of each system prompt it holds (a
  persona is worn by a supervisor it is chosen for instead, `docs/supervisors.md`, 「A chosen persona and voice」).
  A piece stands in this store while their copy of the plugin stands, and is composed after the person's own words in their instruction layer, in the
  order of the items' keys. A head's turning such an item on for a unit installs it for the members under that link,
  so their pieces stand in each of their own layers.
- **Nothing of a person's own writing is changed by it.** The text they set for themselves is composed as it stands,
  and the pieces follow it; taking the copy away takes its piece with it, and the layer reads as it did before.
- **The pieces are read with the layer,** afresh each send, so a copy installed or dropped reaches the next send
  without a session being made again. Where the chain's answer is not read at all, the last read stands, pieces
  included.

## The settings agency declares

- **The kinds the tool host judges the marketplace by** — `personal-apps.share-scope`,
  `personal-apps.share-review`, `personal-apps.install` and each `catalogue.registry.<id>.attached` — are declared
  as `pocket`'s, with `Declared-By: agency`, so one agency declared before changes hands. A refusal leaves the other
  kinds declared, and once the host takes the registration its clock asks again until they are taken.
- **Agency declares the kinds of its layers on the account service** (`PUT /chain/kinds/{key}`, under the unit
  name `agency`) as its server stands, from the declarations `policy/prompt-layers.toml` holds — the organisation's
  instructions, the persona's choice, the person's instructions with whether they may give them, and the
  maintainer's switch — and again wherever a
  resolution finds a kind undeclared. A process on a copy of the data root declares nothing as it stands. Its
  other kinds are declared with them, from `policy/organisation.toml`: repository management (`docs/repositories.md`, 「Who may add and change a
  repository」), a person's own changes over the agents supplied to them (`docs/role-agents.md`, 「A person's own
  agents」), personal apps (`docs/person-nodes.md`, 「Personal apps」), a
  person's own local AI (`docs/supply.md`, 「A person's local AI」) and the head check for the resources filed
  under a unit, `agency.unit-resources.manage` (`docs/api.md`, 「Who a caller acts for」). With them agency
  declares its own settings — the research supervisor `agency.research-supervisor`, the deploy queue's flush
  minutes `agency.deploy-flush-minutes` and the DeepSeek top-up's `agency.deepseek.card-secret` and
  `agency.deepseek.login-secret`, each read and written as `docs/api.md`, 「settings」 tells — and one
  `provider.<code>.offered` flag for every provider the build carries, which turns that provider's sources off
  below a link that says it (`docs/supply.md`, 「The sources a run walks」), with one
  `provider.<code>.withheld-models` list beside it, which withholds the models it names below a link that names
  them — and a person's supply reads say so
  of it, naming the link, rather than leaving the provider out of the reads altogether
  (`docs/supply.md`, 「A closed provider is read as closed, not as absent」). A `json` kind's value agency judges on its own route, and the console writes it on its chain.
- **Every value is read afresh** as a supervisor's prompt is composed — each send, and each read of its prompt
  on the console — and as a run of an account's role agent starts, with `GET /chain/kinds/{key}/resolve?person=`,
  every kind side by side. A changed answer
  changes the prompt, which reaches the session as any moved prompt does (`docs/sessions.md`, 「Session
  replacement」).
- **An answer that says nothing** — a person the account service does not hold, or a kind that stays
  undeclared after declaring it again — leaves no instructions and the persona kept.
- **Where no account service is named,** there is no chain: no instructions, and the persona kept.
- **Where the account service is named and does not answer,** the layers this process last read for that
  account stand. With none read yet, the send is refused with the sentence of why, so no send of a person's
  supervisor goes out without its organisation's instructions; the console's read of the prompt shows none
  then.

## Tests

- **The proof is composed prompts:** a supervisor of no account carries the platform's rulebooks and one of an
  account serving no platform, a platform administrator's among them, does not, on either prompt shape; the organisation's
  instructions stand between the platform's rules and the role in the chain's order, and a lock above leaves
  a unit's below out; the person's instructions stand after the role, before the persona on the pieces shape and
  last on the window shape, whose persona opens it, the text for every agent before the agent's own, and none stands where the chain withholds them; a persona chosen `none` leaves no
  persona text in the prompt.
