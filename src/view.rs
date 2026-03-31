//! Which rows and columns the table shows, and in what order.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::data::{Dataset, State};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Ascending,
    Descending,
}

/// Rows by whether the model has read them yet, that is, labeled them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReadFilter {
    #[default]
    All,
    Read,
    Failed,
    Unread,
}

/// What to keep of one column.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Filter {
    /// Keep rows whose value contains this, ignoring case.
    pub contains: String,
    /// Values to leave out, for columns with few distinct values.
    pub excluded: BTreeSet<String>,
    /// Bounds for number columns, as typed. Empty means no bound.
    pub min: String,
    pub max: String,
}

impl Filter {
    /// Shows only the rows whose value is `value`, out of `values`. If it was
    /// already the only one shown, shows them all again.
    pub fn show_only(&mut self, value: &str, values: &[(String, usize)]) {
        let only_this = values
            .iter()
            .all(|(other, _)| (other == value) != self.excluded.contains(other));
        if only_this {
            self.excluded.clear();
        } else {
            self.excluded = values
                .iter()
                .map(|(other, _)| other.clone())
                .filter(|other| other != value)
                .collect();
        }
    }

    /// Shows or hides the rows whose value is `value`, and leaves the others as they are.
    pub fn toggle(&mut self, value: &str) {
        if !self.excluded.remove(value) {
            self.excluded.insert(value.to_string());
        }
    }

    pub fn is_active(&self) -> bool {
        !self.contains.trim().is_empty()
            || !self.excluded.is_empty()
            || !self.min.trim().is_empty()
            || !self.max.trim().is_empty()
    }

    /// Whether a row with `value` in this column stays.
    fn keeps(&self, value: &str) -> bool {
        if self.excluded.contains(value) {
            return false;
        }
        let contains = self.contains.trim();
        if !contains.is_empty() && !contains_ignoring_case(value, contains) {
            return false;
        }
        let number = value.trim().parse::<f64>().ok();
        let above_min = bound(&self.min).is_none_or(|min| number.is_some_and(|n| n >= min));
        let below_max = bound(&self.max).is_none_or(|max| number.is_some_and(|n| n <= max));
        above_min && below_max
    }
}

/// Everything that decides which rows show and in what order.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Query {
    /// Keep rows with this in any column, ignoring case.
    pub search: String,
    pub read: ReadFilter,
    /// One filter per column of the dataset.
    pub filters: Vec<Filter>,
    pub sort: Option<(usize, Order)>,
}

pub struct View {
    pub query: Query,
    /// Whether each column is shown, as ticked in the column list.
    pub shown: Vec<bool>,
    /// Show only the columns whose names contain this, ignoring case.
    pub column_search: String,
    /// The columns kept at the left of the table when it scrolls sideways.
    pub frozen: BTreeSet<usize>,
    pub rows: RowCache,
}

impl View {
    pub fn new(data: &Dataset) -> Self {
        View {
            query: Query {
                filters: vec![Filter::default(); data.columns.len()],
                ..Query::default()
            },
            shown: data
                .columns
                .iter()
                .map(|column| column.shown_at_start)
                .collect(),
            column_search: String::new(),
            frozen: BTreeSet::new(),
            rows: RowCache::default(),
        }
    }

    /// The columns to show, in order: ticked, and matching the column search.
    pub fn columns(&self, data: &Dataset) -> Vec<usize> {
        let search = self.column_search.trim();
        (0..data.columns.len())
            .filter(|&column| self.shown[column])
            .filter(|&column| {
                search.is_empty() || contains_ignoring_case(&data.columns[column].name, search)
            })
            .collect()
    }

    /// How many column filters are on.
    pub fn active_filters(&self) -> usize {
        self.query
            .filters
            .iter()
            .filter(|filter| filter.is_active())
            .count()
    }

    pub fn clear_filters(&mut self) {
        self.query.search.clear();
        self.query.read = ReadFilter::All;
        for filter in &mut self.query.filters {
            *filter = Filter::default();
        }
    }
}

/// The rows a query keeps, worked out again only when the query changes.
#[derive(Default)]
pub struct RowCache {
    rows: Vec<usize>,
    computed_for: Option<Query>,
}

impl RowCache {
    /// The rows that pass `query`, in its order.
    pub fn get(&mut self, data: &Dataset, query: &Query) -> &[usize] {
        if self.computed_for.as_ref() != Some(query) {
            self.rows = rows_for(data, query);
            self.computed_for = Some(query.clone());
        }
        &self.rows
    }

    /// Forgets the rows, for when the dataset changes under the same query.
    pub fn clear(&mut self) {
        self.computed_for = None;
    }

    /// How many rows the last query kept.
    pub fn shown(&self) -> usize {
        self.rows.len()
    }
}

fn rows_for(data: &Dataset, query: &Query) -> Vec<usize> {
    let search = query.search.trim();
    let mut rows: Vec<usize> = (0..data.rows.len())
        .filter(|&index| {
            let row = &data.rows[index];
            let read = match query.read {
                ReadFilter::All => true,
                ReadFilter::Read => data.state(index) == State::Read,
                ReadFilter::Failed => data.state(index) == State::Failed,
                ReadFilter::Unread => data.state(index) == State::NotRead,
            };
            read && (search.is_empty()
                || row
                    .cells
                    .iter()
                    .any(|cell| contains_ignoring_case(cell, search)))
                && query
                    .filters
                    .iter()
                    .zip(&row.cells)
                    .all(|(filter, cell)| filter.keeps(cell))
        })
        .collect();

    if let Some((column, order)) = query.sort {
        let numeric = data.columns[column].numeric;
        // A stable sort, so rows with equal values keep their order in the table.
        rows.sort_by(|&a, &b| {
            compare(
                &data.rows[a].cells[column],
                &data.rows[b].cells[column],
                numeric,
                order,
            )
        });
    }
    rows
}

/// Compares two values for sorting. Empty values go last in either order.
fn compare(a: &str, b: &str, numeric: bool, order: Order) -> Ordering {
    match (a.trim().is_empty(), b.trim().is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            let ascending = if numeric {
                let number = |value: &str| value.trim().parse::<f64>().unwrap_or(f64::NAN);
                number(a).total_cmp(&number(b))
            } else {
                let lower = |value: &str| {
                    value
                        .chars()
                        .flat_map(char::to_lowercase)
                        .collect::<String>()
                };
                lower(a).cmp(&lower(b))
            };
            match order {
                Order::Ascending => ascending,
                Order::Descending => ascending.reverse(),
            }
        }
    }
}

/// A bound typed in a range filter, or `None` when it is empty or not a number.
fn bound(text: &str) -> Option<f64> {
    text.trim().parse().ok()
}

pub fn contains_ignoring_case(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_keeps_matching_values() {
        let filter = Filter {
            contains: "VALUE".into(),
            ..Filter::default()
        };
        assert!(filter.keeps("poor value"));
        assert!(!filter.keeps("fair"));

        let range = Filter {
            min: "5".into(),
            max: " 7 ".into(),
            ..Filter::default()
        };
        assert!(range.keeps("6"));
        assert!(!range.keeps("8"));
        assert!(!range.keeps(""));

        let excluded = Filter {
            excluded: BTreeSet::from(["no".to_string()]),
            ..Filter::default()
        };
        assert!(!excluded.keeps("no"));
        assert!(excluded.keeps("yes"));
    }

    #[test]
    fn showing_only_one_value_and_back() {
        let values = [("yes".to_string(), 3), ("no".to_string(), 5)];
        let mut filter = Filter::default();
        filter.show_only("yes", &values);
        assert!(filter.keeps("yes") && !filter.keeps("no"));
        filter.toggle("no");
        assert!(filter.keeps("yes") && filter.keeps("no"));
        filter.show_only("no", &values);
        filter.show_only("no", &values);
        assert!(!filter.is_active());
    }

    #[test]
    fn sorts_numbers_as_numbers_and_empty_values_last() {
        let mut values = vec!["10", "", "9", "2"];
        values.sort_by(|a, b| compare(a, b, true, Order::Ascending));
        assert_eq!(values, ["2", "9", "10", ""]);
        values.sort_by(|a, b| compare(a, b, true, Order::Descending));
        assert_eq!(values, ["10", "9", "2", ""]);

        let mut words = vec!["banana", "Apple", "cherry"];
        words.sort_by(|a, b| compare(a, b, false, Order::Ascending));
        assert_eq!(words, ["Apple", "banana", "cherry"]);
    }
}
