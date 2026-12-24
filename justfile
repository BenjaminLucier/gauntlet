# List the recipes.
default:
    @just --list

# Everything CI checks, on this platform and toolchain. The problems take a few minutes.
check: lint test problems
    cargo fmt --all --check
    cargo deny --locked check
    zizmor .github/workflows

# Format the code.
fmt:
    cargo fmt --all

# Lint and type-check.
lint:
    cargo clippy --all-targets --locked -- -D warnings

# Test gauntlet itself.
test:
    cargo nextest run --locked

# Every reference solution passes and every template is untouched, or only those in a scope.
problems scope="all":
    cargo run --release --locked -- check {{ quote(scope) }}

# Regenerate the problem index in the README.
generate:
    cargo run --locked -- readme
