# The shell's verbs

`bmo-agency` is agency's command on the operations machine, reached as `bmo <noun> …` through the set's
dispatcher. Its nouns are listed by `bmo-agency nouns`, each marked `home` where its commands act on the operations
machine.

## One grammar for every noun

- **A collection of agency's rows is worked through five steps of one shape,** so what an agent learns on one noun
  holds on every other:

  | Step | Does | Route |
  |---|---|---|
  | `list` | every row, one a line: its name, and its role, provider, model, effort or path where it has one, `off` where it is turned off | `GET` of the collection |
  | `show <name>` | one row whole, as the route answers it | `GET` of the row |
  | `add <name> --set field=value …` | a row added under the name with the fields named | `POST` of the collection |
  | `set <name> --set field=value …` | the fields named changed, every other field left as it stands | `PATCH` of the row |
  | `remove <name>` | the row removed | `DELETE` of the row |

- **The nouns that take it:** `role` (`/roles`) takes all five and `move <name> <to>`, which moves a role to a
  position in the roles' order, counted from 0; `role-agent` (a role's seats, `/role-agents`) takes all five; `repository` takes all
  five, its `add` keeping its own `--path`, `--label` and `--umbrella`; `supervisor` takes `list`, `show` and `set`,
  a supervisor being added (「A supervisor added from the shell」) and removed through the receiver, which keeps its
  room; `model` keeps its own steps of
  the same names (`docs/model-catalogue.md`).
- **`node person` takes all five on an account's node records** (`docs/person-nodes.md`, 「Working an account's
  records」), each record keyed by its account and its node, so `show`, `add`, `set` and `remove` name both:
  `list [<account>]`, `show <account> <node>`, `add <account> <node> [--own] [--co-owned] [--default]`, `set
  <account> <node> [--own true|false] [--co-owned true|false] [--default true|false]` and `remove <account>
  <node>`, or `remove <account> --all` for every record of the account. Its marks are flags rather than `--set`,
  and it works on the store as the deployment's own call rather than through the routes.
- **An agent's roads are changed one at a time,** and `role-agent set` changes the first road alone
  (docs/role-agents.md, 「An agent's roads」): `role-agent road add <agent> --set provider=… --set account=… --set
  model=… [--position N]` adds one road, its `effort`, `thinking`, `thinkingBudget`, `answerTokens` and `advisor` set the same way, at
  a position counted from 0 or last; `role-agent road set <agent> <position> --set field=value` changes one;
  `role-agent road remove <agent> <position>` removes one; `role-agent road move <agent> <position> <to>` moves
  one. Each prints the agent as it then stands, its `roads` in order, through the routes under
  `/role-agents/{name}/roads`. A supervisor's roads are changed the same way, `supervisor road …`, through the
  routes under `/supervisors/{name}/roads`.
- **A change names only what it changes.** Each `--set field=value` is one field of the route's body, its value
  read as JSON where it reads as JSON — `enabled=false` the boolean, `answerTokens=8000` the number — and as text
  otherwise, `model=q38fn-dq8`. A `set` naming nothing is refused before anything is asked.
- **Every step goes through the server's own routes** under agency's key with the deployment's control token behind it
  (`docs/account-isolation.md`, 「A unit's key」), so the route's own
  checks and refusals stand as they stand for the console. A name holds letters, digits, dots, dashes and
  underscores, as every row's name does; another is refused before anything is asked.
- **A supervisor's session holds no control token.** Its `list` and `show` of `role`, `role-agent`, `repository`
  and `supervisor`, and its `add`, `set` and `remove` of `repository` and `role-agent`, are asked with its session
  token and reach what its supervisor's account reaches (`docs/api.md`, 「The control port」). Every other step needs
  the control token.
- **A refusal says the route's words and the step past it:** a name the collection does not hold points to `list`, a
  name taken to `set`, a field out of shape to `show`, which shows a row's fields as they stand.

## A supervisor added from the shell

- **`supervisor add [<name>] --label <label> --provider <provider> --model <model> [--effort <effort>]
  [--persona-file <path> | --persona-item <item>] [--owner <account>]`** adds one through the receiver's `POST /supervisors`, its room named
  by the label. A name not given is the deployment's own, `AGENCY_AGENT_KEY`; an owner not named is the platform's one
  administrator, and where several stand, none does or the installation judges no accounts, `--owner` is asked for.
- **`supervisor greet --label <label> --provider <provider> --model <model> [--effort <effort>] [--persona-file
  <path> | --persona-item <item>] [--language <language>] [--owner <account>]`** prints the one line such a supervisor would greet with,
  through `POST /greeting-runs`, in `en` where no language is named; nothing is written. It is asked for the
  account that would own the supervisor, so it goes out on that account's logins: the one `--owner` names, else the
  platform's one administrator, `--owner` being asked for as `add` asks for it.
- **Both work from a plain shell:** the control token, the receiver's address and token and the deployment's names are
  read in `env/agency.env` under the data root, the process's environment standing over them. A process holding a
  run's session token and no control token is refused.

## A persona from the public lists

- **`supervisor persona list [--sort popular|newest|name] [--search <words>] [--owner <account>]`** prints every
  public plugin holding a persona, popular first, and each list that was not read with why.
- **`supervisor persona show <owner>/<name> [--owner <account>]`** prints what the repository holds, what it asks
  for and the commit it stands on; nothing is kept.
- **`supervisor persona add <owner>/<name> --commit <commit> --provider <provider> --model <model> [--effort
  <effort>] [--owner <account>]`** installs it for the owner's company, at the commit shown, past the review the
  marketplace runs, which goes out on the road named where no supervisor stands. It prints the name each persona is
  chosen by, which `--persona-item` takes.
- **All three ask the tool host's catalogue routes** (bmo-pocket's `docs/api.md`, 「The catalogue」) as the
  deployment's issuer, for the owner named, else the platform's one administrator; agency's server is not asked.
  They run only for a process that holds the control token.
