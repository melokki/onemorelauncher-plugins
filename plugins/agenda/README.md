## Agenda 0.1.1 — native calendar development build

Agenda is a separate foreground-session plugin with a `schedule` command,
optional global shortcut, grouped native presentation and clipboard permission
for copying selected event details. The normal build reads native calendars on
macOS 14 or newer through EventKit. Other systems display an unsupported state.
It never falls back to demo data. Joining meetings is not implemented yet.

### Build and install

Agenda requires the core SDK changes through Batch 6. Keep the actual published
core revision in `registry/sources.json` and the matching sibling checkout.
The companion Batch 8 launcher patch adds the macOS calendar privacy purpose
string to the existing application bundle; install that updated bundle first.
No SDK or runtime wire changes are needed. Xcode Command Line Tools with a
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
then enable Agenda. Version 0.1.1 is an update from the Batch 7 preview (0.1.0).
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
request permission while the prompt is pending. Denied access is recovered
in System Settings → Privacy & Security → Calendars. Restricted access may
require administrator intervention. macOS can attribute consent to the
responsible parent process, so the exact app name and success of the prompt
must be verified using the installed launcher, not inferred from the old probe.
If the prompt does not appear or the schedule remains unavailable, report the
visible status and the app name listed in Calendar privacy settings. Do not
reset permissions for unrelated apps or run the plugin with sudo.

### Data and privacy

The adapter requests full calendar authorization because read access requires
it on macOS 14+. It never writes events. Queries load today and the next six
local calendar days once per foreground session; subsequent searches filter
the snapshot. Reopening refreshes it. All-day and overlapping events are
listed once, under their first visible date. Canceled events are omitted.
Time displays use 24-hour time; the current/past status is evaluated at fetch.
The SDK returns at most 64 results per query and reports matching totals.
The native adapter rejects more than 4096 fetched events or an oversized
native payload with an explicit error. No calendar data is cached to disk,
logged, synchronized or sent to external services. This batch reads event
names, calendar names, times, attendee counts and recurrence status, not
meeting notes or attendee identities. OS authorization is checked on each
query and before copying an event; revocation discards the snapshot on the
next such interaction. Native plugins are not sandboxed by the host SDK.

### Developer-only preview

`just stage-agenda-demo` produces a separately staged package containing
seven clearly labelled fictional events. Demo tests use an injected provider;
macOS native runtime tests only perform the handshake, not access personal
calendars. Do not install the demo over a normal build of the same version;
use Manager to uninstall/reinstall if switching between those builds.
Agenda is not listed in the official catalogue until real installation and
permission behavior are validated. Linux support and meeting joining remain
future batches.
