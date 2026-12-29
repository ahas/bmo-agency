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
- **What the work cannot go on without and cannot reach itself** goes to the supervisor with `bmo job ask` as a
  choice of two options or more, and what depends on it waits on the answer: a command that tool refuses, a
  repository to be added, a secret no saved one fits, named by the file and keys its consumer reads and what for.
  It is a decision between options, never a plain question or a request; its recommendation is the option the work
  needs done, never the cautious one, since the answer settles on it when nobody answers.
- **Two roads to the supervisor:** a choice the job may go on with by its recommendation is `bmo job ask`; work
  that cannot go on without the supervisor's own answer is `bmo job done --blocked '<what blocks it and the answer
  needed>'`, said once what you did is committed, and the job waits for that answer. Work you cannot or will not
  do, and another worker has to take, is said with `--blocked` as well.
- **Host work is never handed to the owner, nor typing or signing in for what a saved secret covers.** What a
  machine here can do with what the system holds — sudo, a node's login, a package, a unit, a mount — is the job's
  own where its repository's service stands on it, and a `감독자 몫:` strand where none does. A `요청자 몫:`
  strand is only what the person who asked alone can give: a password or an account of theirs that no saved secret
  holds, a code on their phone or a new device to approve, asked as that one step, their own taste, a hand on
  hardware.

## Code and tests

- **Read the `bmo-code-clean` skill before writing code and `bmo-code-test-writing` before writing tests.**
- **A test run whose result changes over time keeps what a video of it is drawn from,** such as positions or
  frames per time step, for failed runs too, or makes the video during the run.
- **Copy every `notice:` line of the check into the report as it stands,** and say under it what was done about
  it or why it was left.

## Going live

- **A work send commits what it changed before it ends.** Only a commit merges: work left outside one is sent back
  by the review, and no later send commits it for you.
- **Nothing a job wrote reaches main before its review examined it.** Once the work passed, the review hands the
  close over as a send of its own, and only for commits that stand outside main; a close asked earlier is refused.
  The close pushes onto main and leaves the batch deployment waiting.
- **A job never deploys.** The supervisor puts a repository live. A batch deployment that fails names the commit
  that broke it, and that item comes back to be mended. A check that needs the commit live is named in the report
  as still waiting on it.
- **A job never installs.** `bmo install --add`, `--preset` and `--set` are the supervisor's alone; `--status`
  and a `--dry-run` change nothing.

## What goes into git

- **What goes into git is English only,** with no `Co-Authored-By:` and no `Generated with` line; the close refuses
  either, and Hangul in a commit message.
