# Research: Signed Cross-Platform Releases, SBOMs & Provenance Attestations

**Feature**: `010-signed-release-attestations` | **Date**: 2026-12-06

## Decisions & Rationales

### 1. Chaining `post-release.yml` to `release.yml` via `workflow_call`
- **Decision**: Support `on: push: tags: ['v*']`, `on: workflow_call` (inputs: `tag` required string, `dry_run` boolean default `false`), and `on: workflow_dispatch` (inputs: `tag` optional string, `dry_run` boolean default `true`) in `.github/workflows/release.yml`, and invoke `./.github/workflows/release.yml` from `.github/workflows/post-release.yml`.
- **Rationale**: In `.github/workflows/post-release.yml`, `git push origin "$TAG"` uses `secrets.GITHUB_TOKEN`. By GitHub Actions security design, tags pushed with `GITHUB_TOKEN` do not trigger downstream `on: push: tags` workflows. Chaining `release-artifacts` via `workflow_call` ensures automated `release/*` and `hotfix/*` merges into `main` automatically produce signed binaries, SBOMs, contracts, and attestations while still allowing manual `v*` tag pushes and `workflow_dispatch` dry-runs.
- **Alternatives considered**: Using a PAT (`secrets.RELEASE_TOKEN`) for tag push (rejected — unnecessary long-lived credential and harder to rotate); duplicating build jobs inside `post-release.yml` (rejected — violates DRY and splits verification logic).

### 2. Runner Selection & Cross-Compilation Strategy
- **Decision**: Use `ubuntu-24.04` for `verify-contracts`, `x86_64-unknown-linux-gnu` builds, and `package-scan-attest`; `macos-latest` for both `aarch64-apple-darwin` (native) and `x86_64-apple-darwin` (cross-target via `rustup target add x86_64-apple-darwin`); and `windows-latest` (`shell: bash`) for `x86_64-pc-windows-msvc`.
- **Rationale**: `ubuntu-24.04` provides reliable OIDC/attestation tooling (`gh`, `jq`, `sha256sum`, `tar`) for `actions/attest-build-provenance`. Standard `macos-latest` runs Apple Silicon (`arm64`), so compiling `x86_64-apple-darwin` works reliably with `rustup target add x86_64-apple-darwin` and a Mach-O `file` architecture check without depending on Rosetta 2. Using `shell: bash` on `windows-latest` keeps packaging/build scripts consistent, using Python's `zipfile` module (pre-installed on all runners) for deterministic `.zip` packaging.
- **Alternatives considered**: `macos-13` Intel runners (deprecated/slower and unnecessary since Rust cross-compiles `x86_64-apple-darwin` cleanly on `macos-latest`); `ubuntu-26.04` for release packaging (rejected — `ubuntu-24.04` is explicitly required for predictable LTS toolchain & `gh attestation verify` availability).

### 3. Pinned Toolchain & Per-Target Rust Caching
- **Decision**: Run `jdx/mise-action` (reading `.mise.toml`: Rust `1.100.1`, `just 1.59.0`) followed by `Swatinem/rust-cache` with `key: ${{ matrix.target }}` in `build-binaries` (and default key in `verify-contracts`).
- **Rationale**: `cae-cli` already enforces `.mise.toml` parity across CI (`contracts.yml`, `test.yml`). Keying `rust-cache` by `matrix.target` prevents cache cross-contamination between `aarch64-apple-darwin` and `x86_64-apple-darwin` on `macos-latest`.
- **Alternatives considered**: `dtolnay/rust-toolchain` (rejected — drifts from `.mise.toml` pinned Rust & `just` versions).

### 4. SBOM & Security Gate Using `aquasecurity/trivy-action`
- **Decision**: Use `aquasecurity/trivy-action@ed142fd0673e97e23eac54620cfb913e5ce36c25` (`v0.36.0`) first to generate `dist/cae-<tag>-sbom.cdx.json` (`format: cyclonedx`, `skip-dirs: target`), validate `.bomFormat == "CycloneDX"` via `jq`, then run `format: json` (`exit-code: "0"`, `skip-setup-trivy: true`) to upload `trivy-release-report.json`, and finally run the blocking gate (`format: table`, `severity: CRITICAL,HIGH`, `ignore-unfixed: true`, `scanners: vuln,secret,misconfig`, `skip-dirs: target`, `exit-code: "1"`, `skip-setup-trivy: true`).
- **Rationale**: Reuses the exact pinned Trivy version and conventions already proven in `.github/workflows/test.yml`, covers both repo dependencies (`Cargo.lock`) and staged `dist/` artifacts, and guarantees a downloadable JSON audit report even if the blocking gate fails.
- **Alternatives considered**: `cargo-cyclonedx` + separate Trivy install (rejected — extra Cargo build tool installation and diverges from repository Trivy standard).

### 5. Provenance Attestation & Immediate Self-Verification
- **Decision**: Use `actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8` (`v4.2.2`) with `subject-path: 'dist/*'` and immediately run `gh attestation verify` against all 4 platform archives (`--repo "$GH_REPO"`).
- **Rationale**: `JLG-Technology-LLC/cae-cli` is a public GitHub repository, where Sigstore/GitHub Artifact Attestations work natively with `id-token: write` and `attestations: write`. Running `gh attestation verify` in the same job proves end-to-end attestation validity before publishing the GitHub Release (and during dry-runs).
- **Alternatives considered**: Attesting only the 4 binary archives (rejected — attesting `dist/*` covers binaries, contract bundle, contract schemas, SBOM, and `checksums.txt`).

### 6. Workflow Security & Rust Contract Test Strategy
- **Decision**: Enforce zero `${{ ... }}` interpolation inside `run:` blocks across `release.yml` and `post-release.yml` (all GitHub context values passed via `env:`), and validate workflow invariants in `tests/release_workflow_contract_test.rs` using `serde_yaml` (already a `Cargo.toml` dependency) and `anyhow::Result<()>`.
- **Rationale**: Prevents command injection in GitHub Actions and lets `cargo test --all-targets --all-features` enforce structural, pinning, and security regressions locally and in CI without adding new Cargo dependencies.
- **Alternatives considered**: External Python-only test scripts (rejected — not executed automatically by `cargo test` in `test.yml`).
