# bmo/live_waits

Changes how long your own live talk waits in silence before it takes what was said as a line. The supervisor
is always the one whose send makes the call; no argument names it.

- `silenceMs`: the wait after a line judged finished, in milliseconds.
- `patienceMs`: the wait after a line judged unfinished, in milliseconds; never shorter than `silenceMs`.

Name one or both; a wait left out stays as it is. A shorter wait answers sooner and cuts a speaker off more
often.

```
bmo use bmo/live_waits --json '{"patienceMs": <milliseconds>}'
```

Answer: both waits as they now stand.

A refusal is an answer with `isError: true`; its text says why, naming the bounds where a value is outside them.
