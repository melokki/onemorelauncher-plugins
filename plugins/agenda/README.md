## Agenda 0.1.0 — development foundation (not in the catalogue)

Agenda is a separate foreground-session plugin with a `schedule` command,
optional global shortcut, grouped native presentation and explicit clipboard
permission for copying selected event details. It does not contain any real
calendar adapter yet. The default executable displays an unavailable state;
it never substitutes fictional events for missing calendar data. The next
stage will connect native EventKit access on macOS.

**SDK requirement:** Agenda needs the launcher changes through Agenda Batch 6.
Before committing this batch, merge those changes into the core repository's
main branch, push them and update `registry/sources.json`'s `core_revision` to
that actual full commit ID. Check out the same revision in the sibling
`one-more-launcher` directory. Do not publish a catalogue pinned to an older
SDK; the existing pin is intentionally unchanged in the patch because the
new remote commit ID is not known. This is a prerequisite for CI and source
installation, including Calculator. Validate the lockfile with Cargo.

```sh
cargo fmt -p oml-plugin-agenda
just check
just test
just lint
just test-agenda-demo
just stage-agenda-demo
```

Install the directory `target/agenda-demo/packages/org.onemorelauncher.agenda`
via Manager → Extensions → Installation, review the clipboard permission and
enable the plugin. The demo uses clearly labelled fictional data, works on
both supported platforms, and requires no calendar access. Invoke:

```sh
oml open --plugin org.onemorelauncher.agenda --command schedule
```

Or assign a shortcut to **Open Agenda** in Manager. Try filtering `stand-up`
(three results), `refinement` (one result), an unmatched search, and then
clearing the query (seven events). Enter copies the selected sample details.
No meeting links are opened. The provider is loaded once per plugin connection;
closing the command releases its snapshot. The development feature
`demo-calendar` is never enabled in the ordinary build or staged package.
Uninstall the demo before installing a normal build of the same version;
do not overwrite the approved executable in place. `just stage-agenda` builds
and stages the normal unavailable-state executable. Agenda is intentionally
not listed in `registry/sources.json` until live access and installation are
validated, so the local package will not yet carry the official catalogue badge.
