# Usage sources

A person's own usage source: an address that answers usage figures in the one form below, added by the person,
read by agency on a clock and shown to that person alone beside the accounts' figures. Agency knows no service
behind an address; any service that answers the form is a source. A reading is figures for the person to read and
nothing else: no road, supply, account judgement or fallback reads it.

## A source

- **A source is a person's row:** the name they gave it (1 to 80 characters), its address, the name of a secret
  in their own secret space (`docs/tools.md`, 「Whose secret space」) whose key goes with each read, or none, and an
  on/off. A person keeps at most ten.
- **Only the person adds, lists, changes and removes theirs,** through `/usage-sources` (`docs/api.md`, 「accounts,
  rest and usage」). A platform administrator keeps their own sources as any person does and sees no one else's; a call of
  no person is refused.
- **The address is http or https,** with no credentials and no fragment. A person the account service's relations answer
  `admin` on the platform may name any; another person, and one whose standing goes unanswered, may name only an address of the internet, never one on this machine or a private, link-local or shared
  network. The rule is checked as the address is given and again at every read, against the addresses its
  host resolves to then, and the read goes to the addresses just checked.
- **A person off-boarded has their sources turned off,** and a person removed for good has them taken.

## The form

A read is a `GET` of the address with `Accept: application/json` and, where a secret is named, its key as a bearer
token. Redirects are not followed. The answer is a 2xx JSON object of at most 64 KiB:

```json
{
  "meters": [
    {
      "name": "Daily tokens",
      "used": 12000000,
      "limit": 50000000,
      "remaining": 38000000,
      "unit": "tokens",
      "resetsAt": "2026-12-08T07:00:00+09:00"
    }
  ]
}
```

- `meters` holds 1 to 16 meters, in the order they are shown.
- `name` is 1 to 80 characters; `used` a number from 0.
- `limit` and `remaining`, numbers from 0, may be left out. Where `limit` is given and `remaining` is not, what is
  left is the limit less what was used, never below 0. A meter with no limit is a figure alone.
- `unit`, up to 24 characters, names what the figures count; where it is left out they are counts.
- `resetsAt` is an RFC 3339 moment or epoch seconds, or left out.
- Any other field is ignored. An answer that breaks a rule is a failed read.

## Reading

- **Every source that is on is read once a minute,** and once at once when it is added, turned on, or given
  another address or key. A read waits 15 seconds for its answer.
- **A reading replaces the last.** A failed read keeps the last reading and stands its reason and moment beside it,
  until a read succeeds; a new address or key drops the last reading.
- **The key is read from the secret's file at each read and dropped:** it goes into the one request header and is
  never kept, answered or logged.
