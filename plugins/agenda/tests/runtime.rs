//! Exercise the actual native executable using the host runtime.
use oml_plugin_runtime::{Approval, Cancellation, Package, Session};
use oml_plugin_sdk::manifest::Capability;
#[cfg(any(agenda_local_date, feature = "demo-calendar", not(any(target_os = "macos", agenda_eds))))]
use oml_plugin_sdk::protocol::Query;
#[cfg(any(agenda_local_date, feature = "demo-calendar"))]
use oml_plugin_sdk::protocol::{Invocation, Outcome};
use std::{fs, path::PathBuf, sync::atomic::{AtomicUsize, Ordering}, time::{Duration, SystemTime, UNIX_EPOCH}};

const ID: &str = "org.onemorelauncher.agenda";
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("oml-agenda-{}-{nonce}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let package = root.join(ID);
        fs::create_dir_all(&package).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_oml-plugin-agenda"), package.join("oml-plugin-agenda")).unwrap();
        fs::write(package.join("plugin.ron"), include_str!("../plugin.ron")).unwrap();
        Self(root)
    }

    fn start(&self, capabilities: Vec<Capability>) -> Session {
        let package = Package::load(&self.0, ID).unwrap();
        assert_eq!(package.manifest().version, env!("CARGO_PKG_VERSION"));
        Session::start(&package, Approval { enabled: true, capabilities }, Duration::from_secs(3), &Cancellation::default()).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(any(feature = "demo-calendar", not(any(target_os = "macos", agenda_eds))))]
fn query(text: &str) -> Query {
    Query { text: text.into(), mode: Some("schedule".into()), limit: 64, context: None, settings: Default::default(), filters: Default::default() }
}

#[cfg(all(not(feature = "demo-calendar"), not(any(target_os = "macos", agenda_eds))))]
#[test]
fn normal_build_reports_unavailable_without_fake_events() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![Capability::ClipboardWrite, Capability::OpenUrl]);
    let first = session.query(query(""), &cancel).unwrap();
    assert!(first.items.is_empty());
    assert_eq!(first.presentation.unwrap().summary.unwrap().title, "Agenda");
    let pid = session.pid().unwrap();
    let second = session.query(query("review"), &cancel).unwrap();
    assert!(second.items.is_empty());
    assert_eq!(session.pid(), Some(pid));
    session.shutdown().unwrap();
}

#[cfg(feature = "demo-calendar")]
#[test]
fn demo_supports_grouped_results_and_reuses_the_process() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![Capability::ClipboardWrite, Capability::OpenUrl]);
    let first = session.query(query(""), &cancel).unwrap();
    assert_eq!(first.items.len(), 7);
    assert_eq!(first.presentation.unwrap().groups.len(), 3);
    let pid = session.pid().unwrap();
    let empty = session.query(query("nonexistent"), &cancel).unwrap();
    assert!(empty.items.is_empty());
    assert_eq!(empty.presentation.unwrap().summary.unwrap().title, "Agenda · Demo");
    let batch = session.query(query("refinement"), &cancel).unwrap();
    assert_eq!(batch.items.len(), 1);
    let action = Invocation { query_id: batch.query_id, result_id: batch.items[0].id.clone(), action_id: "copy-details".into() };
    let outcome = session.invoke(action, &cancel).unwrap();
    assert!(matches!(outcome, Outcome::CopyText(text) if text.starts_with("Fictional demo event")));
    assert_eq!(session.query(query(""), &cancel).unwrap().items.len(), 7);
    assert_eq!(session.pid(), Some(pid));
    session.shutdown().unwrap();
}

#[cfg(feature = "demo-calendar")]
#[test]
fn copy_requires_host_permission() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![]);
    let batch = session.query(query("refinement"), &cancel).unwrap();
    let action = Invocation { query_id: batch.query_id, result_id: batch.items[0].id.clone(), action_id: "copy-details".into() };
    assert!(session.invoke(action, &cancel).is_err());
}

#[cfg(all(not(feature = "demo-calendar"), any(target_os = "macos", agenda_eds)))]
#[test]
fn native_handshake_does_not_read_calendar_or_request_permission() {
    let fixture = Fixture::new();
    let session = fixture.start(vec![Capability::ClipboardWrite, Capability::OpenUrl]);
    session.shutdown().unwrap();
}

#[cfg(feature = "demo-calendar")]
#[test]
fn settings_query_through_runtime_has_no_action_targets() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![]);
    let mut request = query("");
    request.mode = Some("settings".into());
    request.limit = 1;
    let batch = session.query(request, &cancel).unwrap();
    assert!(batch.items.is_empty());
    assert_eq!(batch.presentation.unwrap().settings_info.unwrap().choices[0].options.len(), 3);
    assert!(session.invoke(Invocation { query_id: batch.query_id, result_id: "event-0".into(), action_id: "copy-details".into() }, &cancel).is_err());
    session.shutdown().unwrap();
}

#[cfg(all(agenda_local_date, any(feature = "demo-calendar", all(target_os = "linux", not(agenda_eds)))))]
#[test]
fn monthly_calendar_pages_and_selects_without_live_calendar_access() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![]);
    let mut request = Query { text: "2026-12-11".into(), mode: Some("calendar".into()), limit: 64,
        context: None, settings: Default::default(), filters: Default::default() };
    let first = session.query(request.clone(), &cancel).unwrap();
    let pid = session.pid();
    assert!(pid.is_some());
    let first_grid = first.presentation.unwrap().grid.unwrap();
    assert_eq!(first_grid.cells.len(), 42);
    assert_eq!(first_grid.cells[11].result_id.as_deref(), Some("day-2026-12-11"));
    let outcome = session.invoke(Invocation { query_id: first.query_id, result_id: "next-month".into(),
        action_id: "change-page".into() }, &cancel).unwrap();
    assert_eq!(outcome, Outcome::ReplaceQuery("2027-01-11".into()));
    request.text = "2027-01-11".into();
    let next = session.query(request.clone(), &cancel).unwrap();
    assert_eq!(next.presentation.unwrap().summary.unwrap().title, "January 2027");
    let outcome = session.invoke(Invocation { query_id: next.query_id, result_id: "day-2027-01-31".into(),
        action_id: "select-date".into() }, &cancel).unwrap();
    assert_eq!(outcome, Outcome::ReplaceQuery("2027-01-31".into()));
    request.text = "2027-01-31".into();
    let selected = session.query(request.clone(), &cancel).unwrap();
    assert_eq!(selected.presentation.unwrap().preferred_result.as_deref(), Some("day-2027-01-31"));
    assert_eq!(session.invoke(Invocation { query_id: selected.query_id, result_id: "today".into(),
        action_id: "change-page".into() }, &cancel).unwrap(), Outcome::ReplaceQuery(String::new()));
    request.text.clear();
    let current = session.query(request, &cancel).unwrap().presentation.unwrap();
    let grid = current.grid.unwrap();
    let highlighted: Vec<_> = grid.cells.iter().filter(|cell| cell.highlighted).collect();
    assert_eq!(highlighted.len(), 1);
    assert_eq!(highlighted[0].result_id.as_ref(), current.preferred_result.as_ref());
    assert_eq!(session.pid(), pid);
    session.shutdown().unwrap();
}

#[cfg(all(agenda_local_date, feature = "demo-calendar"))]
#[test]
fn marked_day_and_back_reuse_the_same_connection() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![]);
    let mut request = Query { text: "2024-02-04".into(), mode: Some("calendar".into()), limit: 64,
        context: None, settings: Default::default(), filters: Default::default() };
    let grid = session.query(request.clone(), &cancel).unwrap();
    let pid = session.pid();
    let Outcome::ReplaceQuery(day) = session.invoke(Invocation { query_id: grid.query_id,
        result_id: "day-2024-02-04".into(), action_id: "open-day".into() }, &cancel).unwrap() else { panic!("day query") };
    request.text = day;
    let batch = session.query(request.clone(), &cancel).unwrap();
    let navigation = batch.presentation.unwrap().navigation.unwrap();
    assert_eq!(batch.items.len(), 4);
    assert!(navigation.matches_query(&request.text));
    request.text = format!("{}stand-up", navigation.prefix);
    assert_eq!(session.query(request.clone(), &cancel).unwrap().items.len(), 1);
    request.text = navigation.back_query;
    let back = session.query(request, &cancel).unwrap().presentation.unwrap();
    assert_eq!(back.preferred_result.as_deref(), Some("day-2024-02-04"));
    assert!(back.grid.is_some());
    assert_eq!(session.pid(), pid);
    session.shutdown().unwrap();
}
