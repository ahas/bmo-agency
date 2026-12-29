# Paid calls

A job spends a paid provider key only through a permit: a gateway key of its own, limited to one model, a number
of calls and optionally an amount. The gateway counts its calls and stops them.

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

## At the gateway

- A permit's key reaches the model request routes alone, for the permit's model alone, paid as its account. It
  goes on without its query, its run and session, and LiteLLM's headers; a body that would reach past the permit
  (the policy's `refused_fields`, an advisor tool) is refused.
- Each call is counted as `paid_calls` under the permit's lock before it is sent. A call answered as failed, or
  never written to the gateway's child, counts and costs nothing; one written and not answered has no cost kept.
- Under an amount, one call goes at a time: the next waits for the cost of the one before, and is refused where
  that does not come in the policy's span. An answered call named no cost stops the permit. The
  amount may be passed by the last call, since a cost is known once its answer ends.
- The front alone names a call to the costs hook, in `x-bmo-paid-call`; the cost is written on the call and on
  the `gateway_requests` row, which names the permit.
- A refusal is `401` `permit-ended`, `402` `permit-spent` or `permit-price-unknown`, `429`
  `permit-cost-unknown`, `403` `permit-route` or `permit-model`, or `400` `permit-field`.

## In the report

The job pipeline writes a "Paid calls" section under a job's report in the item's review record: a line for each
granted permit of the job and of the jobs it was resumed from, with its model, key file, calls used of those
allowed, the estimated cost, and how many calls have no known cost. A job with no granted permit has no section.
Where the permits cannot be read the report goes without it, and the pipeline's log says why.

## Before a call

A job's shell is refused a paid key used without a permit (`docs/live-claude-guard.md`, 「What it refuses of a
paid key」).
