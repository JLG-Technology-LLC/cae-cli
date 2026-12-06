# Data Model: Signed Release Pipeline & Bundle Artifacts

**Feature**: `010-signed-release-attestations` | **Date**: 2026-12-06

## Entities

### 1. ReleaseTriggerContext
Represents the resolved release parameters output by `verify-contracts` to downstream jobs.

| Field | Type | Validation / Constraints | Source |
|-------|------|--------------------------|--------|
| `tag` | SemVer string | Must match `^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$`; must equal `v<Cargo.toml version>` when `dry_run != "true"` | `GITHUB_REF_NAME` (tag push), `inputs.tag` (`workflow_call` / `workflow_dispatch`), or `v<Cargo.toml version>` fallback in dry-run |
| `dry_run` | Boolean string (`"true"` \| `"false"`) | `"false"` on tag push; `inputs.dry_run` otherwise (`false` default for `workflow_call`, `true` default for `workflow_dispatch`) | Workflow trigger & inputs |

### 2. PlatformBuildTarget
Matrix entry describing a single compiled release binary artifact.

| Target Triple | Runner OS | Archive Extension | Binary Filename | Smoke Check |
|---------------|-----------|-------------------|-----------------|-------------|
| `x86_64-unknown-linux-gnu` | `ubuntu-24.04` | `tar.gz` | `cae` | `./target/<triple>/release/cae --version` |
| `aarch64-apple-darwin` | `macos-latest` | `tar.gz` | `cae` | `./target/<triple>/release/cae --version` |
| `x86_64-apple-darwin` | `macos-latest` | `tar.gz` | `cae` | `file` Mach-O `x86_64` check |
| `x86_64-pc-windows-msvc` | `windows-latest` | `zip` | `cae.exe` | `./target/<triple>/release/cae.exe --version` |

### 3. ReleaseBundle (`dist/`)
Complete staged output directory produced by `package-scan-attest`.

| Filename | Type | Description |
|----------|------|-------------|
| `cae-<tag>-x86_64-unknown-linux-gnu.tar.gz` | Archive | Linux x86_64 release binary + `README.md` (+ `LICENSE` if present) |
| `cae-<tag>-aarch64-apple-darwin.tar.gz` | Archive | macOS arm64 release binary + `README.md` (+ `LICENSE` if present) |
| `cae-<tag>-x86_64-apple-darwin.tar.gz` | Archive | macOS x86_64 release binary + `README.md` (+ `LICENSE` if present) |
| `cae-<tag>-x86_64-pc-windows-msvc.zip` | Archive | Windows x86_64 release binary + `README.md` (+ `LICENSE` if present) |
| `cae-<tag>-contracts.tar.gz` | Archive | Tarball of canonical Boundary 1 `contracts/` JSON artifacts |
| `wallet-profile.schema.json` | JSON Schema | Canonical `~/.cae/wallet.json` schema (`schemars`) |
| `project-ledger.schema.json` | JSON Schema | Canonical `~/.cae/projects/<id>.json` schema (`schemars`) |
| `dir-output.schema.json` | JSON Schema | Canonical `cae dir --json` schema (`schemars`) |
| `crypto-test-vectors.json` | JSON Vectors | Golden `enc:v1` AES-256-GCM / HKDF / PBKDF2 test vectors |
| `cae-<tag>-sbom.cdx.json` | CycloneDX BOM | CycloneDX SBOM validated with `.bomFormat == "CycloneDX"` |
| `checksums.txt` | SHA-256 Manifest | Sorted `sha256sum` digests for all other files in `dist/`, self-verified via `sha256sum --check` |

## State Transitions

```text
[Trigger: tag push v* | workflow_call | workflow_dispatch]
  │
  ▼
[verify-contracts] ──(drift or contract failure or tag mismatch)──▶ [FAIL: block all builds]
  │ (pass: outputs tag, dry_run)
  ▼
[build-binaries (4x matrix)] ──(build or smoke check failure)──────▶ [FAIL: abort packaging]
  │ (4/4 archives uploaded)
  ▼
[package-scan-attest]
  ├─ Stage archives + contracts bundle + contracts/*.json into dist/
  ├─ Generate & validate CycloneDX SBOM -> dist/cae-<tag>-sbom.cdx.json
  ├─ Generate & verify dist/checksums.txt
  ├─ Run Trivy JSON report (artifact) + blocking CRITICAL,HIGH gate ──(finding)──▶ [FAIL]
  ├─ Mint actions/attest-build-provenance (dist/*) & verify 4/4 via gh attestation verify
  ├─ Upload cae-release-bundle workflow artifact (always on success, 30d retention)
  └─ If dry_run != 'true': create or clobber-upload GitHub Release $TAG
```
