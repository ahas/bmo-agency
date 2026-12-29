# Paid calls

A job spends a paid provider key only through a permit: a gateway key of its own, limited to one model, a number
of calls and optionally an amount. The gateway accepting a permit's key, counting and stopping is not built yet.

## Who is asked

- `bmo paid-calls --ask --model <name> [--calls N] [--usd X] --purpose '<why>'`, from a job's own shell, writes a
  request and prints the `bmo job ask` that puts it to the supervisor.
- `bmo paid-calls --grant <permit> [--calls N] [--usd X]`, outside any job, opens it. A job's answered question
  opens nothing by itself, since an unanswered one settles on its recommendation.
- `--close <permit>` ends one; a job closes its own alone. `--list` shows a job its own permits, and every permit
  outside a job.

## What can be asked for

A model of the gateway that costs something and is the job's account's: a member it owns, or a member of a road on a
key of its own (`docs/own-llm.md`, 「Personal members」). Whether a member costs nothing is its `free`, else what its
provider reads off it. A registration and a custom provider's model are not counted as paid. A model the gateway
does not serve opens nothing; the supervisor is asked to add it.

## The permit

- The calls are always limited; a permit stating an amount alone takes the policy's most calls.
- The key is written at the grant into `env/llm-gateway-permits/<permit>.key` under the data root, private to its
  owner; the store keeps its digest alone, and nothing prints it.
- It stays open for the policy's hours from the grant. Its bounds and words are `policy/paid-calls.toml`.
