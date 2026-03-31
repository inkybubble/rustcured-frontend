# explorer

A desktop app that shows a CSV table next to the answers that the `label` tool
saved for it: each field's answer, the model's reason, and where its quotes are
in the text. It can also run `label` itself.

```
cargo run --release -- table.csv labels.jsonl
```

Give the table, the labels, or both, in any order. A `.jsonl` file is taken as
the labels. You can also drop files on the window.

## Requirements

- Rust 1.94. `rust-toolchain.toml` pins 1.94.0 for rustup.
- `../rustcured-output` and `../rusticpie`, whose `label` and `rusticpie` crates
  the app uses.
- To label from the explorer: LM Studio 0.4 or newer, and its `lms` command.

## Screenshots

![The table](docs/screenshots/table.png)
![Why an answer was given](docs/screenshots/why-tooltip.png)
![The inspector](docs/screenshots/record.png)

All features: [docs/screenshots](docs/screenshots/README.md).

## The window

- **Table.** The CSV's columns, then the model's answer to each field as a
  colored chip. A row gets the answer whose text matches its text column,
  after the cleaning `label` does, so rows with the same text share one answer.
- **Read marks.** A blue dot (answered), red ring (failed) or gray ring (not
  read yet) starts each row. The toolbar counts and filters them. The explorer
  reloads the labels file when it changes, so you can watch a `label` run.
- **Why.** Hover over an answer to see the model's reason and its quotes. Each
  quote is tagged `exact` (in the text word for word), `close` (found once
  case, spacing, end punctuation, "..." and HTML entities are ignored) or
  `missing`. Each field has its own color, which marks its quotes in the text.
- **Sort and filter.** Click a column's name to sort it. Its funnel filters by
  text, range or value, and can keep the column at the left. Right-click a cell
  to copy it, or to keep or hide the rows with its value. "Filter rows"
  searches every column. "Columns by name" shows the columns whose names match.
- **Values** (left sidebar). The columns with few values, and a count for each
  value. Click a value to show only its rows. ⌘-click adds or removes one.
- **Inspector** (right). Click a cell to open its row. **Record** shows the
  row's fields, answers first. Click a field to see why it has its value, then
  the raw value, the text with all quotes marked, or the saved line as JSON.
  **Columns** lists every column: tick one to show it. **Find** searches every
  row, shown or not.

## Labeling

The panel at the top of the left sidebar runs the same code as `label`, on its
own thread. Pick the job (at first, the one named like the table's file), the
model, and how many texts to ask about at a time.

- **Continue**: every row without an answer, failed rows included.
- **Label chosen**: the rows chosen with ⌘-click or Shift-click, if unanswered.
- **Label this row**, in the inspector: the row shown.
- **More**: **Start over…** deletes the labels file and labels every row again.
  **Delete answers…** only deletes it. Both ask first.
- **Stop**: ends the run once the answers in progress are saved.

Answers go to the open labels file, or else to `<table>.labels.jsonl` next to
the table. The run starts LM Studio's server and loads the model if needed.

## Keys

| Key | Does                       |
|-----|----------------------------|
| ⌘F  | filter rows                |
| ⌘I  | show or hide the inspector |
| ⌘B  | show or hide the sidebar   |
| ↑ ↓ | the previous or next row   |
| Esc | clear the selection        |

## Development

`cargo test` runs the tests. With `EXPLORER_TABLE`, `EXPLORER_LABELS` and
`EXPLORER_SHOTS` set, `cargo test screenshots -- --ignored` saves the screenshots
into the `EXPLORER_SHOTS` folder. The ones in `docs/screenshots` use the
job-postings example.

## License

MIT, copyright 2026 inkybubble. See [LICENSE](LICENSE). The colors are GitHub
Primer's dark theme, from `@primer/primitives` 11.6.0 under the MIT license:
see [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES).
