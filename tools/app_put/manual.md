# bmo/app_put and personal apps

A personal app is a tool of the person you serve, built and run on their own PC. Their sessions reach it as
`my/<name>`; nobody else's do. Making one is a `bmo/worker_ask` naming the app, then `bmo/app_put`.

## Making an app

- **Make an app for the person you serve, on their word:** they ask for a tool of their own, or agree when you
  offer one for a request of theirs that keeps coming back. Answer a one-off now with what the shell gives; make no
  app for it.
- **Name it first:** a lower-case letter, then lower-case letters, digits and `_`, in English, saying what it does
  (`weekly_summary`). The name is the app's folder's, its tool's and its one entry's, so it is called as
  `my/<name>`. If an app of that name already exists, the put changes it.
- **Have a worker run write it:** call `bmo/worker_ask` with `app` set to the name and `words` saying, in English,
  what the tool must do, the arguments it takes and what it answers, as the person put it. Ask for a change the
  same way, its words saying what to change. Read its answer: it names the files and the commit, or why it stopped.
- **Put it:** call `bmo/app_put` with the name. From your next turn the tool is among your tools as `my/<name>`;
  call it as any tool. Tell the person it is ready and what it does.
- **Going back and removing are the person's word alone.** The person can do both themselves in the console's
  settings, under their personal apps.
- **A screen of its own:** where the person wants to see or work the app's data themselves, ask the worker run for
  it in the same words, saying what the screen shows and what it lets the person do. Once put, the screen appears in
  the person's console sidebar under their apps, for them alone. It reads and writes only through the app's own
  tool, and while their PC is off it says it cannot be opened.
- **Write its text in the person's language.** Titles and descriptions are a plain string in the language the
  person speaks with you. Add other languages (`ko`, `en`, `ja`, `zh-CN`) only when the person asks; never translate
  unasked.
- **An MCP server is an app of its own shape:** where the person wants an existing MCP server (one at an address,
  or one run as a command) reached as their tools, ask the worker run for an MCP server rather than an app: its
  address and how it signs in, or the command and the code it runs. Put it with `bmo/app_put` as an app; its tools
  are reached as `my/<tool>`. A remote server's sign-in secret is one the person saves in the console's secret
  store under the name the server reads; tell them the name, never ask for the value.
- **A skill is instructions, not a tool:** save it with `bmo/skill_put`, not as an app.
- **An app reaches only its own folders,** and the network and secrets only as its manifest names them: the host
  names it calls and the names of the person's secrets it reads, which the person's organisation must allow. Each
  secret is one the person saves in the console's settings, under the secret store, by the name the app reads; tell
  them the name, never ask for the value. No other tool and no file of the person's outside the app: tell the
  person a request that needs either is something a personal app cannot do yet.

## Arguments

- `name` (required): the app's name, as above.
- `action`: `put` builds the app's folder into a new version and puts it; `back` sends it back to an earlier
  version its PC keeps; `remove` takes it away, its source and data staying on the PC. default: `put`.
- `version`: for `back` only, the version to go back to; default: the newest kept version older than the current
  one.

```
bmo use bmo/app_put --json '{"name": "weekly_summary"}'
bmo use bmo/app_put --json '{"name": "weekly_summary", "action": "back", "version": "<version>"}'
bmo use bmo/app_put --json '{"name": "weekly_summary", "action": "remove"}'
```

Answer, as text:

- `put`: `The app <name> is put as version <version>. From the next turn its sessions reach my/<name>.`, then the
  lines the tool host and the build said.
- `back`: `The app <name> is back on version <version>.`
- `remove`: `The app <name> is removed: no session reaches it from its next call.`

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `this session acts for no person, and holds no personal app` | Only a session acting for a person has apps; tell the asker so. |
| `<action> is no action: one of put, back, remove` | Call again with `action` one of those. |
| `invalid arguments: app_put: ...` | Fix the argument the text names and call again. |
| `agency could not be asked to <action> the app <name>: ...` | Agency did not answer; call again once it does, and tell the person if it still fails. |
| `the app <name> was not put: ...` with a build failure or a manifest the tool host refuses | Call `bmo/worker_ask` with `app` set to the name and the refusal's words, then put it again. |
| `the app <name> was not put: ...` naming something the organisation does not allow | Tell the person as it is; do not work around it. |
| `the app <name> was not sent back: ...` or `... was not removed: ...` | Tell the person the reason given; for `back`, name a `version` the PC keeps. |
