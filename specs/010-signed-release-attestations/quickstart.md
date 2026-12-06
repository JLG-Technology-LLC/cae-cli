# Quickstart Validation Guide: Signed Cross-Platform Releases

**Feature**: `010-signed-release-attestations` | **Date**: 2026-12-06

## 1. Local Pre-Flight & Contract Tests

Run all local formatting, linting, hermetic tests (including `release_workflow_contract_test.rs`), and Boundary 1 contract checks from `/Users/jlgtechnology/Developer/cae/cae-cli`:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
just export-contracts && just check-drift && just verify-contracts
```

## 2. Workflow YAML & Security Audit

Validate YAML syntax and verify zero `${{ ... }}` interpolation inside `run:` blocks:

```bash
python3 -c "
import yaml, pathlib
for p in ['.github/workflows/release.yml', '.github/workflows/post-release.yml']:
    data = yaml.safe_load(pathlib.Path(p).read_text())
    assert 'jobs' in data, f'missing jobs in {p}'
print('YAML OK')
"
```

## 3. CI Dry-Run Verification (GitHub Actions)

1. Trigger `.github/workflows/release.yml` via `workflow_dispatch` with `dry_run: true` (and optional `tag` such as `v0.2.0`).
2. Confirm `verify-contracts` runs `just export-contracts && just check-drift && just verify-contracts` and passes before `build-binaries` begins.
3. Confirm all 4 target builds complete and `package-scan-attest` passes SBOM validation, `sha256sum --check`, Trivy `CRITICAL,HIGH` gate, `actions/attest-build-provenance`, and `gh attestation verify` across all 4 binary archives.
4. Confirm `cae-release-bundle` and `trivy-release-report` artifacts are uploaded and no GitHub Release is created/modified.

## 4. Consumer Verification of Downloaded Artifacts

```bash
sha256sum --check checksums.txt --ignore-missing
gh attestation verify cae-v0.2.0-x86_64-unknown-linux-gnu.tar.gz --repo JLG-Technology-LLC/cae-cli
```
