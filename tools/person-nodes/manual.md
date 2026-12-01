# agency/person_node_list, agency/person_node_show, agency/person_node_add, agency/person_node_set, agency/person_node_remove

The records of the nodes an account stands on: an account holds one record a node, many accounts a node and many
nodes an account. Only the owner's supervisors call these, and each call acts as the deployment.

A record is named by its account and its node:

- `account` is the account's decimal id, as the listing names it in `ownerAccount`.
- `node` is the node's key, the `name` the node service keeps fixed for it, never the label it is shown by.
  Renaming a node is changing its label at the node service, and leaves every record naming it standing.

Each record carries three marks:

- `own`: the node is the account's own machine. An account has one, and another account comes onto it only
  co-owned.
- `coOwned`: the node is co-owned with other accounts, each under a root of its own there. Two records naming one
  node must both be co-owned.
- `default`: the node is the account's default node, the one its runs are placed on. An account has one at most:
  setting it on one record clears it on the account's others.

A record may name any node the node service keeps, a hub node or one reached over SSH alike. Two cases are
narrower: a node the node service reserves for a service is the administrator's account's alone to hold, and a
node no hub link reaches is no PC of the account that names it, so `own` and `default` stand on a hub node
alone, and on any node where the account is the administrator's, whose own machine is this one.

## agency/person_node_list

Lists every account's records, or one account's.

- `account`: the account whose records are listed; every account's where it is left out.

```
bmo use agency/person_node_list --json '{"account": "7"}'
```

Answer: `{"items": [...]}`, each record with `ownerAccount`, `node`, `own`, `coOwned`, `default`, `setAt` and
`linked`, whether the node's link is up now.

## agency/person_node_show

Shows one record.

- `account` (required), `node` (required).

```
bmo use agency/person_node_show --json '{"account": "7", "node": "u7"}'
```

Answer: the record, as one item of the listing.

## agency/person_node_add

Puts an account onto a node it does not stand on yet. Each mark left out is false.

- `account` (required), `node` (required).
- `own`, `coOwned`, `default`: true or false.

```
bmo use agency/person_node_add --json '{"account": "7", "node": "u7", "own": true, "default": true}'
```

Answer: the record as it was added.

## agency/person_node_set

Changes the marks the call names on a record that stands, every other mark kept as the record holds it. This is how
the account's default node is chosen: name `default` true alone.

- `account` (required), `node` (required).
- `own`, `coOwned`, `default`: at least one, each true or false.

```
bmo use agency/person_node_set --json '{"account": "7", "node": "u7", "default": true}'
```

Answer: the record as it then stands.

## agency/person_node_remove

Takes one record away, the account's other records standing.

- `account` (required), `node` (required).

```
bmo use agency/person_node_remove --json '{"account": "7", "node": "u7"}'
```

Answer: `{"account", "node", "removed": true}`.

## Refusals

An answer with `isError: true` is a refusal. A refusal of agency's server is `{"status", "code", "error", "next"}`:
the `error` sentence says why and `next` the step past it.

| Refusal | What to do |
|---|---|
| `only the owner's supervisors manage the nodes an account stands on` | This session is none of the owner's supervisors: ask the owner, or set the records from the console's node screen. Nothing was read or changed. |
| `the arguments are not the shape this tool takes` | Fix the argument the sentence names and call again. |
| `` `account` is ..., no decimal id `` or `` `node` is blank `` | Name the account by its id and the node by its key, as the listing names them. |
| `a change names at least one of ...` | Name the marks that change on `agency/person_node_set`. |
| status 409, `record-stands` | The account stands on the node already: change its marks with `agency/person_node_set`. |
| status 404, `not-found`, on a change | Add the record with `agency/person_node_add`, or name a node the listing holds for the account. |
| status 404, `not-found` | Call `agency/person_node_list` with the account and name a node it lists for it. |
| status 409, `node-taken` | Another account's record names the node: mark both records co-owned, the other one on its owner's call, or choose another node. |
| status 422, `not-a-hub-node` | The node service keeps no node of that name, reserves it for a service, which is the administrator's account's alone to hold, or the record marks `own` or `default` on a node no hub link reaches, which is no PC: name a node the console's node screen lists, by its key. |
| status 403, `not-in-unit` | A unit's node takes only an account standing in a unit holding it: ask the unit's head, or tell the owner. |
| status 502, `upstream-failed` | The node service did not answer: call again once it does, or tell the owner. |
| status 503, `access-unchecked` | The account service did not answer: call again once it does, or tell the owner. |
| status 401 | Agency's server refused the deployment's control token; tell the owner. |
| `agency's server did not answer` | Call again once it answers, or tell the owner. |
