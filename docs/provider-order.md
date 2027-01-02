# Roads

How a run gets its provider and its model. Every supervisor and every agent of a role stands on one road: a
provider, one model of it, the effort and the thinking its runs go out with there, the advisor its program may
consult where the provider takes one and, on the registry's provider, the answer ceiling. Its runs go out on that road and on no other. No row holds an order of
providers, nothing is forced over a road, and nothing stands in for a road that cannot answer: a supervisor's send on such a road fails and says why, and a job waits for its agent's road. A supervisor's roads are set on its
row (`docs/supervisors.md`), an agent's on the agent (`docs/role-agents.md`), each a list in the order a person
sets (「A row's roads, in their order」). There is no road shared by
everything, no level of work standing between a role and its model, and no limit on how many runs go out on
one provider at once. How the Claude Code provider's registered accounts are judged, each named by the
roads that go out on it, is `docs/cache-fallback.md`; how quota is read is `docs/usage-windows.md`; on which credential and at whose cost a
person's run goes out inside its road is `docs/supply.md`.

## A supply source is an axis inside a road

- **A run of a person takes a supply source as it starts,** a platform administrator's as any other's: the person's own
  credential, their organisation's that the supply hook reserves, or none (`docs/supply.md`). The source never moves a
  run to another provider or model: a source holding no credential for the road's provider is passed over, and
  one that runs out hands the run to the next source on the same road.
- **A source with nothing left is a road that cannot take the run:** a supervisor's send fails with the
  sentence naming the source, and a job waits for supply as it waits for its road.

## What a road is

- **A road names one provider and what the row runs on there:**
  - the credential it goes out on, or none: on a provider that holds logins one account of the provider's
    registered accounts by its id (`docs/cache-fallback.md`, 「The accounts are registered; a road's logins carry a send」); on a
    gateway road one key of that road, a row of personal supply, by `key:<row>` (`docs/supply.md`, 「A road naming
    a credential」); none on the registry's provider;
  - the model, one the provider holds (「Models a provider holds」 below);
  - the effort, a level of the one scale `low`, `medium`, `high`, `xhigh` and `max`, or none for the
    provider's own default; the provider turns a level into its own word (「Effort and thinking」 below);
  - whether the run thinks, where the provider takes the switch;
  - on the registry's provider, the answer ceiling, or none for the registration's own;
  - the advisor, a stronger model the run's program may consult, or none, where the provider takes one
    (「The advisor」 below);
  - on an agent's road, the model the run's subagents run on, or none, where the provider takes one (「The
    subagent model」 below).
- **A road names only a provider agency carries,** on whatever line its row runs on (the chat line for a
  supervisor, the role's own line for an agent): every provider stands on every line. A write naming another
  is refused with the provider and why. A road on a provider that holds logins names an account of it the row's owner may use, a gateway road
  may name a key of its own road the row's owner may use, and a road on the registry's provider names none; a
  write that does otherwise is refused, naming the credential. A road of a person's or a
  unit's row may name no account on such a provider, and its run then takes the account its supply chooses
  (`docs/supply.md`).

## A row's roads, in their order

- **A supervisor and an agent each hold a list of roads, in the order a person sets,** and nothing else: no road
  of the list stands apart from the others, and no account is reached but through a road naming it. A list may
  hold the same provider and model on several accounts, and roads of different providers between them, as
  a subscription login, then an API key, then another login, then another key.
- **A run goes out on the first road of its list that can take it now** (「Whether a road can answer」 below),
  judged from the road its agent runs on now as the run starts. A supervisor's list is walked from its road in use and then from the top
  (`docs/supervisors.md`, 「What a supervisor row holds」). A road that cannot take it for a clear reason — read
  before anything
  goes out, or a send its provider refused for the credential or a limit (「A road that fails」) — is passed
  over for the next; a road that cannot take it for anything else is waited for, never left
  (`docs/role-agents.md`, 「An agent's roads」).
- **The list is the whole of what moves a run.** A run walks only the logins its roads offer: a run on a login
  that stops answering is carried by the next login its road offers — on a road naming no account, the next of
  its person's own logins in their supply's order (`docs/cache-fallback.md`, 「The accounts are registered; a
  road's logins carry a send」) — then by the next road of its list that can, and where none can, it fails or
  waits as its row's line says.
- **Roads that follow each other on one provider and model are one run's to walk.** A run goes out on a road and,
  where its account fails under it for a clear reason, goes out again at once on the next road of its list where
  that road names the same provider, model, effort, thinking, answer ceiling, advisor and subagent model on another account, as a list of logins
  and keys of one provider is meant to be walked. A road of another provider or model is taken by a job's next send (「A road that fails」), never inside the same run. A supervisor's send walks none: its next send stands on
  the first road of its walk that answers (`docs/supervisors.md`).
- **The list is judged from the road in use every time,** so a row returns to the head of its walk — a
  supervisor's or an agent's road in use — as soon as that road can answer again, and a supervisor's session moves back through
  its handoff as it moved away.
- **A supervisor always holds one road at least.** An agent may hold none and follow the supervisor that asks it
  (「Runs on another's road」 below).
- **The first road stands for the row where one is read alone:** a listing, a screen or a caller that reads a row's
  `provider` and `model` reads the first road's, and a write of those fields writes the first road.

## Quota: what a provider has left

- **Each provider holds one quota, read for the provider as a whole,** by the provider's own member out of
  what agency keeps (`docs/usage-windows.md`, 「What reads the windows」):
  - **a provider with usage windows** — Claude Code and Codex, each with a five-hour and a weekly window —
    has left what its window with the least left has left: one less the used fraction of that window;
  - **a provider with a balance** — DeepSeek and OpenRouter — has quota while the balance its reader last
    kept is above zero, and none once it is at or below zero; a balance never read reads as quota;
  - **the registry's provider** — a registered model on the deployment's own engine — always has quota;
  - **a provider that reports neither** has quota.
- **A spent balance closes only the models that cost.** A run on a model its provider says costs nothing
  has quota and can answer whatever the balance: the provider answers it of the gateway member the model is,
  out of the member's `free`, or where the member leaves that out, out of the provider's own reading of the
  member (`docs/own-llm.md`, 「The gateway's members」). A read of the provider as a whole, which names no
  model — the providers' listing, the warming — reads a spent balance as no quota and the provider as
  unable to answer, as it is for every model that costs.
- **A spent balance is topped up only on the owner's word.** The supervisor's DeepSeek top-up (`docs/tools.md`,
  「The DeepSeek top-up」) runs only when called with the amount the owner names, and pays at most once a call.
  One call is held to the cap `policy/providers/deepseek.toml` holds for the balance's currency. The card and
  the DeepSeek login are read from the console's secret store, from the secrets agency's settings
  `deepseekCardSecret` and `deepseekLoginSecret` name (`docs/api.md`, 「settings」), which the owner changes with
  no deployment; with either setting empty every call is refused. DeepSeek has no payment API, so the tool pays
  on its web platform in the owner's own Firefox, on his profile and sign-in, out of his sight, and refuses while
  his Firefox is open; it signs in with that login only where DeepSeek asks, and approves the sign-in's check from
  the code or link DeepSeek mails to the platform's own mailbox. A step only a person can take, such as a human
  check, a sign-in check no mail approved or the card issuer's confirmation, stops it there: it answers the
  sentence the person acts on and pays nothing it was not confirmed for. It answers the amount paid and the
  balance its reader kept after the payment. The quota stays closed until the balance reader reads a balance above zero.
- **Claude Code's quota is its accounts':** a road on it has quota while the account it names has any quota
  left by its own least-left window (`docs/cache-fallback.md`, 「The account judgement」).
- **A window read full and not reset,** all of it used, is no quota left; anything short of full is
  quota, and no share of it is held back, so a road runs its provider to the end of its quota. A login
  whose usage credits pay has quota past a full window (`docs/usage-windows.md`, 「What reads the windows」).
- **What a provider has left is read afresh as each run starts,** never kept on the road.

## Whether a road can answer

- **A road is judged as each run starts, and the judgement is kept for the run:** it can take the run while its
  provider has quota left and can answer now. Can answer now is the provider's own answer
  (`docs/cache-fallback.md`, 「Availability: whether a provider can answer now」): the owner's switch on it is
  on; its credential stands on this machine; for a provider that offers a balance, the balance is not spent
  or the road's model costs nothing; and, for a provider that holds logins, the account the road names is open
  (`docs/cache-fallback.md`, 「The account judgement」). A run
  already going finishes where it went out; a change of the road holds from the next run.
- **It goes out on the model, the effort and the thinking the road names.** An effort or a thinking the road
  leaves to the provider is the provider's own: the effort its program runs at by default, and the thinking
  default of the gateway member or the registration the model is, which is read beside the model
  (「Models a provider holds」); a model of the Claude CLI's catalogue states none, and its thinking is the
  line's own.
- **A supervisor's send goes out on the first road of its walk that can take it,** and where none can it fails at
  once and says why. The send ends closed (`docs/api.md`, 「Sessions」) with one sentence for each road of its list: the road, its reason, the moment it reopens where a window names one, and what a person does
  where only a person can reopen it — an account waiting for a person with the sign-in command and that
  account's own configuration directory, a spent balance where its provider's member says it is topped up.
  Nothing is stood in its place and nothing waits: the supervisor's next send judges the road again.
- **A job waits while no road of its agent's list can take it,** held with the same sentence, and goes out
  once one can; it is never refused for that, and holds no slot while it waits (`docs/role-slots.md`, 「The
  line」). A job every road of whose list refused it for its credential ends instead, on the login failure naming
  each account a person must sign in to.

## A road that fails

- **A run that fails for its provider fails on its road.** A failure for the provider is a limit met, a quota
  or balance refused, a credential refused, the road's account closing under it, or the provider found unable
  to answer as the send ends; it is read off the run's ending by the one failure reading every run asks
  (`docs/cache-fallback.md`, 「A run goes out on one road's account」). A supervisor's send ends failed with it,
  naming the road and the failure, and its next send judges its list from the top again; a job's send ends, and
  the job goes on on the next road of its agent's list that can take it where the failure is a clear reason
  (「A row's roads, in their order」), or waits for the road to answer again otherwise. A role session's send
  ends failed with it too, and its caller is told the same words: nothing stands in for the send inside the
  session, and the caller's own work judges its order again when it next goes out. A provider that answered
  it cannot serve now has that answer kept as its block, and a job on that road waits for the block to open,
  its `heldFor` naming the answer, rather than ending on it.
- **A request failure the run's program reports is one of these.** A program that gives a send up on a
  failed request says so itself — Claude Code through its `StopFailure` hook, with the error's kind — and
  the send ends `errored` on it at once (`docs/agent-control.md`, 「Telling that a send's program is
  gone」). The failure reading reads it as the provider's where the provider could not answer: a server
  error (a 5xx status, the kinds `server_error` and `overloaded`, under which Claude Code reports a
  connection lost — the model gateway's cut of a streamed answer whose bytes have stopped among them,
  `docs/own-llm.md`, 「The gateway」), the connection to the provider or the model gateway refused, too
  many requests or a spent window (a 429, `rate_limit`), and a refused credential or balance (a 401 or 402,
  `authentication_failed`, `billing_error`).
- **A request the provider refused for its shape is the work's own:** a 400, 413 or 422, the kinds
  `invalid_request` and `max_output_tokens`. The run ends failed with that error, except a job's send refused for
  its context's size, which goes on in a new session (`docs/job-review.md`, 「Parts」); that refusal blocks no road. A 400 whose words say the key
  itself cannot be used as it is — the Anthropic API's key that is not scoped to a workspace — is no request's
  shape but the credential's, and reads as a refused credential.
- **No account outside the road is walked:** a run that fails on its road's account rests that account as the
  failure says (`docs/cache-fallback.md`, 「The account judgement」) and is carried by the next login the road
  offers, then by the next road of its list, never by an account the road does not offer.
- **A road a send left for its provider's failure is blocked for a while,** with the failure's kind and words:
  a job's send leaves the road it moved off as it goes on to the next, and a role session's send leaves the one
  it went out on. A minute for an outage — a server error, a refused connection, or a failure no kind is read off —,
  five for a refused access — a refused credential —, six hours for a balance refused as spent, which nothing
  but its owner topping it up opens again, so the runs between start on the next road of their list rather than
  meeting the same refusal, and fifteen for a limit, or until its reset where the failure names one
  (`policy/roads.toml`, `[blocks]`). A server error whose words name when the provider can answer again, a
  `retry_after_s` in its body, blocks the road as the kind `retry-after` until that moment, held to the policy's
  most (`retry_after_most_seconds`). Such a road cannot answer while its block stands, for every walk alike, a
  road walked alone and a walk all of whose roads are blocked among them; no health answer opens it sooner, and
  a job on it waits for the moment as for an outage. A balance topped up sooner opens its road by deleting the block
  (`DELETE /road-blocks/{blockId}`). A run of a role that names no agent and could
  take any free agent of its role passes a blocked agent's road over while another agent's road can answer; a
  road a run names alone — its agent's, a supervisor's, a pin, a named road — is never passed over for a block,
  save that a road blocked for `access` or a `limit` gives way to the next road of its row's list
  (`docs/role-agents.md`, 「An agent's roads」); a block for an outage gives way to nothing.
  A failure of the work itself blocks nothing, and a road on a provider that holds logins is blocked by no
  failure: a failure there is its account's, which rests that account alone. A failure on a person's own key blocks nothing
  either: the key waits for its person and the run takes its next source (`docs/supply.md`, 「Running out
  mid-send」). The harness blocks a road the same way through
  `POST /road-blocks` (`docs/api.md`, 「road-blocks and launch-room」). A registration blocked for an outage is
  asked for its health before it is passed over, and one whose engine answers and is not set aside is opened
  again at once, once agency's model gateway answers too; one that only lists its models stays blocked
  (`docs/harness-machine.md`, 「An engine's health」). A road through the gateway stays closed to a waiting
  job while the gateway refuses the connection or answers a server error, as while it restarts or has no table
  to serve yet, whatever its block's span.

## Runs on another's road

- **A job goes out on the road of its agent,** the one its item names or its launch took for its item's model,
  that agent's provider, model and effort (`docs/repositories.md`, 「An agent an item names」). Every job has one
  from its launch, so no repository's pin carries a job.
- **A repository's pinned model** carries a run in the repository that names no agent — a word said at its
  checkout, for instance — instead of the role's agents' roads, and that run waits while the pin cannot take it
  (`docs/repositories.md`, 「A pinned model」).
- **A run of an agent that names no road** — the `coder` role's, as seeded — goes out on the asking
  supervisor's road as it stands when it is asked, and waits while that road cannot take it
  (`docs/role-slots.md`, 「A role that follows its supervisor」). An agent the owner sets a road goes out on that road instead.
- **A subagent a run's program opens** stands inside that program and goes out on its road; it takes no road
  of its own (`docs/agent-roles.md`, 「Subagents」).
- **A session a caller starts naming a provider and a model** goes out on exactly that, as a named road: the
  provider must hold the model, else it cannot answer.

## The facts told

- **A role's runs taking another agent's road is a fact, told once.** Each role's last road is kept beside it,
  so the system acts first and then publishes what it did (`docs/api.md`, 「Events」):
  - `road-moved` as a role's runs go out on another road than the last one's: the role, the provider and model
    it moved from and to — with the account where the provider holds logins — and why each road passed could
    not take it;
  - `road-returned` as a run on its first road answers again after a move or a closing: a run that only goes
    out there tells nothing and leaves what is kept as it was, so a road that refuses it again was never said
    to be back;
  - `road-closed` as no road of its agents can take a run: every road's reason, and what a person does to
    reopen the first one a person can reopen.
- **What is kept is kept per walk:** a role's runs walk different roads — an item's model, a repository's pin,
  the asker's road, the role's own order — so each walk, named by the road at its head, keeps its own last road.
  A run answering on one walk never tells another walk's road back, and a model that fails on one walk closes
  that walk alone.
- **What is kept is read and written by one run at a time,** so runs that answer together tell the same fact once.
- **A supervisor's road never moves,** so none of these is told of a supervisor: its sends that cannot go out
  fail and say why (「Whether a road can answer」 above).
- **The consumer holding the owner's chat tells the owner each once.** A road that reopens on its own is
  never said as the end of the matter: each fact names what the system moved to, or the moment and what a
  person does.

## Models a provider holds

- **Claude Code:** a model the catalogue the Claude CLI keeps names (「The Claude catalogue」 below).
- **Codex, OpenRouter and DeepSeek:** a member of the provider's own road on agency's gateway, each with its
  window, answer ceiling and thinking default (`docs/cache-fallback.md`, 「The Codex road is a member of the
  gateway」 and the sections after it).
- **The registry's provider:** an offered registration, one with an address or naming a card service, each
  with its answer ceiling and thinking default, and with its window where it holds one: one naming a card
  service holds none, its runs reading the window its card's instance opened (`docs/own-llm.md`, 「Registered models」). A
  registration a supervisor's road, an agent's road or a repository's pin names is not removed, and the
  refusal names each row that names it.
- **A catalogue that cannot be read at the moment a road is written** keeps the model rather than refusing
  it, since a catalogue that cannot be read says nothing against the name; one that reads and does not name
  the model refuses it.
- **A run in a place of its own is held to the same as it goes out:** a model of a provider whose models
  are the gateway's members must be a member of the provider's own road, and a Claude Code model must be one
  the Claude catalogue names, a catalogue that cannot be read letting the run go out. A run whose model its
  provider does not hold ends failed, naming the provider and the model.

## The media a model reads

- **What the run's model reads natively stands beside the road, not in it:** the media the model's own
  request takes — `image`, `pdf`, `video` — judged from the provider and the model the run goes out on and
  handed to the placed tools under the `reads` label of the run's session record (`docs/tools.md`,
  「A tool's folder」).
- **Each provider declares which of its models read which media,** in its own policy file beside its
  harness, never in a table of providers: each rule names a model by the start of its name and lists the media
  after it; where several name the start the run's model goes out under, the longest one takes it, and a model
  no rule names reads nothing. A run that reads nothing is handed a record with no `reads` label at all, and
  a tool reading the label takes no label for no media.
- **The registry's provider judges a registration by the engine its row names** as well as by the name the
  run goes out under, the name first: every registration standing on one engine then reads what that engine
  reads, while the owner can still state the media of one registration apart from its engine.
- **The label states what the model reads, not what its harness can make of a file.** A harness that turns a
  document into pictures for a model that reads pictures reads the document through `image`, and a tool
  decides from the media its own answer carries what a missing media costs the run.

## Effort and thinking

- **The levels are one scale:** `low`, `medium`, `high`, `xhigh` and `max`. A road names a level once, and
  the provider turns it into its own word.
- **Each provider answers for itself,** declared beside its harness, never in a table of providers: which
  levels a run of one model takes, whether the thinking switch reaches its runs, the effort word a run
  goes out with, and whether a run thinks where its road names no switch. That last is read off the road's
  effort word where the provider's own words say it — DeepSeek's, Codex's and OpenRouter's `none` is a run that
  does not think, and a registered model's `thinking` and `no-thinking` say it outright — and otherwise a run
  that names an effort thinks at that depth, and one that names none takes the model's own, else the line's
  own. No line or runner reads a provider's word for itself.

  | Provider | Levels | Thinking off | Thinking on |
  |---|---|---|---|
  | Claude Code | those the model's catalogue entry names, every level where it names none | `MAX_THINKING_TOKENS=0` | the line's own, or the road's `thinkingBudget` |
  | Codex | `low` to `max`, as the backend's effort through Claude Code's effort word | effort `low` | the line's own |
  | OpenRouter | `low` to `xhigh`, as the backend's effort through Claude Code's effort word | reasoning off | the line's own |
  | DeepSeek | `low` to `max`, as the backend's effort through Claude Code's effort word | effort `none`, reasoning off | the model's own |
  | Registered models | none | effort `no-thinking` | effort `thinking` |

- **A provider says whether a road's effort holds while its thinking is off,** as `effortWithoutThinking` on the
  provider: not where the thinking off of the table takes the effort's place.

- **A road's own thinking switch reaches its provider as an agent's choice does,** in a supervisor's step, a
  pieces-shaped send and a role's run alike, so the row above is the word the run goes out with: a DeepSeek road
  that turns thinking off goes out at `none`, a Codex one at `low`, a registered one at `no-thinking` and one that
  turns it on at `thinking`; on Claude Code the switch is the program's environment, whatever the word.
- **A road may cap the tokens its thinking spends** with `thinkingBudget`, a whole number above zero; none
  leaves the program's own. Each provider answers for itself whether its program reads such a cap
  (`takes_thinking_budget`). On Claude Code its cap is `MAX_THINKING_TOKENS`: a road naming none leaves the
  process environment's value standing, and a road that turns thinking off sends `0` however its budget
  reads. A run on a registered model sends its budget to the gateway in the `x-bmo-thinking-budget` header,
  and the gateway's thinking hook writes it into the model request as `reasoning_budget_tokens`, or into an
  Anthropic-compatible address's thinking choice (`docs/own-llm.md`, 「The gateway」). A budget on any other
  provider is refused as the road is written: its own transport names no cap, and the gateway writes one only
  for the registry's provider. A budget names a run's thinking on where its road names no switch, as an effort
  does.
- **A level the road's model does not take is refused as the road is written,** and a road written before
  the model's catalogue named its levels runs at the provider's default for that run.
- **What a run went out with is what its record, its session's key and its prefix digest carry,** so a
  changed model or effort selects another session (`docs/sessions.md`, 「A role's session」).

## The advisor

- **An advisor is a second, stronger model the run's own model consults** at the moments it chooses —
  before it commits to an approach, when an error keeps coming back, before it says the work is done. It reads
  the whole conversation and answers with advice; its tokens are spent at its own model's rates, and on a
  subscription they count toward the login's usage windows.
- **A road names it or names none,** none by default: a model of the provider's own catalogue, or one of the
  words the provider names its families by. A run of a road naming none consults nothing.
- **Each provider answers for itself whether its runs take an advisor,** declared beside its harness, and
  answers `takesAdvisor` on the provider (`docs/api.md`, 「providers, models and model files」). Claude Code
  on its own logins takes one, as `--advisor` on its program's line (`docs/launch-lines.md`), and so does the
  Anthropic API, whose requests the gateway hands on with the advisor tool as it came; every other provider
  carried through agency's gateway takes none, since the advisor is a tool Anthropic's own service runs. A road
  of a provider that takes none is refused an advisor as it is written.
- **The Anthropic API's advisor is a member of its road whose name is its API id,** since the program sends the
  name as the advisor's model; a family word is refused there, every family being read as the run's own model.
- **An advisor ranks at or above the model it advises.** Claude Code's declaration holds the pairings its
  program attaches (`policy/providers/claude-code.toml`, `[advisor]`): for each model, by the start of its name,
  the models that may advise it, also by the start of theirs, the longest start naming a model taking it. A
  family word is read through the catalogue's own aliases to the model it stands for now. A road is refused, as
  it is written, an advisor the model is not paired with, one that is no model the catalogue holds and no family
  word, and one for a model no pairing names; a family word the catalogue cannot be read for is kept, since an
  unread catalogue says nothing against it.
- **A run checks the pairing again as it goes out,** on the model it really goes out on — an agent following its
  supervisor, an item's model, a repository's pin — and goes out without the advisor where the pairing does not
  hold, saying so in agency's log; the program would otherwise refuse to start.
- **An agent that names no road follows its supervisor's advisor** with the rest of its road
  (「Runs on another's road」 above). An agent of a road of its own names its own.
- **A changed advisor moves a role's session and not a supervisor's.** It is one of the tools the program
  lists, so it stands in the tools part of a role session's key and the agent's next run opens a new session
  (`docs/sessions.md`, 「A role's session」). It is no road move: a supervisor's program is started again on its
  own session with it (「Session replacement」).

## The subagent model

- **An agent's road names the model its subagents run on, or names none,** none by default: a model of the
  provider's own catalogue, or one of the words the provider names its families by. A run of a road naming none
  is handed nothing, and its program chooses as it does on its own. A supervisor's road names none.
- **Each provider answers for itself whether its runs take one,** declared beside its harness, and answers
  `takesSubagentModel` on the provider (`docs/api.md`, 「providers, models and model files」). Claude Code on its
  own logins takes one (`policy/providers/claude-code.toml`, `[subagent]`). A provider carried through agency's
  gateway takes none, since its subagents already run on the road's model, and its road is refused one as it is
  written. A road of Claude Code is refused a model its catalogue does not hold; a family word is kept, and so is any model
  where the catalogue cannot be read. No pairing with the road's model is asked.
- **Claude Code is handed two variables,** `CLAUDE_CODE_SUBAGENT_MODEL` naming the model and
  `CLAUDE_CODE_SUBAGENT_MODEL_FORCE=1`. The first alone gives way to a model an Agent call or an agent's
  definition names and does not reach the built-in Explore and Plan agents; with the second every subagent runs
  on it. The program reads the second from version 2.1.257.
- **The value is that of the road the run takes,** so a run on a later road of the list runs its subagents as
  that road says.
- **A changed subagent model moves no session.** It stands outside the prefix the model's cache keeps and is no
  part of a session's key.

## The Claude catalogue

- **The list is not written in this repository.** Which Claude models an entry may name is read from the
  catalogue the Claude Code CLI keeps under the configuration directory of the login a run would go out on,
  which the CLI fetches and refreshes on its own as it is used. A model the CLI has begun offering can be
  chosen here without a deployment.
- **The efforts are read from the same entry.** A model's catalogue entry names the efforts it accepts, and
  a road of that model is validated against those words.
- **Absence of evidence refuses nothing.** A model whose entry names no effort and a model the catalogue does
  not name at all both take whichever effort words the harness itself declares.
- **In service and superseded.** The catalogue separates the generation it currently serves from the ones it
  has superseded, and both are offered, marked as which.
- **A stale read is still an answer:** past its stale mark it is served as it stands, and the answer says it
  is the last read and when it was taken.
- **A catalogue that cannot be read refuses,** as Codex, OpenRouter and the own LLM services refuse: no file
  where one is expected, nothing that parses, or a catalogue naming no model is a listing failure rather
  than an empty list.
- **It is read from the first open account registered,** and from the machine's configuration directory where
  that login keeps none of its own.
- **What is picked from falls back on the published list.** A login the CLI never ran on keeps no catalogue,
  so where the login's cannot be read, the list a person or a role picks from is the one Anthropic publishes
  (`policy/providers/claude-code.toml`, 「catalogue」), read over the network and kept for the life of the
  process; a later read that fails serves the kept one, saying when it was read. It judges no model already
  chosen: that stays with the login's own file.

## The owner's switch on a provider

- **Each provider carries an on/off the owner throws** (`docs/api.md`, 「providers, models and model
  files」). A provider that is off cannot answer now, so no run goes out on a road of it and its sessions are
  not warmed; turning it on again lets every road on it answer again.
- **The last provider left on is not turned off,** since nothing would answer.
- **Outside the console,** `bmo-agency agent --provider-on <provider>` and `--provider-off <provider>`.
