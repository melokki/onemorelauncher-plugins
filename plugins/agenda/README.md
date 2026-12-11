## Agenda — calendar and meetings

Agenda is a separate foreground-session plugin with a `schedule` command,
optional global shortcut, grouped native presentation, clipboard and open-link
permissions for selected events. The normal build reads native calendars on
macOS 14 or newer through EventKit, or Linux through Evolution Data Server (EDS) when its native development libraries are available at build time. Other systems display an unsupported state.
It never falls back to demo data. Recognized Teams, Meet, Zoom and Webex links
are available as explicit event actions.

### Install from Marketplace

In Manager → Extensions → Discover, refresh the official catalogue and select
Agenda → Review & install → Build & install disabled. Enable Agenda after
reviewing its capabilities. The source build requires Git and Rust/Cargo; on macOS it also requires Xcode
Command Line Tools with a macOS 14+ SDK. On Linux, see the EDS setup below. The current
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
identities. On macOS, OS authorization is checked on each query and before invoking an
event action; revocation discards the snapshot on the next such interaction. Linux uses the desktop calendar service and refreshes access on reopening. Native plugins are not sandboxed by the host SDK.

### Developer-only preview

`just stage-agenda-demo` produces a separately staged package containing
seven clearly labelled fictional events. Demo tests use an injected provider;
macOS native runtime tests only perform the handshake, not access personal
calendars. Do not install the demo over a normal build of the same version;
use Manager to uninstall/reinstall if switching between those builds.
Agenda is listed in the official source catalogue. Native installation and
permission behavior still require validation on the installed launcher. Linux support is experimental; richer event descriptions remain a future improvement.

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
and text search combine; changing either does not reload the native provider. Reopening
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

### Linux: Evolution Data Server (experimental)

Agenda uses the enabled event calendars exposed by EDS in the current user's
D-Bus desktop session. It does not read arbitrary calendar files, launch a
calendar daemon itself, configure accounts, or ask for macOS-style consent.
EDS may be D-Bus activated and may synchronize configured accounts according
to its own settings. The plugin never writes calendar events or calls a remote
calendar API directly. Close Agenda to release the foreground snapshot.

On Pop!_OS / Ubuntu, install native build prerequisites before installing or
updating Agenda from Marketplace:

```sh
sudo apt install evolution-data-server pkg-config libecal2.0-dev libedataserver1.2-dev libjson-glib-dev
```

A calendar application such as Evolution or GNOME Calendar must expose an
account/calendar through EDS; an account in a browser alone is not sufficient.
Test with a local calendar first. No additional launcher SDK pin change is
required. The build detects EDS (libecal 3.34+, GLib 2.68+) using pkg-config;
without the libraries, Agenda builds a status-only Linux fallback. If that
fallback was installed, stage a native build and use Manager’s explicit local
replacement action after installing the libraries (requires the updated launcher). Normal native builds link
the distribution's EDS libraries. No cross-compilation is attempted.

For developers, enforce the native adapter build with:

```sh
AGENDA_REQUIRE_EDS=1 cargo test -p oml-plugin-agenda --locked
AGENDA_REQUIRE_EDS=1 cargo clippy -p oml-plugin-agenda --all-targets --locked -- -D warnings
```

The native synthetic test in CI checks JSON booleans, date-only events,
local time conversion, meeting candidate extraction and cancellation without
accessing personal calendars. Real EDS recurrence exceptions, remote account
availability, and cold-start latency must be tested on a desktop. The existing
host request deadline is two seconds; cold or offline services may time out.
EDS exposes a void recurrence generation API: the adapter preflights the
bounded query to detect read failures, but errors during later expansion
cannot always be distinguished from an empty/partial schedule. On Linux,
calendar access changes are reflected on reopening, not immediately in an
existing snapshot. No automatic account authentication flow is implemented.

### Foreground interaction

This development build requires the SDK's Batch 13A interaction hints. Enter joins
an upcoming/current online meeting or opens the selected event's metadata for
ordinary and completed events. Copy actions remain in the action menu and
metadata view; copying refreshes the action lease without replacing the
schedule. The default highlight prefers a current online meeting, then a
current timed event, an upcoming timed event, an active/upcoming all-day event,
or the last completed event in the returned list. The host does not execute
an action merely by highlighting a result. Ranking uses the existing snapshot
and only includes returned matches. No changes to calendar permissions,
provider artwork or data retrieval are required.

### Compact schedule (development batch 13B)

Calendar colours are used only for the status marker. EventKit converts the
native colour to sRGB; EDS supplies its configured colour when it is a
`#RRGGBB` value. Unavailable or unsupported colours fall back to the launcher
theme. Calendar names remain in the selector, event details and clipboard
output rather than being repeated on every row. The next event's date/time
has its own summary line. Branded meeting artwork is not included.

This change requires the launcher SDK with `SummaryItem.detail` and
`RowPresentation.marker_rgb`. During development, Agenda remains at 0.1.7;
use a locally staged package to test same-version changes. Publish the final
version only after the remaining refinement batches are complete.

### Extension information (development)

In Manager, use **Refresh** under Extension information to check calendar access and load default-calendar choices. This explicitly starts an enabled plugin for a bounded read-only settings query, with no permission prompt or meeting action. Choices list native calendars (including calendars without events); they store the native identifier (`id:` prefix), with existing exact-name preferences still supported. The native settings probe enumerates calendars without retrieving events. The selector is bounded to 63 individual calendars. The permission status describes the Manager-side query, which may have different macOS authorization attribution than the launcher. Reopen Agenda to apply saved changes. Event details contain structured metadata, never raw invitation notes or meeting credentials.


### Development replacement and exact-SDK preflight (13D)

Keep Agenda at 0.1.7 during the refinement cycle. Build with `just stage-agenda`,
then inspect the staged directory in Manager → Extensions → Install local
package. Choose **Replace local build (disabled)** if the same version is
already installed. Settings and shortcuts are retained, the previous package
is retained for rollback, and the new executable must be enabled explicitly.
Marketplace updates still require a newer version. A same-version rollback also
requires re-enabling. Do not copy binaries directly over an installed package.

Before publishing, stage the intended Marketplace changes (including the
correct `registry/sources.json` core revision) and run `just check-marketplace`.
The recipe exports the Git index to a temporary directory, clones the public
launcher main branch, checks out the exact pinned revision, checks ancestry,
and runs the workspace tests, lint and release build plus demo tests. It does
not change the sibling checkout or update the pin. Requires network access,
Git, jq, Cargo/Clippy and the native Linux build prerequisites on Linux.

### Native performance acceptance

Use a launcher development build and its Performance Lab. Restart the launcher
before opening Agenda so the first reply belongs to Agenda. Record the first
and latest plugin timings after filtering, including the PID and whether the
session was reused. The first query should report a new process; subsequent
edits should report the same PID and a reused session. Repeat after dismissing
and reopening. Timings are reply delivery, not first paint. Check process RSS
with `ps -p PID -o pid=,rss=,comm=` while the schedule is open (replace PID with
the measured process ID). Dismiss the schedule and check that the process is
no longer present; a PID may be reused by the OS, so also check the command.
Compare multiple observations on the same host rather than claiming a fixed
latency target from the standalone EventKit proof of concept. Never include
calendar titles or meeting links in diagnostic reports.


### Monthly calendar (development batch 14B)

Agenda now declares a separate **Open Calendar** command. Assign it its own
shortcut in Manager, or run:

```sh
oml open --plugin org.onemorelauncher.agenda --command calendar
```

The compact six-week grid opens on the current local month, highlights today,
and uses Monday-first Gregorian dates. The local date is obtained from the
platform C library without querying EventKit or EDS. Native Linux builds work
without EDS; the existing macOS target architectures are supported. A Linux
native build now needs a C compiler and archiver even without EDS. Other target
builds without the local-date adapter report that the date is unavailable.

Use arrow keys to select dates within the displayed month, Page Up/Down to
change months, Shift+Page Up/Down to change years, and T or the Today button
to reset to the current local date. Adjacent-month dates are decorative. At
this stage selecting a date updates the grid's date anchor; it does not open
a schedule yet. Page controls preserve that anchor's day number when possible
and clamp to the last day of shorter months. Arrow navigation itself is local
to the host and does not change the anchor until the date is activated.

The command accepts an empty query (today) or an exact YYYY-MM-DD date, with
Gregorian years 1–9999. All cells and controls use the existing single-use
result lease and ReplaceQuery. Date browsing itself needs no calendar access,
additional processes or persistent cache. Cross-month arrow navigation, day
schedules and return-state restoration remain later batches. The SDK pin must already include Batch 14A.
Agenda remains at version 0.1.7; test using the local replacement workflow.

### Monthly event indicators (development batch 14C)

The Calendar command now attempts a read-only query for the displayed local
month using EventKit or EDS. Native adapters return only inclusive local date
spans, calendar identities, colours and all-day/past flags; titles, descriptions,
attendees and links are not serialized for the month view. Spanning events mark
each overlapping date; an exclusive midnight end does not mark the next date.
Cancelled events are ignored, and no more than three distinct calendars are
represented by dots per date. Missing or invalid colours use an orange fallback.
The saved default calendar and past/all-day visibility preferences also apply to
month indicators. Schedule duration does not limit the displayed month.

Up to six recently used months of derived indicators are retained in the
foreground plugin process. Entries expire after 60 seconds and are discarded or
refetched on the next query, not through polling. Changing preferences or local
date clears the cache. Access is checked before cached results are reused and
after a native read. EDS cannot independently detect every account access change;
reopening the view forces a fresh read. Native read/decode errors are not cached.

If access is denied or a native provider returns an error, date browsing remains
available without dots. The calendar never requests permission automatically;
use Open Agenda to authorize access. Native calls are synchronous and remain
subject to the launcher's existing query timeout; a slow backend can still cause
the host to terminate the request. Demo builds explicitly label fictional dots.
Only the displayed month is queried; adjacent-month cells remain decorative.
Selecting a date still updates the anchor; the day's actual schedule is 14D.
Agenda remains at 0.1.7 and the SDK revision is unchanged by this batch.

### Open a day from the monthly calendar

Activate a date with event dots to open the existing schedule for that local
civil day. Dates without dots remain selectable as a date reference. The daily
view uses a dedicated native one-day range, including overlapping events and
recurrences; the ordinary schedule-duration setting does not affect that range.
The existing visibility and default-calendar preferences still apply. Search,
filtering, details and meeting actions are available in the daily view. Escape
(or the Back button) returns to the same month and selected date. The foreground
session retains the bounded month cache and releases the daily snapshot when
returning to the grid. If access changes, the daily view can show the permission
status and still navigate back. No permission is requested by date selection.
