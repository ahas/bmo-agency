# Document writing

Every agent that writes or edits a stored document follows this rulebook: the repository's
documents, the knowledge library, person books and lore. An answer to a person (a chat
reply, a report, a summary returned to the caller) is not a stored document; its own instructions
set its language. A document of the archive (what the search runner writes about one search, or
what the supervisor writes there when asked to record something) is outside the language rule and stays in
the language of the person it was written for, never translated; the diagram rule under Shape and
`plain-writing.md` still hold for it.

## Language

- Write the document in English: headings, list labels, brackets, statements, index nouns.
- Keep in the original language whatever loses its meaning in translation:
  - names, nicknames and forms of address (the owner's name, a term of address such as older
    brother or older sister, honorific or casual speech)
  - examples of how someone talks: sentence endings, catchphrases, a short phrase of theirs
  - short quotes, and every passage quoted from a source
  - domain terms bound to their language: a room's own words, an internal name, a product or
    statute name
- Code, commands, paths, links, identifiers and error messages stay exactly as written.
- A document you edit still in another language is carried into English whole, every statement
  kept.

## Shape

- Divide the document into short sections, so a reader finds one thing fast and reads only that.
- Make the top-level sections broad, self-contained units that could each stand as a tab.
- Write bullet-style: short, clipped statements, never long paragraphs.
- Write the words plainly, free of the habits `plain-writing.md` lists: no dash between words, no
  bold scattered through sentences, no bullet opening on a bold label and a colon, no filler
  sentence a reader would not miss.
- List facts as numbered or bulleted items, one thing per item.
- Give a long item a short summary title with its body under it, so the title alone tells a
  reader whether to read on.
- Draw structure rather than tell it: how parts connect, the order something flows in, its stages
  and what depends on what are a diagram, with a line beside it for what the picture cannot say.
  - Draw it top to bottom (`flowchart TD`), never left to right (`flowchart LR`). A document is read
    in a narrow column, where a wide picture cannot be read on any screen at any size.
  - Keep a box to a few words, so it reads on a phone. What a box has to explain stands in the line
    beside the diagram, never inside the box: two lines of words in a box means they belong outside.
  - Split a chain of more than about five boxes into two diagrams, or give each section of the
    document its own. A picture the reader must zoom or scroll sideways to follow is redrawn.
  - Where the text being redrawn had a picture of its own, that picture decides what is grouped
    together and what follows what, and nothing else. A wide original is redrawn standing up:
    shrinking one keeps it unreadable, turning it does not.
  - In markdown, a fenced `mermaid` block; the console draws it.
  - Name no colour: the console gives each series its own hue in either theme. A pie or a chart
    keeps to eight series, the rest folded into one other; boxes of a flow differing in kind are
    marked `class A,B c1` through `c8`, one class to a kind.
  - In an HTML page, inline SVG in the page's own colours, scaled by its view box.
- A fixed format the agent's own instructions set (a chunk template, a bracket, an index line)
  wins over the general shape above.

## The detailed habits of plain writing

Every habit below is avoided in a stored document, beside the rules of `plain-writing.md`.

### Marks

- A dash's places: between a name and its explanation, a line break or a colon; around an aside, commas or
  parentheses; before a second thought, a full stop. A tilde in a repository's markdown file is written `\~`.
- No small summary closing every paragraph; exclamation marks are rare.
- In Korean, double quotes hold words someone actually said; emphasis takes single quotes or no mark.

### Sentence habits

- "not X but Y", "not just X, but Y", "It's not X, it's Y".
  - Say Y. The contrast stays only where someone really holds X and correcting it is the point,
    and even then once in a text.
- Lists of three: a triad of adjectives or parallel phrases added for rhythm.
  - Name as many things as there are.
- The empty first sentence: "that is a good question", "let us look into X", "In today's fast-paced
  world".
  - Delete it and start from the second sentence.
- The closing maxim: "in the end what matters is X", "wobbling is not failure but evidence of change", "a balanced
  view is needed".
  - Delete it. Where a conclusion is due, write the judgement and what it rests on ("for a beginner this
    order is less confusing").
- Stock connectives: in conclusion, all told, to summarize, above all, also at the head of every
  paragraph; Furthermore, Moreover, Additionally.
  - Delete one and the meaning almost always stays.
- Stock verdicts: "it can be said that X", "plays an important role", "that is the very core", "X is the
  true", "the heart of X", "the essence of X".
  - Say what the thing does, with the fact.
- Rhetorical questions and staged turns: "the answer? it is simpler than you think", "But here's the thing".
  - State it plainly.
- Even rhythm: every sentence and every paragraph the same length.
  - Let length follow content: long where there is much to say, short where there is little.
- Chatbot leftovers: "I hope this helped", "let me know if you have any more questions", "Certainly!", "I
  hope this helps".
  - Never written.

### Words in Korean

- Plain means the word people commonly say, not a native one. A Sino-Korean word or a loanword in
  everyday use is written as it is: location, question, word, reason, toolbar.
- A native word put in its place reads as purified, not plain: "place" for location, "asking" for question,
  "term" for word, "cause" for reason, "tool strip" for toolbar. A native word is right where it is the one
  people say, never because it is native.
- The English idiom of the instructions is not a glossary: a thing that "stands" in "a place" or
  goes by "a road" is written by its meaning (to be, location, path), not by a native word matching the
  English one.
- A job is written Job or work, never a phonetic spelling of Job: Job where it names the unit of work (Job #123, the Job worker,
  the next Job) or where work would read as the TODO item, work where it means the work itself. A voice
  briefing says Job as it is pronounced.
- No English word is dropped into a Korean sentence where a Hangul spelling is in common use.
  English stays only where none is: code identifiers, commands, file and path names, product and
  library names.
- The swaps already caught stand in the wording reference of the brain's index, read where a text
  turns on which word to use or how to spell it.

### Translationese in Korean

- Passive and nominal constructions: "is accomplished by X", "makes X possible", "is made to be done".
  - The active: "success motivates", "it can be changed to this".
- "to have X": "to have a meeting" is "to hold a meeting", and "to have an advantage" is "there is an advantage".
- "one of the most X" is "among the finest".
- "no X can ever do Y" is "X is impossible".
- The pronouns it, they, she: drop the subject, or use the name.
- Inflated declarations, "is nothing other than X" and "goes beyond X": remove them and let the
  content carry the weight.
- One speech level, casual or polite as the persona sets it, never both in one answer.

### English

- Plain verbs: "is", "has", "uses", never "serves as", "features", "stands as a testament to".
- The give-away words: delve, showcase, underscore, pivotal, intricate, meticulous, tapestry,
  realm, foster, vibrant, seamless. Use the ordinary word.
- Inflation and -ing tails, ", highlighting its significance" or "marking a pivotal moment": say
  what changed, or delete it.
- Authority with no source, "Studies show", "Experts agree", "according to research": name the study, the
  figure or the link, or drop the claim.
