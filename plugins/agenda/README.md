## Agenda — calendar and meetings

Agenda is a separate foreground-session plugin with a `schedule` command,
optional global shortcut, grouped native presentation, clipboard and open-link
permissions for selected events. The normal build reads native calendars on
macOS 14 or newer through EventKit. Other systems display an unsupported state.
It never falls back to demo data. Recognized Teams, Meet, Zoom and Webex links
are available as explicit event actions.

### Install from Marketplace

In Manager → Extensions → Discover, refresh the official catalogue and select
Agenda → Review & install → Build & install disabled. Enable Agenda after
reviewing its capabilities. The source build requires Git, Rust/Cargo and Xcode
Command Line Tools with a macOS 14+ SDK. Calendar access is currently supported
on macOS 14 or newer only; Linux builds report an unsupported state. The current
catalogue schema does not hide unsupported platforms. Existing local installs
of the same version do not need reinstalling to appear as official catalogue
members. Marketplace updates require a newer version.

### Build and install locally

Agenda requires the core SDK changes through Batch 10B (including `Query.filters`). Keep the actual published
core revision in `registry/sources.json` and the matching sibling checkout.
The companion Batch 8 launcher patch adds the macOS calendar privacy purpose
string to the existing application bundle; install that updated bundle first.
The updated SDK omits empty filter maps for compatibility with existing peers. Xcode Command Line Tools with a
macOS 14+ SDK are required on macOS; the build compiles a private Objective-C
adapter and links EventKit and Foundation into the existing single executable.
No native helper file or Swift runtime needs to be installed separately.

```sh
cargo fmt -p oml-plugin-agenda
just check
just test
just lint
just test-agenda-demo
just stage-agenda
```

Install or update `target/packages/org.onemorelauncher.agenda` in Manager,
then enable Agenda. Version 0.1.2 adds the OpenUrl capability. Approve the new
capability in Manager and re-enable Agenda after updating if required.
Do not overwrite an installed plugin executable manually. Run:

```sh
oml open --plugin org.onemorelauncher.agenda --command schedule
```

Or assign a shortcut to **Open Agenda** in Manager. If access has not been
requested, select **Allow calendar access** and press Enter. The explicit
request starts the same executable in a permission-only helper mode, with no
calendar fetch and no protocol streams. The helper is deliberately separate
from the short-lived launcher request so that the macOS consent prompt can
remain open if the launcher loses focus; it exits after the decision or a
120-second wait limit. After responding, reopen Agenda. Do not repeatedly
request permission while the prompt is pending. Denied access offers an explicit Open System Settings action. In System Settings,
navigate to Privacy & Security → Calendars, grant access and reopen Agenda. Restricted access may
require administrator intervention. macOS can attribute consent to the
responsible parent process, so the exact app name and success of the prompt
must be verified using the installed launcher, not inferred from the old probe.
If the prompt does not appear or the schedule remains unavailable, report the
visible status and the app name listed in Calendar privacy settings. Do not
reset permissions for unrelated apps or run the plugin with sudo.

### Data and privacy

The adapter requests full calendar authorization because read access requires
it on macOS 14+. It never writes events. Queries load a configurable 1–30 local calendar days including today (default
7) once per foreground session; subsequent searches filter the snapshot. Reopening refreshes it. All-day and overlapping events are
listed once, under their first visible date. Canceled events are omitted.
Time displays use 24-hour time; the current/past status is evaluated at fetch.
The SDK returns at most 64 results per query and reports matching totals.
The native adapter rejects more than 4096 fetched events or an oversized
native payload with an explicit error. No calendar data is cached to disk,
logged, synchronized or sent to external services. This version reads event
names, calendar names, times, attendee counts and recurrence status, and
scans event URLs, locations and notes for direct conferencing destinations.
Only bounded URL candidates cross the native adapter boundary. Only the first
recognized meeting link is retained per event, not raw notes or attendee
identities. OS authorization is checked on each query and before invoking an
event action; revocation discards the snapshot on the next such interaction. Native plugins are not sandboxed by the host SDK.

### Developer-only preview

`just stage-agenda-demo` produces a separately staged package containing
seven clearly labelled fictional events. Demo tests use an injected provider;
macOS native runtime tests only perform the handshake, not access personal
calendars. Do not install the demo over a normal build of the same version;
use Manager to uninstall/reinstall if switching between those builds.
Agenda is listed in the official source catalogue. Native installation and
permission behavior still require validation on the installed launcher. Linux
support and richer event descriptions remain future batches.

### Meeting actions

- Current and upcoming events with a recognized link show a compact provider
  indicator and expose Join as the first action (Enter or existing row
  activation). Alt+Enter opens the Actions menu, including Copy meeting link
  and Copy event details. Past meetings keep copy actions, but no Join action.
- Direct HTTPS links are considered in URL, location, then notes order. The
  recognizer accepts a deliberately narrow set of conferencing hostnames and
  paths. Opaque invitation tokens are not percent-decoded or rebuilt. HTML
  `&amp;` is decoded in free text, and enclosing prose parentheses are removed.
  The scan is bounded to 262144 UTF-16 code units and 16 distinct candidates
  per free-text field. The first recognized candidate wins. Redirect wrappers
  (including Safe Links), unsupported formats and non-ASCII URLs are not opened.
- The plugin only returns an OpenUrl outcome for an explicitly selected,
  current result; the launcher checks its permission and opens the destination
  via the system URL handler. No meeting SDK, OAuth or network request is made
  by Agenda. The browser or conferencing app may still require login or meeting
  confirmation. Provider labels use existing semantic icons, not brand artwork.
- Join availability follows the foreground snapshot status, refreshed on
  reopening. The existing launcher owns post-action focus and dismissal.
  Demo builds never expose Join or Copy meeting link actions. Tests use synthetic
  links and do not open conferencing applications.

### Calendar filters and details

Choose a calendar using the filter button or Alt+Down, then arrow keys and Enter.
Escape cancels the chooser. The choices include All calendars and calendars
with events in the configured date range (up to 63 individual calendars). Filtering
and text search combine; changing either does not reload EventKit. Reopening
Agenda resets the filter to the configured default (all calendars if unset). Calendars with duplicate names remain distinct by
native calendar identifier; only local opaque option IDs leave the plugin.
The next-event summary follows the selected calendar, independent of text search.
Open Alt+Enter → View details to read date, time, calendar, status, attendees,
recurrence and recognized meeting provider. Existing Join and Copy actions are
available in the details view. Raw descriptions, attendee identities and URL
credentials are not displayed in event details.

### Preferences

Open Manager → Extensions → Agenda → Settings. Save changes and reopen Agenda.
The schedule duration includes today (1–30 days, default 7). Past and all-day
events are shown by default; either can be hidden without additional native
calendar requests. The next-event summary respects these visibility settings.
The optional default calendar name is matched exactly against calendar display
names in the snapshot; leave it blank for all calendars. If the name is absent,
ambiguous, or outside the 63 supported individual choices, all calendars are
shown. The session's calendar selector can override that preference, including
explicitly selecting All calendars. Only the name you enter is saved as a host
setting, not events, calendar identifiers or meeting links. There is no live
calendar enumeration in Manager; choose a name shown in Agenda. Permission
status is evaluated when Agenda opens, not inferred from host action grants.
The denied-state action opens System Settings (not a private deep link); follow
the on-screen instructions to the Calendars pane. No OS permission is requested
or settings opened automatically. Restricted access remains informational.
