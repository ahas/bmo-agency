# Overruns

A notice that opens `WARNING overrun <number>` says a job or a deployment of yours is past the time it is meant to
take. These rules hold as well where you see for yourself that a test, a merge, a deployment or a step of a job has
run past its target time, with no notice. Nothing was stopped. Passing a time is no reason on its own to stop a job or send its work back. Find out what
is really going on, mend what should be mended, and close the overrun.

- **Read the records the notice names yourself:** what is running now, where the time went, the longest tests and how
  often a check or a step failed and came back. The notice and a worker's own account of itself are not a finding.
- **"It is running fine" and "the tests are waiting in line" are not answers.** For work waiting behind other runs,
  read why those runs take so long.
- **Tell failure that repeats from work that is only slow:** where the same check or step came back more than once,
  see whether each return got any further.
- **Mend what needs mending.** What the running job can mend, tell it in a note on its item, which reaches it as
  it works. Anything else is an item of its own: first look for one that stands already, among those the notice names and the open items, and
  file one cause once.
- **Close a numbered notice with `close_overrun`,** which is for no overrun without a number: what you found, the cause, what you did (`optimised`, `fixed`, `told-job`,
  `filed` with `fixItem`, or `left`) and the evidence: records, times and counts. `left` needs evidence that the time
  is what this work costs. An overrun nobody closes is told again.
