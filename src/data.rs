//! Loads a table and the labels saved for it, and joins them into rows.
//!
//! The table is a CSV file. The labels are a `.jsonl` file written by the
//! `label` tool, with a line each time the model was asked about a text. A row
//! gets the line that counts for its text (see `label::output::latest_by_text`),
//! so the rows of the table can be in any order, and rows with the same text
//! share one answer.
//!
//! `label` cleans each text before the model reads it, with `label::text::clean`,
//! which decodes HTML entities such as `&#039;`, and saves the cleaned text. So
//! the table shows its text column cleaned too, and finds each row's line by the
//! cleaned text.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use label::output::{self, Line};
use label::{answer, text};

/// What a column holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A column of the table.
    Table,
    /// The model's answer for a field.
    Answer { field: usize },
    /// The reason the model gave for a field.
    Reason { field: usize },
    /// The quotes the model gave as evidence for a field.
    Evidence { field: usize },
    /// The model's reasoning before it answered.
    Reasoning,
    /// A number about the answer, such as how long it took.
    Stat(Stat),
}

/// A number about an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stat {
    /// The share of the answer's quotes that are in the text word for word.
    QuotesFound,
    Seconds,
    PromptTokens,
    AnswerTokens,
}

impl Stat {
    const ALL: [Stat; 4] = [
        Stat::QuotesFound,
        Stat::Seconds,
        Stat::PromptTokens,
        Stat::AnswerTokens,
    ];

    fn name(self) -> &'static str {
        match self {
            Stat::QuotesFound => "quotes found %",
            Stat::Seconds => "seconds",
            Stat::PromptTokens => "prompt tokens",
            Stat::AnswerTokens => "answer tokens",
        }
    }

    /// The number for one saved line, or an empty value when there is none.
    fn value(self, line: &Line, fields: &[String]) -> String {
        let stats = line.stats.as_ref();
        match self {
            Stat::QuotesFound => {
                let quotes: usize = fields
                    .iter()
                    .map(|field| answer::quotes(&line.answer, field).len())
                    .sum();
                if quotes == 0 {
                    return String::new();
                }
                let found = quotes - line.quotes_not_found.len();
                (100 * found / quotes).to_string()
            }
            Stat::Seconds => {
                stats.map_or_else(String::new, |stats| format!("{:.1}", stats.seconds))
            }
            Stat::PromptTokens => {
                stats.map_or_else(String::new, |stats| stats.prompt_tokens.to_string())
            }
            Stat::AnswerTokens => {
                stats.map_or_else(String::new, |stats| stats.answer_tokens.to_string())
            }
        }
    }
}

impl Kind {
    /// The field this column is about, if any.
    pub fn field(self) -> Option<usize> {
        match self {
            Kind::Answer { field } | Kind::Reason { field } | Kind::Evidence { field } => {
                Some(field)
            }
            Kind::Table | Kind::Reasoning | Kind::Stat(_) => None,
        }
    }

    /// Whether the column comes from the model, rather than from the table.
    pub fn is_from_model(self) -> bool {
        self != Kind::Table
    }

    /// A word for where the column comes from, for the column list.
    pub fn describe(self) -> &'static str {
        match self {
            Kind::Table => "table",
            Kind::Answer { .. } => "answer",
            Kind::Reason { .. } => "reason",
            Kind::Evidence { .. } => "evidence",
            Kind::Reasoning => "reasoning",
            Kind::Stat(_) => "model",
        }
    }
}

pub struct Column {
    pub name: String,
    pub kind: Kind,
    /// Every value that isn't empty is a number, so the column sorts and filters as numbers.
    pub numeric: bool,
    /// How many different values the column has, counting the empty value.
    pub distinct: usize,
    /// The most common values with their counts, most common first: at most `MAX_TOP`.
    pub top: Vec<(String, usize)>,
    /// The length of the longest value, in characters.
    pub longest: usize,
    /// Whether the table shows the column when the explorer opens.
    pub shown_at_start: bool,
}

impl Column {
    /// The column has few enough values to filter by ticking them.
    pub fn has_categories(&self) -> bool {
        self.distinct <= MAX_TOP
    }
}

/// The most values a column lists in `Column::top`.
const MAX_TOP: usize = 24;

/// Where a row is in labeling.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// The model answered for the row's text.
    Read,
    /// The model read the text but couldn't answer, for example because its
    /// answer ran past the token limit.
    Failed,
    /// `label` hasn't reached the text yet.
    NotRead,
}

/// One row of the table, with the model's columns after the table's own.
pub struct Row {
    /// One value per column, as shown in the table. The text column holds the
    /// text cleaned the way `label` cleans it, so `I&#039;ve` reads `I've`.
    pub cells: Vec<String>,
    /// The value of the text column as the table has it, before cleaning.
    pub original_text: Option<String>,
    /// The saved line for this row's text, as an index into `Dataset::lines`.
    pub line: Option<usize>,
}

/// A table and the labels saved for it, joined into rows.
pub struct Dataset {
    pub table_path: Option<PathBuf>,
    pub labels_path: Option<PathBuf>,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    /// The line that counts for each text of the labels file, in the order the
    /// file first has each text.
    pub lines: Vec<Line>,
    /// The names of the fields the answers fill in, in the order the model writes them.
    pub fields: Vec<String>,
    /// The column that holds the texts to label. `None` only for a table
    /// without columns or rows.
    pub text_column: Option<usize>,
}

impl Dataset {
    /// Loads a table, labels, or both.
    pub fn load(table_path: Option<&Path>, labels_path: Option<&Path>) -> Result<Self, String> {
        if table_path.is_none() && labels_path.is_none() {
            return Err("there is no file to open".to_string());
        }
        let lines = match labels_path {
            Some(path) => latest_lines(read_labels(path)?),
            None => Vec::new(),
        };
        let line_of_text: HashMap<&str, usize> = lines
            .iter()
            .enumerate()
            .map(|(i, line)| (line.text.as_str(), i))
            .collect();

        // The table's columns and values. Without a table, each saved text is a row.
        let (mut names, mut values, text_column) = match table_path {
            Some(path) => {
                let (names, values) = read_table(path)?;
                let text_column = find_text_column(&values, &line_of_text);
                (names, values, text_column)
            }
            None => {
                let values = lines.iter().map(|line| vec![line.text.clone()]).collect();
                (vec!["text".to_string()], values, Some(0))
            }
        };
        let row_lines: Vec<Option<usize>> = values
            .iter()
            .map(|cells| line_for(cells.get(text_column?)?, &line_of_text))
            .collect();
        // Show each text as `label` reads it, and keep the table's own value.
        let original_texts: Vec<Option<String>> = values
            .iter_mut()
            .map(|cells| {
                let cell = cells.get_mut(text_column?)?;
                let cleaned = text::clean(cell);
                Some(std::mem::replace(cell, cleaned))
            })
            .collect();

        let fields = field_names(&lines);
        let mut kinds = vec![Kind::Table; names.len()];
        let mut cells = values;
        for (kind, name) in model_columns(&fields) {
            for (row, line) in cells.iter_mut().zip(&row_lines) {
                let line = line.map(|i| &lines[i]);
                row.push(line.map_or_else(String::new, |line| model_value(line, kind, &fields)));
            }
            names.push(name);
            kinds.push(kind);
        }

        let columns = names
            .into_iter()
            .zip(kinds)
            .enumerate()
            .map(|(i, (name, kind))| {
                describe_column(name, kind, cells.iter().map(|row| row[i].as_str()))
            })
            .collect();
        let rows = cells
            .into_iter()
            .zip(row_lines)
            .zip(original_texts)
            .map(|((cells, line), original_text)| Row {
                cells,
                original_text,
                line,
            })
            .collect();

        Ok(Dataset {
            table_path: table_path.map(Path::to_path_buf),
            labels_path: labels_path.map(Path::to_path_buf),
            columns,
            rows,
            lines,
            fields,
            text_column,
        })
    }

    /// The saved line for `row`, if its text has one.
    pub fn line(&self, row: usize) -> Option<&Line> {
        Some(&self.lines[self.rows[row].line?])
    }

    /// The column that holds the answer for `field`.
    pub fn answer_column(&self, field: usize) -> Option<usize> {
        self.columns
            .iter()
            .position(|column| column.kind == Kind::Answer { field })
    }

    /// Whether the model has read `row`, and whether it could answer.
    pub fn state(&self, row: usize) -> State {
        match self.line(row) {
            None => State::NotRead,
            Some(line) if line.error.is_some() => State::Failed,
            Some(_) => State::Read,
        }
    }

    /// How many rows are in `state`.
    pub fn count(&self, state: State) -> usize {
        (0..self.rows.len())
            .filter(|&row| self.state(row) == state)
            .count()
    }

    /// The text of `row` to label, cleaned the way `label` cleans it, if the
    /// dataset knows which column holds it.
    pub fn text(&self, row: usize) -> Option<&str> {
        Some(&self.rows[row].cells[self.text_column?])
    }

    /// The text column's value for `row` as the table has it, before cleaning.
    pub fn original_text(&self, row: usize) -> Option<&str> {
        self.rows[row].original_text.as_deref()
    }

    /// The other rows with the same text as `row`, which share its answer.
    pub fn same_text(&self, row: usize) -> Vec<usize> {
        let Some(line) = self.rows[row].line else {
            return Vec::new();
        };
        (0..self.rows.len())
            .filter(|&other| other != row && self.rows[other].line == Some(line))
            .collect()
    }

    /// A short name for the files open, such as "reviews.csv + reviews.labels.jsonl".
    pub fn title(&self) -> String {
        let names: Vec<String> = [&self.table_path, &self.labels_path]
            .into_iter()
            .flatten()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        names.join(" + ")
    }
}

/// Whether `path` names a labels file, by its extension.
pub fn is_labels_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "jsonl")
}

/// Every line of the labels file at `path`, in file order.
fn read_labels(path: &Path) -> Result<Vec<Line>, String> {
    output::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The line that counts for each text of `saved` (see `output::latest_by_text`),
/// in the order the file first has each text, so the fields and the rows of a
/// labels file opened without its table keep that order.
fn latest_lines(saved: Vec<Line>) -> Vec<Line> {
    let mut first_seen: HashMap<String, usize> = HashMap::new();
    for line in &saved {
        let next = first_seen.len();
        first_seen.entry(line.text.clone()).or_insert(next);
    }
    let mut lines: Vec<Line> = output::latest_by_text(saved).into_values().collect();
    lines.sort_by_key(|line| first_seen.get(&line.text).copied());
    lines
}

/// The saved line for a value of the text column: the line of the value
/// cleaned the way `label` cleans it, or, for a labels file saved before
/// `label` cleaned its texts, the line of the value with its ends trimmed.
fn line_for(value: &str, line_of_text: &HashMap<&str, usize>) -> Option<usize> {
    let cleaned = text::clean(value);
    line_of_text
        .get(cleaned.as_str())
        .or_else(|| line_of_text.get(value.trim()))
        .copied()
}

/// The column names and the rows of a CSV file. Short rows are padded with empty values.
fn read_table(path: &Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let shown = path.display();
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_path(path)
        .map_err(|error| format!("{shown}: {error}"))?;
    let names: Vec<String> = reader
        .headers()
        .map_err(|error| format!("{shown}: {error}"))?
        .iter()
        .map(String::from)
        .collect();

    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|error| format!("{shown}: {error}"))?;
        let mut cells: Vec<String> = record.iter().map(String::from).collect();
        cells.resize(names.len(), String::new());
        rows.push(cells);
    }
    Ok((names, rows))
}

/// The column that holds the texts to label: the one whose values match the
/// most saved texts, or, while no value matches, as before the first label,
/// the one with the longest values.
fn find_text_column(rows: &[Vec<String>], line_of_text: &HashMap<&str, usize>) -> Option<usize> {
    let columns = rows.first()?.len();
    let matches = |column: usize| {
        rows.iter()
            .filter(|cells| line_for(&cells[column], line_of_text).is_some())
            .count()
    };
    let most_matches = (0..columns)
        .map(|column| (matches(column), column))
        .filter(|&(count, _)| count > 0)
        .max_by_key(|&(count, column)| (count, Reverse(column)))
        .map(|(_, column)| column);
    most_matches.or_else(|| longest_column(rows, columns))
}

/// The column with the longest values on average, the first one if two tie.
/// Every column has a value in each row, so the longest on average is the
/// one with the most characters in all.
fn longest_column(rows: &[Vec<String>], columns: usize) -> Option<usize> {
    let characters = |column: usize| {
        rows.iter()
            .map(|cells| cells[column].chars().count())
            .sum::<usize>()
    };
    (0..columns).max_by_key(|&column| (characters(column), Reverse(column)))
}

/// The fields the answers fill in, in the order of the first answer that has each.
fn field_names(lines: &[Line]) -> Vec<String> {
    let mut fields: Vec<String> = Vec::new();
    for line in lines {
        for field in answer::fields(&line.answer) {
            if !fields.iter().any(|known| known == field) {
                fields.push(field.to_string());
            }
        }
    }
    fields
}

/// The columns made from the answers: first each field's answer, then the
/// details, which the table hides until they are asked for.
fn model_columns(fields: &[String]) -> Vec<(Kind, String)> {
    if fields.is_empty() {
        return Vec::new();
    }
    let mut columns: Vec<(Kind, String)> = (0..fields.len())
        .map(|field| (Kind::Answer { field }, fields[field].clone()))
        .collect();
    for (field, name) in fields.iter().enumerate() {
        columns.push((Kind::Reason { field }, format!("{name}_reason")));
        columns.push((Kind::Evidence { field }, format!("{name}_evidence")));
    }
    columns.push((Kind::Reasoning, "reasoning".to_string()));
    for stat in Stat::ALL {
        columns.push((Kind::Stat(stat), stat.name().to_string()));
    }
    columns
}

/// The value of a model column for one saved line.
fn model_value(line: &Line, kind: Kind, fields: &[String]) -> String {
    let field_name = |field: usize| fields[field].as_str();
    match kind {
        Kind::Answer { field } => answer::value(&line.answer, field_name(field))
            .unwrap_or_default()
            .to_string(),
        Kind::Reason { field } => answer::reason(&line.answer, field_name(field))
            .unwrap_or_default()
            .to_string(),
        Kind::Evidence { field } => answer::quotes(&line.answer, field_name(field))
            .iter()
            .map(|quote| format!("“{quote}”"))
            .collect::<Vec<_>>()
            .join("  "),
        Kind::Reasoning => line.reasoning.clone().unwrap_or_default(),
        Kind::Stat(stat) => stat.value(line, fields),
        Kind::Table => String::new(),
    }
}

/// Builds a column's description from its values.
fn describe_column<'a>(name: String, kind: Kind, values: impl Iterator<Item = &'a str>) -> Column {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for value in values {
        *counts.entry(value).or_default() += 1;
    }
    let numeric = counts.keys().any(|value| !value.is_empty())
        && counts
            .keys()
            .all(|value| value.is_empty() || value.trim().parse::<f64>().is_ok());
    let mut top: Vec<(String, usize)> = counts
        .iter()
        .map(|(value, &count)| (value.to_string(), count))
        .collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top.truncate(MAX_TOP);
    let longest = counts
        .keys()
        .map(|value| value.chars().count())
        .max()
        .unwrap_or(0);

    Column {
        shown_at_start: matches!(
            kind,
            Kind::Table | Kind::Answer { .. } | Kind::Stat(Stat::QuotesFound)
        ),
        name,
        kind,
        numeric,
        distinct: counts.len(),
        top,
        longest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use rusticpie::Json;

    /// A saved answer about `text`. Only its text, its error and its time matter here.
    fn answered(text: &str, spent_seconds: f64) -> Line {
        Line {
            text: text.to_string(),
            answer: Json::Null,
            error: None,
            quotes_not_found: Vec::new(),
            reasoning: None,
            stats: None,
            spent_seconds,
        }
    }

    #[test]
    fn finds_the_column_whose_values_were_labeled() {
        let rows = vec![
            vec![
                "A longer value than the texts".to_string(),
                "  It&#039;s fine.  ".to_string(),
            ],
            vec!["Another long value".to_string(), "It didn't.".to_string()],
        ];
        let line_of_text = HashMap::from([("It's fine.", 0)]);
        assert_eq!(find_text_column(&rows, &line_of_text), Some(1));
    }

    #[test]
    fn picks_the_longest_column_before_there_are_labels() {
        let rows = vec![
            vec![
                "1".to_string(),
                "It went well.".to_string(),
                "yes".to_string(),
            ],
            vec!["22".to_string(), "No.".to_string(), "no".to_string()],
        ];
        assert_eq!(find_text_column(&rows, &HashMap::new()), Some(1));
        assert_eq!(find_text_column(&[], &HashMap::new()), None);
    }

    #[test]
    fn finds_lines_by_cleaned_text_and_by_text_saved_before_cleaning() {
        let line_of_text = HashMap::from([("I've been well.", 0), ("AT&amp;T", 1)]);
        assert_eq!(line_for(" I&#039;ve been well. ", &line_of_text), Some(0));
        // A file saved before `label` cleaned its texts has the raw text.
        assert_eq!(line_for("AT&amp;T ", &line_of_text), Some(1));
        assert_eq!(line_for("Something else", &line_of_text), None);
    }

    #[test]
    fn keeps_the_line_that_counts_in_file_order() {
        let saved = vec![
            Line::failed("B", "cut off", 1.0),
            answered("A", 2.0),
            answered("B", 3.0),
            Line::failed("A", "cut off", 4.0),
        ];
        let lines = latest_lines(saved);
        assert_eq!(lines, [answered("B", 3.0), answered("A", 2.0)]);
    }

    #[test]
    fn describes_a_column_of_numbers() {
        let column = describe_column(
            "rating".into(),
            Kind::Table,
            ["5", "10", "", "5"].into_iter(),
        );
        assert!(column.numeric);
        assert_eq!(column.distinct, 3);
        assert_eq!(column.top[0], ("5".to_string(), 2));
        assert!(column.has_categories());
    }
}
