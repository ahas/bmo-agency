# bmo/deepseek_top_up

Tops the DeepSeek balance up by one amount. It pays on DeepSeek's web platform in the owner's own Firefox on this
machine, out of his sight, with the card saved in the console's secret store, and signs in with the saved DeepSeek
login only where DeepSeek asks. A call pays at most once and never tries a payment again by itself. Call it only
with the amount the owner names, and again only on his new word, whatever it answered.

## Arguments

- `amount`: a number above zero, in the currency DeepSeek keeps the balance in; a call without it is refused. One
  call pays at most the cap the tool holds for that currency. An amount named in another currency is converted to
  the balance's and confirmed with the person who named it before the call.

```
bmo use bmo/deepseek_top_up --json '{"amount": <amount>}'
```

## Answer

Text, ending on the balance:

- Paid: `Paid: <amount> <currency>. Balance: <balance> <currency>, as the balance reader last read it at <time>.`
  It may add that the balance was read before the payment, where the reader has not read it since.
- Not paid: a sentence opening `Nothing was paid`, then the same balance line with `Paid: 0`. The sentence says
  what a person does next; pass it to the owner word for word.

| Not paid because | What to do |
|---|---|
| DeepSeek takes no card for the balance's currency | Tell the owner a person tops it up as the sentence says. |
| DeepSeek asks a person to sign in or pass a human check | Tell the owner to sign in to DeepSeek in his own Firefox at the machine's desktop and close Firefox; call again on his word. |
| DeepSeek refused the saved login | Ask for the login secret again with `bmo/secret_request` (the name and kind the sentence gives). |
| DeepSeek asks for identity verification | Tell the owner; only a person gives it on DeepSeek's platform. |
| DeepSeek or the card's issuer refused the payment | Tell the owner to check DeepSeek's billing page; do not call again unasked. |
| The issuer's confirmation did not come within the wait | Tell the owner to check DeepSeek's billing page before asking for another top-up. |

## Refusals

An answer with `isError: true` is a refusal; its text says why. Nothing was paid.

| Refusal | What to do |
|---|---|
| `Name the amount ...`, `the call names amount, a number, and nothing else` | Pass `amount` alone, a number above zero. |
| `No card secret is named ...`, `No DeepSeek login secret is named ...` | Tell the owner to fill the agency setting the sentence names (`deepseekCardSecret` or `deepseekLoginSecret`). |
| `No card is saved ...`, `No DeepSeek login is saved ...` | Ask for the secret with `bmo/secret_request`, by the name and kind the sentence gives. |
| `The ... saved as <name> lacks <fields>` | Ask for that secret again with `bmo/secret_request`, every field filled. |
| `The DeepSeek balance has not been read yet` | Call again once the balance reader has read the balance. |
| `... over the single top-up cap ...`, `No single top-up cap is held for <currency>` | Tell the owner; a larger top-up, or one in that currency, is his own on DeepSeek's platform. |
| `the owner's Firefox is open on this machine` | Call again once the owner has closed Firefox. |
| `another DeepSeek top-up is under way` | Call again once that call has answered. |
| `the browser ... could not be started`, `stopped answering`, `did not show <what> within <n> seconds` | Tell the owner what the sentence says; call again only on his word. |
| `Agency's settings could not be read ...`, `The DeepSeek balance could not be read from agency ...` | Agency did not answer; call again once it does. |
