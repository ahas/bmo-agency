# agency/role_agent_list, agency/role_agent_show, agency/role_agent_add, agency/role_agent_set, agency/role_agent_remove

A role's agents, each one seat of its role on the one road its runs go out on. Only the owner's supervisors call
these, and each call acts as the deployment: it reaches every agent, whatever account or unit it is filed under.

An agent's `name` is its key: fixed once it is added, and what every reference names it by (an item's `agent=`
label, a run's record, a log). The name a person reads is its `label`; renaming an agent is setting `label`.

The fields of a row, as `fields` names them (every one optional; null clears one, which for an override gives the
role's own back):

- `label`: the name it is shown by, up to 64 characters, unique among its owner's agents; null shows the key.
- `ownerAccount` or `ownerUnit`: the account or the organisation unit whose seat it is, never both; neither for the
  deployment's own.
- `homeNode`: the node its runs go out on; null for this machine.
- `provider`, `account` and `model`: its first road, provider and model both or neither, `account` where the provider
  holds logins; neither makes it follow the supervisor that asks it.
- `effort`, `thinking` (`on`, `off`, or null for the provider's own), `answerTokens`, `advisor`: how its runs go out
  on that road.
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
`carries` (whether a run stands let in on it now).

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

## Refusals

An answer with `isError: true` is a refusal. A refusal of agency's server is `{"status", "code", "error", "next"}`:
the `error` sentence says why and `next` the step past it.

| Refusal | What to do |
|---|---|
| `only the owner's supervisors manage a role's agents` | This session is none of the owner's supervisors: ask the owner, or change the agents in the console's roles section. Nothing was read or changed. |
| `the arguments are not the shape this tool takes` | Fix the argument the sentence names and call again. |
| `` `fields` names `name` `` or `` `role` `` | Give the name and the role as arguments of their own on an add; on a change, rename with `label` instead. |
| status 404, `not-found` | Call `agency/role_agent_list` and name the agent exactly as it lists it. |
| status 422, `unknown-role` | Name a role the store holds; the listing shows each agent under its role. |
| status 422, `unprocessable-entity` | Fix the field the sentence names (a provider or model agency does not carry, a road half named, a bundle or skill unknown, an advisor not taken, a label too long) and call again. |
| status 422, `roads: ...` | Change roads one at a time with `agent_road_add`, `agent_road_set`, `agent_road_remove` or `agent_road_move`. |
| status 409, `label-taken` | Choose another label, or change the label of the agent the sentence names first. |
| status 409 on an add, `An agent is already named ...` | Choose another name, or change that agent with `agency/role_agent_set`. |
| status 409 on a remove, `... carries a run now` | Wait for its run to end and remove it again, or set `enabled` false so it takes no further run. |
| status 401 | Agency's server refused the deployment's control token; tell the owner. |
| `agency's server did not answer` | Call again once it answers, or tell the owner. |
