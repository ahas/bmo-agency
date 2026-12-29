---
name: bmo-drawing
description: Read before drawing or redrawing any picture, with any tool or model. It tells a specified subject, whose looks are already settled (a character, a real person, product, object or place, or something shown in a photo), from a free picture, and how to draw the first from references without inventing any part of it.
---

# Drawing a specified subject

## Which kind of picture is it

**A subject is specified when someone could lay the finished picture beside the real thing and say "this part is
wrong".** Its looks were settled before you drew.

- **Specified:** a character from a work or any other already designed character, a real person, a particular
  product or object, a real place, and whatever the person asking showed you in a picture of theirs.
- **Free:** a kind of thing only (some fox, some street) and a wholly original creation. Draw these straight
  away as you like; nothing below applies.
- **Mixed:** the rules below hold for the specified subject, and the rest of the picture is free. In "the robot
  from my comic walking down some street", the robot is specified and the street is not.
- **Unsure which it is:** ask the person.

## Gather references first

1. Settle the composition, then write down every part of the subject it will show: face, body, sides, back,
   small details, materials, colours.
2. Gather as many references as you can, and open them large enough to read the details.
3. Go down your list and confirm that each part is shown by at least one reference.

## Never fill a gap from imagination

A part no reference shows is a gap, even where you feel sure what it must look like. Search further for material
that shows it. Where there is none, either change the composition so the part does not appear, or tell the person
asking what you could not confirm. For a teapot whose underside no picture shows, draw it standing on a table,
not tipped over.

## Write the prompt from what you saw

Describe each part by the shape, material and colour seen in the references, not from memory or guesswork.

## A new style or pose keeps the looks

A request for another style or pose still keeps the subject's own proportions, the shape of each part, its
markings and its colours. Change only what the person asked to change about the looks themselves. A boxy robot
with one round eye, asked for in watercolour and sitting down, stays boxy with one round eye.

## Compare before you send

Open the result beside the references and go through your list part by part. Where a part differs, correct the
prompt or the references and draw again. A drawing tool's own check is not this comparison.

## With `bmo/paint`

Pass `subject` (or `subjects`) with `references: "required"`, and give the pictures you gathered as
`referenceSets` `images`. The tool's manual says which of them reach the model and what each argument takes.
