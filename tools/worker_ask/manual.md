# bmo/worker_ask

Hands a run of the worker role a small coding task, such as a one-file change or a question about a checkout, and
answers with the run's words and the files it changed. It files no item, takes no lease and leaves no report. A
task that needs a record, a report, an approval, more than one worker or a change that ships with a repository is
filed as an item instead.

The call waits for a free slot of the worker role and for the run to end, however long both take; it is never
refused for being busy.

## Arguments

- `words` (required): the task, written in English, as the worker run is given it. Words in another language are
  put into English through the platform's translator before the run reads them, never refused. The run never sees
  this conversation: say everything it needs.
- `folder`: the absolute path the run works in, made if it does not exist. default: your scratch workspace. Name a
  repository's checkout only in the owner's own turn; a checkout on another node cannot be named. Where you act for
  an account that is not the platform administrator's, the folder stands in a folder that is yours: your own home,
  your own work folder, or a room you stand in. A folder of somebody else, the machine owner's own folders among
  them, is refused, and the refusal says nothing of whether it exists.
- `app`: a personal app of the person you serve, by its name (a lower-case letter, then lower-case letters, digits
  and `_`). The run works in that app's folder on their PC and follows the app guide; `bmo/app_put` then puts it.
  Not with `folder`.

```
bmo use bmo/worker_ask --json '{"words": "<the task, in English>"}'
bmo use bmo/worker_ask --json '{"words": "<the task, in English>", "folder": "<absolute path>"}'
bmo use bmo/worker_ask --json '{"words": "<what the app must do, its arguments and its answer>", "app": "weekly_summary"}'
```

Answer, as text: the run's own answer, then, where it changed files in the folder, `Files changed:` and one
`- <path>` line per file.

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `words must not be empty` | Call again with the task in `words`. |
| `invalid arguments: worker_ask: ...` | Fix the argument the text names and call again. |
| `name an app or a folder, not both` | Call again with only one of `app` and `folder`. |
| `this session acts for no person, and makes no personal app` | Only a session acting for a person makes apps; leave `app` out or tell the asker so. |
| `"<app>" is no app's name: ...` | Call again with a name of a lower-case letter, then lower-case letters, digits and `_`. |
| `the guide ... could not be read: ...` | The app guide is missing from agency's deployment; tell the owner. |
| `<folder> is <repository>'s checkout on <node>, and this tool names no folder on that node` | Name a folder on this machine, or file the work as an item for that repository. |
| `<folder> is <repository>'s checkout, which may be named only in the owner's turn; name another folder` | Leave `folder` out or name another folder; in the owner's own turn the checkout may be named. |
| `path-outside: the path is not one of the caller's own` | The folder stands outside the folders that are yours. Name one of yours, or have the folder's owner file the work themselves. |
| `ground-unknown: ...` | No unit answered which folders are yours, and nothing was asked of a slot. Report the sentence; do not retry. |
| `<path> could not be made: ...` | Name a folder you may write to. |
| `the slot was given back (<state>) before it was let in` | The slot was cancelled before the run started; call again. |
| `the worker run was not started: ...`, `the run did not come back: ...` | Read the reason; call again once it is fixed, or file the task as an item. |
| `no slot was asked: ...`, `the slot ...`, `agency answered ... with no ...`, `agency could not be asked ...`, `the repositories could not be read: ...` | Agency did not serve the call; call again once it answers. |
