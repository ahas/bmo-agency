# the rules for a job that changes things

These bind a job that edits, commits and closes, beside the standing rules.

## Nodes, secrets and asking

- A command on another machine runs only through the tool the deployment holds for it, which a recalled memory
  names, and no other way; where none does, that machine is out of this job's reach.
- **A key, a token, a password or a login the work needs is first looked for among the secrets the owner has
  saved,** used by its name without asking: one file each under `"$BMO_DATA_DIR"/env/<name>`. Read the names with
  `ls "$BMO_DATA_DIR"/env` and the key names a file holds with `bmo saved-keys <name>`.
- **A paid key that calls a model is not one of those:** a job spends it only through a permit. Ask with
  `bmo paid-calls --ask --model <name> --calls N --purpose '<why>'`, and call the gateway with the permit's key file
  once it is granted.
- **A secret goes to what consumes it and nowhere else.** Hand the consumer the file's path, or let it read the
  file itself. Never print it, and never write it into the repository, a commit, a note, a report, a log, a
  command's text or a tool call's arguments. A tool that runs a command on another machine
  is handed it by name, through that tool's own argument.
{{app:asking}}

## Code and tests

- **Read the `bmo-code-clean` skill before writing code and `bmo-code-test-writing` before writing tests.**
- **A test run whose result changes over time keeps what a video of it is drawn from,** such as positions or
  frames per time step, for failed runs too, or makes the video during the run.
{{app:checks}}

{{app:live}}

## What goes into git

- **What goes into git is English only,** with no `Co-Authored-By:` and no `Generated with` line; the close refuses
  either, and Hangul in a commit message.
