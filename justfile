default:
    @just --list

fmt:
    cargo fmt -p oml-plugin-calculator -p oml-plugin-agenda

check:
    cargo check --workspace --all-targets --locked

test:
    cargo test --workspace --locked

lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings

build:
    cargo build --release --locked -p oml-plugin-calculator

# Assemble a local package; does not install or approve any executable.
stage-calculator: build
    mkdir -p target/packages/org.onemorelauncher.calculator
    install -m 755 target/release/oml-plugin-calculator target/packages/org.onemorelauncher.calculator/oml-plugin-calculator
    install -m 644 plugins/calculator/plugin.ron target/packages/org.onemorelauncher.calculator/plugin.ron
    install -m 644 plugins/calculator/icon.png target/packages/org.onemorelauncher.calculator/icon.png

# Artwork authoring only; Inkscape is not needed for installing or building plugins.
render-calculator-icon:
    inkscape plugins/calculator/icon.svg --export-type=png --export-filename=plugins/calculator/icon.png --export-width=128 --export-height=128

# The normal build never returns fictional calendar data.
build-agenda:
    cargo build --release --locked -p oml-plugin-agenda

stage-agenda: build-agenda
    mkdir -p target/packages/org.onemorelauncher.agenda
    install -m 755 target/release/oml-plugin-agenda target/packages/org.onemorelauncher.agenda/oml-plugin-agenda
    install -m 644 plugins/agenda/plugin.ron target/packages/org.onemorelauncher.agenda/plugin.ron
    install -m 644 plugins/agenda/icon.png target/packages/org.onemorelauncher.agenda/icon.png

# Developer-only preview, isolated from normal staged packages.
stage-agenda-demo:
    cargo build --release --locked -p oml-plugin-agenda --features demo-calendar --target-dir target/agenda-demo
    mkdir -p target/agenda-demo/packages/org.onemorelauncher.agenda
    install -m 755 target/agenda-demo/release/oml-plugin-agenda target/agenda-demo/packages/org.onemorelauncher.agenda/oml-plugin-agenda
    install -m 644 plugins/agenda/plugin.ron target/agenda-demo/packages/org.onemorelauncher.agenda/plugin.ron
    install -m 644 plugins/agenda/icon.png target/agenda-demo/packages/org.onemorelauncher.agenda/icon.png

test-agenda-demo:
    cargo test --locked -p oml-plugin-agenda --features demo-calendar
    cargo clippy --locked -p oml-plugin-agenda --all-targets --features demo-calendar -- -D warnings

render-agenda-icon:
    inkscape plugins/agenda/icon.svg --export-type=png --export-filename=plugins/agenda/icon.png --export-width=128 --export-height=128
