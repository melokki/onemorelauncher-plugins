use crate::{CalendarError, EventStatus, Snapshot, preferences::Preferences};
use oml_plugin_sdk::{
    presentation::{Accessory, ActionIcon, DetailField, Filter, FilterOption, Group, Icon, ListPresentation, ResultDetails, RowPresentation, SettingChoices, SettingOption, SettingsInfo, StatusKind, Summary, SummaryItem, Tone},
    protocol::{Action, Query, SearchResult},
};
use std::collections::BTreeMap;

pub(crate) struct EventActions {
    pub details: String,
    pub meeting: Option<crate::meetings::Meeting>,
    pub joinable: bool,
}

type Schedule = (Vec<SearchResult>, ListPresentation, BTreeMap<String, EventActions>);

// Native calendars may contain control characters, empty strings or very long
// labels. Normalize before creating bounded host presentation strings.
pub(crate) fn label(value: &str, max: usize, fallback: &str) -> String {
    let mut result = String::new();
    for ch in value.trim().chars() {
        let ch = if ch.is_control() { ' ' } else { ch };
        if result.len() + ch.len_utf8() > max {
            break;
        }
        result.push(ch);
    }
    let result = result.trim();
    if result.is_empty() {
        fallback.into()
    } else {
        result.into()
    }
}

pub(crate) fn unavailable(reason: CalendarError) -> Schedule {
    let items = if let Some(action) = reason.permission_action() {
        vec![SearchResult {
            id: "calendar-access".into(),
            title: action.label().into(),
            subtitle: None,
            preview: None,
            actions: vec![Action { id: action.id().into(), label: action.label().into() }],
        }]
    } else { Vec::new() };
    (
        items,
        ListPresentation {
            status: Some(if reason.can_request() { StatusKind::Info } else { StatusKind::Error }),
            summary: Some(Summary {
                title: if reason.can_request() { "Calendar access required".into() } else if reason == CalendarError::Denied { "Calendar access denied".into() } else { "Agenda".into() },
                subtitle: Some(if reason.can_request() { "Allow calendar access in the macOS prompt, then reopen Agenda. Your events stay on this device.".into() } else { reason.message().into() }),
                secondary: None,
            }),
            ..Default::default()
        },
        BTreeMap::new(),
    )
}

pub(crate) fn selectable_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 253 && id.trim() == id && !id.chars().any(char::is_control)
}

pub(crate) fn calendar_names(snapshot: &Snapshot) -> BTreeMap<String, String> {
    let mut calendars: BTreeMap<_, _> = snapshot.calendars.iter().filter(|calendar| selectable_id(&calendar.id))
        .map(|calendar| (calendar.id.clone(), label(&calendar.name, 100, "Calendar"))).collect();
    for event in &snapshot.events {
        let id = if event.calendar_id.is_empty() { event.calendar.clone() } else { event.calendar_id.clone() };
        if selectable_id(&id) { calendars.insert(id, label(&event.calendar, 100, "Calendar")); }
    }
    calendars
}

// Keep source titles display-only. Stable native IDs and legacy name matching
// must not change when an account is renamed. Use the same labels in Manager
// and the schedule; fall back to a numbered label only for remaining collisions.
fn calendar_display_labels(calendars: &BTreeMap<String, String>, entries: &[crate::CalendarIdentity]) -> BTreeMap<String, String> {
    let sources: BTreeMap<_, _> = entries.iter().filter_map(|calendar| {
        calendar.source.as_deref().map(|source| (calendar.id.as_str(), source))
    }).collect();
    let base: BTreeMap<_, _> = calendars.iter().map(|(id, name)| {
        let source = sources.get(id.as_str()).map_or_else(String::new, |source| label(source, 40, ""));
        let display = if source.is_empty() || source == *name { name.clone() }
            else { format!("{} · {source}", label(name, 70, "Calendar")) };
        (id.clone(), display)
    }).collect();
    let mut counts = BTreeMap::new();
    for name in base.values() { *counts.entry(name.as_str()).or_insert(0_usize) += 1; }
    base.iter().enumerate().map(|(index, (id, name))| {
        let duplicate = name == "All calendars" || counts.get(name.as_str()).copied().unwrap_or_default() > 1;
        let display = if duplicate { format!("{name} ({})", index + 1) } else { name.clone() };
        (id.clone(), display)
    }).collect()
}

pub(crate) fn settings_info(available: Result<(Vec<crate::CalendarIdentity>, bool), CalendarError>) -> ListPresentation {
    let info = match available {
        Ok((entries, demo)) => {
            let calendars: BTreeMap<_, _> = entries.iter().filter(|calendar| selectable_id(&calendar.id))
                .map(|calendar| (calendar.id.clone(), label(&calendar.name, 100, "Calendar"))).collect();
            let labels = calendar_display_labels(&calendars, &entries);
            let mut options = vec![SettingOption { value: String::new(), label: "All calendars".into() }];
            for (id, name) in labels.iter().take(63) {
                options.push(SettingOption { value: format!("id:{id}"), label: name.clone() });
            }
            SettingsInfo { status: if demo { "Demo calendar data".into() } else { "Calendar catalogue available in this settings session".into() },
                choices: vec![SettingChoices { setting_id: "default-calendar".into(), options }] }
        }
        Err(reason) => SettingsInfo { status: reason.message().into(), choices: Vec::new() },
    };
    ListPresentation { settings_info: Some(info), ..Default::default() }
}

pub(crate) fn calendar_rgb(value: Option<&str>) -> Option<[u8; 3]> {
    let hex = value?.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) { return None; }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    Some([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8])
}

fn event_count(count: usize) -> String {
    if count == 1 { "1 event".into() } else { format!("{count} events") }
}

// Count the whole visible snapshot, not just the bounded result list. Native
// providers already label today's local date; demo data has an explicit day 1.
fn schedule_summary(snapshot: &Snapshot, visible: impl Fn(&crate::Event) -> bool, searching: bool, matched: usize, shown: usize) -> String {
    if searching {
        return if matched == 0 { "No matching events".into() }
            else if shown < matched { format!("Showing {shown} of {matched} matching events") }
            else if matched == 1 { "1 matching event".into() }
            else { format!("{matched} matching events") };
    }
    if shown < matched { return format!("Showing {shown} of {matched} events"); }
    let (mut count, mut ongoing, mut upcoming, mut all_day) = (0, 0, 0, 0);
    for event in snapshot.events.iter().filter(|event| visible(event)) {
        let today = if snapshot.demo { event.day_key == "01" }
            else { event.day_label == "Today" || event.day_label.starts_with("Today · ") };
        if !today { continue; }
        count += 1;
        if event.time == "All day" && event.status != EventStatus::Past { all_day += 1; }
        else if event.status == EventStatus::Current { ongoing += 1; }
        else if event.status == EventStatus::Upcoming { upcoming += 1; }
    }
    if count == 0 { return "No visible events today".into(); }
    let mut parts = vec![format!("{} today", event_count(count))];
    if ongoing == 0 && upcoming == 0 && all_day == 0 { parts.push("All completed".into()); }
    else {
        if ongoing > 0 { parts.push(format!("{ongoing} in progress")); }
        if upcoming > 0 { parts.push(format!("{upcoming} upcoming")); }
        if all_day > 0 { parts.push(format!("{all_day} all-day")); }
    }
    parts.join(" · ")
}

pub(crate) fn schedule(snapshot: &Snapshot, query: &Query, preferences: &Preferences) -> Schedule {
    schedule_with_day(snapshot, query, preferences, None)
}

pub(crate) fn schedule_with_day(snapshot: &Snapshot, query: &Query, preferences: &Preferences, date: Option<crate::month::Date>) -> Schedule {
    let needle = query.text.trim().to_lowercase();
    let calendar_key = |event: &crate::Event| if event.calendar_id.is_empty() { event.calendar.clone() } else { event.calendar_id.clone() };
    let calendars = calendar_names(snapshot);
    // Reserve one option for All calendars. Stable indices are scoped to this snapshot.
    let labels = calendar_display_labels(&calendars, &snapshot.calendars);
    let options: Vec<_> = labels.iter().take(63).enumerate().map(|(index, (key, name))| {
        (key.clone(), FilterOption { id: format!("calendar-{index}"), label: name.clone() })
    }).collect();
    // An explicit session selection, including "all", overrides the saved default.
    // Never persist snapshot-local option IDs. A name must identify exactly one
    // calendar in this snapshot; missing or ambiguous names fall back to all.
    let selected = if let Some(id) = query.filters.get("calendar") {
        options.iter().find(|(_, option)| &option.id == id)
    } else if preferences.default_calendar.is_empty() {
        None
    } else if let Some(id) = preferences.default_calendar.strip_prefix("id:") {
        options.iter().find(|(key, _)| key == id)
    } else {
        let mut keys = calendars.iter().filter(|(_, name)| name.as_str() == preferences.default_calendar.as_str()).map(|(key, _)| key);
        let first = keys.next();
        if keys.next().is_none() {
            first.and_then(|key| options.iter().find(|(candidate, _)| candidate == key))
        } else { None }
    };
    let matches_calendar = |event: &crate::Event| selected.is_none_or(|(key, _)| calendar_key(event).as_str() == key.as_str());
    let visible = |event: &crate::Event| matches_calendar(event)
        && (preferences.show_past || event.status != EventStatus::Past)
        && (preferences.show_all_day || event.time != "All day");
    let filters = if options.is_empty() { Vec::new() } else {
        vec![Filter { id: "calendar".into(), label: "Calendar".into(),
            selected: selected.map_or_else(|| "all".into(), |(_, option)| option.id.clone()),
            options: std::iter::once(FilterOption { id: "all".into(), label: "All calendars".into() })
                .chain(options.iter().map(|(_, option)| option.clone())).collect() }]
    };
    let mut items = Vec::new();
    let mut rows = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut targets = BTreeMap::new();
    let mut previous_day = None;
    let mut matched = 0;
    let mut details_on_activate = Vec::new();
    let mut details = Vec::new();
    let mut preferred: Option<(u8, String)> = None;
    // The next timed event is independent of the current text filter.
    let next = snapshot.events.iter().find(|event| visible(event) && event.status == EventStatus::Current && event.time != "All day")
        .or_else(|| snapshot.events.iter().find(|event| visible(event) && event.status == EventStatus::Upcoming && event.time != "All day"));
    for (index, event) in snapshot.events.iter().enumerate() {
        if !visible(event) { continue; }
        if !needle.is_empty()
            && ![&event.title, &event.calendar, &event.day_label, &event.time]
                .iter()
                .any(|value| value.to_lowercase().contains(needle.as_str()))
        {
            continue;
        }
        matched += 1;
        if items.len() >= usize::from(query.limit) {
            continue;
        }
        let id = format!("event-{index}");
        let title = label(&event.title, 256, "Untitled event");
        let calendar = label(&event.calendar, 128, "Calendar");
        let day = label(&event.day_label, 128, "Date unavailable");
        let time = label(&event.time, 96, "Time unavailable");
        let (tone, icon) = match event.status {
            EventStatus::Past => (Tone::Muted, Icon::CheckCircle),
            EventStatus::Current => (Tone::Accent, Icon::Clock),
            EventStatus::Upcoming => (Tone::Normal, Icon::Circle),
        };
        if previous_day != Some(event.day_key.as_str()) {
            groups.push(Group {
                id: format!("day-{}", groups.len()),
                title: day.split_once(" · ").map_or(day.as_str(), |(name, _)| name).into(),
                subtitle: day.split_once(" · ").map(|(_, date)| date.into()),
                result_ids: Vec::new(),
            });
            previous_day = Some(event.day_key.as_str());
        }
        groups.last_mut().expect("group for visible event").result_ids.push(id.clone());
        let mut accessories = Vec::new();
        if let Some(count) = event.attendees {
            accessories.push(Accessory {
                icon: Some(Icon::People),
                text: Some(count.to_string()),
                tone,
            });
        }
        if event.recurring {
            accessories.push(Accessory { icon: Some(Icon::Repeat), text: None, tone });
        }
        // Demo events never expose real conferencing destinations.
        let meeting = if snapshot.demo { None } else { event.meeting.clone() };
        let joinable = meeting.is_some() && event.status != EventStatus::Past;
        if !joinable { details_on_activate.push(id.clone()); }
        let rank = match (event.status, event.time.as_str() == "All day", joinable) {
            (EventStatus::Current, _, true) => 0,
            (EventStatus::Current, false, _) => 1,
            (EventStatus::Upcoming, false, _) => 2,
            (EventStatus::Current | EventStatus::Upcoming, true, _) => 3,
            (EventStatus::Past, _, _) => 4,
        };
        if preferred.as_ref().is_none_or(|(best, _)| rank < *best || (rank == 4 && *best == 4)) {
            preferred = Some((rank, id.clone()));
        }
        if let Some(meeting) = &meeting {
            accessories.push(Accessory {
                icon: Some(Icon::Video),
                text: Some(meeting.provider().indicator().into()),
                tone,
            });
        }
        rows.push(RowPresentation {
            result_id: id.clone(),
            leading_icon: Some(icon),
            marker_rgb: calendar_rgb(event.calendar_color.as_deref()),
            leading_text: Some(time.clone()),
            tone,
            accessories,
        });
        let demo_prefix = if snapshot.demo { "Fictional demo event\n" } else { "" };
        let mut actions = Vec::new();
        if let Some(meeting) = &meeting && joinable {
            actions.push(Action { id: "join-meeting".into(), label: format!("Join {}", meeting.provider().name()) });
        }
        actions.push(Action { id: "copy-details".into(), label: "Copy event details".into() });
        if meeting.is_some() {
            actions.push(Action { id: "copy-meeting-link".into(), label: "Copy meeting link".into() });
        }
        targets.insert(id.clone(), EventActions {
            details: format!("{demo_prefix}{title}\n{day} · {time}\n{calendar}"), meeting, joinable,
        });
        let mut detail = format!("Date: {day}\nTime: {time}\nCalendar: {calendar}\nStatus: {}", match event.status {
            EventStatus::Past => "Past", EventStatus::Current => "In progress", EventStatus::Upcoming => "Upcoming",
        });
        if let Some(count) = event.attendees { detail.push_str(&format!("\nAttendees: {count}")); }
        if event.recurring { detail.push_str("\nRecurring event"); }
        if let Some(meeting) = &event.meeting && !snapshot.demo { detail.push_str(&format!("\nMeeting: {}", meeting.provider().name())); }
        let mut fields = vec![
            DetailField { label: "Date".into(), value: day.clone(), icon: Some(Icon::Calendar) },
            DetailField { label: "Time".into(), value: time.clone(), icon: Some(Icon::Clock) },
            DetailField { label: "Calendar".into(), value: calendar.clone(), icon: Some(Icon::Calendar) },
            DetailField { label: "Status".into(), value: match event.status { EventStatus::Past => "Past", EventStatus::Current => "In progress", EventStatus::Upcoming => "Upcoming" }.into(), icon: Some(icon) },
        ];
        if let Some(count) = event.attendees { fields.push(DetailField { label: "Attendees".into(), value: count.to_string(), icon: Some(Icon::People) }); }
        if event.recurring { fields.push(DetailField { label: "Recurrence".into(), value: "Recurring event".into(), icon: Some(Icon::Repeat) }); }
        if let Some(meeting) = &event.meeting && !snapshot.demo { fields.push(DetailField { label: "Meeting".into(), value: meeting.provider().name().into(), icon: Some(Icon::Video) }); }
        let action_icons = actions.iter().filter_map(|action| {
            let icon = match action.id.as_str() {
                "join-meeting" => Icon::Video,
                "copy-details" => Icon::Copy,
                "copy-meeting-link" => Icon::Link,
                _ => return None,
            };
            Some(ActionIcon { action_id: action.id.clone(), icon })
        }).collect();
        details.push(ResultDetails { result_id: id.clone(), fields, action_icons });
        items.push(SearchResult {
            id,
            title,
            subtitle: None,
            preview: Some(detail),
            actions,
        });
    }
    let counts = if date.is_some() && needle.is_empty() {
        if items.len() < matched { format!("Showing {} of {matched} events", items.len()) }
        else if matched == 0 { "No visible events".into() }
        else { event_count(matched) }
    } else { schedule_summary(snapshot, visible, !needle.is_empty(), matched, items.len()) };
    let subtitle = if snapshot.demo { format!("Fictional data · {counts}") } else { counts };
    let presentation = ListPresentation {
        search_placeholder: Some("Filter events...".into()),
        summary: Some(Summary {
            title: if let Some(date) = date { format!("{} {} {}", date.day, date.month_name(), date.year) }
                else if snapshot.demo { "Agenda · Demo".into() } else { "Your schedule".into() },
            subtitle: Some(subtitle),
            secondary: next.map(|event| SummaryItem {
                label: if event.status == EventStatus::Current { "In progress".into() } else { "Next up".into() },
                value: label(&event.title, 512, "Upcoming event"),
                detail: Some(label(&format!("{} · {}", event.day_label.split_once(" · ").map_or(event.day_label.as_str(), |(name, _)| name), event.time), 128, "Time unavailable")),
            }),
        }),
        groups,
        rows,
        filters,
        status: None,
        preferred_result: preferred.map(|(_, id)| id),
        details_on_activate,
        details,
        settings_info: None,
        grid: None,
        navigation: None,
    };
    (items, presentation, targets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_counts_today_not_the_entire_range_and_respects_visibility() {
        use crate::providers::{CalendarProvider, DemoProvider};
        let snapshot = DemoProvider.load(7).unwrap();
        assert_eq!(schedule_summary(&snapshot, |_| true, false, 7, 7), "3 events today · 1 in progress · 1 upcoming");
        assert_eq!(schedule_summary(&snapshot, |event| event.status != EventStatus::Past, false, 6, 6), "2 events today · 1 in progress · 1 upcoming");
        assert_eq!(schedule_summary(&snapshot, |event| event.status == EventStatus::Past, false, 1, 1), "1 event today · All completed");
        assert_eq!(schedule_summary(&snapshot, |_| false, false, 0, 0), "No visible events today");
        assert_eq!(schedule_summary(&snapshot, |_| true, true, 1, 1), "1 matching event");
        assert_eq!(schedule_summary(&snapshot, |_| true, true, 3, 1), "Showing 1 of 3 matching events");
        assert_eq!(schedule_summary(&snapshot, |_| true, false, 7, 1), "Showing 1 of 7 events");
    }

    #[test]
    fn native_all_day_event_does_not_count_as_a_meeting_in_progress() {
        use crate::providers::{CalendarProvider, DemoProvider};
        let mut snapshot = DemoProvider.load(7).unwrap();
        snapshot.demo = false;
        snapshot.events.retain(|event| event.time == "All day");
        snapshot.events[0].day_label = "Today · Fri, 11 Dec".into();
        snapshot.events[0].status = EventStatus::Current;
        assert_eq!(schedule_summary(&snapshot, |_| true, false, 1, 1), "1 event today · 1 all-day");
    }

    #[test]
    fn calendar_colours_are_optional_and_bounded() {
        assert_eq!(calendar_rgb(Some("#ff8000")), Some([255, 128, 0]));
        assert_eq!(calendar_rgb(Some("#7fA8D5")), Some([127, 168, 213]));
        for invalid in [None, Some(""), Some("red"), Some("#fff"), Some("#gg0000"), Some("#11223344")] {
            assert_eq!(calendar_rgb(invalid), None);
        }
    }

    #[test]
    fn labels_are_bounded_on_unicode_boundaries_and_control_free() {
        assert_eq!(label("  a\nb\0c  ", 20, "fallback"), "a b c");
        assert_eq!(label("ééé", 5, "fallback"), "éé");
        assert_eq!(label("\n\t", 128, "fallback"), "fallback");
    }
}
