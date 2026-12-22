---
name: "bmo-closing-a-job"
bundle: worker
version: "1.5.0"
description: "How a job ends: the design sweep of a screen it changed, the commit and the close, the item marked done or held, what a 미결 strand may carry and what the report says of work beyond the item, checking the work by machine instead of asking the owner, and the three-part report. Use before the first commit of a job's change, and again before writing its report."
---

# Closing a job

## A screen the job changed

Where the job changed a screen, load `bmo-ux-design-rules` again at the end, sweep each screen you touched on
the running screen, fix what the sweep finds in the same pass, and write the sweep under Checked. The sweep is
one look at a wide width and a phone's width and leaves no test; the design rules say the rest.

## Closing the change

- Every work send ends with each change it made committed in the checkout it stands in (commits and reasons in
  English), never pushed onto main, and its report names the commits. Before the commit, run the static check
  and the tests your change touched.
- Only a commit merges. A pass over files no commit took is not taken: the review sends the work back, and no
  later send commits it for you. A job that ends holding no commit outside main merges nothing.
- The close is a send the review hands you once the work passed, and only for commits that stand outside main; a
  close asked earlier is refused. Finish the stage under way, report it, and ask nobody for leave.
- On that send, commit nothing new: run the document reload for any document a chat session relies on, then close
  the way the repository's documents give the command, naming every checkout the change spans. The close checks
  the change, pushes onto main and leaves the item waiting for the batch deployment; it runs no suite. A commit
  made after the review permitted one goes back to review.
- You never deploy; the report names the commit handed over. A batch deployment that fails sends the item back to
  be mended.
- A stage the plan marks as live is handed to you once the commits are live; a check that needs the live
  system and has no such stage is named under what you did not confirm.

## Saying the work is done

- Once nothing of a send's work is left but what comes after it, run `bmo job done` as the send's words say.
- Work left that you can do yourself is done first. Work left that only the supervisor's decision unblocks is said
  with `bmo job done --blocked '<what blocks it and the answer needed>'`, after committing what you did: the
  question goes to the supervisor, the job waits, and the answer comes back to this session. It is not a sending
  back.
- Anything else left leaves the word unsaid, and the report says what and why.

## Marking the item

- Done only once its work is finished and its tests passed:
  `bmo todo --done <id> --report '<how the work was done>' --unfinished '<what it left behind>'`.
- An item the owner wound down or stopped (its added words open with [멈춤 요청]; it reads 재개 대기 or 중지) is
  never closed: `bmo job stop-here <id> --report '<what is finished and where the next run picks up>'`.
- Told in words to stop short: `bmo job stop-here <id> --report '<…>'`, the reason for stopping written in that
  report, in its language. It moves no state; holding the item is the supervisor's. A work order's further work is
  a step of the same order: `bmo work-order --todo <id> --add '<title>' --instruction '<instruction>'`. A job
  never takes a hold off.
- `--report` is the same account as your answer, in its language and whole, the reason for stopping included;
  `--unfinished` is in that language too, and the strand marks below stay as written.

## What a 미결 may carry

- `--unfinished` is only for what this job's hands could not reach. Closing without it is the ordinary ending;
  it is never a record of what you did not do or a check you did not make.
- A strand that only the supervisor's decision unblocks, without which the step is not done, is not left for the
  report: say it with `bmo job done --blocked` («Saying the work is done»).
- Number the strands, one to a line, each opened with `감독자 몫:` (host work no repository's service owns — a
  machine or OS setting, a mount, a backup, the router — with its exact steps, which the supervisor does) or
  `요청자 몫:` (the one thing only the person who asked holds, from the trailer's list). A strand with neither
  mark, or a `요청자 몫:` that reads as host
  work, is refused.
- An improvement is never a strand: make it. Work a repository's own domain covers is done here or said in the
  report's Left part as a fact.

## Work beyond the item

- What the work needs to be right — a defect on your code path, a failure your change leaves reachable, a name
  left inconsistent, the same fix in the next file — is done inside this job.
- No job raises a row. What is genuinely separate is said once in Left as a fact: what is broken or missing,
  and where. Left never proposes, suggests or defers an improvement; the closing refuses one that does.

## Before you answer

- Collect everything you started (a Workflow, a subagent, a unit you watch) and stop every helper you raised,
  a dev server above all.
- Work still running in the background is waited for by ending the send; its notice wakes you and the report
  follows. A report saying something is still going is refused.

## Checking the work

- Verifying your work is yours: check it here by the browser, the shell, a script or a real run, never by
  asking the owner to press or look. A real send goes only into the room the item names, and carries only
  what the job made for the check.
- A screen is checked in that same look, not a second round, by values read off it — its accessibility snapshot
  and measurements in the page — never by reading a screenshot. Where a picture is wanted, take the checkout's
  bounded shot at the needed width.
- Nothing a check could settle is reported unchecked: sudo, a package, a documented login, the real path, the
  code, the maker's issues all count. Only what no job can reach now is named, with why.
- Measuring, tuning or researching what the lab runs follows `bmo-tools-researching-and-benching` from its
  first step.

## Filing a row

Only where the owner's own word asks for that row:
`bmo todo --add --title '<제목>' --judgement '<무엇이고 왜 남았고 무엇을 하자는 것인지>' [--from-todo <id>:<미결 번호>]
--raised-by <네 항목 id> [--repository <저장소 이름>]`. The title and the 판단 are Korean, listed in numbered lines.

## The report

The report is the one the standing rules' 「Language」 and the trailer set: written in the language of the
person who asked, as the item's goal names it (English where it names none), to the supervisor, never in its
voice and never addressed to the owner. It opens on the summary with nothing before it, and has three parts
separated by blank lines:

1. The summary: two or three sentences on what the job did, the result first in the asker's words, the item
   named as `Job#N` with its title; a document filed in the 아카이브 comes first as its link.
2. The detail: paragraphs headed Fixed, Checked, Left, Blocked, each listing in numbered lines. Checked holds
   values and outcomes; Left holds only facts the next reader needs and what no job can reach now.
3. The conclusion: one line of counts joined with · dots, under 200 characters.

    Job#59 Job report shape fixed: the worker's instructions now set the three paragraphs.

    Fixed
    1. Added the three-paragraph shape and an example to the worker's instructions.

    Checked
    1. Ran the typecheck and the repository's whole test suite: 600 passed.

    1 done · 0 left · 600 tests passed · 4 documents changed

A job that could not do its work still reports in this shape.

An investigation reports its plan in this shape's place: the summary; one paragraph headed Plan holding the to-do
list numbered in the order the coder carries it out, each step with what changes, where, its ground and the test
that shows it holds, one Plan paragraph for each part where the work is divided; Blocked for what could not be
confirmed, with why; and the line of counts. It has no Left, since nothing is handed on to find out.
