# Feature Specification: Signed Cross-Platform Releases, SBOMs & Provenance Attestations

**Feature Branch**: `feature/010-signed-release-attestations`
**Created**: 2026-12-06
**Status**: Draft
**Tracking Issue**: [DEVOPS-10 / JLG-Technology-LLC/cae-cli#25](https://github.com/JLG-Technology-LLC/cae-cli/issues/25)
**Input**: User description: "Automate cross-platform signed binary releases, SBOMs, contract bundle attachment, SHA-256 checksums, Trivy artifact security gate, dry-run verification, and GitHub artifact provenance attestations for cae-cli on SemVer v* tag releases and post-release merges."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Contract-Gated Cross-Platform Binary Packaging (Priority: P1)

When a release version of `cae-cli` is published on a `v*` SemVer tag, downstream consumers (developers, CI pipelines, and `AICareerAssetEngine` integrators) receive pre-built, verified `cae` CLI binaries for Linux, Apple Silicon macOS, Intel macOS, and Windows alongside the canonical Boundary 1 `~/.cae/` contract bundle attached to the GitHub Release, gated on Boundary 1 contract verification passing first.

**Why this priority**: Delivering verified, contract-aligned binaries across all supported desktop/server platforms is the core release capability; without cross-platform binaries and contract verification gating, no release bundle exists to checksum, scan, or attest.

**Independent Test**: Trigger the release workflow on a `v*` tag (or dry-run with a SemVer tag), confirm the Boundary 1 contract gate runs using the repository's pinned toolchain before any build starts, and verify that all four target archives (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`) plus the exported `contracts/` bundle are produced and validated.

**Acceptance Scenarios**:

1. **Given** a SemVer tag matching `v*` is pushed or passed to the release workflow, **When** the pre-build contract gate executes, **Then** it exports Boundary 1 contracts, confirms zero uncommitted drift against the repository's `contracts/` directory, verifies all schema and golden crypto test vectors pass, and validates that the release tag matches the package version in `Cargo.toml` before any binary build job starts.
2. **Given** the contract gate fails or contract drift is detected, **When** the release pipeline runs, **Then** all downstream cross-platform build, packaging, attestation, and release publication steps are blocked and no partial release assets are published.
3. **Given** the contract gate passes, **When** the cross-platform build matrix runs, **Then** release binaries are compiled in locked release mode for `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, and `x86_64-pc-windows-msvc`, smoke-checked on the build runner, packaged as `cae-<tag>-<target>.tar.gz` (POSIX) or `cae-<tag>-<target>.zip` (Windows), and bundled together with `cae-<tag>-contracts.tar.gz` and the four canonical contract JSON files (`wallet-profile.schema.json`, `project-ledger.schema.json`, `dir-output.schema.json`, `crypto-test-vectors.json`).

---

### User Story 2 - SHA-256 Checksums, CycloneDX SBOM & Release Artifact Security Gate (Priority: P2)

Security auditors, automated installers, and end users downloading `cae-cli` release assets need deterministic SHA-256 checksums for integrity checking, a machine-readable CycloneDX Software Bill of Materials (SBOM) for supply-chain visibility, and an automated vulnerability/secret/misconfiguration gate that blocks release publication if any `CRITICAL` or `HIGH` unfixed-excluded findings exist in the source or packaged release bundle.

**Why this priority**: Distributing binaries without integrity checksums, an SBOM, or an artifact-level security scan exposes users to tampering and unvetted dependency vulnerabilities.

**Independent Test**: Run the packaging and scanning stage on the staged `dist/` release bundle, verify that `checksums.txt` passes `sha256sum --check`, verify that `cae-<tag>-sbom.cdx.json` validates as a CycloneDX BOM, and confirm that the Trivy scan enforces a blocking exit code on `CRITICAL` and `HIGH` findings while uploading the full JSON report artifact.

**Acceptance Scenarios**:

1. **Given** all four binary archives and the contract bundle are staged in `dist/`, **When** the packaging step runs, **Then** a CycloneDX SBOM (`cae-<tag>-sbom.cdx.json`) is generated and validated to have `bomFormat == "CycloneDX"`, and `checksums.txt` is generated with SHA-256 digests covering every release file in `dist/` and verified locally with `sha256sum --check`.
2. **Given** the complete `dist/` release bundle and repository workspace, **When** the release security gate scans for vulnerabilities, secrets, and misconfigurations at `CRITICAL` and `HIGH` severity (ignoring unfixed advisories and excluding `target/`), **Then** the scan report (`trivy-release-report.json`) is retained as a workflow artifact, a summary is written to the job summary, and any `CRITICAL` or `HIGH` finding aborts the workflow before attestation verification or GitHub Release publication.

---

### User Story 3 - Signed Provenance Attestations, Dry-Run Verification & Post-Release Integration (Priority: P3)

Maintainers and security-conscious consumers need SLSA build provenance attestations cryptographically bound to every published `cae-cli` release artifact, automated self-verification via `gh attestation verify`, a safe `workflow_dispatch` dry-run mode for pre-release testing, and seamless chaining from `post-release.yml` so automated release PR merges to `main` actually publish signed binaries instead of being silently skipped by `GITHUB_TOKEN` tag-push suppression.

**Why this priority**: Provenance attestations and automated post-release chaining complete end-to-end supply-chain trust and remove manual release steps after a release PR merges to `main`.

**Independent Test**: Trigger the release workflow manually via `workflow_dispatch` with `dry_run: true`, confirm that artifacts, checksums, SBOM, Trivy report, and provenance attestations are generated and verified via `gh attestation verify` and uploaded as the `cae-release-bundle` workflow artifact without creating or modifying a public GitHub Release; and inspect `post-release.yml` to confirm it passes the resolved SemVer tag to the reusable release workflow with `dry_run: false`.

**Acceptance Scenarios**:

1. **Given** the security gate passes for the staged `dist/` artifacts, **When** provenance attestation runs, **Then** GitHub build provenance attestations are minted for all release archives, contract files, SBOM, and `checksums.txt`, and `gh attestation verify` passes against all four platform binary archives.
2. **Given** a maintainer triggers the release workflow manually with `dry_run: true`, **When** all jobs succeed, **Then** the complete bundle (`cae-release-bundle`) is uploaded as a workflow artifact with 30-day retention and no GitHub Release is created or mutated.
3. **Given** a `release/*` or `hotfix/*` pull request is merged into `main` and `post-release.yml` creates the `v*` tag and release using `GITHUB_TOKEN` (which suppresses downstream `on: push: tags` triggers), **When** the `post-release` job finishes creating the tag and back-merge PR, **Then** a chained reusable-workflow job invokes the release workflow with that exact tag and `dry_run: false`, attaching all signed, attested binaries, SBOM, checksums, and contracts to the GitHub Release.

---

### Edge Cases

- What happens when a manual `workflow_dispatch` dry-run omits the `tag` input? The workflow resolves a deterministic tag from `Cargo.toml`'s package version (e.g., `v0.2.0` or `v0.2.0-rc.<short-sha>`), validates its SemVer format, and continues the dry-run without requiring manual tag creation.
- What happens when a `v*` tag push does not match `Cargo.toml`'s `[package].version`? On a non-dry-run tag push (`push: tags: ['v*']` or `workflow_dispatch` with `dry_run: false`), the tag-version validation check fails immediately in the pre-build gate so mismatched binaries are never published; in `dry_run: true`, a mismatch either uses the explicit dry-run tag safely or emits an explicit warning without publishing to GitHub Releases.
- What happens when `post-release.yml` already created an empty GitHub Release via `gh release create "$TAG" --title "$TAG" --generate-notes` before the chained release workflow completes? The release publication step detects the existing release with `gh release view` and uploads all `dist/*` assets with `--clobber` instead of failing on duplicate release creation.
- What happens when an existing `LICENSE` file is absent from the repository? Packaging includes `README.md` unconditionally and includes `LICENSE` only when present, preventing archive failures on repositories without a separate `LICENSE` file.
- What happens on `x86_64-apple-darwin` cross-compilation from an Apple Silicon `macos-latest` runner? The workflow explicitly installs the `x86_64-apple-darwin` Rust target after toolchain setup and verifies the compiled binary format (Mach-O `x86_64`) via `file`, avoiding Rosetta/execution assumptions if native execution is unavailable.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The release pipeline MUST trigger on `v*` Git tag pushes, reusable `workflow_call` invocations (requiring `tag` and defaulting `dry_run` to `false`), and manual `workflow_dispatch` invocations (with optional `tag` and defaulting `dry_run` to `true`).
- **FR-002**: The pre-build gate MUST set up the repository's pinned Rust and `just` toolchains, export Boundary 1 contracts, confirm zero uncommitted drift in `contracts/`, and pass `just verify-contracts` before any target binary build job begins.
- **FR-003**: On release tag triggers (`v*` push) and non-dry-run invocations, the pipeline MUST validate that the release tag is a valid SemVer `vX.Y.Z` (with optional pre-release suffix) matching `[package].version` in `Cargo.toml`.
- **FR-004**: The build matrix MUST compile `cae` with `--release --locked` across four target triples: `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, and `x86_64-pc-windows-msvc`, execute a target-appropriate smoke check, and archive each binary with documentation (`README.md` and `LICENSE` if present) as `cae-<tag>-<target>.tar.gz` (Linux/macOS) or `cae-<tag>-<target>.zip` (Windows).
- **FR-005**: The packaging job MUST stage all four binary archives alongside `cae-<tag>-contracts.tar.gz` and the individual exported Boundary 1 contract files (`wallet-profile.schema.json`, `project-ledger.schema.json`, `dir-output.schema.json`, `crypto-test-vectors.json`) inside `dist/`.
- **FR-006**: The packaging job MUST generate a CycloneDX SBOM (`dist/cae-<tag>-sbom.cdx.json`), verify `.bomFormat == "CycloneDX"`, generate `dist/checksums.txt` covering all staged files in `dist/` using SHA-256, and verify `checksums.txt` with `sha256sum --check`.
- **FR-007**: The packaging job MUST run a `CRITICAL,HIGH` Trivy scan (`vuln,secret,misconfig`, ignoring unfixed advisories, skipping `target/`) across the repository and `dist/` artifacts, upload `trivy-release-report.json` as a workflow artifact, publish a job summary table, and fail the release on any `CRITICAL` or `HIGH` finding.
- **FR-008**: The packaging job MUST mint GitHub build provenance attestations for all release artifacts in `dist/` and verify all four platform binary archives using `gh attestation verify` against the repository.
- **FR-009**: The packaging job MUST upload the full `cae-release-bundle` workflow artifact on every run (including dry-runs) and MUST create or update the GitHub Release for `$TAG` with all `dist/*` assets only when `dry_run` is not `true`.
- **FR-010**: The post-release workflow (`.github/workflows/post-release.yml`) MUST output the resolved `$TAG` from its `post-release` job and invoke the release workflow via `workflow_call` with `dry_run: false` and `contents: write`, `id-token: write`, and `attestations: write` permissions so `GITHUB_TOKEN` tag pushes still produce full signed release bundles.
- **FR-011**: All GitHub Actions used in the release and post-release workflows MUST be pinned to full 40-character commit SHAs, and workflows MUST NEVER interpolate `${{ ... }}` expressions directly inside `run:` shell scripts (all dynamic inputs/outputs MUST pass through `env:`).
- **FR-012**: Repository documentation (`README.md`) MUST document how users verify downloaded `cae-cli` release archives using `checksums.txt` and `gh attestation verify`, while maintaining `.opencodereview/rule.json` markdown rules.
- **FR-013**: Automated contract tests (`tests/release_workflow_contract_test.rs`) MUST verify the structural invariants of `.github/workflows/release.yml` and `.github/workflows/post-release.yml` (triggers, permissions, target triples, SHA pinning, no `${{ }}` inside `run:`, contract gate ordering, SBOM/checksum/Trivy/attestation steps, and `post-release.yml` chaining) without `.unwrap()` or `.expect()`.

### Key Entities

- **Release Bundle (`dist/`)**: The complete set of release outputs for a given SemVer tag `$TAG`, containing four target archives (`cae-<tag>-<target>.(tar.gz|zip)`), the packaged Boundary 1 contract archive (`cae-<tag>-contracts.tar.gz`), the four canonical Boundary 1 JSON files, the CycloneDX SBOM (`cae-<tag>-sbom.cdx.json`), and `checksums.txt`.
- **Boundary 1 Contract Snapshot**: The committed `contracts/` artifacts (`wallet-profile.schema.json`, `project-ledger.schema.json`, `dir-output.schema.json`, `crypto-test-vectors.json`) validated by `just export-contracts && just check-drift && just verify-contracts`.
- **Provenance Attestation**: A GitHub-signed SLSA build provenance record generated via OIDC (`id-token: write`, `attestations: write`) binding each artifact in `dist/` to the exact source commit, workflow, and repository.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of supported release targets (4/4 target triples: `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`) are built from the same contract-verified commit and packaged with deterministic filenames in a single workflow run.
- **SC-002**: 100% of release runs execute Boundary 1 contract verification (`export-contracts`, drift check, and `verify-contracts`) prior to binary compilation, blocking 100% of builds when contracts fail or drift.
- **SC-003**: 100% of published release files in `dist/` are covered by `checksums.txt`, accompanied by a valid CycloneDX SBOM (`bomFormat == "CycloneDX"`), gated by zero `CRITICAL` or `HIGH` fixable Trivy findings, and attested with verifiable build provenance (`gh attestation verify` passes on 4/4 binary archives).
- **SC-004**: Running the workflow in `workflow_dispatch` dry-run mode (`dry_run: true`) completes all verification, build, scan, and attestation checks while producing 0 public GitHub Release mutations.
- **SC-005**: Automated structural contract tests, formatting (`cargo fmt`), linting (`cargo clippy`), full test suite (`cargo test`), and Boundary 1 contract checks pass with 0 warnings and 0 test failures.

## Assumptions

- `cae-cli` is a public GitHub repository under `JLG-Technology-LLC`, so GitHub Artifact Attestations (`actions/attest-build-provenance`) and `gh attestation verify` are natively supported with `id-token: write` and `attestations: write` permissions without requiring GitHub Enterprise Cloud.
- The pinned Rust and `just` versions in `.mise.toml` (`rust 1.100.1`, `just 1.59.0`) remain the single source of truth for CI and release builds.
- Standard GitHub-hosted runners (`ubuntu-24.04` / `macos-latest` / `windows-latest`) are used for cross-platform release compilation, with `ubuntu-24.04` used for Linux builds and final packaging/attestation so runner tooling (`gh`, `jq`, `sha256sum`, `tar`) is consistent and proven with `actions/attest-build-provenance`.
- Downstream consumer verification instructions in `README.md` complement existing installation instructions without altering CLI command behavior or `~/.cae/` runtime schemas.
