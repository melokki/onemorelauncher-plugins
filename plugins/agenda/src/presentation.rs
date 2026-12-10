use crate::{CalendarError, EventStatus, Snapshot};
use oml_plugin_sdk::{
    presentation::{Accessory, Group, Icon, ListPresentation, RowPresentation, Summary, Tone},
    protocol::{Action, Query, SearchResult},
};
use std::collections::BTreeMap;

type Schedule = (Vec<SearchResult>, ListPresentation, BTreeMap<String, String>);

// Native calendars may contain control characters, empty strings or very long
// labels. Normalize before creating bounded host presentation strings.
fn label(value: &str, max: usize, fallback: &str) -> String {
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
    let items = if reason.can_request() {
        vec![SearchResult {
            id: "calendar-access".into(),
            title: "Allow calendar access".into(),
            subtitle: Some("After responding to the macOS prompt, reopen Agenda.".into()),
            preview: None,
            actions: vec![Action { id: "request-access".into(), label: "Allow calendar access".into() }],
        }]
    } else { Vec::new() };
    (
        items,
        ListPresentation {
            search_placeholder: Some("Filter events...".into()),
            summary: Some(Summary {
                title: "Agenda".into(),
                subtitle: Some(reason.message().into()),
                secondary: None,
            }),
            ..Default::default()
        },
        BTreeMap::new(),
    )
}

pub(crate) fn schedule(snapshot: &Snapshot, query: &Query) -> Schedule {
    let needle = query.text.trim().to_lowercase();
    let mut items = Vec::new();
    let mut rows = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut copies = BTreeMap::new();
    let mut previous_day = None;
    let mut matched = 0;
    for (index, event) in snapshot.events.iter().enumerate() {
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
                title: day.clone(),
                subtitle: None,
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
        rows.push(RowPresentation {
            result_id: id.clone(),
            leading_icon: Some(icon),
            leading_text: Some(time.clone()),
            tone,
            accessories,
        });
        let demo_prefix = if snapshot.demo { "Fictional demo event\n" } else { "" };
        copies.insert(id.clone(), format!("{demo_prefix}{title}\n{day} · {time}\n{calendar}"));
        items.push(SearchResult {
            id,
            title,
            subtitle: Some(calendar),
            preview: None,
            actions: vec![Action { id: "copy-details".into(), label: "Copy event details".into() }],
        });
    }
    let counts = if matched == 0 {
        if needle.is_empty() { "No events in this schedule".into() } else { "No matching events".into() }
    } else {
        format!("Showing {} of {matched} matching events", items.len())
    };
    let subtitle = if snapshot.demo { format!("Fictional data · {counts}") } else { counts };
    let presentation = ListPresentation {
        search_placeholder: Some("Filter events...".into()),
        summary: Some(Summary {
            title: if snapshot.demo { "Agenda · Demo".into() } else { "Your schedule".into() },
            subtitle: Some(subtitle),
            secondary: None,
        }),
        groups,
        rows,
        filters: Vec::new(),
    };
    (items, presentation, copies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_bounded_on_unicode_boundaries_and_control_free() {
        assert_eq!(label("  a\nb\0c  ", 20, "fallback"), "a b c");
        assert_eq!(label("ééé", 5, "fallback"), "éé");
        assert_eq!(label("\n\t", 128, "fallback"), "fallback");
    }
}
