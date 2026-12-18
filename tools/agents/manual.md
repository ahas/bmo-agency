# agency/role_agent_list, agency/role_agent_show, agency/role_agent_add, agency/role_agent_set, agency/role_agent_remove, agency/provider_list, agency/provider_add, agency/provider_set, agency/provider_remove

A role's agents, each one seat of its role on the one road its runs go out on. Only the owner's supervisors call
these, and each call acts as the deployment: it reaches every agent, whatever account or unit it is filed under.

An agent's `name` is its key: fixed once it is added, and what every reference names it by (an item's `agent=`
label, a run's record, a log). The name a person reads is its `label`; renaming an agent is setting `label`.

The fields of a row, as `fields` names them (every one optional; null clears one, which for an override gives the
role's own back):

- `label`: the name it is shown by, up to 64 characters, unique among its owner's agents; null shows the key.
- `ownerAccount`: the account whose seat it is; none for the deployment's own. An organisation holds no seat: it
  declares the agents its people are given instead.
- `homeNode`: the node its runs go out on; null for this machine.
- `provider`, `account` and `model`: its first road, provider and model both or neither, `account` where the provider
  holds logins; neither makes it follow the supervisor that asks it.
- `effort`, `thinking` (`on`, `off`, or null for the provider's own), `answerTokens`, `advisor`, `subagentModel`: how
  its runs go out on that road.
- `followsAsker`: true or false, or null for its role's setting.
- `enabled`: false switches it off, so it takes no run.
- `keepsCache`: whether its kept session is kept warm between runs.
- `sessions`: `keep` or `fresh`.
- `foldRatio`: the share of its model's window a session may fill before it is folded, above 0 and at most 1.
- `prompt`, `bundles`, `skills`: what it lays over its role's preset.

Its roads are never written whole in `fields`, which change its first road alone: add, change, remove and move
them one at a time with `agent_road_add`, `agent_road_set`, `agent_road_remove` and `agent_road_move` (the routes
`POST /role-agents/{name}/roads`, `PATCH` and `DELETE /role-agents/{name}/roads/{position}` and
`POST /role-agents/{name}/roads/{position}/move`). A road on Claude Code names its `account`.

A change holds from the next run: a run already let in finishes on the agent as it stood.

## agency/role_agent_list

Lists every agent, by role and name, or one role's.

- `role`: the role whose agents are listed; every agent where it is left out.

```
bmo use agency/role_agent_list --json '{"role": "coder"}'
```

Answer: `{"items": [...]}`, each agent with every field of its row, its `fallbacks`, `followsSupervisor` and
`carries` (whether a run stands let in on it now) and `busy` (whether it takes no other run now). An agent whose
`busy` is false is free for an item even while it `carries` a job, so an item waits on an agent only while its
`busy` is true. An agent is busy only while a send of one of its jobs is on the model: a job under review, resting
on its own background work, running a shell command of its send (its check, its tests, its close), or whose
item's close merged its commit leaves it free, and the new job takes a checkout of its own.

## agency/role_agent_show

Shows one agent.

- `name` (required): the agent's key.

```
bmo use agency/role_agent_show --json '{"name": "coder-01"}'
```

Answer: the agent, as one item of the listing.

## agency/role_agent_add

Adds an agent to a role. Every field left out stands as its role says.

- `role` (required): the role it is a seat of.
- `name`: its key, kebab-case; the role and a number, `coder-01`, where it is left out.
- `fields`: the fields of its row, as listed above.

```
bmo use agency/role_agent_add --json '{"role": "coder", "name": "coder-03", "fields": {"label": "Coder (fast)", "provider": "<provider>", "model": "<model>", "effort": "high"}}'
```

Answer: the agent as it was added.

## agency/role_agent_set

Changes the fields `fields` names, every other field left as it stands. The name and the role never change: rename
with `label`, and move an agent to another role by adding one there and removing this one.

- `name` (required): the agent's key.
- `fields` (required): the fields that change; null clears one.

```
bmo use agency/role_agent_set --json '{"name": "coder-03", "fields": {"label": "Coder (slow)", "enabled": false}}'
```

Answer: the agent as it then stands, with `runningWork` `run-to-end` where it carries a run.

## agency/role_agent_remove

Removes an agent. An agent carrying a run is not removed.

- `name` (required): the agent's key.

```
bmo use agency/role_agent_remove --json '{"name": "coder-03"}'
```

Answer: `{"name", "removed": true}`.

## The providers

A provider is a place that serves models: its addresses, the key they take, how many requests each serves at once
and the models it holds. A built-in provider is one the system carries from the start: it is switched on and off,
the one that takes a workspace has it chosen, and it is never removed. A custom provider is one the owner adds, an
engine at its own addresses serving registered models; it is added, changed field by field and removed, and its
addresses are laid on every model it lists.

The fields of a custom provider's form:

- `label`: the name it is shown by, unique among the providers, case aside; its name where none is given.
- `protocol`: `openai`, an address ending in `/chat/completions`, or `anthropic`, one ending in `/v1/messages`.
- `keyFile`: the file name of a secret saved under the data root's `env/`, or null for addresses that take no key.
  The key's value is never given.
- `addresses`: one or more, each `node` (a label unique within the provider), `url` and `mostRuns` (the most
  requests it is sent at once, from 1, or null for no limit of its own).
- `models`: each a registered model's key, or an object of `key` with any of `model`, `contextTokens`,
  `answerTokens` and `thinking`, saved on the model and making it where the registry holds none of the key.
- `enabled`: whether it is on; on where it is left out.

## agency/provider_list

Lists every provider, the built-in ones in the build's order, then the custom ones in the order they were added.
It takes no arguments.

```
bmo use agency/provider_list --json '{}'
```

Answer: the route's listing, each provider with `builtIn`, `road`, `protocol`, `enabled` and what it has left, and a
custom one its `keyFile`, `addresses` and `models`.

## agency/provider_add

Adds a custom provider from its whole form.

- `name` (required): its key, by the registry's rule for a name, fixed once it is added.
- `protocol`, `addresses` and `models` (required), and `label`, `keyFile` and `enabled`: the fields above.

```
bmo use agency/provider_add --json '{"name": "lab-engine", "label": "Lab engine", "protocol": "openai", "keyFile": "lab-engine.key", "addresses": [{"node": "a", "url": "https://engine.example/v1/chat/completions", "mostRuns": 4}], "models": ["<model>", {"key": "<new-model>", "model": "<model id>", "contextTokens": 131072}]}'
```

Answer: the provider as it was added.

## agency/provider_set

Changes the fields `fields` names, every other field left as it stands; a list replaces the list it names whole. A
custom provider takes any of `label`, `protocol`, `keyFile`, `addresses`, `models` and `enabled`; a built-in one
takes `enabled` alone, and `workspace` (an id, or null for its key's default) where it takes one. The name never
changes: rename with `label`. The last provider left on is not switched off.

- `name` (required): the provider's key.
- `fields` (required): the fields that change.

```
bmo use agency/provider_set --json '{"name": "lab-engine", "fields": {"enabled": false}}'
```

Answer: the provider as it then stands, with `runningWork` `run-to-end` where a run goes out on it as it is
switched off.

## agency/provider_remove

Removes a custom provider, its addresses taken off every model it lists. A built-in provider is not removed.

- `name` (required): the provider's key.

```
bmo use agency/provider_remove --json '{"name": "lab-engine"}'
```

Answer: `{"name", "removed": true}`.

## Refusals

An answer with `isError: true` is a refusal. A refusal of agency's server is `{"status", "code", "error", "next"}`, with `field` where it names one:
the `error` sentence says why and `next` the step past it.

| Refusal | What to do |
|---|---|
| `only the owner's supervisors manage a role's agents` | This session is none of the owner's supervisors: ask the owner, or change the agents in the console's roles section. Nothing was read or changed. |
| `the arguments are not the shape this tool takes` | Fix the argument the sentence names and call again. |
| `` `fields` names `name` `` or `` `role` `` | Give the name and the role as arguments of their own on an add; on a change, rename with `label` instead. |
| status 404, `not-found` | Call `agency/role_agent_list` and name the agent exactly as it lists it. |
| status 422, `unknown-role` | Name a role the store holds; the listing shows each agent under its role. |
| status 422, `unprocessable-entity` | Fix the field the sentence names (a provider or model agency does not carry, a road half named, a bundle or skill unknown, an advisor or subagent model not taken, a label too long) and call again. |
| status 422, `roads: ...` | Change roads one at a time with `agent_road_add`, `agent_road_set`, `agent_road_remove` or `agent_road_move`. |
| status 409, `label-taken` | Choose another label, or change the label of the agent the sentence names first. |
| status 409 on an add, `An agent is already named ...` | Choose another name, or change that agent with `agency/role_agent_set`. |
| status 409 on a remove, `... carries a run now` | Wait for its run to end and remove it again, or set `enabled` false so it takes no further run. |
| `only the owner's supervisors manage the providers` | As above, for a provider entry. Nothing was read or changed. |
| `` `fields` names `name` `` on a provider | A provider's name never changes: rename it with `label`. |
| status 404 on a provider | Call `agency/provider_list` and name the provider exactly as it lists it. |
| status 409, `provider-name-taken` | Choose another name; the listing shows the names the providers hold. |
| status 409, `built-in` | A built-in provider is never removed and takes `enabled` alone, and `workspace` where it takes one. |
| status 400 on a provider, with `field` | Fix the field named (a label taken, a node label twice, an address off its protocol's path, a model unknown or twice) and call again; a change or removal leaving a model something names with no address names what names it, to change first. |
| status 422 on a provider | Fix what the sentence names, a workspace on a provider that takes none among them. |
| status 401 | Agency's server refused the tool's credential; tell the owner. |
| `agency's server did not answer` | Call again once it answers, or tell the owner. |
