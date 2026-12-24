# The agents' sleep

Once a day, at a quiet hour, agency starts each supervisor's sleep: the brain is asked to tend itself, then the
supervisor's own runs outside every room consolidate what its brain holds pending, judge the duplicates the tending
left open, close what has ended and say what came of it (the brain's `docs/design.md`, 「Sleep」 and 「Tending」).
Agency's clock is what starts a sleep, and agency writes its summary and tells the owner.

## When a supervisor sleeps

- **Once a day, at its hour.** A supervisor sleeps at the hour its setting names (「Its setting」), on the
  deployment's clock, the policy's `utc_offset_hours` (`policy/sleep.toml`), and within the policy's
  `window_hours` from that hour on. The day it sleeps for is the date its window began on, so a window that runs
  past midnight sleeps for the day before.
- **At most one try an hour.** A sleep that could not go out, or did not answer, is tried again in the next hour of
  the window and no sooner; a window that ends with no sleep leaves that day unslept, and the next day's window
  tries again.
- **A last try a restart cut is made once more.** A try is marked in the store while it is under way. Where a mark
  still stands once its window has passed, the day is unslept and no pass is at work for the supervisor, the try is
  made again, in a later hour than the cut one: one send, with no wait for the tending.
- **Only while the cards are free.** The nodes' cards are their owner's first (the arbiter's claims): a sleep goes
  out only while no card of any node stands under a claim, as the arbiter's master pictures them, and a claim
  standing puts the sleep off to the next hour. A deployment naming no arbiter has no claims, and its sleeps are
  never put off for one.
- **Only where there is something to sleep on.** A supervisor with no brain does not sleep. One whose brain holds
  no unconsolidated episode and no row written since its last sleep — the moment of the newest summary its brain
  holds — is counted as having slept that day, and no run goes out, unless its last sleep ended with something left.
- **The clock** is a pass of agency's own, every `tick_seconds`, that sleeps every supervisor due side by side. A
  pass does not wait for the one before it, and leaves alone a supervisor another pass is still at work for.

## The tending first

- **Asked and waited for.** Once the cards are free and the supervisor has a brain, agency starts a tending
  (`POST /brains/{brainId}/tending`) and reads it every `tending_poll_seconds` until it ends, the sleep's window
  does or `tending_wait_minutes` have passed; the run then goes out while the tending goes on in the brain. One cut
  off by a restart of the brain is asked for again while it is waited for. The tending reads with the brain's own model, so
  it runs on a night the supervisor's logins are spent too.
- **It never holds the sleep back.** A brain that is not set up to tend, or a tending that cannot be read, leaves
  the run to go out all the same.
- A supervisor with nothing pending runs only where the tending left a pair for it to judge or its last sleep
  left something.

## The run

- **On the supervisor's own road, apart from its sessions.** The sleep is a conversation of the supervisor's
  (`docs/api.md`, 「sessions」): started on the provider and model the supervisor's road resolves to now, in a
  folder of its own beneath the supervisor's own folder, `supervisor-homes/<name>/sleep`, which a node the
  supervisor stands on makes beside that folder (`docs/person-nodes.md`, 「Which node is a person's」), one send,
  and ended once that send answers. It is the supervisor's own
  program on the chat line, with its persona and its brain's tools, so what it writes is the supervisor's; it
  answers no room, resumes none of the supervisor's sessions, and leaves none of them changed. Its record is
  pulled back here off the node as the supervisor's other send records are, so its send reads its end off it
  (`docs/work-nodes.md`, 「The link」).
- **As many sends as it takes.** Each answer says what is left; while something is, a new conversation goes out,
  until nothing is left, a send after the first settles nothing and leaves no less than the one before, or the window
  ends. The counts are summed and the summaries joined.
- **What it is asked** is the policy's sleep instruction, with the date, the token budget and the moment the window
  began in it: read every unconsolidated episode, as many readings as it takes and within the budget, write what
  each comes to through the write judgement and mark each consolidated; judge the duplicate candidates a tending
  left open, merging the rows about one thing, invalidating the lesser of a contradiction and setting a distinct
  pair apart; walk the live `state`, `followup`, `promise` and `situation` rows and the rows an ending
  situation is tied to, longest unchecked first, move to `done` what something shows has ended and confirm what
  still holds; say nothing in any room; and answer one JSON object, `summary` (what was learned, merged
  and closed, in English), the counts `learned`, `merged`, `closed` and `checked`, and `left`, what still waits,
  each one whole number.
- **How it is read.** A whole number may also stand as a string holding only that. A count of what was done that is
  anything else is 0. An answer with no JSON object, an empty `summary`, or a `left` that is missing or is not a
  whole number of 0 or more does not read, and the reason it does not is why the try failed.
- **What agency writes of it.** An answer that reads is written into the supervisor's brain as one `reflection`,
  its text the summary, labelled `sleep` with the date, written as `sleep`; the owner is then told in one record-only
  line, the receiver's `slept` with the date and the counts, kept in the supervisor's owner's private room and sent
  to no chat service (the receiver's `docs/api.md`, 「Kept lines」). The day is then slept. An answer that does not
  read writes no summary and tells nobody, and the sleep is tried again in the next hour of the window; what
  earlier sends wrote into the brain stands.

## What the owner is alerted of

Each alert is an instruction to the private room of the account that owns the supervisor, the deployment owner's
where no account does; its words are the policy's.

- **A night missed:** the window's last try did not end slept, whether it failed or a card stood under a claim.
  Once for the day, as `sleep-missed`.
- **Memories out of reach:** the tending found more than `unreached_percent` of the memories past asks needed that
  their words still do not bring. Once, as `tending-unreached`, and anew only after a tending that did not.
- **Judged once the tending has ended.** A tending the run did not wait out is read again once the run's sends are
  over; one still to end is read at each later pass until it has, and only then judged. The pairs it leaves open
  are kept as something left for the next sleep.

## Its setting

- **One setting a supervisor, on its own screen:** whether it sleeps and at what hour, `on` and `hour` (0 to 23,
  or none for the policy's `hour`), read and written on `GET` and `PUT /supervisors/{supervisorName}/sleep`
  (`docs/api.md`, 「supervisors」). A supervisor whose setting was never written sleeps, at the policy's hour: every
  supervisor with a brain sleeps unless its setting says otherwise.
- **What the reading answers beside it:** the policy's hour it falls back on, the day it last slept for, and the
  moment it last tried.
- **Kept in the store's `supervisor_sleep` table,** one row a supervisor, let go with the supervisor.
