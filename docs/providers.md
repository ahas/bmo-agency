# Providers in one form

A provider is a place that serves models: an address, the key it takes, how many requests each of its
addresses serves at once and the models it holds. A model is what a run asks for, with its window, its answer
size and whether it thinks. An agent is a seat holding a role and the model it runs on, and the provider its
road goes out on where the model alone does not settle it (`docs/role-agents.md`). Work is ordered by the
model, or by the role; which address a request goes out at is the system's to choose from the limits and the
state of the addresses (「One model at several addresses」 below).

## The three layers

- **A provider** answers where a model is served and on what terms. Every provider but Codex is the same
  program, Claude Code over agency's model gateway, so every one but Codex answers the same form
  (「The form」 below). Codex is another program, and stands outside the form: it answers its switch and
  what it has left, and nothing of the form.
- **A model** holds its own settings once: its window, its answer size, its thinking default and the rest a
  registration holds (`docs/own-llm.md`, 「What a registration holds」). One model is registered once for one
  owner, so two providers serving one model never disagree about it: a provider's model list names the model,
  and what the list shows of it is the model's own.
- **An agent** names a role and a model, on a road naming the provider it goes out on
  (`docs/provider-order.md`, 「A row's roads, in their order」). A road naming the registry's provider and a
  model reaches every address of every provider serving that model, so naming the model is enough.

## The form

Every provider in the form answers the same fields (`docs/api.md`, 「providers, models and model files」):

- **Its name,** its key, and **its label,** the name a screen shows it by, any characters up to the registry's
  label length. No two providers are shown alike: a label another provider holds, case aside, is refused,
  naming that provider.
- **Its protocol,** the shape its addresses are asked in: `openai`, an OpenAI-compatible chat completions
  address ending in `/chat/completions`, or `anthropic`, an Anthropic-compatible messages address ending in
  `/v1/messages`.
- **Its key,** the name of a file under the data root's `env/`, a secret the console saved there or the key
  file a model's own address held, or none for an address that takes none. Its value is never given, shown or kept anywhere else. A Claude provider's key is the login account
  its road names (`docs/cache-fallback.md`).
- **Its addresses,** one or more, each with a node label unique within the provider, the address itself and
  **its most requests at once**, `mostRuns`, a whole number from 1, or none for no limit of its own.
- **Its headers,** a custom provider's alone: what every request to its addresses carries beside its key, by name,
  such as a setting its engine reads from a header of its own. A name is letters, digits and `-`; a value is one line
  and no secret, since a secret stands in a key file alone. They stay the provider's: every address it lays carries
  them, and laying its addresses again keeps them.
- **Its models,** each a model of the registry with its window, its answer size and its thinking default.
  The registry's effort words are whether a model thinks (`policy/providers/registered.toml`), so a model's
  thinking default is its effort.
- **Whether it is on,** the owner's switch.

## Built-in and custom providers

- **A built-in provider** is one the system carries from the start, each declared by its own policy file
  (`policy/providers/`): Claude Code on the owner's logins, the Anthropic API, OpenRouter, DeepSeek, and the
  registry's provider, which serves the cards the arbiter places and every registered model. Its addresses and
  its protocol are its declaration's; it is switched on and off (`docs/provider-order.md`, 「The owner's switch
  on a provider」), and the one that takes a workspace has it chosen (`docs/provider-presence.md`, 「A
  provider's workspace」). It is never removed, and a change naming any other field of the form is refused.
  Its models are read through the models it holds (`docs/provider-presence.md`, 「Models a provider holds」).
- **A custom provider** is one the owner adds: an engine outside the deployment's cards, reached at its own
  addresses. It is added, changed field by field and removed. Its runs go out on the registry's road, since
  its models are registered models: its view answers `road`, the provider a road names to reach it, the
  registry's provider for a custom provider and its own name for a built-in one.
- **The two are told apart nowhere work is divided.** A run naming a model goes out at any address serving
  it, whichever kind of provider the address belongs to.

## Who owns a custom provider

- **A custom provider is owned by a person's account or an organisation unit, never both,** as every row is; its
  view answers `account` and `unit`. Its owner relation stands in the account service as
  `agency/provider:<name>`, written as every owned row's is (`docs/account-isolation.md`, 「Relations」).
- **Adding one names its owner:** the form's `account` or `unit`, else the person whose call adds it; a form naming
  neither from a call acting for no person is refused. A change may give it another owner and never none.

## A custom provider's addresses on its models

- **A custom provider's addresses are laid on each model it lists,** one address of the model for each address
  of the provider: the node label is the provider's name and the address's own label joined by a hyphen,
  held to the registry's rule for a node label; the address, its protocol, its most and the provider's key are
  the provider's. Such an address belongs to its provider: the model's own address route refuses to change or
  remove it, naming the provider, and the provider's change rewrites it.
- **A model's own address at one of the provider's addresses is taken in by it,** so one engine is never two
  addresses of one model: the own address goes, and its key file stays where it stands, for the provider to
  name.
- **A change to the provider reaches every model it lists in one transaction,** so a refusal of any part leaves
  every model as it stood. A model the change takes off the list loses the provider's addresses; a provider
  switched off lays none, and switched on lays them again.
- **What a model listed is held to:** it is a registration of the registry, never one naming a card service,
  whose addresses are the arbiter's to say. Settings a list entry names beside the model — its window, its
  answer size, its thinking — are saved on the model by the registry's own rules, in the same transaction, and
  make the model where the registry holds none of its key.
- **A provider switched off** lays no address, and its removal is never refused for what it lays, since it
  lays nothing.
- **A removal is refused** where it would leave a model something names with no address
  (`docs/own-llm.md`, 「Where it is set」), naming what names it; a model listed by a provider is not removed
  from the registry either, the refusal naming the provider.
- **A new provider's name** follows the registry's rule for a name and is none a built-in or another custom
  provider holds.

## One model at several addresses

- **Each address counts its own requests.** An address naming a most is sent at most that many requests at
  once, by the gateway (`docs/own-llm.md`, 「The gateway」); an address of a custom provider counts every
  request it is sent, whichever model of the provider asks, since one engine stands behind it.
- **A request naming the model alone goes to an address with a free seat:** of the addresses serving the model,
  one sent fewer requests than its most, the one with the fewest in hand first and the model's own order among
  equals; an address naming no most always has a seat. Where every address is full, the request waits in the
  model's line, in the order requests came, and goes out at the first address a request in hand frees.
- **A request naming one address,** as a session's program does, which keeps to its node
  (`docs/own-llm.md`, 「Nodes and sessions」), waits for a seat at that address alone.
- **A new session is placed by the addresses' seats,** in a smooth weighted round: each address weighs its
  most requests at once, one where it names none, and the round gives each new session to the address
  standing highest, the one given a session least recently among equals. Sessions so spread over the
  addresses as their mosts stand, an address serving twice as many at once being given twice as many, and an
  address newly added joins the round at once. A provider laying its addresses again keeps where each stood
  in the round.
- **Work waits in the queue before it reaches the gateway** where every seat is taken: a model whose addresses
  all name a most holds as many runs at once as their mosts add up to, or as its own `mostRuns` where that is
  fewer, and a slot request past it waits in its role's line (`docs/role-slots.md`, 「The line」).

## Where it is changed

- **The console** reads and writes the providers through `/providers` (`docs/api.md`, 「providers, models and
  model files」): `POST` adds a custom provider, `PATCH` changes the fields it names, `DELETE` removes one.
- **The agent road:** the agents tool's `agency/provider_list`, `agency/provider_add`, `agency/provider_set` and
  `agency/provider_remove` ask the same routes for the owner's supervisors (`docs/tools.md`, 「The role agent
  tools」).
- **Every line stands on every provider.** No provider declares the lines it carries: a supervisor, a role and a
  repository's pin may name any provider on any line.
