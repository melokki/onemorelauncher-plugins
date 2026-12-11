# Agenda

Agenda is a read-only calendar and meeting plugin for One More Launcher. It
provides two independently accessible commands in the same foreground session
architecture: **Open Agenda** for your schedule and **Open Calendar** for a
monthly calendar with a daily preview. Neither command creates, edits or deletes
calendar events.

macOS 14+ is supported through EventKit. Linux support through Evolution Data
Server (EDS) remains experimental. The normal build never returns demo events.
See the [changelog](CHANGELOG.md) for release changes.

## Install and update

In Manager → Extensions → Discover, refresh the official catalogue and select
Agenda. Review and build the package, then enable it after reviewing the
ClipboardWrite and OpenUrl capabilities. Existing installations can use the
Marketplace Update action. Do not overwrite an installed executable manually.

Use a launcher build compatible with the exact core revision in
`registry/sources.json`, including the grid, nested navigation, preview,
date-jump, permission recovery and row-heading presentation support. The
launcher application bundle must include the macOS calendar privacy purpose
string. Marketplace builds require Git, Rust/Cargo and a native linker; macOS
requires Xcode Command Line Tools with a macOS 14+ SDK. Linux prerequisites
are described below.

Assign separate global shortcuts to **Open Agenda** and **Open Calendar** in
Manager. Neither shortcut is assigned automatically. The commands can also be
opened from the terminal:

```sh
oml open --plugin org.onemorelauncher.agenda --command schedule
oml open --plugin org.onemorelauncher.agenda --command calendar
```

## Monthly calendar

The calendar opens at the current local month in the standard dedicated
launcher workspace. Today is highlighted, adjacent-month dates are decorative,
and the selected day's preview appears on the right. Click a date or move the
selection with the arrow keys to update the preview. The preview shows up to
five events, with the full count and an indication when more events exist.
Each date displays up to three distinct calendar colours, not one dot per event.

| Key | Action |
| --- | --- |
| Left / Right | Move by one day |
| Up / Down | Move by one week |
| Page Up / Page Down | Previous / next month |
| Shift + Page Up / Page Down | Previous / next year |
| G | Open Go to date (also available from the month title) |
| T | Return to today |
| Enter | Open the selected day's schedule if it has events |
| Escape | Close the current overlay, return to the calendar, or dismiss |

Arrow navigation crosses month boundaries. The month/year picker supports
entering a year and choosing a month, or directly entering a date such as
`aug 2028`, `September 2020`, `2028-08`, `2028-08-24` or `15 sep 2020`.
Month-only destinations select the first day; invalid Gregorian dates are
rejected. Only the destination month is requested. Gregorian years 1–9999
are supported for date calculations, subject to native provider availability.

Select **Open day** or press Enter on a date with events to open the existing
schedule renderer for that local civil day. Search, filters, details and
meeting actions are available there. Escape returns to the same calendar
month and selected date. Dates without events remain selectable without
opening a schedule. Hiding event dots does not disable previews or day actions.

## Schedule and meeting actions

The normal schedule covers a configurable 1–30 local calendar days including
today (default seven). Search filters the current snapshot. Use the calendar
filter button or Alt+Down, then arrow keys and Enter, to select a calendar.
Escape cancels the chooser. Calendars with duplicate names remain distinct by
native identifiers. The next-event summary follows the selected calendar.

Enter joins current/upcoming meetings with a recognized direct link; otherwise
it opens event details. Alt+Enter opens contextual actions, including Copy event
details and, where available, Copy meeting link. Completed events do not offer
Join. Details include date, time, calendar, status, attendee count, recurrence
and recognized meeting provider, not raw invitation notes or credentials.

Recognized direct HTTPS meeting links include Teams, Google Meet, Zoom and
Webex. Agenda checks URL, location and notes in that order using a bounded
recognizer; redirect wrappers and unsupported formats are not opened. The
launcher validates explicit action targets and permissions before opening a
link or copying text. The system browser or meeting app may require login or
confirmation. No meeting SDK, OAuth or direct remote calendar API is used.
Branded provider artwork is not included.

## Preferences

In Manager → Extensions → Agenda, configure settings and reopen the command
for changes to take effect.

| Setting | Default |
| --- | --- |
| Schedule duration | 7 days |
| Show past events | On |
| Show all-day events | On |
| Default calendar | All calendars |
| Calendar first day of week | Monday |
| Show calendar week numbers | Off |
| Show calendar event indicators | On |

Week numbers follow ISO weeks; Sunday-first rows use the ISO week number of
that row's Monday. Past/all-day visibility and the default calendar also apply
to the monthly view. Schedule duration does not limit the monthly or daily view.

Use **Refresh** under Extension information to enumerate available calendars,
including empty ones, and check authorization. This read-only settings query
never requests permission. The default calendar is saved as a native identifier
(`id:` prefix); legacy exact-name settings are supported. Missing or ambiguous
choices fall back to all calendars. The selector supports up to 63 individual
calendars. The Manager-side permission status may differ from the launcher's
macOS authorization attribution.

## Permissions and privacy

On macOS, reading events requires full calendar access. Both commands can offer
**Allow calendar access** when authorization has not been determined or full
access is missing. In the Calendar preview panel, A invokes the recovery action
and R refreshes it. Authorization is explicit, never requested automatically.
The permission-only helper runs separately from the launcher request, exits
after the decision or a 120-second limit, and does not fetch calendar events.
After a Calendar recovery action the launcher temporarily refreshes authorization
for up to two minutes. Ordinary calendar browsing does not poll. If automatic
refresh does not complete, use Refresh or reopen the command.

Denied access offers Open System Settings; enable full access under Privacy &
Security → Calendars. Restricted access may require administrator intervention.
The date grid remains usable without event access. If the prompt does not
appear, verify the responsible app listed in Calendar privacy settings. Do not
reset permissions for unrelated apps or run the plugin with sudo.

The monthly view reads only the displayed month's bounded event spans and
metadata, including calendar identities, colours, visibility flags, titles and
times. The cache keeps up to six recently used months of derived indicators,
counts and at most five preview rows per day. Entries expire after 60 seconds
and are refreshed on demand. Preference or local-date changes invalidate the
cache. Selecting another date within the displayed month updates the preview
locally, without another native read. Opening the daily schedule retrieves its
full event snapshot; returning to the month releases that detailed snapshot.

Multi-day events mark overlapping dates; an exclusive midnight end does not
mark the next date. Cancelled events are omitted. Schedule and daily views
retrieve bounded event metadata, including attendee counts and recognized
meeting links, not attendee identities or raw notes. Monthly previews exclude
meeting links, notes and attendee details. The native adapters reject more than
4,096 fetched events or oversized native payloads; the SDK limits a response
to 64 results. Local calendar data is not persisted to disk by Agenda or sent to
external services. OS authorization is checked before cached results are reused
and before event actions on macOS. Native plugins are not sandboxed by the host.

## Linux (experimental)

Agenda uses enabled event calendars exposed by EDS in the user's D-Bus desktop
session. EDS may activate and synchronize its configured accounts independently.
A browser account alone is not sufficient; configure a calendar through EDS,
for example using Evolution or GNOME Calendar.

On Pop!_OS / Ubuntu, install native build prerequisites:

```sh
sudo apt install build-essential evolution-data-server pkg-config libecal2.0-dev libedataserver1.2-dev libjson-glib-dev
```

The build detects EDS (libecal 3.34+, GLib 2.68+) using pkg-config. A native
Linux build without EDS still provides date browsing and unavailable calendar
status, but requires a C compiler and archiver for local date calculation.
After installing EDS libraries, build and replace the package through Manager.
To require EDS during a native developer build:

```sh
AGENDA_REQUIRE_EDS=1 cargo test -p oml-plugin-agenda --locked
AGENDA_REQUIRE_EDS=1 cargo clippy -p oml-plugin-agenda --all-targets --locked -- -D warnings
```

Real account availability, recurring exceptions and cold-start performance
require desktop testing. EDS may not detect every access change while a cached
view is open; reopen for a fresh read. Its recurrence expansion may not expose
all read failures. Native calendar reads are synchronous and subject to the
host's request deadline; slow services may time out. Cross-compilation of the
native Linux adapters is not supported.

## Local development and release validation

Use the sibling launcher checkout matching `registry/sources.json`.

```sh
just fmt
just check
just test
just lint
just test-agenda-demo
just stage-agenda
```

Inspect `target/packages/org.onemorelauncher.agenda` in Manager and install or
update the local build. **Replace local build (disabled)** is available for
same-version development replacements. Re-enable after reviewing capabilities;
settings and shortcuts should survive upgrades and must be checked during
release acceptance. Use Manager's package operations, not manual overwrites.

`just stage-agenda-demo` builds separately with fictional events. Demo tests
use injected providers; native handshake tests do not access personal calendars.
Do not replace a real installation with a demo build. Keep synthetic fixtures
for regression testing. The normal staged build does not enable demo-calendar.

Before publishing, update the registry to the actual published compatible core
commit on launcher main and stage all intended changes, including `Cargo.lock`.
Run `just check-marketplace`. It validates the staged tree against a detached
checkout of the exact published SDK pin without modifying the sibling checkout.
CI also runs native synthetic adapter tests on macOS and Linux. A successful
source build is necessary but does not replace desktop acceptance.

For native performance acceptance, use the launcher's Performance Lab to
compare first and latest plugin reply timings and PID across schedule searches,
calendar month navigation, daily previews and calendar-to-schedule transitions.
Check that selection within a month does not issue another query, that the
session is reused, and that dismissal releases the plugin process. Measure RSS
with `ps -p PID -o pid=,rss=,comm=` using the observed PID. Record multiple
observations on the same host; reply latency is not first-paint latency. Do not
include personal event titles or links in diagnostics.
