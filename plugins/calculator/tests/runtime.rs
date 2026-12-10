//! Exercise the real host runtime from Batch 15, not a mock protocol.
use oml_plugin_runtime::{Approval, Cancellation, Package, Session};
use oml_plugin_sdk::{
    manifest::Capability,
    protocol::{Invocation, Outcome, Query},
    settings::{Value, Values},
};
use std::{fs, path::PathBuf, sync::atomic::{AtomicUsize, Ordering}, time::{Duration, SystemTime, UNIX_EPOCH}};

const ID: &str = "org.onemorelauncher.calculator";
const TIMEOUT: Duration = Duration::from_secs(3);
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("oml-calculator-{}-{nonce}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let package = root.join(ID);
        fs::create_dir_all(&package).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_oml-plugin-calculator"), package.join("oml-plugin-calculator")).unwrap();
        fs::write(package.join("plugin.ron"), include_str!("../plugin.ron")).unwrap();
        Self(root)
    }
    fn start(&self, capabilities: Vec<Capability>) -> Session {
        let package = Package::load(&self.0, ID).unwrap();
        assert_eq!(package.manifest().version, env!("CARGO_PKG_VERSION"));
        Session::start(&package, Approval { enabled: true, capabilities }, TIMEOUT, &Cancellation::default()).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
fn query(text: &str) -> Query {
    Query { text: text.into(), mode: None, limit: 6, context: None, settings: Values::new(), filters: Default::default() }
}
fn invoke(id: u64, action: &str) -> Invocation {
    Invocation { query_id: id, result_id: "answer".into(), action_id: action.into() }
}

#[test]
fn actual_native_process_returns_copyable_results() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![Capability::ClipboardWrite]);
    let batch = session.query(query("128*32"), &cancel).unwrap();
    assert_eq!(batch.items[0].title, "4096");
    assert_eq!(batch.items[0].actions.len(), 3);
    assert_eq!(session.invoke(invoke(batch.query_id, "copy"), &cancel).unwrap(), Outcome::CopyText("4096".into()));
    let batch = session.query(query("2+2"), &cancel).unwrap();
    assert_eq!(session.invoke(invoke(batch.query_id, "copy-equation"), &cancel).unwrap(), Outcome::CopyText("2+2 = 4".into()));
    let batch = session.query(query("3+2"), &cancel).unwrap();
    assert_eq!(session.invoke(invoke(batch.query_id, "copy-expression"), &cancel).unwrap(), Outcome::CopyText("3+2".into()));
    session.shutdown().unwrap();
}

#[test]
fn settings_reach_the_process_and_stale_results_are_rejected() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![Capability::ClipboardWrite]);
    let first = session.query(query("1/3"), &cancel).unwrap();
    assert_eq!(first.items[0].title, "0.33333333");
    let mut second_query = query("1/3");
    second_query.settings.insert("precision".into(), Value::Integer(3));
    let second = session.query(second_query, &cancel).unwrap();
    assert_eq!(second.items[0].title, "0.333");
    assert!(session.invoke(invoke(first.query_id, "copy"), &cancel).is_err());
    assert_eq!(session.invoke(invoke(second.query_id, "copy"), &cancel).unwrap(), Outcome::CopyText("0.333".into()));
    session.shutdown().unwrap();
}

#[test]
fn blank_input_and_invalid_math_have_no_copyable_result() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![Capability::ClipboardWrite]);
    assert!(session.query(query(""), &cancel).unwrap().items.is_empty());
    assert!(session.query(query("1/0"), &cancel).is_err());
    assert_eq!(session.pid(), None);
}

#[test]
fn host_requires_clipboard_grant() {
    let fixture = Fixture::new();
    let cancel = Cancellation::default();
    let mut session = fixture.start(vec![]);
    let batch = session.query(query("2+2"), &cancel).unwrap();
    assert!(session.invoke(invoke(batch.query_id, "copy"), &cancel).is_err());
    assert_eq!(session.pid(), None);
}
