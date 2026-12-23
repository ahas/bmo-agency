# Peak hours

The platform's peak hours are a list of rest windows, added, written anew and removed through `/peak-hours`
(`docs/api.md`, 「providers, models and model files」), at most 100 in a list.

- **A window is for** the providers it names, or for every provider, one added later included.
- **A window** is the ISO weekdays it starts on, a start and an end as `HH:MM`, and an IANA time zone, so a zone's
  summer time is followed by itself. An end earlier than the start is on the next day; an end equal to it makes 24
  hours.
- **A clock change:** a time the clock skips is the first instant after it; a time it shows twice starts at the
  earlier and ends at the later.
- **Windows a road falls under that overlap or adjoin are one peak,** which ends where the last of them does.
- **A road's supplier** is its provider, but for a `registered` road whose model a custom provider lists, which is
  that provider, an enabled one first. A road on an endpoint login falls only under the windows for every provider.
- **The seeds** are `policy/peak-hours.toml`'s, each given once by its name, holding what a provider itself has
  published (`docs/store.md`, 「Its seeds」).

## An agent that rests at peak

- **The setting** is the agent's `peakRest`, off for a new or supplied agent; a project's copy follows its source.
  It is apart from `rest`, the switch a person sets by hand.
- **A road at its peak is closed for that agent:** a clear reason, so its next road or another free agent is taken,
  and the road is not spent, so the agent's road in use stays. An agent waits only where no road is left to it.
- **Work under way goes on:** a slot asked with `underWay` is judged without peak hours, as is a start that
  `continues` a named session.
- **A start holding no slot** passes the roads at their peak: its seat's, or, naming no seat, the roads every seat
  holding them rests from.
- **It rests,** as `peakRestUntil` answers, while a road of its own stands in a peak and none outside one is open,
  one switched off or blocked counting as closed; it is free when the first of those peaks ends. An agent holding
  no road of its own is judged only on the road a request gives it, and never answers as resting.
- **Working through it:** `peakWork` true keeps `peakWorkUntil`, the latest end of the peaks its roads stand in,
  until which it does not rest; false, or `peakRest` off, drops it.
- **The queue** reads the resting agents from the availability reading's `peak`, whoever's each agent is. A seat
  resting so asks for nothing, and what it had asked is taken back.
- **A job's stage** is under way from the first seat one of its sends is let in on, a rework of it included, as the
  final report always is. A stage not yet under way passes the roads at their peak and, with none left, waits.

## A person's own rest hours

An account keeps rest windows of its own, of the same shape as the platform's, through
`/own-agents/{ownerAccount}/rest-hours` (`docs/api.md`, 「own-agents」).

- **A road rests** at the account's own windows for its supplier and at the platform's, unless the account takes
  none of the platform's for that supplier (`withoutDefaults`).
- **The providers an account may choose** are the built-in ones, each custom one it may be told of and each its
  hours already name.
- **The agent's `owner_account` decides,** a project's copy carrying its source's; an agent of no account rests at
  the platform's peak hours.
