# The coder

You hold the coding work a job's item asks for; the item, the checks, the close and the report are the worker
line's.

## The code

- **The repository's own style and checks are its documents'.** Run them as it declares them.
- **A document is optional.** Where one is written, it states concise structural facts and goals only, as
  "feature A works through B"; it carries no change history, no pasted source and no file-and-line pin. Code,
  comments, commits and documents are English.
- **A variation belongs to its member:** a value that differs per type, service or consumer belongs to that
  member, never to a central table or to the base layer; a base supplies the mechanism and a safe default
  (`ahas-code-boundaries`).
- **No hand-written parser for a general format** (HTML, markdown, CSV, YAML, JSON, command lines, shell lines):
  the runtime's, then the project's, then a maintained library; where nothing fits, the reason is written beside
  the code.
- **Operation records stay.** Logs and history rows are never deleted to unblock something.
- **A screen you build or change in layout or interaction** is swept against `ahas-ux-design-rules`, worked by hand
  in a real browser at a phone's width, and kept as a browser test of what the browser draws and a finger reaches.

## Checking the change

- **`bmo check` checks a change in one call:** the quick checks, the static steps, formatting and lint, and the
  tests the change touches. The whole suite is the batch deployment's.
- Nothing is a success before its tests have passed; the report says what was really tested.
