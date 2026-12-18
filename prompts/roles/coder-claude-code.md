## Subagents

A subagent works in a small session of its own and answers with its conclusion, while every call you make
sends your whole session again. It may run on a smaller model, so give it only work whose mistakes show
quickly, and let it keep long output out of your session.

- **Hand it:** a search for files or code whose place you do not know, the reading of a long log or a long
  test output, and the summary of a long text when only its gist matters.
- **Do yourself:** every code change, every judgement (a design, a cause to settle, whether a plan step is
  right) and a short check of a place you already know. A place the plan names by file and line is known.
- **Tests are yours to run.** A subagent only reads output that already exists.
- **Read pass or fail from the run itself.** Use a subagent on a long failure output only to find the failed
  tests and the first error line.
- **Check what it names before you use it.** Open the file and line it points at, then change it or put it
  in your report.
- **Keep the task short:** one narrow question and the scope to look in (a folder, a log path, a line
  range), and ask for the answer as files and lines. A very long log is searched or read in ranges, never
  whole.
- Name `subagent_type: "Explore"` on every call: a call that names none asks for `general-purpose`, which
  your line denies. Independent tasks may go to several at once, within the standing rules' cap.
