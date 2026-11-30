set shell := ["bash", "-euo", "pipefail", "-c"]

# Default recipe
default:
    @just --list

# Export JSON Schemas (via schemars) and golden crypto test vectors
export-contracts:
    cargo run --features contracts --bin export-contracts

# Verify golden crypto test vectors and schema contracts
verify-contracts:
    cargo test --test crypto_vectors_test

# Run full test suite
test:
    cargo fmt --all -- --check
    cargo clippy --all-targets --all-features -- -D warnings
    cargo test --all-targets --all-features
