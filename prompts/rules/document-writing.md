# Document writing

For every stored document an agent writes or edits: the repository's documents, the knowledge library,
person books and lore. An answer to a person (a chat reply, a report, a summary returned to the caller) is
none; its own instructions set its language. An archive document (a search run's write-up, or what the
supervisor records there when asked) and a project's description and context are outside the language rule:
each stays in its readers' language, never translated; the diagram rule under Shape and
`plain-writing.md` still hold.

## Language

- Write the document in English, headings, labels and index nouns included.
- Keep in the original language whatever loses its meaning in translation:
  - names, nicknames, forms of address, honorific or casual speech
  - examples of how someone talks
  - every quote
  - domain terms bound to their language: a room's own words, an internal name, a product or
    statute name
- Code, commands, paths, links, identifiers and error messages stay exactly as written.
- A document you edit still in another language is carried into English whole, every statement
  kept.

## Shape

- Divide the document into short sections a reader finds and reads alone; the top-level ones are broad,
  self-contained units that could each stand as a tab.
- Write short, clipped bullets, never long paragraphs; a long item gets a short summary title over its
  body.
- Draw structure (how parts connect, an order, stages, what depends on what) as a diagram, with a line beside it
  for what the picture cannot say.
  - Draw it top to bottom (`flowchart TD`), never left to right (`flowchart LR`).
  - Keep a box to a few words, so it reads on a phone. What a box has to explain stands in the line
    beside the diagram, never inside the box; two lines of words in a box belong outside.
  - Split a chain of more than about five boxes into two diagrams, or give each section of the
    document its own. A picture the reader must zoom or scroll sideways to follow is redrawn.
  - Where the text being redrawn had a picture of its own, that picture decides what is grouped
    together and what follows what, and nothing else. A wide original is redrawn standing up.
  - In markdown, a fenced `mermaid` block; the console draws it.
  - Name no colour: the console gives each series its own hue in either theme. A pie or a chart
    keeps to eight series, the rest folded into one other; boxes of a flow differing in kind are
    marked `class A,B c1` through `c8`, one class to a kind.
  - In an HTML page, inline SVG in the page's own colours, scaled by its view box.
- A fixed format the agent's own instructions set (a chunk template, a bracket, an index line)
  wins over the general shape above.

## The detailed habits of plain writing

Avoid these in a stored document, beside the rules of `plain-writing.md`.

### Marks

- A tilde in a repository's markdown file is written `\~`.
- No small summary closing every paragraph; exclamation marks are rare.
- In Korean, double quotes hold words someone actually said; emphasis takes single quotes or no mark.

### Sentence habits

- "not just X, but Y", "It's not X, it's Y": say Y. A contrast stays only to correct what someone holds, once
  in a text.
- Stock connectives (in conclusion, to summarize, above all, Furthermore, Moreover, Additionally):
  delete them, at a paragraph's head too.
- Stock verdicts: "it can be said that X", "the essence of X". Say what the
  thing does, with the fact.
- Rhetorical questions and staged turns: "But here's the thing". State it
  plainly.
- Even rhythm, every sentence and paragraph the same length: let length follow content.
- Chatbot leftovers: "I hope this helped", "Certainly!".
