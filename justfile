# ==============================================================================
# Meta
# ==============================================================================

# List the recipes.
[group("meta")]
default:
    @just --list --unsorted

# Run every check, as CI does.
[group("meta")]
qc: fmt-check toml clippy test doc docs

# ==============================================================================
# Formatting
# ==============================================================================

# Format Rust, Markdown, JSON, and TOML sources.
[group("format")]
fmt:
    cargo fmt
    rumdl fmt .
    biome format --write .
    taplo fmt

# Check formatting without changing files.
[group("format")]
fmt-check:
    cargo fmt -- --check
    rumdl check .
    biome format .
    taplo fmt --check

# ==============================================================================
# Checks
# ==============================================================================

# Check that every TOML file parses, and each dtkn.toml against the schema.
[group("check")]
toml:
    taplo lint

# Lint every target, denying warnings.
[group("check")]
clippy:
    cargo clippy --locked --workspace --all-targets -- -D warnings

# Run unit, integration, and documentation tests.
[group("check")]
test:
    cargo test --locked --workspace --all-targets
    cargo test --locked --workspace --doc

# Run the benchmarks; pass a filter such as dtkn/parse/palette.
[group("check")]
bench *args:
    cargo bench -p dtkn -- {{args}}

# ==============================================================================
# Documentation
# ==============================================================================

# Build the API documentation, denying warnings.
[group("docs")]
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps

# Build the guide in docs/book, with the dtkn.toml schema beside it.
[group("docs")]
docs:
    mdbook build docs
    cp crates/dtkn-cli/dtkn.schema.json docs/book/

# Serve the guide at http://localhost:3000, and rebuild it when it changes.
[group("docs")]
docs-serve:
    mdbook serve docs
