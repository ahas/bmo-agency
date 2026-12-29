# bmo/secret_request

Ask for a secret: a key, a token, a password, a login or a file a unit or a setting reads by its file name under
the data root's `env/`. The call answers whether it is saved, and it never opens the file:

- **Saved:** a file of that name already exists in the folder this session's secrets are saved into. The answer is
  its name and path. Go on with the work using it by that name: hand the path to the program or setting that
  reads it. Nobody is asked to type, paste or sign in for it.
- **Not saved:** the answer is the console's link for the room this send answers, through which the person types
  the value. Send the link where that person reads it: the room the work was asked in where they are in it, else
  their own chat. Only that person can save through it: the session's own person where the session acts for one,
  else the owner.
- **Not saved, for an agent of an organisation unit:** the folder is the unit's own space, and the answer is the
  link to that unit's secret store in the console, with the name, the shape and the purpose to save it under. Send
  the link and those words where a head of the unit reads them; only a head of the unit can save there. A save there
  puts no line in any room, so call again later: the work goes on once the call answers the secret saved.
- **Cannot be read:** the account service did not answer, as this session was issued, whether its person is a
  platform administrator, so the folder their secrets are saved into is not known. The secret is not known to be
  missing: say so, ask for no value and send no link.

## Arguments

- `name` (required): the file name the consuming unit or setting reads, exactly as its own documents or settings
  spell it. Find it there first; never make one up. English letters, digits, `.`, `_` and `-`, not starting with a dot and
  not ending in `.previous`.
- `kind`: a registered kind by its key, where the file the reader expects is that kind's shape.
- `fields`: the exact field keys the reader expects, each as the reader spells it, with `*` after a key whose value
  is hidden. One field is saved as the bare value; several as `KEY=VALUE` lines in the order given.
- `for` (required): what the secret is for, in a few words in the room's language.

Give `kind` or `fields`, never both.

## Examples

    bmo use bmo/secret_request --json '{"name": "github.token", "kind": "github-token", "for": "pushing the release"}'
    bmo use bmo/secret_request --json '{"name": "mail-imap", "fields": ["USER", "PASSWORD*"], "for": "reading the inbox"}'

## Answers

- Saved: `The secret <name> is saved at <path>. ...`
- Not saved: `No secret <name> is saved. Send this link where the person it is for reads it: <link>`, then a line
  saying the work waits for the console's saved line.
- Not saved, and the console's address is not set: `No secret <name> is saved, and the console's address is not
  set ...`. Say that the console's address is not set in agency's settings, and ask for no value in its place.
- A link, for a room or a unit, on a console address that names the server alone (`localhost`, a name ending in
  `.localhost`, a loopback or unspecified address): the same answer, then `The link opens only in a browser on the
  server itself, ...`. Send the link and say that with it, and that whoever runs the server must set
  `BMO_CONSOLE_ADDRESS` to an address other devices reach.
- Cannot be read: `Whether a secret <name> is saved cannot be read now: ...`. Say that it could not be checked, and
  ask for no value and send no link in its place.
- Not saved, for a unit: `No secret <name> is saved in organisation unit <unit>'s space. Send this link where a head
  of the unit reads it: <link>`, then what to save there and that the work waits until a later call answers it
  saved. Where the unit's company could not be read, the answer says so and writes no link: say so, and ask for no
  value in its place.

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `"<name>" is no secret's name: ...` | Name the file exactly as the unit or setting that reads it spells it. |
| `name either a registered kind or the field keys the reader expects, not both` | Call again with exactly one of `kind` and `fields`, neither empty. |
| `say in a few words what the secret is for` | Call again with `for` filled. |
| `this call answers no room's send, and a link names the room it is saved from` | Call it in the send of the room the person reads. |
| `invalid arguments: secret_request: ...` | Fix the argument the text names and call again. |

## Waiting and using it

- For a unit's agent, the work goes on only once the call, made again, answers the secret saved.
- The work that needs the secret goes on only once the room carries the console's saved line naming that name: a
  line in the name of the person who saved it, saying it was saved to the secret store, its kind after it. Until
  then it waits, and nothing replaces the value. The saved line is the confirmation: never open the file to
  check it.
- Never ask for a value in a room, never open a file under `env/` with your own tools, and never print one.
- A value that reaches a room anyway is never repeated, there or anywhere else, and the owner is told to rotate
  it.
- A job that asks for a key or a sign-in is answered with the saved secret's name and path, which it hands to what
  reads it.
- Only a sign-in step the owner must take in person, a code on his phone or a new device to approve, is put to
  him, and only that step.
