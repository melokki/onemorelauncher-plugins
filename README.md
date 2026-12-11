# One More Launcher — official plugins

Independent Rust plugins for One More Launcher. Nothing in this repository is
linked into the desktop executables or installed automatically.

## Install from Marketplace (Batch 18+)

Open One More Launcher Manager → Extensions → Discover and refresh the official
catalogue. Choose Calculator → Review & install → Build & install disabled.
Manager fetches the source and pinned core SDK, builds the selected package
locally with Cargo, then installs it disabled. Enable it from Installed after
reviewing its capabilities. No terminal, Just or separate SDK checkout is
required for Marketplace installation. Git, Rust/Cargo and a working native
linker are required. No GitHub releases or prebuilt packages are used.

With Batch 19 and Calculator 0.1.2, open the launcher and type `128*32` or
`calc 128*32`. Enter copies 4096 and dismisses the launcher; Alt+Enter shows the
other actions. The explicit `@org.onemorelauncher.calculator 128*32` form still
works with Batch 18. Manager → Extensions → Installed provides Calculator's
settings, including automatic math detection (enabled by default). Changes to
activation preferences take effect on reopening the launcher. Use the Update action in Extensions to upgrade an installed Calculator; preferences are retained.

## Agenda 0.1.8

Agenda provides two independently configurable commands: Open Agenda for
upcoming events and meeting actions, and Open Calendar for monthly navigation
and daily previews. Native calendar access is read-only. macOS 14+ uses
EventKit; Linux EDS support is experimental. See the [Agenda documentation](plugins/agenda/README.md)
and [changelog](plugins/agenda/CHANGELOG.md) for setup and requirements.

## Local development

Use sibling directories (the names matter for path dependencies):

```text
Projects/
  one-more-launcher/
  one-more-launcher-plugins/
```

The required core commit is recorded in `registry/sources.json`. Manager and CI
create the compatible sibling checkout automatically. Using Git directly also
allows full 40- or 64-character commit IDs without relying on Cargo's Git backend.
For manual development, check out that core revision. Then run:

```sh
just fmt
just check
just test
just lint
just stage-calculator
```

Commit `Cargo.lock` whenever dependencies change. Manager builds with `--locked`
and will reject a missing or outdated lockfile. The staged package can also be
installed manually from Manager → Extensions → Installation. Never overwrite an
approved executable outside the installer.

## Calculator 0.1.2

### Expression support

Operators `+ - * / % ^`, parentheses, scientific literals, `pi`/`π`, `e`,
`× ÷ −`, unary signs, and `sqrt abs sin cos tan ln log exp floor ceil round`.
`%` is remainder, not percentage; `log` is base 10. Trigonometry defaults to
degrees. No implicit multiplication, variables, units, currency, arbitrary
code, or arbitrary precision. Calculations use IEEE-754 binary64, not exact
financial or large-integer arithmetic. Decimal display can round tiny values to
zero; scientific and automatic formats help. Copy returns the displayed value.
Invalid math returns a protocol error; blank input returns no results.
Input is limited to 1024 bytes and parser nesting to 48 levels.

### Distribution

`registry/sources.json` is the official source catalogue. Each entry declares a
Cargo package and relative static manifest; Manager derives the binary target
from that validated manifest. No arbitrary shell build commands are accepted.
The catalogue pins one compatible core commit for the monorepo. When the SDK
changes, update that pin deliberately, regenerate the lockfile if necessary,
and run CI before pushing. Source builds execute trusted native build scripts
and procedural macros; this is not a sandbox or signed distribution system.
Binary releases, automatic source updates, custom registries and rollback are
future work. There are no bundled plugins.

Calculator 0.1.2 includes plugin-owned artwork. Edit
`plugins/calculator/icon.svg` (the canonical vector source), then run
`just render-calculator-icon` with Inkscape installed to regenerate `icon.png`.
Commit both files. The Manager reads the committed PNG from the catalogue and
installed package, with a generic fallback for missing artwork. Inkscape is an
optional artwork-authoring tool; neither Marketplace installation nor ordinary
Cargo builds require it. Keep the PNG at 128 × 128 pixels and below 32 KiB.
