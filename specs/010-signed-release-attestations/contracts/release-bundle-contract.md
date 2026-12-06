# Contract: Release Workflow & Release Bundle Interface

**Feature**: `010-signed-release-attestations` | **Date**: 2026-12-06

## 1. Reusable Workflow Interface (`.github/workflows/release.yml`)

### Triggers
- `push.tags`: `['v*']`
- `workflow_call`:
  - `inputs.tag` (`string`, `required: true`): SemVer release tag (e.g., `v0.2.0`)
  - `inputs.dry_run` (`boolean`, `required: false`, `default: false`): Skip GitHub Release mutation when `true`
- `workflow_dispatch`:
  - `inputs.tag` (`string`, `required: false`): Optional override tag; defaults to `v<Cargo.toml package.version>`
  - `inputs.dry_run` (`boolean`, `required: false`, `default: true`): Defaults to `true` for safe manual dry-runs

### Required Permissions
- Top-level: `contents: read`
- `verify-contracts`: `contents: read`
- `build-binaries`: `contents: read`
- `package-scan-attest`: `contents: write`, `id-token: write`, `attestations: write`

### Caller Contract (`.github/workflows/post-release.yml`)
- `post-release` job outputs `tag` (`v<Cargo.toml package.version>`).
- `release-artifacts` job depends on `post-release`, runs when `needs.post-release.outputs.tag != ''`, declares `permissions: contents: write, id-token: write, attestations: write`, and invokes:
  - `uses: ./.github/workflows/release.yml`
  - `with: { tag: ${{ needs.post-release.outputs.tag }}, dry_run: false }`

## 2. Published Release Asset Contract (`dist/`)

Every non-dry-run release attaches—and every run uploads in `cae-release-bundle`—the following exact set of files:
1. `cae-<tag>-x86_64-unknown-linux-gnu.tar.gz`
2. `cae-<tag>-aarch64-apple-darwin.tar.gz`
3. `cae-<tag>-x86_64-apple-darwin.tar.gz`
4. `cae-<tag>-x86_64-pc-windows-msvc.zip`
5. `cae-<tag>-contracts.tar.gz`
6. `wallet-profile.schema.json`
7. `project-ledger.schema.json`
8. `dir-output.schema.json`
9. `crypto-test-vectors.json`
10. `cae-<tag>-sbom.cdx.json`
11. `checksums.txt`

## 3. Consumer Verification Contract

Downstream consumers verify integrity and build provenance via:
```bash
sha256sum --check checksums.txt --ignore-missing
gh attestation verify cae-<tag>-<target>.tar.gz --repo JLG-Technology-LLC/cae-cli
```
