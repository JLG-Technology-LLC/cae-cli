set shell := ["bash", "-euo", "pipefail", "-c"]

# Default recipe
default:
    @just --list

# Export JSON Schemas (via schemars) and golden crypto test vectors
export-contracts:
    cargo run --features contracts --bin export-contracts

# Verify golden crypto test vectors and schema contracts
verify-contracts:
    cargo test --features contracts --test crypto_vectors_test

# Verify contracts/ matches git HEAD with no uncommitted drift
check-drift:
    git diff --exit-code contracts/
    test -z "$(git ls-files --others --exclude-standard contracts/)"

# Run full test suite
test:
    cargo fmt --all -- --check
    cargo clippy --all-targets --all-features -- -D warnings
    cargo test --all-targets --all-features
