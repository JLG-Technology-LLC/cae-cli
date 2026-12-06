# Tasks: Signed Cross-Platform Releases, SBOMs & Provenance Attestations

**Input**: Design documents from `specs/010-signed-release-attestations/`
**Prerequisites**: `plan.md` (required), `spec.md` (required), `research.md`, `data-model.md`, `contracts/release-bundle-contract.md`, `quickstart.md`

**Organization**: Tasks are grouped by user story to enable independent implementation and verification of each story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (`[US1]`, `[US2]`, `[US3]`)
- Include exact file paths in descriptions

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Verify baseline repository toolchain, contracts, and CI workflow directory structure before editing

- [X] T001 Verify pinned toolchain and Boundary 1 baseline via `just export-contracts && just check-drift && just verify-contracts` in `Justfile` and `contracts/`
- [X] T002 Audit existing GitHub Actions workflow conventions and pinned SHAs in `.github/workflows/contracts.yml`, `.github/workflows/test.yml`, and `.github/workflows/post-release.yml`

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Establish the release workflow skeleton, triggers, permissions, and tag-resolution contract test scaffolding

**⚠️ CRITICAL**: No user story packaging, scanning, or attestation work can begin until the workflow triggers and contract gate foundation are defined.

- [X] T003 Create `.github/workflows/release.yml` with `push` (`tags: ['v*']`), `workflow_call` (`tag` required string, `dry_run` boolean default `false`), `workflow_dispatch` (`tag` optional string, `dry_run` boolean default `true`), and top-level `permissions: contents: read`
- [X] T004 Create failing-first structural workflow contract test suite in `tests/release_workflow_contract_test.rs` returning `anyhow::Result<()>` with zero `.unwrap()` or `.expect()` calls

**Checkpoint**: Foundation ready — user story phases can proceed cleanly.

---

## Phase 3: User Story 1 - Contract-Gated Cross-Platform Binary Packaging (Priority: P1) 🎯 MVP

**Goal**: Gate release builds on Boundary 1 contract verification and compile, smoke-check, and package `cae` binaries across all 4 target triples plus the `contracts/` bundle.

**Independent Test**: Verify via `tests/release_workflow_contract_test.rs` and YAML inspection that `verify-contracts` runs `just export-contracts && just check-drift && just verify-contracts` before `build-binaries`, builds all 4 target triples with `--release --locked`, and stages all 4 archives plus `cae-<tag>-contracts.tar.gz` and individual `contracts/*.json` files in `dist/`.

### Implementation for User Story 1

- [X] T005 [US1] Implement `verify-contracts` job in `.github/workflows/release.yml` on `ubuntu-24.04` (`permissions: contents: read`) using SHA-pinned `actions/checkout`, `jdx/mise-action`, `Swatinem/rust-cache`, `just export-contracts && just check-drift && just verify-contracts`, and SemVer tag + `Cargo.toml` version validation outputting `tag` and `dry_run`
- [X] T006 [US1] Implement `build-binaries` matrix job (`needs: [verify-contracts]`) in `.github/workflows/release.yml` across `x86_64-unknown-linux-gnu` (`ubuntu-24.04`), `aarch64-apple-darwin` (`macos-latest`), `x86_64-apple-darwin` (`macos-latest` with `rustup target add x86_64-apple-darwin`), and `x86_64-pc-windows-msvc` (`windows-latest` with `shell: bash`), running `--release --locked` build, target-appropriate smoke check, archive packaging with `README.md` (and `LICENSE` if present), and `actions/upload-artifact`
- [X] T007 [US1] Add `package-scan-attest` download and Boundary 1 contract staging (`cae-<tag>-contracts.tar.gz` and `wallet-profile.schema.json`, `project-ledger.schema.json`, `dir-output.schema.json`, `crypto-test-vectors.json` into `dist/`) in `.github/workflows/release.yml`
- [X] T008 [US1] Add US1 assertions (triggers, `verify-contracts` gating, 4 matrix targets, smoke checks, contract staging) to `tests/release_workflow_contract_test.rs`

**Checkpoint**: User Story 1 contract-gated 4-target build and contract packaging pipeline is structurally complete and verified by tests.

---

## Phase 4: User Story 2 - SHA-256 Checksums, CycloneDX SBOM & Release Artifact Security Gate (Priority: P2)

**Goal**: Generate and validate a CycloneDX SBOM, compute and verify SHA-256 checksums for all `dist/` files, and enforce a blocking `CRITICAL,HIGH` Trivy scan across repository + `dist/`.

**Independent Test**: Verify via `tests/release_workflow_contract_test.rs` that `package-scan-attest` generates `dist/cae-<tag>-sbom.cdx.json` with `.bomFormat == "CycloneDX"` check, produces and verifies `dist/checksums.txt`, uploads `trivy-release-report.json`, publishes a step summary, and blocks on `CRITICAL,HIGH` findings (`exit-code: "1"`).

### Implementation for User Story 2

- [X] T009 [US2] Add CycloneDX SBOM generation (`aquasecurity/trivy-action`, `format: cyclonedx`, `skip-dirs: target`) and `jq -e '.bomFormat == "CycloneDX"'` validation for `dist/cae-<tag>-sbom.cdx.json` in `.github/workflows/release.yml`
- [X] T010 [US2] Add deterministic `dist/checksums.txt` generation and `sha256sum --check checksums.txt` verification in `.github/workflows/release.yml`
- [X] T011 [US2] Add Trivy security scan (`vuln,secret,misconfig`, `severity: CRITICAL,HIGH`, `ignore-unfixed: true`, `skip-dirs: target`), `trivy-release-report.json` artifact upload, step summary publication, and blocking `exit-code: "1"` gate in `.github/workflows/release.yml`
- [X] T012 [US2] Add US2 assertions (CycloneDX SBOM validation, `checksums.txt` generation/check, Trivy `CRITICAL,HIGH` blocking gate) to `tests/release_workflow_contract_test.rs`

**Checkpoint**: User Story 2 SBOM, checksum, and blocking Trivy gate are implemented and covered by contract tests.

---

## Phase 5: User Story 3 - Signed Provenance Attestations, Dry-Run Verification & Post-Release Integration (Priority: P3)

**Goal**: Mint and self-verify GitHub build provenance attestations (`actions/attest-build-provenance` + `gh attestation verify`), support `dry_run` artifact bundles without mutating GitHub Releases, chain `.github/workflows/post-release.yml` to `.github/workflows/release.yml`, and document consumer verification in `README.md`.

**Independent Test**: Verify via `tests/release_workflow_contract_test.rs` that `package-scan-attest` runs `actions/attest-build-provenance`, verifies all 4 binary archives via `gh attestation verify`, always uploads `cae-release-bundle`, gates `gh release view`/`upload`/`create` on `dry_run != 'true'`, and that `.github/workflows/post-release.yml` outputs `tag` and chains `release-artifacts` via `uses: ./.github/workflows/release.yml`.

### Implementation for User Story 3

- [X] T013 [US3] Add `actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8`, 4-archive `gh attestation verify` self-check, `cae-release-bundle` artifact upload (`retention-days: 30`), and `dry_run != 'true'` GitHub Release create/clobber-upload step in `.github/workflows/release.yml`
- [X] T014 [US3] Update `.github/workflows/post-release.yml` so `post-release` exports `outputs.tag` (`id: release`) and add `release-artifacts` job calling `./.github/workflows/release.yml` with `tag` and `dry_run: false` and `contents: write`, `id-token: write`, `attestations: write` permissions
- [X] T015 [P] [US3] Add Release Verification (`sha256sum --check` and `gh attestation verify`) documentation section with fenced bash code blocks while preserving `# ... cae-cli ...` top-level heading in `README.md`
- [X] T016 [US3] Add US3 assertions (provenance attestation, `gh attestation verify`, `cae-release-bundle` upload, `dry_run` gate, `post-release.yml` chaining, full-SHA pinning, and zero `${{ }}` inside `run:` blocks) to `tests/release_workflow_contract_test.rs`

**Checkpoint**: All user stories (US1, US2, US3) are complete and independently verified.

---

## Phase 6: Polish & Cross-Cutting Concerns

**Purpose**: Final formatting, clippy, full test suite, contract parity, YAML security validation, and PR readiness

- [X] T017 Run `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test --all-targets --all-features` across `src/` and `tests/`
- [X] T018 Run `just export-contracts && just check-drift && just verify-contracts` to verify zero Boundary 1 contract drift
- [X] T019 Validate YAML syntax of `.github/workflows/release.yml` and `.github/workflows/post-release.yml` and audit zero `${{ ... }}` interpolation in `run:` blocks using Python

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: No dependencies — starts immediately.
- **Foundational (Phase 2)**: Depends on Phase 1 — creates `.github/workflows/release.yml` skeleton and `tests/release_workflow_contract_test.rs`.
- **User Story 1 (Phase 3)**: Depends on Phase 2 — establishes contract gate, 4-target build matrix, and contract staging.
- **User Story 2 (Phase 4)**: Depends on Phase 3 (`dist/` staging in `package-scan-attest`).
- **User Story 3 (Phase 5)**: Depends on Phase 4 (attestations and release upload follow SBOM, checksums, and Trivy gate); `T015` (`README.md`) can execute in parallel `[P]` with `T013`/`T014`.
- **Polish (Phase 6)**: Depends on Phases 3–5 completion.

### Parallel Opportunities

- `T015` (`README.md`) touches an independent file from `.github/workflows/release.yml` (`T013`) and `.github/workflows/post-release.yml` (`T014`) and can be authored in parallel.

### Implementation Strategy

1. Establish the workflow skeleton and contract test harness first (`T003`–`T004`).
2. Build out US1 (`T005`–`T008`) as the core contract-gated cross-platform build MVP.
3. Layer US2 (`T009`–`T012`) integrity, SBOM, and security gates onto `package-scan-attest`.
4. Complete US3 (`T013`–`T016`) provenance attestations, dry-run artifact publishing, `post-release.yml` chaining, and `README.md` docs.
5. Run all Rust, contract, and YAML security gates (`T017`–`T019`).
