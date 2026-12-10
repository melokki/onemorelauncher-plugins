//! Calendar domain and foreground snapshot, independent of OS calendar APIs.
mod presentation;
pub mod providers;

use oml_plugin_sdk::protocol::{ErrorCode, Invocation, Outcome, Query, RequestId, ResponseMessage};
use providers::CalendarProvider;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventStatus {
    Past,
    Current,
    Upcoming,
}

/// Providers normalize dates and times to the user's local calendar. The day
/// key is chronological (e.g. YYYY-MM-DD); order sorts events within that day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub day_key: String,
    pub day_label: String,
    pub order: i64,
    pub title: String,
    pub calendar: String,
    pub time: String,
    pub status: EventStatus,
    pub attendees: Option<u32>,
    pub recurring: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub events: Vec<Event>,
    /// Visible on every response, including empty demo searches.
    pub demo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarError {
    NotImplemented,
    UnsupportedPlatform,
}

impl CalendarError {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotImplemented => "Native calendar access is not connected yet.",
            Self::UnsupportedPlatform => "Calendar access is not available on this platform yet.",
        }
    }
}

pub const ID: &str = "org.onemorelauncher.agenda";
pub const MANIFEST: &str = include_str!("../plugin.ron");

pub(crate) fn error(code: ErrorCode, message: impl Into<String>) -> ResponseMessage {
    ResponseMessage::Error { code, message: message.into() }
}

/// Snapshot and action targets live only in this connection's process memory.
pub struct Agenda<P> {
    provider: P,
    snapshot: Option<Result<Snapshot, CalendarError>>,
    current: Option<RequestId>,
    copies: BTreeMap<String, String>,
}

impl<P: CalendarProvider> Agenda<P> {
    pub fn new(provider: P) -> Self {
        Self { provider, snapshot: None, current: None, copies: BTreeMap::new() }
    }

    pub fn query(&mut self, id: RequestId, query: &Query) -> ResponseMessage {
        self.current = None;
        self.copies.clear();
        if query.mode.as_deref().is_some_and(|mode| mode != "schedule")
            || query.context.is_some() || !query.settings.is_empty()
        {
            return error(ErrorCode::InvalidRequest, "Unsupported Agenda mode, context or settings");
        }
        if query.limit == 0 || query.limit > oml_plugin_sdk::protocol::MAX_RESULTS {
            return error(ErrorCode::InvalidRequest, "Invalid result limit");
        }
        let snapshot = self.snapshot.get_or_insert_with(|| {
            let mut snapshot = self.provider.load()?;
            snapshot.events.sort_by(|a, b| (&a.day_key, a.order).cmp(&(&b.day_key, b.order)));
            Ok(snapshot)
        });
        let (items, presentation, copies) = match snapshot {
            Ok(snapshot) => presentation::schedule(snapshot, query),
            Err(reason) => presentation::unavailable(*reason),
        };
        if oml_plugin_sdk::protocol::validate_results(&items, query.limit).is_err()
            || presentation.validate(&items).is_err()
        {
            return error(ErrorCode::Internal, "Invalid Agenda presentation");
        }
        self.current = Some(id);
        self.copies = copies;
        ResponseMessage::PresentedResults { items, presentation }
    }

    pub fn invoke(&mut self, invocation: &Invocation) -> ResponseMessage {
        if self.current != Some(invocation.query_id) {
            return error(ErrorCode::StaleResult, "Event selection is no longer current");
        }
        if invocation.action_id != "copy-details" {
            return error(ErrorCode::InvalidRequest, "Unknown Agenda action");
        }
        let Some(details) = self.copies.remove(&invocation.result_id) else {
            return error(ErrorCode::StaleResult, "Event selection is no longer current");
        };
        self.current = None;
        self.copies.clear();
        ResponseMessage::Invoked { outcome: Outcome::CopyText(details) }
    }

    pub fn cancel(&mut self, target: RequestId) {
        if self.current == Some(target) {
            self.current = None;
            self.copies.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oml_plugin_sdk::{manifest::{Lifecycle, Manifest}, protocol::MAX_RESULTS};
    use providers::{DemoProvider, NativeProvider};
    use std::{cell::Cell, rc::Rc};

    fn query(text: &str, limit: u16) -> Query {
        Query { text: text.into(), mode: Some("schedule".into()), limit, context: None, settings: Default::default() }
    }

    struct CountingProvider(Rc<Cell<u32>>);
    impl CalendarProvider for CountingProvider {
        fn load(&mut self) -> Result<Snapshot, CalendarError> {
            self.0.set(self.0.get() + 1);
            DemoProvider.load()
        }
    }

    #[test]
    fn manifest_declares_foreground_command() {
        let manifest = Manifest::from_reader(MANIFEST.as_bytes()).unwrap();
        assert_eq!(manifest.lifecycle, Lifecycle::Session);
        assert_eq!(manifest.id, ID);
        let command = manifest.command("schedule").unwrap();
        assert!(command.global_shortcut);
        assert_eq!(command.mode, "schedule");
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

    #[test]
    fn native_provider_never_returns_fictional_events() {
        let mut agenda = Agenda::new(NativeProvider);
        let ResponseMessage::PresentedResults { items, presentation } = agenda.query(1, &query("", MAX_RESULTS)) else { panic!("expected status presentation") };
        assert!(items.is_empty());
        assert_eq!(presentation.summary.unwrap().subtitle.unwrap(), if cfg!(target_os = "macos") { CalendarError::NotImplemented.message() } else { CalendarError::UnsupportedPlatform.message() });
    }
}
