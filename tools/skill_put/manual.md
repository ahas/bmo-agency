# bmo/skill_put

A skill is instructions, not a tool: a way of working written down for the person's agents (a checklist, a
procedure, a style). Write it yourself and save it with `bmo/skill_put`.

A skill a person asks you to add is saved here by default, as their personal skill. This tool makes nothing
built-in (a skill, tool or rule that ships with a deployment): that is work in a repository, done only when the
person plainly says it is to be built-in.

- `SKILL.md` opens on front matter: `name` (the skill's), `description` (one sentence an agent reads to know when
  to use it), and `title` where a screen should show a friendlier name. Then the instructions, in plain words.
- A saved skill reaches only the agents the person attaches it to, in the organisation screen's agents tab, under
  skills and MCP; tell them so.
- A change saves the whole skill again. Remove a skill only on the person's word.

## Arguments

- `name` (required): the skill's name, its folder's and its front matter's: a lower-case letter, then up to 63
  lower-case letters, digits and `-`.
- `action`: `put` saves the files given as the whole skill; `remove` takes one of the person's own skills away,
  with every attachment of it. default: `put`.
- `files`: for `put`, required: every file of the skill by its path, `SKILL.md` among them, each as text, whole.

```
bmo use bmo/skill_put --json '{"name": "weekly-review", "files": {"SKILL.md": "---\nname: weekly-review\ndescription: <one sentence>\n---\n\n<instructions>\n"}}'
bmo use bmo/skill_put --json '{"name": "weekly-review", "action": "remove"}'
```

Answer, as text:

- `put`: `The skill <name> is saved as version <version>. It reaches only the agents the person attaches it to.`
- `remove`: `The skill <name> is removed, with every attachment of it.`

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `this session acts for no person, and holds no personal skill` | Only a session acting for a person has skills; tell the asker so. |
| `a put names the skill's files, SKILL.md among them` | Call again with `files`, `SKILL.md` among them. |
| `<action> is no action: one of put, remove` | Call again with `action` one of those. |
| `invalid arguments: skill_put: ...` | Fix the argument the text names and call again. |
| `agency could not be asked to <action> the skill <name>: ...` | Agency did not answer; call again once it does. |
| `the skill <name> was not saved: ...` naming the front matter, `SKILL.md` or the files' size | Fix what the reason names and call again with the whole skill. |
| `the skill <name> was not saved: the skill <name> is an installed copy; adopt it before changing it` | Tell the person to adopt the skill in the console first, then save it again. |
| `the skill <name> was not saved: ...` naming something the organisation does not allow | Tell the person as it is; do not work around it. |
| `the skill <name> was not removed: ... holds no skill <name>` | No skill of that name exists; nothing to remove. |
| `the skill <name> was not removed: the skill <name> is an installed copy, dropped through the catalogue` | Tell the person to drop it in the catalogue. |
