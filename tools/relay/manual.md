# bmo/relay, bmo/chat

Both hand a line from you to another person's BMO. The sender is always the agent whose turn makes the call; no
argument names it. The receiving BMO reads the line as another agent's word, never its person's, and may refuse
it. Every line is recorded for both sides, whatever came of it. A call waits until the receiving BMO's turn ends. Neither reaches another
supervisor of your own person: say the line in a room it answers, by the name that wakes it.

## bmo/relay

- `to` (required): the other person's BMO, by its name.
- `text` (required): the line, as it is to be said.
- `room`: the room the line is said in; default: the room this turn answers.
- `person`: the receiving person's account id. Pass it only where you know it; it must be the account the
  receiving BMO belongs to.

```
bmo use bmo/relay --json '{"to": "<their BMO>", "text": "<the line>"}'
```

Answer: `Relayed to <BMO>; record <id>.`

## bmo/chat

Opens a chat into the other person's room at once: the receiving BMO's session there is started or taken up, the
line goes into it, and the call answers with that BMO's reply.

- `to` (required), `text` (required), `person`: as for `bmo/relay`.
- `room` (required): the other person's room the chat is opened into.

```
bmo use bmo/chat --json '{"to": "<their BMO>", "room": <room id>, "text": "<the line>"}'
```

Answer: the receiving BMO's reply, then `(chat with <BMO>, record <id>)`; or `The chat with <BMO> stands; record
<id>.` where it said nothing.

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `this call stands in no agent's turn` | Call from within your own turn; nothing was sent. |
| `to names the other BMO` / `text must not be empty` | Pass the missing argument. |
| `room names ...` | Pass `room`: for `bmo/chat` always, for `bmo/relay` where the turn answers no room. |
| `A BMO does not relay to itself` | Name the other person's BMO in `to`. |
| `<BMO> is another supervisor of the same person` | Say the line in a room that supervisor answers, by the name that wakes it, instead. |
| `No supervisor named <BMO> is held` | Check the BMO's name and call again with the exact name. |
| `<BMO> is not the BMO of the person named` | Leave `person` out, or pass that BMO's person's account id. |
| `<BMO> refused the line` | The receiving BMO would not take it; tell the asker, and do not send it again unasked. |
| `<BMO> did not take the line: ...` | Its session could not take it (busy or failed); tell the asker, and call again later if they still want it sent. |
| `agency stands no places to carry sessions on`, `agency could not be asked ...` | Agency cannot carry the line now; tell the asker it was not sent. |
