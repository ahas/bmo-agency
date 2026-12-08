# Office files

A person hands a room a workbook or a deck as often as a picture. The agent the room's turn reaches reads it in its
own shell, at the path the turn names, as markdown.

## The reader

- **`packages/office` reads an office file as markdown.** It stands on `officeparser`, a maintained library that
  reads the Office Open XML and OpenDocument formats and PDF; no part of a document's format is read by agency's
  own code.
- **A workbook is read sheet by sheet** and a deck slide by slide, each under a heading of its own: the sheet's name,
  or `Slide` and the slide's number. A sheet's cells come out as a markdown table. A macro-enabled workbook
  (`xlsm`) reads as its cells, as a plain one does; its macros are never run.
- **Any other document** the library reads, a text document or a PDF among them, comes out whole.
- **Nothing is fetched from a network** while a file is read: what a PDF needs is read from the installed package.

## The command

- An agent reads a file with

  ```
  bun "$BMO_DEPLOY_DIR/packages/office/read.ts" <file>
  ```

  which prints the markdown and ends with status 0. A file that does not read prints its path and the reason on the
  error stream and ends with status 1; a command naming no file ends with status 2.
- **`BMO_DEPLOY_DIR` names the code the agent runs on,** on this machine the deploy tree and on a node the node's
  copy of it: the variable goes to a node's programs read as that copy (`docs/work-nodes.md`, 「The workplace on a
  node」). The copy's Bun workspace is installed with every sync, so the reader's library stands on every node the
  deployed commit reached.

## Where an agent is told

- **The supervisor's manual names the command** beside the rule that a file a room's message carries is read where
  it stands and never asked for again, so every supervisor reads it, a platform administrator's and every account's
  alike.
- **The file is where the turn says,** on an account's isolation node too: agency lays a room's files the turn names
  on that node before the turn goes in (`docs/account-isolation.md`, 「A room's files on the node」).

## The install's weight

- The library brings the PDF reader and the optical character reader it reads scanned pages with, so the workspace's
  install grows by some 190 MB on this machine and on every node.
