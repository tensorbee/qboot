# Wireframe conventions

Wireframe lines use only the widgets below. qboot draws the frame, puts the
screen name in the top border, draws the annotation gutter and writes the
legend. Write lines and annotations. Do not draw the frame yourself.

## Widget vocabulary

Copy the punctuation exactly, including spaces. Replace the sample words
`Button`, `Select`, `col`, `value` and `error` with the real label, column,
field or message.

- `[ Button ]`: button, drawn as an outlined pill. One space after `[` and one space before `]`.
- `[____]`: text input, drawn as an underlined field. The blank is underscores.
- `[x]`: checkbox.
- `( )`: radio, unselected. One space between the parentheses.
- `(o)`: radio, selected.
- `[ Select ▼]`: select. One space after `[`, one space before `▼`, no space before `]`.
- `|col|col|`: table columns. Column names between pipes, with no spaces, as in `|name|status|`.
- `{value}`: dynamic value. The word inside the braces is the field name, as in `{status}`.
- `!! error`: error. `!!`, a space, then a short message.
- `~~ empty ~~`: empty state. Write this marker as shown.

No lorem ipsum. Text that is not one of these widgets is a plain title or hint.
When a story has an error state or an empty state, draw those as separate
wireframes named `<screen>-error` and `<screen>-empty`.

## Annotation rules

Every widget that matters has an annotation. An annotation has:

- `id`: a short lowercase slug, starting with a letter.
- `line`: the 0-based index of the line it attaches to.
- `label`: at most 30 characters.
- `tags`: 1 to 4 tags.

qboot attaches an annotation to the right of its line, in the gutter, as
`◀ label  [tags]` (two spaces before `[tags]`).

If the gutter does not fit, qboot moves the annotations below the frame as a
numbered list and marks the line with a superscript `①②③…`. Do not put those
markers in the line text. qboot adds them when it renders.

Each tag is one of:

- `R-<LAYER>-NNN`, a requirement, such as `R-CON-005`.
- `A-<LAYER>-NNN`, an assumption, or `A-INTAKE-I11`.
- `ADR-NNNN`, a decision.
- `AC1`, an acceptance criterion. `AC` tags are for story wireframes only.
- `?Q-<LAYER>-NNN` or `?tmp:N`, an open question. See below.

`<LAYER>` is `VIS`, `ARC`, `CON`, `BLG` or `STY`. `NNN` is three digits.

## Size limits

- Each line is at most 74 characters, so the framed width is at most 78 characters (`[diagrams].file_width`).
- A screen has at least 3 lines and at most 30 lines.
- The screen name, drawn in the top border, is at most 40 characters.

## Open questions (`?Q`)

An open question is an unresolved item. Its id in `questions.toml` is
`Q-<LAYER>-NNN`. On a diagram, mark it with a `?` prefix: question `Q-VIS-009`
is the tag `?Q-VIS-009`.

A question this drawing introduces has no id yet. Tag the element `?tmp:N`
(`N` is 1 to 3 digits) and add a `new_questions` entry with the same key.
qboot replaces `?tmp:N` with a real `?Q-…` tag.

A rendered `?Q-…` tag is an open question. Its legend line ends with `◀ open`.
A diagram that still carries a `?Q-` tag has an open question.
