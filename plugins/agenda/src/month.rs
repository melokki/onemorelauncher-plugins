//! Gregorian civil dates and the permission-independent monthly grid.
use oml_plugin_sdk::{
    presentation::{GridCell, GridControl, GridControlKind, GridDateJump, GridPresentation, GridPreview, GridPreviewRow, GridRecovery, ListPresentation, MAX_GRID_PREVIEW_ROWS, Summary, Tone},
    protocol::{Action, SearchResult},
};
use crate::{CalendarError, MonthEvents, preferences::Preferences, providers::CalendarProvider};
use std::{collections::{BTreeMap, VecDeque}, time::{Duration, Instant}};

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August",
    "September", "October", "November", "December",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Date {
    pub(crate) year: u32,
    pub(crate) month: u32,
    pub(crate) day: u32,
}

fn month_days(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn year_start(year: u32) -> u32 {
    let y = year - 1;
    y * 365 + y / 4 - y / 100 + y / 400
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

    pub(crate) fn key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub(crate) fn month_name(self) -> &'static str { MONTHS[(self.month - 1) as usize] }

    fn shift_month(self, delta: i32) -> Option<Self> {
        let index = i32::try_from((self.year - 1) * 12 + self.month - 1).ok()?.checked_add(delta)?;
        if !(0..9999 * 12).contains(&index) { return None; }
        let year = u32::try_from(index / 12 + 1).ok()?;
        let month = u32::try_from(index % 12 + 1).ok()?;
        Self::new(year, month, self.day.min(month_days(year, month)))
    }

    /// Monday = 0. 0001-01-01 was Monday in the proleptic Gregorian calendar.
    fn first_weekday(self) -> u32 {
        (year_start(self.year) + self.before_month()) % 7
    }

    fn before_month(self) -> u32 { (1..self.month).map(|m| month_days(self.year, m)).sum() }

    fn row_week_number(self, first: u32, row: u32, sunday_first: bool) -> String {
        // ISO assigns a week to the year containing its Thursday. A
        // Sunday-first row is labelled by its Monday's ISO week.
        let thursday = i64::from(year_start(self.year) + self.before_month()) - i64::from(first)
            + i64::from(row * 7) + if sunday_first { 4 } else { 3 };
        let start = i64::from(year_start(self.year));
        let end = i64::from(year_start(self.year + 1));
        if thursday < 0 || thursday >= i64::from(year_start(10000)) { return String::new(); }
        let iso_start = if thursday < start { i64::from(year_start(self.year - 1)) }
            else if thursday >= end { end } else { start };
        format!("{:02}", (thursday - iso_start) / 7 + 1)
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

#[cfg(test)]
fn render(date: Date, today: Date) -> MonthView {
    render_with_indicators(date, today, Err(&CalendarError::UnsupportedPlatform), &Preferences::default())
}

pub(crate) fn render_with_indicators(date: Date, today: Date, indicators: Result<&MonthIndicators, &CalendarError>, preferences: &Preferences) -> MonthView {
    let mut view = MonthView { items: Vec::new(), presentation: ListPresentation::default(), actions: BTreeMap::new() };
    let first = (date.first_weekday() + u32::from(preferences.sunday_first)) % 7;
    let row_headings = if preferences.week_numbers {
        (0..6).map(|row| date.row_week_number(first, row, preferences.sunday_first)).collect()
    } else { Vec::new() };
    let headings = if preferences.sunday_first { ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] }
        else { ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] };
    let days = month_days(date.year, date.month);
    let previous_days = date.shift_month(-1).map(|d| month_days(d.year, d.month));
    let has_next = date.shift_month(1).is_some();
    let cells = (0..42).map(|index| {
        let tone = if (index + if preferences.sunday_first { 6 } else { 0 }) % 7 >= 5 { Tone::Muted } else { Tone::Normal };
        if index < first || index >= first + days {
            let label = if index < first {
                previous_days.map(|n| n - first + index + 1)
            } else {
                has_next.then_some(index - first - days + 1)
            };
            return GridCell { label: label.map_or_else(String::new, |n| n.to_string()), result_id: None,
                tone: Tone::Muted, highlighted: false, markers: Vec::new(), preview: None };
        }
        let day = index - first + 1;
        let cell = Date { day, ..date };
        let id = format!("day-{}", cell.key());
        let markers = if preferences.event_indicators {
            indicators.ok().and_then(|data| data.days.get(&day)).cloned().unwrap_or_default()
        } else { Vec::new() };
        let has_events = indicators.ok().is_some_and(|data| data.previews.get(&day).is_some_and(|preview| preview.total > 0));
        let (action, label, query) = if !has_events {
            ("select-date", "Select date", cell.key())
        } else {
            ("open-day", "Open day", format!("day:{}:", cell.key()))
        };
        add_target(&mut view, id.clone(), format!("{} {} {}", day, date.month_name(), date.year), action, label, query);
        let preview = indicators.ok().map(|data| data.previews.get(&day).cloned().unwrap_or(GridPreview { total: 0, summary: "No events scheduled".into(), rows: Vec::new() }));
        GridCell { label: day.to_string(), result_id: Some(id), tone, highlighted: cell == today, markers, preview }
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
    let recovery = indicators.err().map(|reason| {
        let result_id = reason.permission_action().map(|action| {
            let id = "calendar-access".to_owned();
            view.items.push(SearchResult { id: id.clone(), title: action.label().into(), subtitle: None, preview: None,
                actions: vec![Action { id: action.id().into(), label: action.label().into() }] });
            id
        });
        let (title, message) = match reason {
            CalendarError::NotDetermined | CalendarError::WriteOnly => ("Calendar access required", "Allow Agenda to read your calendars to display events and daily previews."),
            CalendarError::Denied => ("Calendar access denied", "Enable full access in System Settings → Privacy & Security → Calendars. Return here to refresh."),
            CalendarError::Restricted => ("Calendar access restricted", reason.message()),
            CalendarError::TooManyEvents => ("Too many events", "This month exceeds the event limit. Dates are still available; previews cannot be loaded."),
            _ => ("Calendar events unavailable", reason.message()),
        };
        GridRecovery { title: title.into(), message: message.into(), result_id }
    });
    view.presentation = ListPresentation {
        summary: Some(Summary { title: format!("{} {}", date.month_name(), date.year),
            subtitle: Some(match indicators {
                Ok(data) if data.demo => "Demo calendar · Fictional events".into(),
                Ok(_) => "PgUp / PgDn · Change month".into(),
                Err(CalendarError::Denied | CalendarError::NotDetermined | CalendarError::Restricted | CalendarError::WriteOnly) => "Calendar access required for events".into(),
                Err(_) => "Calendar events unavailable".into(),
            }), secondary: None }),
        preferred_result: Some(format!("day-{}", date.key())),
        grid: Some(GridPresentation { columns: 7, headings: headings.into_iter().map(str::to_owned).collect(), row_headings, cells, controls, split_preview: true, date_jump: Some(GridDateJump { year: date.year, month: date.month }), recovery }),
        ..Default::default()
    };
    view
}

const CACHE_MONTHS: usize = 6;
const CACHE_TTL: Duration = Duration::from_secs(60);
const FALLBACK_COLOR: [u8; 3] = [230, 145, 85];

#[derive(Debug, Default)]
pub(crate) struct MonthIndicators {
    days: BTreeMap<u32, Vec<[u8; 3]>>,
    previews: BTreeMap<u32, GridPreview>,
    demo: bool,
}

impl MonthIndicators {
    fn from_events(date: Date, events: MonthEvents, preferences: &Preferences) -> Result<Self, CalendarError> {
        if events.spans.len() > 4096 || events.calendars.len() > 4096 {
            return Err(CalendarError::TooManyEvents);
        }
        let names: BTreeMap<_, _> = events.calendars.iter()
            .filter(|calendar| crate::presentation::selectable_id(&calendar.id))
            .map(|calendar| (calendar.id.as_str(), crate::presentation::label(&calendar.name, 100, "Calendar")))
            .collect();
        let selected = if let Some(id) = preferences.default_calendar.strip_prefix("id:") {
            names.keys().take(63).copied().find(|key| *key == id)
        } else if preferences.default_calendar.is_empty() {
            None
        } else {
            let mut matching = names.iter().filter(|(_, name)| *name == &preferences.default_calendar);
            let first = matching.next().map(|(key, _)| *key);
            if matching.next().is_none() { first.filter(|key| names.keys().take(63).any(|id| id == key)) } else { None }
        };
        let first = Date { day: 1, ..date };
        let last = Date { day: month_days(date.year, date.month), ..date };
        let mut per_day: BTreeMap<u32, BTreeMap<&str, [u8; 3]>> = BTreeMap::new();
        // Sort eligible spans once, not a separate unbounded list for each day.
        let mut eligible = Vec::new();
        for span in &events.spans {
            let start = Date::parse(&span.first).ok_or(CalendarError::DecodeFailed)?;
            let end = Date::parse(&span.last).ok_or(CalendarError::DecodeFailed)?;
            if end < start || span.calendar_id.is_empty() { return Err(CalendarError::DecodeFailed); }
            if (!preferences.show_all_day && span.all_day) || (!preferences.show_past && span.past)
                || selected.is_some_and(|id| id != span.calendar_id.as_str()) || start > last || end < first {
                continue;
            }
            let color = crate::presentation::calendar_rgb(span.calendar_color.as_deref()).unwrap_or(FALLBACK_COLOR);
            let (start, end) = (start.max(first).day, end.min(last).day);
            for day in start..=end {
                let colors = per_day.entry(day).or_default();
                colors.entry(span.calendar_id.as_str()).or_insert(color);
                // Keep the same deterministic first three calendar IDs without
                // allocating one entry per distinct calendar on every day.
                if colors.len() > 3 { let _ = colors.pop_last(); }
            }
            eligible.push((span, color, start, end));
        }
        // Stable ordering preserves provider order for exactly equal keys.
        eligible.sort_by(|(a, _, _, _), (b, _, _, _)|
            (a.order, &a.title, &a.calendar_id).cmp(&(b.order, &b.title, &b.calendar_id)));
        let mut previews: BTreeMap<u32, GridPreview> = BTreeMap::new();
        for (span, color, start, end) in eligible {
            for day in start..=end {
                let preview = previews.entry(day).or_insert_with(|| GridPreview {
                    total: 0, summary: String::new(), rows: Vec::new(),
                });
                preview.total += 1;
                if preview.rows.len() < MAX_GRID_PREVIEW_ROWS {
                    preview.rows.push(GridPreviewRow {
                        title: crate::presentation::label(&span.title, 120, "Untitled event"),
                        subtitle: crate::presentation::label(&span.time, 48, "Time unavailable"),
                        marker_rgb: color,
                    });
                }
            }
        }
        for preview in previews.values_mut() {
            let total = preview.total;
            preview.summary = format!("{total} {}", if total == 1 { "event" } else { "events" });
        }
        Ok(Self { days: per_day.into_iter().map(|(day, colors)| (day, colors.into_values().collect())).collect(), previews, demo: events.demo })
    }
}

struct CachedMonth {
    month: Date,
    loaded: Instant,
    indicators: MonthIndicators,
}

#[derive(Default)]
pub(crate) struct MonthCache {
    entries: VecDeque<CachedMonth>,
    scope: Option<(Date, Preferences)>,
}

impl MonthCache {
    pub(crate) fn get(&mut self, provider: &mut impl CalendarProvider, date: Date, today: Date, preferences: &Preferences) -> Result<&MonthIndicators, CalendarError> {
        // Never consult cached data after authorization is revoked. EDS cannot
        // check per-account access separately, so its successful cache is short-lived.
        if let Err(reason) = provider.check_access() {
            self.entries.clear();
            return Err(reason);
        }
        if self.scope.as_ref().is_none_or(|(day, saved)| *day != today || saved != preferences) {
            self.entries.clear();
            self.scope = Some((today, preferences.clone()));
        }
        self.entries.retain(|entry| entry.loaded.elapsed() < CACHE_TTL);
        let month = Date { day: 1, ..date };
        let entry = if let Some(index) = self.entries.iter().position(|entry| entry.month == month) {
            self.entries.remove(index).expect("located cached month")
        } else {
            let events = match provider.load_month(date.year, date.month) {
                Ok(events) => events,
                Err(reason) => { self.entries.clear(); return Err(reason); }
            };
            if let Err(reason) = provider.check_access() {
                self.entries.clear();
                return Err(reason);
            }
            let indicators = match MonthIndicators::from_events(date, events, preferences) {
                Ok(indicators) => indicators,
                Err(reason) => { self.entries.clear(); return Err(reason); }
            };
            CachedMonth { month, loaded: Instant::now(), indicators }
        };
        self.entries.push_front(entry);
        self.entries.truncate(CACHE_MONTHS);
        Ok(&self.entries.front().expect("cached month").indicators)
    }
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

    fn span(first: &str, last: &str, id: &str, color: &str) -> crate::MonthSpan {
        crate::MonthSpan { first: first.into(), last: last.into(), calendar_id: id.into(),
            calendar_color: Some(color.into()), all_day: false, past: false, title: "Example".into(), time: "09:00 – 10:00".into(), order: 900 }
    }

    #[test]
    fn week_start_and_iso_labels_preserve_selected_date() {
        let today = date("2027-01-01");
        let data = MonthIndicators::default();
        for (sunday_first, position, weeks) in [
            (false, 4, ["53", "01", "02", "03", "04", "05"]),
            (true, 5, ["53", "01", "02", "03", "04", "05"]),
        ] {
            let preferences = Preferences { sunday_first, week_numbers: true, ..Default::default() };
            let view = render_with_indicators(today, today, Ok(&data), &preferences);
            view.presentation.validate(&view.items).unwrap();
            assert_eq!(view.presentation.preferred_result.as_deref(), Some("day-2027-01-01"));
            let grid = view.presentation.grid.unwrap();
            assert_eq!(grid.row_headings, weeks.map(str::to_owned));
            assert_eq!(grid.headings[0], if sunday_first { "Sun" } else { "Mon" });
            assert_eq!(grid.cells[position].result_id.as_deref(), Some("day-2027-01-01"));
            assert!(grid.cells[position].highlighted);
            assert_eq!(grid.cells[position + 1].tone, Tone::Muted);
        }
        let year_end = date("2026-12-31");
        assert_eq!(year_end.row_week_number(year_end.first_weekday(), 4, false), "53");
        assert_eq!(year_end.row_week_number(year_end.first_weekday(), 5, false), "01");
    }

    #[test]
    fn hiding_markers_preserves_preview_and_open_day_action() {
        let today = date("2026-12-11");
        let preferences = Preferences { event_indicators: false, ..Default::default() };
        let data = MonthIndicators::from_events(today, MonthEvents {
            spans: vec![span("2026-12-11", "2026-12-11", "work", "#010203")],
            calendars: vec![], demo: false,
        }, &preferences).unwrap();
        let view = render_with_indicators(today, today, Ok(&data), &preferences);
        view.presentation.validate(&view.items).unwrap();
        assert_eq!(view.actions["day-2026-12-11"].query, "day:2026-12-11:");
        assert_eq!(view.actions["day-2026-12-11"].action_id, "open-day");
        let grid = view.presentation.grid.unwrap();
        assert!(grid.row_headings.is_empty());
        assert!(grid.cells[11].markers.is_empty());
        assert_eq!(grid.cells[11].preview.as_ref().unwrap().total, 1);
    }

    #[test]
    fn markers_clip_spans_and_count_distinct_calendars() {
        let spans = vec![span("2026-11-29", "2026-12-03", "a", "#010203"),
            span("2026-12-02", "2026-12-02", "a", "#010203"),
            span("2026-12-02", "2026-12-02", "b", "#040506"),
            span("2026-12-02", "2026-12-02", "c", "#070809"),
            span("2026-12-02", "2026-12-02", "d", "#101112"),
            span("2026-12-31", "2027-01-03", "b", "invalid")];
        let data = MonthIndicators::from_events(date("2026-12-11"), MonthEvents { spans, calendars: vec![], demo: false }, &Preferences::default()).unwrap();
        assert_eq!(data.days[&1], [[1, 2, 3]]);
        assert_eq!(data.days[&2], [[1, 2, 3], [4, 5, 6], [7, 8, 9]]);
        assert_eq!(data.days[&3], [[1, 2, 3]]);
        assert!(!data.days.contains_key(&4));
        assert_eq!(data.days[&31], [FALLBACK_COLOR]);
        assert_eq!(data.previews[&2].total, 5);
        assert_eq!(data.previews[&2].rows.len(), 5);
        assert_eq!(data.previews[&2].rows[0].title, "Example");
        assert_eq!(data.previews[&2].summary, "5 events");
        let view = render_with_indicators(date("2026-12-11"), date("2026-12-11"), Ok(&data), &Preferences::default());
        view.presentation.validate(&view.items).unwrap();
        let grid = view.presentation.grid.unwrap();
        assert_eq!(grid.cells[2].markers.len(), 3);
        assert!(grid.cells.iter().filter(|cell| cell.result_id.is_none()).all(|cell| cell.markers.is_empty()));
    }

    #[test]
    fn markers_respect_visibility_and_saved_calendar() {
        let mut past = span("2026-12-01", "2026-12-01", "work", "#010203");
        past.past = true;
        let mut all_day = span("2026-12-02", "2026-12-02", "work", "#010203");
        all_day.all_day = true;
        let events = MonthEvents { spans: vec![past, all_day,
            span("2026-12-03", "2026-12-03", "work", "#010203"),
            span("2026-12-04", "2026-12-04", "personal", "#040506")],
            calendars: ["work", "personal"].into_iter().map(|id| crate::CalendarIdentity { id: id.into(), name: id.into(), source: None }).collect(), demo: false };
        let preferences = Preferences { show_past: false, show_all_day: false, default_calendar: "id:work".into(), ..Default::default() };
        let data = MonthIndicators::from_events(date("2026-12-11"), events, &preferences).unwrap();
        assert_eq!(data.days, BTreeMap::from([(3, vec![[1, 2, 3]])]));
        assert_eq!(data.previews.keys().copied().collect::<Vec<_>>(), vec![3]);
    }

    #[test]
    fn cache_is_bounded_and_revocation_clears_dots() {
        struct Provider { calls: usize, allowed: bool }
        impl CalendarProvider for Provider {
            fn check_access(&self) -> Result<(), CalendarError> {
                if self.allowed { Ok(()) } else { Err(CalendarError::Denied) }
            }
            fn load(&mut self, _: u8) -> Result<crate::Snapshot, CalendarError> { panic!("no full snapshot") }
            fn load_month(&mut self, year: u32, month: u32) -> Result<MonthEvents, CalendarError> {
                self.calls += 1;
                crate::providers::DemoProvider.load_month(year, month)
            }
        }
        let mut cache = MonthCache::default();
        let mut provider = Provider { calls: 0, allowed: true };
        let today = date("2026-12-11");
        let preferences = Preferences::default();
        assert!(cache.get(&mut provider, today, today, &preferences).unwrap().demo);
        cache.get(&mut provider, date("2026-12-30"), today, &preferences).unwrap();
        assert_eq!(provider.calls, 1);
        for delta in 1..=6 {
            cache.get(&mut provider, today.shift_month(delta).unwrap(), today, &preferences).unwrap();
        }
        assert_eq!(cache.entries.len(), CACHE_MONTHS);
        cache.get(&mut provider, today, today, &preferences).unwrap();
        assert_eq!(provider.calls, 8);
        cache.entries.front_mut().unwrap().loaded -= CACHE_TTL;
        cache.get(&mut provider, today, today, &preferences).unwrap();
        assert_eq!(provider.calls, 9);
        let changed = Preferences { show_all_day: false, ..preferences.clone() };
        cache.get(&mut provider, today, today, &changed).unwrap();
        assert_eq!(provider.calls, 10);
        provider.allowed = false;
        assert!(matches!(cache.get(&mut provider, today, today, &changed), Err(CalendarError::Denied)));
        assert!(cache.entries.is_empty());
        assert_eq!(provider.calls, 10);
    }

    #[test]
    fn preview_rows_are_sorted_and_bounded_without_losing_total() {
        let spans = (0..8).rev().map(|order| {
            let mut item = span("2026-12-11", "2026-12-11", "work", "#010203");
            item.order = order;
            item.title = format!("Event {order}");
            item
        }).collect();
        let today = date("2026-12-11");
        let data = MonthIndicators::from_events(today, MonthEvents { spans, calendars: vec![], demo: false }, &Preferences::default()).unwrap();
        assert_eq!(data.previews[&11].total, 8);
        assert_eq!(data.previews[&11].rows.len(), MAX_GRID_PREVIEW_ROWS);
        assert_eq!(data.previews[&11].rows[0].title, "Event 0");
        let view = render_with_indicators(today, today, Ok(&data), &Preferences::default());
        assert!(view.presentation.validate(&view.items).is_ok());
        let grid = view.presentation.grid.unwrap();
        assert_eq!(grid.cells[11].preview.as_ref().unwrap().total, 8);
        assert_eq!(grid.cells[12].preview.as_ref().unwrap().total, 0);
        let unavailable = render(today, today).presentation.grid.unwrap();
        assert!(unavailable.cells.iter().all(|cell| cell.preview.is_none()));
    }

    #[test]
    fn dense_overlapping_month_retains_exact_counts_and_only_bounded_rows() {
        let today = date("2026-12-11");
        let spans = (0..4096).rev().map(|order| {
            let mut item = span("2026-11-30", "2027-01-01",
                ["z", "b", "a", "c"][order % 4],
                ["#ffffff", "#020304", "#010203", "#030405"][order % 4]);
            item.order = order as i64;
            item.title = format!("Event {order}");
            item
        }).collect();
        let data = MonthIndicators::from_events(today, MonthEvents { spans, calendars: vec![], demo: false }, &Preferences::default()).unwrap();
        assert_eq!(data.previews.len(), 31);
        for day in 1..=31 {
            let preview = &data.previews[&day];
            assert_eq!(preview.total, 4096);
            assert_eq!(preview.rows.len(), MAX_GRID_PREVIEW_ROWS);
            assert_eq!(preview.rows[0].title, "Event 0");
            assert_eq!(preview.rows[4].title, "Event 4");
            assert_eq!(data.days[&day], vec![[1, 2, 3], [2, 3, 4], [3, 4, 5]]);
        }
        let view = render_with_indicators(today, today, Ok(&data), &Preferences::default());
        view.presentation.validate(&view.items).unwrap();
    }

}
