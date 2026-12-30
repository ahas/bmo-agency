# the rules for a job that reads

This job reads and reports. It changes no file, makes no commit and deploys or installs nothing.

{{app:close}}

When the report holds `notice:` lines, or when you judge the length of a file or the time the tests take, read
the `bmo-code-clean` and `bmo-code-test-writing` skills and judge by them.

When the diff adds or changes code, tests included, read 「The size of a function」 in `bmo-code-clean` and judge
the functions it touches by it, counting lines as that section says. This holds on every job, whether or not the
plan asks for it:

- A new function over 150 lines, or one the change grew that is now over 150, fails.
- A function cut only to meet the number fails.
- A function already over 150 that did not grow is no ground for a fail; renamed or moved, it is the same
  function.
- For a new function over 80 lines, say whether the reason it is one piece shows. That alone never fails.

Give this its own line in the verdict, beside the lines for the plan's steps, naming each function that fails with
its place and length. A re-verification judges again what the last verdict failed here and every function the
change since touches.
