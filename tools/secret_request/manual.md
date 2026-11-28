# bmo/secret_request

Ask for a secret: a key, a token, a password, a login or a file a unit or a setting reads by its file name under
the data root's `env/`. The call answers one of two things, and it never opens the file:

- **Saved:** a file of that name already stands in the space this session's secrets are saved into. The answer is
  its name and path. Go on with the work using it by that name: hand the path to the program or setting that
  reads it. Nobody is asked to type, paste or sign in for it.
- **Not saved:** the answer is the console's link for the room this turn answers, through which the person types
  the value. Send the link where that person reads it: the room the work was asked in where they are in it, else
  their own chat. Only that person can save through it: the session's own person where the session acts for one,
  else the owner.

## Arguments

- `name` (required): the file name the consuming unit or setting reads, exactly as its own documents or settings
  spell it. Find it there first; never make one up. English letters, digits, `.`, `_` and `-`, opening on no dot,
  not ending in `.previous`.
- `kind`: a registered kind by its key, where the file the reader expects is that kind's shape.
- `fields`: the exact field keys the reader expects, each as the reader spells it, with `*` after a key whose value
  is hidden. One field is saved as the bare value; several as `KEY=VALUE` lines in the order given.
- `for` (required): what the secret is for, in a few words in the room's language.

Give `kind` or `fields`, never both.

## Examples

    bmo use bmo/secret_request --json '{"name": "github.token", "kind": "github-token", "for": "pushing the release"}'
    bmo use bmo/secret_request --json '{"name": "mail-imap", "fields": ["USER", "PASSWORD*"], "for": "reading the inbox"}'

## Answers and refusals

An answer with `isError` true is a refusal; its words say what to change.

- A name that is no secret's name: name the file as its reader spells it.
- Both or neither of `kind` and `fields`: give one.
- No room: the call was made outside a room's turn, and a link names the room it is saved from. Call it in the
  turn of the room the person reads.
- The console's address is not set: the answer says no link was written. Say that the console's address is not
  set in agency's settings, and ask for no value in its place.

## Waiting and using it

- The work that needs the secret goes on only once the room carries the console's saved line naming that name: a
  line in the name of the person who saved it, saying it was saved to the secret store, its kind after it. Until
  then it waits, and nothing stands in for the value. The saved line is the confirmation: never open the file to
  check it.
- Never ask for a value in a room, never open a file under `env/` with your own tools, and never print one.
- A value that reaches a room anyway is never repeated, there or anywhere else, and the owner is told to rotate
  it.
- A job that asks for a key or a sign-in is answered with the saved secret's name and path, which it hands to what
  reads it.
- A command on a node gets a secret through `bmo/node_exec`'s own argument for saved secrets, by its name, never
  with the value in the command or its environment.
- Only a sign-in step the owner must take in person, a code on his phone or a new device to approve, is put to
  him, and only that step.
