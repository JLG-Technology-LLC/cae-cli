# Implementation Plan: Signed Cross-Platform Releases, SBOMs & Provenance Attestations

**Branch**: `feature/010-signed-release-attestations` | **Date**: 2026-12-06 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/010-signed-release-attestations/spec.md`

## Summary

Automate contract-gated, cross-platform binary releases for `cae-cli` across four target triples (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`) in `.github/workflows/release.yml`, complete with Boundary 1 `contracts/` bundle attachment, SHA-256 `checksums.txt`, CycloneDX SBOM generation and schema validation, blocking `CRITICAL,HIGH` Trivy security scanning, GitHub Artifact Attestations (`actions/attest-build-provenance`) verified via `gh attestation verify`, `workflow_dispatch` dry-run artifact output, and reusable `workflow_call` chaining from `.github/workflows/post-release.yml`.

## Technical Context

**Language/Version**: GitHub Actions YAML + Bash/Python 3 + Rust (`1.100.1` pinned in `.mise.toml`, edition 2021) + `just` (`1.59.0` pinned in `.mise.toml`)
**Primary Dependencies**:
- `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1`
- `jdx/mise-action@7e2b3c3d1450331892809a84e22e30e3f52c1e92` (`v5.5.0`)
- `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0` (`v2.9.3`)
- `aquasecurity/trivy-action@ed142fd0673e97e23eac54620cfb913e5ce36c25` (`v0.36.0`)
- `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9` (`v7.0.2`)
- `actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333` (`v8.0.2`)
- `actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8` (`v4.2.2`)
- `serde_yaml` / `serde_json` / `anyhow` (for structural workflow contract tests in `tests/release_workflow_contract_test.rs`)
**Storage**: Ephemeral CI staging directory (`dist/`), GitHub Actions workflow artifacts (`cae-release-bundle`, `trivy-release-report`), and GitHub Releases
**Testing**: `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-targets --all-features` (including `tests/release_workflow_contract_test.rs`), `just export-contracts && just check-drift && just verify-contracts`, Python YAML validation & `${{ }}` injection audit
**Target Platform**: GitHub-hosted runners (`ubuntu-24.04`, `macos-latest`, `windows-latest`) targeting `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`
**Project Type**: Standalone Rust CLI (`cae-cli`) CI/CD Release Engineering
**Performance Goals**: Pre-build contract gate fails fast before spawning 4 matrix runners; cargo registry/target caching per target triple minimizes cross-platform build duration
**Constraints**:
- Zero `${{ ... }}` interpolation inside any `run:` block (always pass via `env:`)
- All GitHub Actions pinned by full 40-character commit SHA
- Zero `.unwrap()` or `.expect()` in `tests/*.rs` (return `anyhow::Result<()>`)
- Preserve `# ... cae-cli ...` heading and fenced code blocks in `README.md`
- No modifications to `AICareerAssetEngine` or `fastapi_agent`
**Scale/Scope**: 3 release workflow jobs, 4 build matrix targets, 11+ staged release files in `dist/`, 1 post-release caller workflow update, 1 Rust contract test file, 1 README verification section

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **Principle I (Local-First Ledger Integrity & Atomic Persistence)**: PASS — Release automation does not modify `src/ledger.rs`, `src/wallet/`, or outbound runtime behavior of `cae`.
- **Principle II (Deterministic Manifest & Agent Context Extraction)**: PASS — No changes to `src/manifest.rs` or `src/context.rs`.
- **Principle III (Read-Only Git Introspection & Zero Repository Mutation)**: PASS — No changes to `src/git.rs`.
- **Principle IV (Hermetic Tempdir Testing)**: PASS — `tests/release_workflow_contract_test.rs` reads repo workflow files read-only without touching `~/.cae/`, and existing hermetic tests remain intact.
- **Principle V (Idiomatic Rust, Dual Output Contract & Zero-Warning Quality Gates)**: PASS — Contract tests return `anyhow::Result<()>` with zero `.unwrap()`/`.expect()` and pass `cargo fmt`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test --all-targets --all-features`.
- **Principle VI (Boundary 1 Contract Authority)**: PASS — Release pipeline explicitly gates on `just export-contracts && just check-drift && just verify-contracts` using `.mise.toml` pinned toolchains and attaches all canonical `contracts/*.json` files to the release bundle.

*Post-Phase 1 Design Re-check*: PASS — All artifacts respect Principles I–VI and `.opencodereview/rule.json`.

## Project Structure

### Documentation (this feature)

```text
specs/010-signed-release-attestations/
├── plan.md                              # This file (/speckit-plan output)
├── research.md                          # Phase 0 research decisions
├── data-model.md                        # Phase 1 release bundle & job state model
├── quickstart.md                        # Phase 1 validation & verification guide
├── contracts/
│   └── release-bundle-contract.md       # Phase 1 release artifact & workflow interface contract
├── checklists/
│   └── requirements.md                  # Spec quality checklist (16/16 checked)
└── tasks.md                             # Phase 2 output (/speckit-tasks)
```

### Source Code (repository root)

```text
.github/workflows/
├── release.yml                          # New contract-gated cross-platform release workflow
└── post-release.yml                     # Updated to output tag and chain release.yml via workflow_call

tests/
└── release_workflow_contract_test.rs    # Structural & security invariant tests for release workflows

README.md                                # Added Release Verification (SHA-256 & gh attestation verify) section
```

**Structure Decision**: Implement the release pipeline as a dedicated reusable + tag-triggered workflow (`.github/workflows/release.yml`), update `.github/workflows/post-release.yml` to invoke it via `workflow_call`, validate all workflow invariants via `tests/release_workflow_contract_test.rs` using existing `serde_yaml` and `anyhow` crates in `Cargo.toml`, and document consumer verification in `README.md`.

## Complexity Tracking

No Constitution violations or exceptions required.
