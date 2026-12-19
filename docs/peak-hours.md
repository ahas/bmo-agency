# Peak hours

A provider holds windows of peak hours, added, changed and removed through `/providers/{providerName}/peak-hours`
(`docs/api.md`, 「providers, models and model files」).

- **A window** is the ISO weekdays it starts on, a start and an end as `HH:MM`, and an IANA time zone, so a zone's
  summer time is followed by itself. An end earlier than the start is on the next day; an end equal to it makes 24
  hours.
- **A clock change:** a time the clock skips is the first instant after it; a time it shows twice starts at the
  earlier and ends at the later.
- **Windows of one provider that overlap or adjoin are one peak,** which ends where the last of them does.
- **A road's supplier** is its provider, but for a `registered` road whose model a custom provider lists, which is
  that provider, an enabled one first. A road on an endpoint login falls under no provider's peak hours.
- **The seeds** are `policy/peak-hours.toml`'s, each given once by its name, holding what a provider itself has
  published (`docs/store.md`, 「Its seeds」).
