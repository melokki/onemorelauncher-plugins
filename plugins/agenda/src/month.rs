//! Gregorian civil dates and the permission-independent monthly grid.
use oml_plugin_sdk::{
    presentation::{GridCell, GridControl, GridControlKind, GridPresentation, ListPresentation, Summary, Tone},
    protocol::{Action, SearchResult},
};
use std::collections::BTreeMap;

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August",
    "September", "October", "November", "December",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Date {
    year: u32,
    month: u32,
    day: u32,
}

fn month_days(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    fn new(year: u32, month: u32, day: u32) -> Option<Self> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=month_days(year, month)).contains(&day) {
            return None;
        }
        Some(Self { year, month, day })
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-'
            || bytes.iter().enumerate().any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit()) {
            return None;
        }
        Self::new(text[..4].parse().ok()?, text[5..7].parse().ok()?, text[8..].parse().ok()?)
    }

    fn key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    fn month_name(self) -> &'static str { MONTHS[(self.month - 1) as usize] }

    fn shift_month(self, delta: i32) -> Option<Self> {
        let index = i32::try_from((self.year - 1) * 12 + self.month - 1).ok()?.checked_add(delta)?;
        if !(0..9999 * 12).contains(&index) { return None; }
        let year = u32::try_from(index / 12 + 1).ok()?;
        let month = u32::try_from(index % 12 + 1).ok()?;
        Self::new(year, month, self.day.min(month_days(year, month)))
    }

    /// Monday = 0. 0001-01-01 was Monday in the proleptic Gregorian calendar.
    fn first_weekday(self) -> u32 {
        let y = self.year - 1;
        let before_year = y * 365 + y / 4 - y / 100 + y / 400;
        let before_month: u32 = (1..self.month).map(|m| month_days(self.year, m)).sum();
        (before_year + before_month) % 7
    }
}

#[cfg(agenda_local_date)]
#[allow(unsafe_code)]
pub(crate) fn today() -> Option<Date> {
    unsafe extern "C" { fn agenda_local_date() -> u32; }
    // SAFETY: returns a scalar, takes no arguments and retains no Rust memory.
    let value = unsafe { agenda_local_date() };
    Date::new(value / 10000, value / 100 % 100, value % 100)
}

#[cfg(not(agenda_local_date))]
pub(crate) fn today() -> Option<Date> { None }

#[derive(Debug)]
pub(crate) struct GridAction {
    pub action_id: &'static str,
    pub query: String,
}

pub(crate) struct MonthView {
    pub items: Vec<SearchResult>,
    pub presentation: ListPresentation,
    pub actions: BTreeMap<String, GridAction>,
}

fn add_target(view: &mut MonthView, id: String, title: String, action_id: &'static str, label: &str, query: String) {
    view.items.push(SearchResult { id: id.clone(), title, subtitle: None, preview: None,
        actions: vec![Action { id: action_id.into(), label: label.into() }] });
    view.actions.insert(id, GridAction { action_id, query });
}

pub(crate) fn render(date: Date, today: Date) -> MonthView {
    let mut view = MonthView { items: Vec::new(), presentation: ListPresentation::default(), actions: BTreeMap::new() };
    let first = date.first_weekday();
    let days = month_days(date.year, date.month);
    let previous_days = date.shift_month(-1).map(|d| month_days(d.year, d.month));
    let has_next = date.shift_month(1).is_some();
    let cells = (0..42).map(|index| {
        let tone = if index % 7 >= 5 { Tone::Muted } else { Tone::Normal };
        if index < first || index >= first + days {
            let label = if index < first {
                previous_days.map(|n| n - first + index + 1)
            } else {
                has_next.then_some(index - first - days + 1)
            };
            return GridCell { label: label.map_or_else(String::new, |n| n.to_string()), result_id: None,
                tone: Tone::Muted, highlighted: false, markers: Vec::new() };
        }
        let day = index - first + 1;
        let cell = Date { day, ..date };
        let id = format!("day-{}", cell.key());
        add_target(&mut view, id.clone(), format!("{} {} {}", day, date.month_name(), date.year),
            "select-date", "Select date", cell.key());
        GridCell { label: day.to_string(), result_id: Some(id), tone, highlighted: cell == today, markers: Vec::new() }
    }).collect();
    let mut controls = Vec::new();
    for (kind, id, label, delta) in [
        (GridControlKind::Previous, "previous-month", "Previous month", -1),
        (GridControlKind::Next, "next-month", "Next month", 1),
        (GridControlKind::PreviousLarge, "previous-year", "Previous year", -12),
        (GridControlKind::NextLarge, "next-year", "Next year", 12),
    ] {
        if let Some(target) = date.shift_month(delta) {
            add_target(&mut view, id.into(), label.into(), "change-page", label, target.key());
            controls.push(GridControl { kind, result_id: id.into() });
        }
    }
    add_target(&mut view, "today".into(), "Today".into(), "change-page", "Today", String::new());
    controls.push(GridControl { kind: GridControlKind::Reset, result_id: "today".into() });
    view.presentation = ListPresentation {
        summary: Some(Summary { title: format!("{} {}", date.month_name(), date.year),
            subtitle: Some(format!("{} {} {} · PgUp / PgDn", date.day, date.month_name(), date.year)), secondary: None }),
        preferred_result: Some(format!("day-{}", date.key())),
        grid: Some(GridPresentation { columns: 7, headings: ["M", "T", "W", "T", "F", "S", "S"].into_iter().map(str::to_owned).collect(), cells, controls }),
        ..Default::default()
    };
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use oml_plugin_sdk::protocol::{MAX_RESULTS, validate_results};

    fn date(value: &str) -> Date { Date::parse(value).unwrap() }

    #[test]
    fn gregorian_dates_and_weekdays() {
        assert_eq!(date("0001-01-01").first_weekday(), 0);
        assert_eq!(date("2026-12-11").first_weekday(), 1);
        assert_eq!(date("2024-02-29").first_weekday(), 3);
        assert_eq!(date("2000-01-01").first_weekday(), 5);
        for invalid in ["1900-02-29", "2100-02-29", "2026-04-31", "0000-01-01", "2026-1-01", "2026-00-01", "2026-01-00", "2026-01-é", "2026-01-01 "] {
            assert!(Date::parse(invalid).is_none(), "{invalid}");
        }
        assert!(Date::parse("2000-02-29").is_some());
    }

    #[test]
    fn page_navigation_clamps_dates_and_bounds() {
        assert_eq!(date("2026-01-31").shift_month(1), Some(date("2026-02-28")));
        assert_eq!(date("2024-01-31").shift_month(1), Some(date("2024-02-29")));
        assert_eq!(date("2024-02-29").shift_month(12), Some(date("2025-02-28")));
        assert_eq!(date("2026-12-31").shift_month(1), Some(date("2027-01-31")));
        assert_eq!(date("0001-01-01").shift_month(-1), None);
        assert_eq!(date("9999-12-31").shift_month(1), None);
    }

    #[test]
    fn grid_targets_and_markers_are_valid_for_every_month() {
        let today = date("2026-12-11");
        for year in [1, 1900, 2000, 2024, 2026, 9999] {
            for month in 1..=12 {
                let selected = Date::new(year, month, 1).unwrap();
                let view = render(selected, today);
                validate_results(&view.items, MAX_RESULTS).unwrap();
                view.presentation.validate(&view.items).unwrap();
                assert_eq!(view.items.len(), view.actions.len());
                let grid = view.presentation.grid.unwrap();
                assert_eq!(grid.cells.len(), 42);
                assert_eq!(grid.cells.iter().filter(|c| c.result_id.is_some()).count(), month_days(year, month) as usize);
                assert_eq!(grid.cells.iter().filter(|c| c.highlighted).count(), usize::from(year == 2026 && month == 12));
                assert!(grid.cells.iter().all(|c| c.markers.is_empty()));
            }
        }
        let view = render(today, today);
        let grid = view.presentation.grid.unwrap();
        assert_eq!(grid.cells[0].label, "30");
        assert_eq!(grid.cells[0].result_id, None);
        assert_eq!(grid.cells[11].label, "11");
        assert!(grid.cells[11].highlighted);
        assert_eq!(view.actions["next-month"].query, "2027-01-11");
        assert_eq!(view.actions["today"].query, "");
    }
}
