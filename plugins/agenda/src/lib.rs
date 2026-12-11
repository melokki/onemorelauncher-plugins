//! Calendar domain and foreground snapshot, independent of OS calendar APIs.
#[cfg(target_os = "macos")]
mod eventkit;
#[cfg(agenda_eds)]
mod eds;
mod month;
mod presentation;
mod preferences;
pub mod meetings;
pub mod providers;

use oml_plugin_sdk::protocol::{ErrorCode, Invocation, Outcome, Query, RequestId, ResponseMessage};
use providers::CalendarProvider;
use preferences::Preferences;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(any(target_os = "macos", agenda_eds), derive(serde::Deserialize))]
#[cfg_attr(any(target_os = "macos", agenda_eds), serde(rename_all = "snake_case"))]
pub enum EventStatus {
    Past,
    Current,
    Upcoming,
}

/// Providers normalize dates and times to the user's local calendar. The day
/// key is chronological (e.g. YYYY-MM-DD); order sorts events within that day.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(any(target_os = "macos", agenda_eds), derive(serde::Deserialize))]
#[cfg_attr(any(target_os = "macos", agenda_eds), serde(deny_unknown_fields))]
pub struct Event {
    pub day_key: String,
    pub day_label: String,
    pub order: i64,
    pub title: String,
    pub calendar: String,
    #[cfg_attr(any(target_os = "macos", agenda_eds), serde(default))]
    pub calendar_id: String,
    #[cfg_attr(any(target_os = "macos", agenda_eds), serde(default))]
    pub calendar_color: Option<String>,
    pub time: String,
    pub status: EventStatus,
    pub attendees: Option<u32>,
    pub recurring: bool,
    #[cfg_attr(any(target_os = "macos", agenda_eds), serde(rename = "meeting_candidates", default, deserialize_with = "meetings::deserialize_candidates"))]
    pub meeting: Option<meetings::Meeting>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(any(target_os = "macos", agenda_eds), derive(serde::Deserialize))]
#[cfg_attr(any(target_os = "macos", agenda_eds), serde(deny_unknown_fields))]
pub struct CalendarIdentity {
    pub id: String,
    pub name: String,
    #[cfg_attr(any(target_os = "macos", agenda_eds), serde(default))]
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(any(target_os = "macos", agenda_eds), derive(serde::Deserialize))]
#[cfg_attr(any(target_os = "macos", agenda_eds), serde(deny_unknown_fields))]
pub struct Snapshot {
    pub events: Vec<Event>,
    pub calendars: Vec<CalendarIdentity>,
    /// Visible on every response, including empty demo searches.
    #[cfg_attr(any(target_os = "macos", agenda_eds), serde(default))]
    pub demo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarError {
    NotDetermined,
    Denied,
    Restricted,
    WriteOnly,
    UnsupportedVersion,
    ReadFailed,
    DecodeFailed,
    TooManyEvents,
    UnsupportedPlatform,
    LinuxDependenciesMissing,
    LinuxCalendarServiceUnavailable,
    LinuxNoCalendars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PermissionAction {
    Request,
    Settings,
}

impl PermissionAction {
    pub fn id(self) -> &'static str {
        match self { Self::Request => "request-access", Self::Settings => "open-settings" }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Request => "Allow calendar access", Self::Settings => "Open System Settings" }
    }
}

impl CalendarError {
    pub(crate) fn permission_action(self) -> Option<PermissionAction> {
        if self.can_request() { Some(PermissionAction::Request) }
        else if self == Self::Denied { Some(PermissionAction::Settings) }
        else { None }
    }

    pub fn can_request(self) -> bool {
        matches!(self, Self::NotDetermined | Self::WriteOnly)
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::NotDetermined => "Calendar access is required. Select Allow calendar access to request permission.",
            Self::Denied => "Calendar access denied. Enable access in System Settings → Privacy & Security → Calendars, then reopen Agenda.",
            Self::Restricted => "Calendar access is restricted by system or organizational policy.",
            Self::WriteOnly => "Reading events requires full calendar access. Select Allow calendar access.",
            Self::UnsupportedVersion => "Agenda requires macOS 14 or newer for native calendar access.",
            Self::ReadFailed => "Could not read the calendar. Reopen Agenda to retry.",
            Self::DecodeFailed => "Calendar data could not be decoded (Agenda adapter). Reopen Agenda to retry.",
            Self::TooManyEvents => "More than 4096 events in the selected range. Reduce Schedule duration in Agenda preferences, then reopen.",
            Self::LinuxDependenciesMissing => "Linux calendar adapter not built. Install Evolution Data Server development packages and rebuild Agenda.",
            Self::LinuxCalendarServiceUnavailable => "Evolution Data Server is unavailable. Check your desktop calendar service and reopen Agenda.",
            Self::LinuxNoCalendars => "No enabled calendars found. Configure a calendar in Evolution or your desktop calendar settings, then reopen Agenda.",
            Self::UnsupportedPlatform => "Calendar access is not available on this platform yet.",
        }
    }
}

/// Bounded native metadata for monthly indicators and previews; dates are inclusive local civil days.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(any(target_os = "macos", agenda_eds), derive(serde::Deserialize))]
#[cfg_attr(any(target_os = "macos", agenda_eds), serde(deny_unknown_fields))]
pub struct MonthSpan {
    pub first: String,
    pub last: String,
    pub calendar_id: String,
    pub calendar_color: Option<String>,
    pub all_day: bool,
    pub past: bool,
    pub title: String,
    pub time: String,
    pub order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(any(target_os = "macos", agenda_eds), derive(serde::Deserialize))]
#[cfg_attr(any(target_os = "macos", agenda_eds), serde(deny_unknown_fields))]
pub struct MonthEvents {
    pub spans: Vec<MonthSpan>,
    pub calendars: Vec<CalendarIdentity>,
    #[cfg_attr(any(target_os = "macos", agenda_eds), serde(default))]
    pub demo: bool,
}

pub const ID: &str = "org.onemorelauncher.agenda";
pub const MANIFEST: &str = include_str!("../plugin.ron");

pub(crate) fn error(code: ErrorCode, message: impl Into<String>) -> ResponseMessage {
    ResponseMessage::Error { code, message: message.into() }
}

/// Snapshot and action targets live only in this connection's process memory.
pub struct Agenda<P> {
    provider: P,
    snapshot: Option<Snapshot>,
    loaded_days: u8,
    loaded_date: Option<month::Date>,
    permission_action: Option<PermissionAction>,
    current: Option<RequestId>,
    targets: BTreeMap<String, presentation::EventActions>,
    calendar_actions: BTreeMap<String, month::GridAction>,
    month_cache: month::MonthCache,
}

impl<P: CalendarProvider> Agenda<P> {
    pub fn new(provider: P) -> Self {
        Self { provider, snapshot: None, loaded_days: 0, loaded_date: None, permission_action: None, current: None, targets: BTreeMap::new(), calendar_actions: BTreeMap::new(), month_cache: month::MonthCache::default() }
    }

    pub fn query(&mut self, id: RequestId, query: &Query) -> ResponseMessage {
        self.current = None;
        self.targets.clear();
        self.calendar_actions.clear();
        self.permission_action = None;
        if query.mode.as_deref() == Some("calendar") && !query.text.starts_with("day:") {
            self.snapshot = None;
            self.loaded_date = None;
            if query.context.is_some() || !query.filters.is_empty() || query.limit == 0
                || query.limit > oml_plugin_sdk::protocol::MAX_RESULTS {
                return error(ErrorCode::InvalidRequest, "Invalid monthly calendar query");
            }
            let Some(today) = month::today() else {
                return error(ErrorCode::Internal, "Local date unavailable on this build");
            };
            let date = if query.text.is_empty() { today } else {
                let Some(date) = month::Date::parse(&query.text) else {
                    return error(ErrorCode::InvalidRequest, "Expected a Gregorian date (YYYY-MM-DD)");
                };
                date
            };
            let preferences = match Preferences::from_settings(&query.settings) {
                Ok(preferences) => preferences,
                Err(reason) => return error(ErrorCode::InvalidRequest, reason),
            };
            let indicators = self.month_cache.get(&mut self.provider, date, today, &preferences);
            self.permission_action = indicators.as_ref().err().and_then(|reason| reason.permission_action());
            let view = month::render_with_indicators(date, today, indicators.as_ref().copied(), &preferences);
            if oml_plugin_sdk::protocol::validate_results(&view.items, query.limit).is_err()
                || view.presentation.validate(&view.items).is_err() {
                return error(ErrorCode::InvalidRequest, "Calendar grid exceeds the result limit or is invalid");
            }
            self.current = Some(id);
            self.calendar_actions = view.actions;
            return ResponseMessage::PresentedResults { items: view.items, presentation: view.presentation };
        }
        let mut day_query = None;
        let day = if query.mode.as_deref() == Some("calendar") {
            let Some((date, text)) = query.text.strip_prefix("day:").and_then(|text| text.split_once(':')) else {
                return error(ErrorCode::InvalidRequest, "Invalid daily calendar query");
            };
            let Some(date) = month::Date::parse(date) else {
                return error(ErrorCode::InvalidRequest, "Invalid daily calendar date");
            };
            let mut scoped = query.clone();
            scoped.text = text.to_owned();
            day_query = Some(scoped);
            Some(date)
        } else {
            self.month_cache = month::MonthCache::default();
            None
        };
        if query.mode.as_deref() == Some("settings") {
            if !query.text.is_empty() || query.context.is_some() || !query.filters.is_empty() || query.limit != 1 {
                return error(ErrorCode::InvalidRequest, "Invalid settings query");
            }
            let preferences = match Preferences::from_settings(&query.settings) {
                Ok(preferences) => preferences,
                Err(reason) => return error(ErrorCode::InvalidRequest, reason),
            };
            let available = self.provider.check_access().and_then(|()| self.provider.catalogue(preferences.days));
            let presentation = presentation::settings_info(available);
            if presentation.validate(&[]).is_err() { return error(ErrorCode::Internal, "Invalid settings information"); }
            return ResponseMessage::PresentedResults { items: Vec::new(), presentation };
        }
        if (day.is_none() && query.mode.as_deref().is_some_and(|mode| mode != "schedule"))
            || query.context.is_some()
            || query.filters.keys().any(|id| id != "calendar")
        {
            return error(ErrorCode::InvalidRequest, "Unsupported Agenda mode, context or filter");
        }
        if query.limit == 0 || query.limit > oml_plugin_sdk::protocol::MAX_RESULTS {
            return error(ErrorCode::InvalidRequest, "Invalid result limit");
        }
        let preferences = match Preferences::from_settings(&query.settings) {
            Ok(preferences) => preferences,
            Err(reason) => return error(ErrorCode::InvalidRequest, reason),
        };
        let available = self.provider.check_access().and_then(|()| {
            if self.snapshot.is_none() || self.loaded_date != day || (day.is_none() && self.loaded_days != preferences.days) {
                self.snapshot = None;
                let mut snapshot = if let Some(date) = day {
                    let snapshot = self.provider.load_day(date.year, date.month, date.day)?;
                    let key = date.key();
                    if snapshot.events.iter().any(|event| event.day_key != key) { return Err(CalendarError::DecodeFailed); }
                    snapshot
                } else { self.provider.load(preferences.days)? };
                snapshot.events.sort_by(|a, b| (&a.day_key, a.order).cmp(&(&b.day_key, b.order)));
                self.snapshot = Some(snapshot);
                self.loaded_days = preferences.days;
                self.loaded_date = day;
            }
            Ok(())
        });
        let (items, mut presentation, targets) = match available {
            Ok(()) => {
                let snapshot = self.snapshot.as_ref().expect("loaded snapshot");
                if let Some(date) = day {
                    presentation::schedule_with_day(snapshot, day_query.as_ref().expect("scoped day query"), &preferences, Some(date))
                } else { presentation::schedule(snapshot, query, &preferences) }
            },
            Err(reason) => {
                self.snapshot = None;
                self.permission_action = reason.permission_action();
                presentation::unavailable(reason)
            }
        };
        if let Some(date) = day {
            presentation.navigation = Some(oml_plugin_sdk::presentation::QueryNavigation {
                prefix: format!("day:{}:", date.key()), back_query: date.key(),
            });
        }
        if oml_plugin_sdk::protocol::validate_results(&items, query.limit).is_err()
            || presentation.validate(&items).is_err()
        {
            return error(ErrorCode::Internal, "Invalid Agenda presentation");
        }
        self.current = Some(id);
        self.targets = targets;
        ResponseMessage::PresentedResults { items, presentation }
    }

    pub fn invoke(&mut self, invocation: &Invocation) -> ResponseMessage {
        if self.current != Some(invocation.query_id) {
            return error(ErrorCode::StaleResult, "Event selection is no longer current");
        }
        if !self.calendar_actions.is_empty() && invocation.result_id != "calendar-access" {
            let Some(action) = self.calendar_actions.get(&invocation.result_id)
                .filter(|action| action.action_id == invocation.action_id.as_str()) else {
                return error(ErrorCode::StaleResult, "Calendar selection is no longer current");
            };
            let outcome = Outcome::ReplaceQuery(action.query.clone());
            self.current = None;
            self.calendar_actions.clear();
            return ResponseMessage::Invoked { outcome };
        }
        if invocation.result_id == "calendar-access" {
            let Some(action) = self.permission_action.filter(|action| action.id() == invocation.action_id.as_str()) else {
                return error(ErrorCode::StaleResult, "Permission action is no longer current");
            };
            self.current = None;
            self.permission_action = None;
            self.snapshot = None;
            let monthly = !self.calendar_actions.is_empty();
            self.calendar_actions.clear();
            self.month_cache = month::MonthCache::default();
            // Consent can change externally while the status view is open.
            if self.provider.check_access().err().and_then(CalendarError::permission_action) != Some(action) {
                // No OS action is performed using a stale grant. The retained
                // monthly grid can safely request a new lease and show the new state.
                if monthly { return ResponseMessage::Invoked { outcome: Outcome::Done }; }
                return error(ErrorCode::StaleResult, "Calendar authorization changed; reopen Agenda");
            }
            let result = match action {
                PermissionAction::Request => self.provider.request_access(),
                PermissionAction::Settings => self.provider.open_settings(),
            };
            return match result {
                Ok(()) => ResponseMessage::Invoked { outcome: Outcome::Done },
                Err(_) if action == PermissionAction::Settings => error(ErrorCode::Internal, "Could not open System Settings. Open Privacy & Security → Calendars manually."),
                Err(reason) => error(ErrorCode::Internal, reason.message()),
            };
        }
        if let Err(reason) = self.provider.check_access() {
            self.current = None;
            self.targets.clear();
            self.permission_action = None;
            self.snapshot = None;
            return error(ErrorCode::Internal, reason.message());
        }
        let Some(target) = self.targets.get(&invocation.result_id) else {
            return error(ErrorCode::StaleResult, "Event selection is no longer current");
        };
        let outcome = match invocation.action_id.as_str() {
            "copy-details" => Some(Outcome::CopyText(target.details.clone())),
            "join-meeting" if target.joinable => target.meeting.as_ref().map(|m| Outcome::OpenUrl(m.url().into())),
            "copy-meeting-link" => target.meeting.as_ref().map(|m| Outcome::CopyText(m.url().into())),
            _ => None,
        };
        let Some(outcome) = outcome else {
            return error(ErrorCode::InvalidRequest, "Unknown or unavailable Agenda action");
        };
        self.current = None;
        self.targets.clear();
        ResponseMessage::Invoked { outcome }
    }

    pub fn cancel(&mut self, target: RequestId) {
        if self.current == Some(target) {
            self.current = None;
            self.targets.clear();
            self.calendar_actions.clear();
            self.permission_action = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oml_plugin_sdk::{manifest::{Lifecycle, Manifest}, protocol::MAX_RESULTS};
    use providers::DemoProvider;
    #[cfg(not(any(target_os = "macos", agenda_eds)))]
    use providers::NativeProvider;
    use std::{cell::Cell, rc::Rc};

    fn query(text: &str, limit: u16) -> Query {
        Query { text: text.into(), mode: Some("schedule".into()), limit, context: None, settings: Default::default(), filters: Default::default() }
    }

    struct CountingProvider(Rc<Cell<u32>>);
    impl CalendarProvider for CountingProvider {
        fn load(&mut self, days: u8) -> Result<Snapshot, CalendarError> {
            self.0.set(self.0.get() + 1);
            DemoProvider.load(days)
        }
    }

    #[test]
    fn manifest_declares_foreground_command() {
        let manifest = Manifest::from_reader(MANIFEST.as_bytes()).unwrap();
        assert_eq!(manifest.lifecycle, Lifecycle::Session);
        assert_eq!(manifest.id, ID);
        assert!(manifest.capabilities.contains(&oml_plugin_sdk::manifest::Capability::OpenUrl));
        let command = manifest.command("schedule").unwrap();
        assert!(command.global_shortcut);
        assert_eq!(command.mode, "schedule");
        let calendar = manifest.command("calendar").unwrap();
        assert!(calendar.global_shortcut);
        assert_eq!(calendar.mode, "calendar");
    }

    #[cfg(agenda_local_date)]
    #[test]
    fn calendar_grid_remains_available_when_access_is_denied() {
        struct NoCalendarAccess;
        impl CalendarProvider for NoCalendarAccess {
            fn check_access(&self) -> Result<(), CalendarError> { Err(CalendarError::Denied) }
            fn request_access(&mut self) -> Result<(), CalendarError> { panic!("calendar must not request access") }
            fn load(&mut self, _: u8) -> Result<Snapshot, CalendarError> { panic!("calendar must not read events") }
            fn load_month(&mut self, _: u32, _: u32) -> Result<MonthEvents, CalendarError> { panic!("calendar must not read denied access") }
        }
        let mut agenda = Agenda::new(NoCalendarAccess);
        let mut request = query("2024-02-29", MAX_RESULTS);
        request.mode = Some("calendar".into());
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &request) else {
            panic!("expected a monthly grid");
        };
        assert_eq!(presentation.summary.unwrap().title, "February 2024");
        assert_eq!(presentation.grid.as_ref().unwrap().date_jump, Some(oml_plugin_sdk::presentation::GridDateJump { year: 2024, month: 2 }));
        assert!(presentation.grid.as_ref().unwrap().cells.iter().all(|cell| cell.markers.is_empty()));
        assert_eq!(presentation.preferred_result.as_deref(), Some("day-2024-02-29"));
        assert_eq!(items.len(), 35);
        assert_eq!(presentation.grid.as_ref().unwrap().recovery.as_ref().unwrap().result_id.as_deref(), Some("calendar-access"));
        let action = Invocation { query_id: 1, result_id: "next-year".into(), action_id: "change-page".into() };
        assert_eq!(agenda.invoke(&action), ResponseMessage::Invoked { outcome: Outcome::ReplaceQuery("2025-02-28".into()) });
        assert!(matches!(agenda.invoke(&action), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        request.text = "2025-02-28".into();
        assert!(matches!(agenda.query(2, &request), ResponseMessage::PresentedResults { .. }));
        agenda.cancel(2);
        assert!(matches!(agenda.invoke(&Invocation { query_id: 2, ..action }), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        request.text = "2025-02-29".into();
        assert!(matches!(agenda.query(3, &request), ResponseMessage::Error { code: ErrorCode::InvalidRequest, .. }));
    }

    #[cfg(agenda_local_date)]
    #[test]
    fn marked_day_opens_scoped_schedule_and_restores_month_without_reload() {
        struct Provider { months: usize, days: usize, allowed: bool }
        impl CalendarProvider for Provider {
            fn check_access(&self) -> Result<(), CalendarError> {
                if self.allowed { Ok(()) } else { Err(CalendarError::Denied) }
            }
            fn load(&mut self, _: u8) -> Result<Snapshot, CalendarError> { panic!("must not load today's range") }
            fn load_day(&mut self, year: u32, month: u32, day: u32) -> Result<Snapshot, CalendarError> {
                self.days += 1;
                DemoProvider.load_day(year, month, day)
            }
            fn load_month(&mut self, year: u32, month: u32) -> Result<MonthEvents, CalendarError> {
                self.months += 1;
                DemoProvider.load_month(year, month)
            }
        }
        let mut agenda = Agenda::new(Provider { months: 0, days: 0, allowed: true });
        let mut request = query("2024-02-29", MAX_RESULTS);
        request.mode = Some("calendar".into());
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(1, &request) else { panic!("grid") };
        assert_eq!(items.iter().find(|item| item.id == "day-2024-02-04").unwrap().actions[0].id, "open-day");
        let action = Invocation { query_id: 1, result_id: "day-2024-02-04".into(), action_id: "open-day".into() };
        assert_eq!(agenda.invoke(&action), ResponseMessage::Invoked { outcome: Outcome::ReplaceQuery("day:2024-02-04:".into()) });
        assert!(matches!(agenda.invoke(&action), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        request.text = "day:2024-02-04:".into();
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(2, &request) else { panic!("day") };
        assert_eq!(items.len(), 4);
        assert_eq!(presentation.summary.as_ref().unwrap().title, "4 February 2024");
        assert_eq!(presentation.navigation.as_ref().unwrap().back_query, "2024-02-04");
        assert!(presentation.grid.is_none());
        assert!(presentation.validate(&items).is_ok());
        request.text.push_str("stand-up");
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(3, &request) else { panic!("filtered day") };
        assert_eq!(items.len(), 1);
        assert!(presentation.navigation.unwrap().matches_query(&request.text));
        assert_eq!(agenda.provider.days, 1);
        request.text = "2024-02-04".into();
        let ResponseMessage::PresentedResults { presentation, .. } = agenda.query(4, &request) else { panic!("return grid") };
        assert_eq!(presentation.preferred_result.as_deref(), Some("day-2024-02-04"));
        assert!(presentation.navigation.is_none());
        assert!(agenda.snapshot.is_none());
        assert_eq!(agenda.provider.months, 1);
        agenda.provider.allowed = false;
        request.text = "day:2024-02-04:".into();
        let ResponseMessage::PresentedResults { presentation, .. } = agenda.query(5, &request) else { panic!("denied day") };
        assert!(presentation.status.is_some());
        assert!(presentation.navigation.is_some());
        assert_eq!(agenda.provider.days, 1);
        agenda.provider.allowed = true;
        for (id, query_text, year, month) in [(6, "2028-08-01", 2028, 8), (7, "2020-09-15", 2020, 9)] {
            request.text = query_text.into();
            let ResponseMessage::PresentedResults { presentation, .. } = agenda.query(id, &request) else { panic!("destination grid") };
            assert_eq!(presentation.grid.unwrap().date_jump, Some(oml_plugin_sdk::presentation::GridDateJump { year, month }));
            assert_eq!(presentation.preferred_result, Some(format!("day-{query_text}")));
        }
        assert_eq!(agenda.provider.months, 3);
        assert_eq!(agenda.provider.days, 1);
    }

    #[test]
    fn settings_query_returns_only_choices_and_never_prompts() {
        let mut agenda = Agenda::new(DemoProvider);
        let mut request = query("", 1);
        request.mode = Some("settings".into());
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &request) else { panic!("expected settings information") };
        assert!(items.is_empty());
        assert!(presentation.summary.is_none());
        assert!(presentation.validate(&items).is_ok());
        let info = presentation.settings_info.unwrap();
        assert_eq!(info.status, "Demo calendar data");
        assert_eq!(info.choices[0].options.len(), 3);
        assert!(info.choices[0].options.iter().any(|option| option.value == "id:Work (demo)"));
        assert!(matches!(agenda.invoke(&Invocation { query_id: 1, result_id: "calendar-access".into(), action_id: "request-access".into() }), ResponseMessage::Error { .. }));
    }

    #[test]
    fn stable_calendar_selection_includes_empty_calendars() {
        use oml_plugin_sdk::settings::Value;
        let mut snapshot = DemoProvider.load(7).unwrap();
        snapshot.calendars.push(CalendarIdentity { id: "empty-calendar".into(), name: "Empty calendar".into(), source: None });
        let mut request = query("", MAX_RESULTS);
        request.settings.insert("default-calendar".into(), Value::Text("id:empty-calendar".into()));
        let preferences = Preferences::from_settings(&request.settings).unwrap();
        let (items, presentation, _) = presentation::schedule(&snapshot, &request, &preferences);
        assert!(items.is_empty());
        assert!(presentation.validate(&items).is_ok());
        let filter = &presentation.filters[0];
        assert!(filter.options.iter().any(|option| option.id == filter.selected && option.label == "Empty calendar"));
    }

    #[test]
    fn snapshot_is_reused_and_empty_results_remain_presented() {
        let calls = Rc::new(Cell::new(0));
        let mut agenda = Agenda::new(CountingProvider(calls.clone()));
        for (id, text, count) in [(1, "", 7), (2, "STAND-UP", 3), (3, "not present", 0), (4, "", 7)] {
            let ResponseMessage::PresentedResults { items, presentation } = agenda.query(id, &query(text, MAX_RESULTS)) else { panic!("expected presented results") };
            assert_eq!(items.len(), count);
            assert!(presentation.summary.unwrap().title.contains("Demo"));
        }
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn range_changes_reload_snapshot_but_visibility_changes_do_not() {
        use oml_plugin_sdk::settings::Value;
        let calls = Rc::new(Cell::new(0));
        let mut agenda = Agenda::new(CountingProvider(calls.clone()));
        let mut request = query("", MAX_RESULTS);
        request.settings.insert("schedule-days".into(), Value::Integer(1));
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(1, &request) else { panic!("expected results") };
        assert_eq!(items.len(), 3);
        assert_eq!(calls.get(), 1);
        request.settings.insert("show-past".into(), Value::Boolean(false));
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(2, &request) else { panic!("expected results") };
        assert_eq!(items.len(), 2);
        assert_eq!(calls.get(), 1);
        request.settings.insert("schedule-days".into(), Value::Integer(2));
        request.settings.insert("show-all-day".into(), Value::Boolean(false));
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(3, &request) else { panic!("expected results") };
        assert_eq!(items.len(), 4);
        assert!(items.iter().all(|item| item.title != "Demo out of office"));
        assert_eq!(calls.get(), 2);
        request.settings.insert("schedule-days".into(), Value::Integer(31));
        assert!(matches!(agenda.query(4, &request), ResponseMessage::Error { code: ErrorCode::InvalidRequest, .. }));
        assert_eq!(calls.get(), 2);
        assert!(matches!(agenda.invoke(&Invocation { query_id: 3, result_id: "event-2".into(), action_id: "copy-details".into() }), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
    }

    #[test]
    fn default_calendar_can_be_overridden_including_all() {
        use oml_plugin_sdk::settings::Value;
        let mut agenda = Agenda::new(DemoProvider);
        let mut request = query("", MAX_RESULTS);
        request.settings.insert("default-calendar".into(), Value::Text("Personal (demo)".into()));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &request) else { panic!("expected schedule") };
        assert_eq!(items.len(), 1);
        assert_ne!(presentation.filters[0].selected, "all");
        request.filters.insert("calendar".into(), "all".into());
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(2, &request) else { panic!("expected schedule") };
        assert_eq!(items.len(), 7);
        assert_eq!(presentation.filters[0].selected, "all");
        request.filters.clear();
        request.settings.insert("show-all-day".into(), Value::Boolean(false));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(3, &request) else { panic!("expected empty filtered schedule") };
        assert!(items.is_empty());
        assert_ne!(presentation.filters[0].selected, "all");
        request.settings.insert("default-calendar".into(), Value::Text("Missing calendar".into()));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(4, &request) else { panic!("expected schedule") };
        assert_eq!(items.len(), 6);
        assert_eq!(presentation.filters[0].selected, "all");
    }

    #[test]
    fn ambiguous_default_calendar_falls_back_to_all() {
        let mut snapshot = DemoProvider.load(7).unwrap();
        for event in &mut snapshot.events { event.calendar = "Calendar".into(); }
        let preferences = Preferences { default_calendar: "Calendar".into(), ..Preferences::default() };
        let (items, presentation, _) = presentation::schedule(&snapshot, &query("", MAX_RESULTS), &preferences);
        assert_eq!(items.len(), 7);
        assert_eq!(presentation.filters[0].selected, "all");
    }

    #[test]
    fn calendar_filter_combines_with_search_and_keeps_snapshot_and_targets_scoped() {
        let calls = Rc::new(Cell::new(0));
        let mut agenda = Agenda::new(CountingProvider(calls.clone()));
        let ResponseMessage::PresentedResults { presentation, .. } = agenda.query(1, &query("", MAX_RESULTS)) else { panic!("expected schedule"); };
        let filter = &presentation.filters[0];
        let personal = filter.options.iter().find(|option| option.label == "Personal (demo)").unwrap().id.clone();
        let mut request = query("", MAX_RESULTS);
        request.filters.insert("calendar".into(), personal.clone());
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(2, &request) else { panic!("expected filtered schedule"); };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Demo out of office");
        assert_eq!(presentation.filters[0].selected, personal);
        assert!(presentation.summary.unwrap().secondary.is_none());
        assert!(items[0].preview.as_ref().unwrap().contains("Calendar: Personal (demo)"));
        request.text = "stand-up".into();
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(3, &request) else { panic!("expected empty schedule"); };
        assert!(items.is_empty());
        assert_eq!(presentation.filters[0].selected, personal);
        assert_eq!(calls.get(), 1);
        request.filters.insert("calendar".into(), "all".into());
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(4, &request) else { panic!("expected schedule"); };
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn calendar_source_labels_distinguish_accounts_without_changing_ids() {
        let mut snapshot = DemoProvider.load(7).unwrap();
        for event in &mut snapshot.events { event.calendar = "Calendar".into(); }
        let ids = presentation::calendar_names(&snapshot).into_keys().collect::<Vec<_>>();
        snapshot.calendars = ids.iter().enumerate().map(|(index, id)| CalendarIdentity {
            id: id.clone(), name: "Calendar".into(), source: Some(if index == 0 { "iCloud" } else { "Exchange" }.into()),
        }).collect();
        let (_, list, _) = presentation::schedule(&snapshot, &query("", MAX_RESULTS), &Preferences::default());
        let labels = list.filters[0].options.iter().map(|option| option.label.as_str()).collect::<Vec<_>>();
        assert_eq!(labels, vec!["All calendars", "Calendar · iCloud", "Calendar · Exchange"]);
        let info = presentation::settings_info(Ok((snapshot.calendars.clone(), false))).settings_info.unwrap();
        assert_eq!(info.choices[0].options[1].value, format!("id:{}", ids[0]));
        assert_eq!(info.choices[0].options[1].label, labels[1]);
        assert_eq!(info.choices[0].options[2].label, labels[2]);
        // Existing stored IDs, not account labels, remain the selection key.
        let preferences = Preferences { default_calendar: format!("id:{}", ids[0]), ..Preferences::default() };
        let (_, list, _) = presentation::schedule(&snapshot, &query("", MAX_RESULTS), &preferences);
        assert_eq!(list.filters[0].selected, "calendar-0");
    }

    #[test]
    fn calendar_filters_distinguish_duplicate_display_names() {
        let mut snapshot = DemoProvider.load(7).unwrap();
        for event in &mut snapshot.events { event.calendar = "Calendar".into(); }
        let (_, presentation, _) = presentation::schedule(&snapshot, &query("", MAX_RESULTS), &Preferences::default());
        let options = &presentation.filters[0].options;
        assert_eq!(options.len(), 3);
        assert_ne!(options[1].label, options[2].label);
        let mut request = query("", MAX_RESULTS);
        request.filters.insert("calendar".into(), options[1].id.clone());
        let (items, _, _) = presentation::schedule(&snapshot, &request, &Preferences::default());
        assert_eq!(items.len(), 1);
        request.filters.insert("calendar".into(), "missing".into());
        let (items, presentation, _) = presentation::schedule(&snapshot, &request, &Preferences::default());
        assert_eq!(items.len(), 7);
        assert_eq!(presentation.filters[0].selected, "all");
    }

    #[test]
    fn bounded_groups_follow_result_order_and_ids_survive_filtering() {
        let mut agenda = Agenda::new(DemoProvider);
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &query("", 4)) else { panic!("expected results") };
        assert_eq!(items.len(), 4);
        assert_eq!(presentation.groups.len(), 2);
        assert!(presentation.validate(&items).is_ok());
        assert_eq!(presentation.rows[0].tone, oml_plugin_sdk::presentation::Tone::Muted);
        let first = &items[0].id;
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(2, &query("stand-up", MAX_RESULTS)) else { panic!("expected results") };
        assert_eq!(&items[0].id, first);
    }

    #[test]
    fn only_current_visible_action_targets_can_be_copied() {
        let mut agenda = Agenda::new(DemoProvider);
        agenda.query(1, &query("", MAX_RESULTS));
        agenda.query(2, &query("refinement", MAX_RESULTS));
        let mut invocation = Invocation { query_id: 1, result_id: "event-2".into(), action_id: "copy-details".into() };
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        invocation.query_id = 2;
        invocation.result_id = "event-0".into();
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        invocation.result_id = "event-2".into();
        let ResponseMessage::Invoked { outcome: Outcome::CopyText(text) } = agenda.invoke(&invocation) else { panic!("expected copy") };
        assert!(text.starts_with("Fictional demo event\nDemo refinement"));
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
    }

    #[test]
    fn cancellation_clears_action_targets() {
        let mut agenda = Agenda::new(DemoProvider);
        agenda.query(1, &query("", MAX_RESULTS));
        agenda.cancel(1);
        assert!(matches!(agenda.invoke(&Invocation { query_id: 1, result_id: "event-0".into(), action_id: "copy-details".into() }), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
    }

    #[cfg(not(any(target_os = "macos", agenda_eds)))]
    #[test]
    fn native_provider_never_returns_fictional_events() {
        let mut agenda = Agenda::new(NativeProvider);
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &query("", MAX_RESULTS)) else { panic!("expected status presentation") };
        assert!(items.is_empty());
        let reason = if cfg!(target_os = "linux") { CalendarError::LinuxDependenciesMissing } else { CalendarError::UnsupportedPlatform };
        assert_eq!(presentation.summary.unwrap().subtitle.unwrap(), reason.message());
    }

    struct PermissionProvider {
        state: Rc<Cell<Result<(), CalendarError>>>,
        requests: Rc<Cell<u32>>,
        settings_opens: Rc<Cell<u32>>,
    }
    impl CalendarProvider for PermissionProvider {
        fn check_access(&self) -> Result<(), CalendarError> { self.state.get() }
        fn load(&mut self, _days: u8) -> Result<Snapshot, CalendarError> {
            self.check_access()?;
            Ok(Snapshot { events: Vec::new(), calendars: Vec::new(), demo: false })
        }
        fn load_month(&mut self, year: u32, month: u32) -> Result<MonthEvents, CalendarError> {
            self.check_access()?;
            DemoProvider.load_month(year, month)
        }
        fn request_access(&mut self) -> Result<(), CalendarError> {
            self.requests.set(self.requests.get() + 1);
            Ok(())
        }
        fn open_settings(&mut self) -> Result<(), CalendarError> {
            self.settings_opens.set(self.settings_opens.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn settings_probe_does_not_request_denied_or_undetermined_permissions() {
        let state = Rc::new(Cell::new(Err(CalendarError::NotDetermined)));
        let requests = Rc::new(Cell::new(0));
        let settings_opens = Rc::new(Cell::new(0));
        let mut agenda = Agenda::new(PermissionProvider { state: state.clone(), requests: requests.clone(), settings_opens: settings_opens.clone() });
        let mut request = query("", 1);
        request.mode = Some("settings".into());
        for (id, reason) in [(1, CalendarError::NotDetermined), (2, CalendarError::Denied)] {
            state.set(Err(reason));
            let ResponseMessage::PresentedResults { items, presentation } = agenda.query(id, &request) else { panic!("expected settings status") };
            assert!(items.is_empty());
            let info = presentation.settings_info.unwrap();
            assert_eq!(info.status, reason.message());
            assert!(info.choices.is_empty());
        }
        assert_eq!(requests.get(), 0);
        assert_eq!(settings_opens.get(), 0);
    }

    #[cfg(agenda_local_date)]
    #[test]
    fn calendar_permission_recovery_is_explicit_and_refreshes_the_same_month() {
        let state = Rc::new(Cell::new(Err(CalendarError::NotDetermined)));
        let requests = Rc::new(Cell::new(0));
        let opens = Rc::new(Cell::new(0));
        let mut agenda = Agenda::new(PermissionProvider { state: state.clone(), requests: requests.clone(), settings_opens: opens.clone() });
        let mut request = query("2024-02-04", MAX_RESULTS);
        request.mode = Some("calendar".into());
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &request) else { panic!("expected grid"); };
        assert!(presentation.validate(&items).is_ok());
        assert_eq!(presentation.preferred_result.as_deref(), Some("day-2024-02-04"));
        assert_eq!(presentation.grid.as_ref().unwrap().recovery.as_ref().unwrap().result_id.as_deref(), Some("calendar-access"));
        assert_eq!(requests.get(), 0);
        let mut action = Invocation { query_id: 0, result_id: "calendar-access".into(), action_id: "request-access".into() };
        assert!(matches!(agenda.invoke(&action), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        action.query_id = 1;
        assert_eq!(agenda.invoke(&action), ResponseMessage::Invoked { outcome: Outcome::Done });
        assert_eq!(requests.get(), 1);
        assert!(matches!(agenda.invoke(&action), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        // The helper returns immediately; later the OS changes authorization.
        state.set(Ok(()));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(2, &request) else { panic!("expected refreshed grid"); };
        assert!(presentation.validate(&items).is_ok());
        assert_eq!(presentation.preferred_result.as_deref(), Some("day-2024-02-04"));
        let grid = presentation.grid.unwrap();
        assert!(grid.recovery.is_none());
        assert!(grid.cells.iter().any(|cell| !cell.markers.is_empty() && cell.preview.is_some()));
        state.set(Err(CalendarError::Denied));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(3, &request) else { panic!("expected denied grid"); };
        assert!(presentation.validate(&items).is_ok());
        assert!(items.iter().any(|item| item.id == "calendar-access" && item.actions[0].id == "open-settings"));
        assert_eq!(opens.get(), 0);
        action.query_id = 3;
        assert!(matches!(agenda.invoke(&action), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        action.action_id = "open-settings".into();
        assert_eq!(agenda.invoke(&action), ResponseMessage::Invoked { outcome: Outcome::Done });
        assert_eq!(opens.get(), 1);
        state.set(Err(CalendarError::Restricted));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(4, &request) else { panic!("expected restricted grid"); };
        assert!(presentation.validate(&items).is_ok());
        assert!(presentation.grid.unwrap().recovery.unwrap().result_id.is_none());
        assert!(!items.iter().any(|item| item.id == "calendar-access"));
    }

    #[test]
    fn permission_request_requires_current_explicit_action() {
        let state = Rc::new(Cell::new(Err(CalendarError::NotDetermined)));
        let requests = Rc::new(Cell::new(0));
        let mut agenda = Agenda::new(PermissionProvider { state: state.clone(), requests: requests.clone(), settings_opens: Rc::new(Cell::new(0)) });
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(1, &query("", MAX_RESULTS)) else { panic!("expected status") };
        assert_eq!(items[0].id, "calendar-access");
        assert_eq!(requests.get(), 0);
        let mut invocation = Invocation { query_id: 0, result_id: "calendar-access".into(), action_id: "request-access".into() };
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        invocation.query_id = 1;
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Invoked { outcome: Outcome::Done }));
        assert_eq!(requests.get(), 1);
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { .. }));
        state.set(Ok(()));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(2, &query("", MAX_RESULTS)) else { panic!("expected schedule") };
        assert!(items.is_empty());
        assert_eq!(presentation.summary.unwrap().title, "Your schedule");
        state.set(Err(CalendarError::Denied));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(3, &query("", MAX_RESULTS)) else { panic!("expected denied") };
        assert_eq!(items[0].actions[0].id, "open-settings");
        assert_eq!(presentation.summary.unwrap().subtitle.unwrap(), CalendarError::Denied.message());
        assert!(agenda.snapshot.is_none());
    }

    #[test]
    fn denied_settings_action_is_explicit_and_checks_current_authorization() {
        let state = Rc::new(Cell::new(Err(CalendarError::Denied)));
        let requests = Rc::new(Cell::new(0));
        let opens = Rc::new(Cell::new(0));
        let mut agenda = Agenda::new(PermissionProvider { state: state.clone(), requests: requests.clone(), settings_opens: opens.clone() });
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(1, &query("", MAX_RESULTS)) else { panic!("expected denied status") };
        assert_eq!(items[0].actions[0].id, "open-settings");
        assert_eq!(opens.get(), 0);
        let mut invocation = Invocation { query_id: 1, result_id: "calendar-access".into(), action_id: "request-access".into() };
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        invocation.action_id = "open-settings".into();
        state.set(Ok(()));
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        assert_eq!(opens.get(), 0);
        state.set(Err(CalendarError::Denied));
        let _ = agenda.query(2, &query("", MAX_RESULTS));
        invocation.query_id = 2;
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Invoked { outcome: Outcome::Done }));
        assert_eq!(opens.get(), 1);
        assert_eq!(requests.get(), 0);
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        state.set(Err(CalendarError::Restricted));
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(3, &query("", MAX_RESULTS)) else { panic!("expected restricted status") };
        assert!(items.is_empty());
        assert_eq!(opens.get(), 1);
    }

    struct MeetingProvider {
        demo: bool,
        allowed: Rc<Cell<bool>>,
    }

    impl CalendarProvider for MeetingProvider {
        fn check_access(&self) -> Result<(), CalendarError> {
            if self.allowed.get() { Ok(()) } else { Err(CalendarError::Denied) }
        }

        fn load(&mut self, days: u8) -> Result<Snapshot, CalendarError> {
            self.check_access()?;
            let mut snapshot = DemoProvider.load(days)?;
            snapshot.demo = self.demo;
            for event in &mut snapshot.events[..3] {
                event.meeting = meetings::Meeting::parse("https://teams.microsoft.com/meet/123?p=synthetic-token");
            }
            Ok(snapshot)
        }
    }

    #[test]
    fn current_and_upcoming_meetings_have_join_primary_and_past_does_not() {
        let mut agenda = Agenda::new(MeetingProvider { demo: false, allowed: Rc::new(Cell::new(true)) });
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &query("", MAX_RESULTS)) else { panic!("expected results") };
        assert_eq!(items[0].actions[0].id, "copy-details");
        assert!(items[0].actions.iter().all(|action| action.id != "join-meeting"));
        assert_eq!(items[1].actions[0].id, "join-meeting");
        assert_eq!(items[2].actions[0].id, "join-meeting");
        assert_eq!(items[3].actions.len(), 1);
        assert_eq!(presentation.preferred_result.as_deref(), Some(items[1].id.as_str()));
        assert!(presentation.details_on_activate.contains(&items[0].id));
        assert!(!presentation.details_on_activate.contains(&items[1].id));
        assert!(presentation.details_on_activate.contains(&items[3].id));
        assert!(presentation.rows[1].accessories.iter().any(|a| a.text.as_deref() == Some("Teams")));
        assert!(presentation.validate(&items).is_ok());
        assert!(!format!("{items:?} {presentation:?}").contains("synthetic-token"));
    }

    #[test]
    fn preferred_result_is_scoped_to_visible_matches() {
        let mut agenda = Agenda::new(MeetingProvider { demo: false, allowed: Rc::new(Cell::new(true)) });
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &query("Demo stand-up", MAX_RESULTS)) else { panic!("expected results") };
        assert_eq!(presentation.preferred_result.as_deref(), Some(items[1].id.as_str()));
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(2, &query("no matching event", MAX_RESULTS)) else { panic!("expected results") };
        assert!(items.is_empty() && presentation.preferred_result.is_none() && presentation.details_on_activate.is_empty());
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(3, &query("Demo out of office", MAX_RESULTS)) else { panic!("expected results") };
        assert_eq!(presentation.preferred_result.as_deref(), Some(items[0].id.as_str()));
        assert_eq!(presentation.details_on_activate, vec![items[0].id.clone()]);
    }

    #[test]
    fn explicit_join_and_copy_preserve_link_and_invalidate_previous_targets() {
        let mut agenda = Agenda::new(MeetingProvider { demo: false, allowed: Rc::new(Cell::new(true)) });
        let link = "https://teams.microsoft.com/meet/123?p=synthetic-token";
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(1, &query("refinement", MAX_RESULTS)) else { panic!("expected results") };
        let mut invocation = Invocation { query_id: 1, result_id: items[0].id.clone(), action_id: "join-meeting".into() };
        let ResponseMessage::Invoked { outcome: Outcome::OpenUrl(url) } = agenda.invoke(&invocation) else { panic!("expected URL outcome") };
        assert_eq!(url, link);
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        let _ = agenda.query(2, &query("refinement", MAX_RESULTS));
        invocation.query_id = 2;
        invocation.action_id = "copy-meeting-link".into();
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Invoked { outcome: Outcome::CopyText(url) } if url == link));
    }

    #[test]
    fn revoked_permission_and_hidden_or_past_events_cannot_join() {
        let allowed = Rc::new(Cell::new(true));
        let mut agenda = Agenda::new(MeetingProvider { demo: false, allowed: allowed.clone() });
        let _ = agenda.query(1, &query("", MAX_RESULTS));
        let mut invocation = Invocation { query_id: 1, result_id: "event-0".into(), action_id: "join-meeting".into() };
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::InvalidRequest, .. }));
        let _ = agenda.query(2, &query("refinement", MAX_RESULTS));
        invocation.query_id = 2;
        invocation.result_id = "event-1".into();
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { code: ErrorCode::StaleResult, .. }));
        invocation.result_id = "event-2".into();
        allowed.set(false);
        assert!(matches!(agenda.invoke(&invocation), ResponseMessage::Error { .. }));
        assert!(agenda.snapshot.is_none());
        assert!(agenda.targets.is_empty());
    }

    #[test]
    fn demo_never_exposes_join_or_copy_link_actions_even_with_candidates() {
        let mut agenda = Agenda::new(MeetingProvider { demo: true, allowed: Rc::new(Cell::new(true)) });
        let ResponseMessage::PresentedResults { items, .. } = agenda.query(1, &query("", MAX_RESULTS)) else { panic!("expected results") };
        assert!(items.iter().all(|item| item.actions.len() == 1 && item.actions[0].id == "copy-details"));
        assert!(matches!(agenda.invoke(&Invocation { query_id: 1, result_id: "event-2".into(), action_id: "join-meeting".into() }), ResponseMessage::Error { .. }));
    }


    #[test]
    fn permission_screen_and_event_summary_use_generic_presentation() {
        use oml_plugin_sdk::presentation::StatusKind;
        let (items, list, _) = presentation::unavailable(CalendarError::NotDetermined);
        assert_eq!(list.status, Some(StatusKind::Info));
        assert_eq!(items.len(), 1);
        assert!(list.validate(&items).is_ok());
        let (items, list, _) = presentation::unavailable(CalendarError::Denied);
        assert_eq!(list.status, Some(StatusKind::Error));
        assert_eq!(items[0].actions[0].id, "open-settings");
        assert!(list.validate(&items).is_ok());
        let mut agenda = Agenda::new(DemoProvider);
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &query("refinement", MAX_RESULTS)) else { panic!("expected results") };
        assert!(presentation.status.is_none());
        let next = presentation.summary.unwrap().secondary.unwrap();
        assert_eq!(next.label, "In progress");
        assert_eq!(next.value, "Demo technical review");
        assert!(next.detail.as_deref().unwrap().contains("11:00"));
        assert!(items[0].subtitle.is_none());
        assert!(items[0].preview.as_ref().unwrap().contains("Work (demo)"));
        assert!(items[0].preview.as_ref().unwrap().contains("Attendees: 12"));
    }

}
