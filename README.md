# One More Launcher — official plugins

Independent Rust plugins for One More Launcher. Nothing in this repository is
linked into the desktop executables or installed automatically.

## Local development

Use sibling directories, with the launcher at Batch 15 or a compatible revision:

```text
Projects/
  one-more-launcher/
  one-more-launcher-plugins/
```

The SDK is currently a versioned local path dependency. The host SDK has not been
published or given a repository URL here. Before independent distribution, pin
a published SDK version or an immutable Git revision instead. The test-only
runtime dependency uses the same sibling checkout. No GUI dependencies are used.

From this repository, with Rust/Cargo and Just installed:

```sh
cargo generate-lockfile
just fmt
just check
just test
just lint
just stage-calculator
```

Commit the generated `Cargo.lock` and formatted sources. The supplied archive
contains source, not a compiled binary or a generated lockfile. CI requires the
repository variables `OML_CORE_REPOSITORY` (owner/repo) and `OML_CORE_REF` (full
40-character core commit SHA); the core checkout must be accessible to CI.

## Calculator 0.1.0

The staged package is `target/packages/org.onemorelauncher.calculator/`.
It contains the executable and static manifest. No installation, approval,
network access, background process, or automatic search activation is performed.

On macOS, with fish, after checking that the destination does not already exist:

```fish
set config "$HOME/Library/Application Support/one-more-launcher"
set package "$config/plugins/org.onemorelauncher.calculator"
mkdir -p "$config/plugins"
mkdir "$package"; and install -m 755 target/packages/org.onemorelauncher.calculator/oml-plugin-calculator "$package/oml-plugin-calculator"; and install -m 644 target/packages/org.onemorelauncher.calculator/plugin.ron "$package/plugin.ron"
```

If the `mkdir` fails, stop and inspect the existing package rather than
replacing an approved executable. On Linux use `$XDG_CONFIG_HOME/one-more-launcher`
(or `$HOME/.config/one-more-launcher` if unset). The existing config directory
must be private (0700). The launcher must already have initialized it.

If no approval file exists, create it without overwriting an existing file:

```fish
if not test -e "$config/plugin-approvals.ron"; and not test -L "$config/plugin-approvals.ron"
    cp -n plugins/calculator/approval.example.ron "$config/plugin-approvals.ron"
    chmod 600 "$config/plugin-approvals.ron"
end
```

If an approval file exists, add the following entry to its existing `plugins`
list (do not duplicate or remove other entries):

```ron
(id: "org.onemorelauncher.calculator", version: "0.1.0", capabilities: [ClipboardWrite]),
```

Approve only the executable you built/reviewed. This version-based approval is
not a signature or sandbox. To disable, remove this entry and dismiss the plugin
view. To uninstall, remove only the package directory; settings remain separate.

Open the launcher and type `@org.onemorelauncher.calculator 128*32`. Enter copies
4096; Alt+Enter shows Copy result, Copy expression and Copy equation. You can also
invoke `one-more-launcher open --plugin org.onemorelauncher.calculator --query '2+2'`.
Refresh Manager → Extensions → Installed to edit precision, angle units and
result notation. Changes apply on the next query; no daemon restart needed.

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

`registry/sources.json` is a development inventory only, not a marketplace
registry and not a signed package index. CI verifies the native process with
the actual host runtime on macOS and Linux. Binary distribution, immutable SDK
publication, installation/approval UI, automatic math activation, signing and
release licensing decisions are separate work. There are no bundled plugins.
