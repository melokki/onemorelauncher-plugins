default:
    @just --list

fmt:
    cargo fmt -p oml-plugin-calculator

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
