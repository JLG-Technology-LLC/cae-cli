use anyhow::{anyhow, ensure, Context, Result};
use serde_yaml::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load_workflow(relative_path: &str) -> Result<(String, Value)> {
    let full_path = repo_root().join(relative_path);
    let raw = fs::read_to_string(&full_path)
        .with_context(|| format!("reading workflow {}", full_path.display()))?;
    let doc: Value = serde_yaml::from_str(&raw)
        .with_context(|| format!("parsing YAML in {}", full_path.display()))?;
    Ok((raw, doc))
}

fn mapping_get<'a>(val: &'a Value, key: &str) -> Result<&'a Value> {
    val.as_mapping()
        .and_then(|map| map.get(Value::String(key.to_string())))
        .ok_or_else(|| anyhow!("missing YAML key '{key}'"))
}

fn as_string_set(seq: &Value) -> Result<BTreeSet<String>> {
    let items = seq
        .as_sequence()
        .ok_or_else(|| anyhow!("expected YAML sequence"))?;
    let mut set = BTreeSet::new();
    for item in items {
        let s = item
            .as_str()
            .ok_or_else(|| anyhow!("expected string in YAML sequence"))?;
        set.insert(s.to_string());
    }
    Ok(set)
}

fn validate_steps_security(job_name: &str, job: &Value) -> Result<()> {
    if let Some(steps) = job.get("steps").and_then(Value::as_sequence) {
        for (idx, step) in steps.iter().enumerate() {
            if let Some(uses) = step.get("uses").and_then(Value::as_str) {
                if !uses.starts_with("./") {
                    let (action_ref, sha) = uses.split_once('@').ok_or_else(|| {
                        anyhow!("{job_name} step #{idx} uses '{uses}' without '@<sha>'")
                    })?;
                    ensure!(
                        sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()),
                        "{job_name} step #{idx} action '{action_ref}' must be pinned by 40-char commit SHA, got '{sha}'"
                    );
                }
            }

            if let Some(run_script) = step.get("run").and_then(Value::as_str) {
                ensure!(
                    !run_script.contains("${{"),
                    "{job_name} step #{idx} must not interpolate '${{{{ ... }}}}' directly inside 'run:' (pass via 'env:')"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn release_workflow_defines_triggers_permissions_and_contract_gate() -> Result<()> {
    // Arrange
    let (_, doc) = load_workflow(".github/workflows/release.yml")?;

    // Act
    let on = mapping_get(&doc, "on")?;
    let push_tags = as_string_set(mapping_get(mapping_get(on, "push")?, "tags")?)?;
    let workflow_call_inputs = mapping_get(mapping_get(on, "workflow_call")?, "inputs")?;
    let call_tag = mapping_get(workflow_call_inputs, "tag")?;
    let call_dry_run = mapping_get(workflow_call_inputs, "dry_run")?;
    let dispatch_inputs = mapping_get(mapping_get(on, "workflow_dispatch")?, "inputs")?;
    let dispatch_dry_run = mapping_get(dispatch_inputs, "dry_run")?;

    let top_perms = mapping_get(&doc, "permissions")?;
    let jobs = mapping_get(&doc, "jobs")?;
    let verify_job = mapping_get(jobs, "verify-contracts")?;
    let verify_steps = mapping_get(verify_job, "steps")?
        .as_sequence()
        .ok_or_else(|| anyhow!("verify-contracts steps must be a sequence"))?;

    // Assert
    ensure!(push_tags.contains("v*"), "push.tags must include 'v*'");
    ensure!(
        call_tag.get("required").and_then(Value::as_bool) == Some(true),
        "workflow_call.inputs.tag must be required"
    );
    ensure!(
        call_dry_run.get("default").and_then(Value::as_bool) == Some(false),
        "workflow_call.inputs.dry_run must default to false"
    );
    ensure!(
        dispatch_dry_run.get("default").and_then(Value::as_bool) == Some(true),
        "workflow_dispatch.inputs.dry_run must default to true"
    );
    ensure!(
        top_perms.get("contents").and_then(Value::as_str) == Some("read"),
        "top-level permissions.contents must be read"
    );
    ensure!(
        verify_job.get("runs-on").and_then(Value::as_str) == Some("ubuntu-24.04"),
        "verify-contracts must run on ubuntu-24.04"
    );

    let runs_mise = verify_steps.iter().any(|s| {
        s.get("uses")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with("jdx/mise-action@"))
    });
    let runs_contracts = verify_steps.iter().any(|s| {
        s.get("run").and_then(Value::as_str).is_some_and(|r| {
            r.contains("just export-contracts")
                && r.contains("just check-drift")
                && r.contains("just verify-contracts")
        })
    });
    ensure!(runs_mise, "verify-contracts must use jdx/mise-action");
    ensure!(
        runs_contracts,
        "verify-contracts must run export-contracts, check-drift, and verify-contracts"
    );

    Ok(())
}

#[test]
fn release_workflow_builds_all_four_targets_after_contract_gate() -> Result<()> {
    // Arrange
    let (_, doc) = load_workflow(".github/workflows/release.yml")?;
    let jobs = mapping_get(&doc, "jobs")?;
    let build_job = mapping_get(jobs, "build-binaries")?;

    // Act
    let needs = as_string_set(mapping_get(build_job, "needs")?)?;
    let matrix_entries = mapping_get(
        mapping_get(mapping_get(build_job, "strategy")?, "matrix")?,
        "include",
    )?
    .as_sequence()
    .ok_or_else(|| anyhow!("matrix.include must be a sequence"))?;

    let mut targets = BTreeSet::new();
    for entry in matrix_entries {
        let target = entry
            .get("target")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("matrix entry missing target"))?;
        targets.insert(target.to_string());
    }

    let build_steps = mapping_get(build_job, "steps")?
        .as_sequence()
        .ok_or_else(|| anyhow!("build-binaries steps must be a sequence"))?;
    let has_locked_build = build_steps.iter().any(|s| {
        s.get("run")
            .and_then(Value::as_str)
            .is_some_and(|r| r.contains("cargo build --release --locked --target"))
    });
    let adds_intel_macos_target = build_steps.iter().any(|s| {
        s.get("run")
            .and_then(Value::as_str)
            .is_some_and(|r| r.contains("rustup target add x86_64-apple-darwin"))
    });

    // Assert
    ensure!(
        needs.contains("verify-contracts"),
        "build-binaries must depend on verify-contracts"
    );
    for expected in [
        "x86_64-unknown-linux-gnu",
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ] {
        ensure!(
            targets.contains(expected),
            "build-binaries matrix missing target '{expected}'"
        );
    }
    ensure!(
        has_locked_build,
        "build-binaries must run cargo build --release --locked --target"
    );
    ensure!(
        adds_intel_macos_target,
        "build-binaries must install x86_64-apple-darwin rustup target"
    );

    Ok(())
}

#[test]
fn release_workflow_packages_sbom_checksums_trivy_and_attestations() -> Result<()> {
    // Arrange
    let (raw, doc) = load_workflow(".github/workflows/release.yml")?;
    let jobs = mapping_get(&doc, "jobs")?;
    let pkg_job = mapping_get(jobs, "package-scan-attest")?;

    // Act
    let needs = as_string_set(mapping_get(pkg_job, "needs")?)?;
    let perms = mapping_get(pkg_job, "permissions")?;
    let steps = mapping_get(pkg_job, "steps")?
        .as_sequence()
        .ok_or_else(|| anyhow!("package-scan-attest steps must be a sequence"))?;

    // Assert
    ensure!(
        needs.contains("verify-contracts") && needs.contains("build-binaries"),
        "package-scan-attest must depend on verify-contracts and build-binaries"
    );
    ensure!(
        pkg_job.get("runs-on").and_then(Value::as_str) == Some("ubuntu-24.04"),
        "package-scan-attest must run on ubuntu-24.04"
    );
    ensure!(
        perms.get("contents").and_then(Value::as_str) == Some("write")
            && perms.get("id-token").and_then(Value::as_str) == Some("write")
            && perms.get("attestations").and_then(Value::as_str) == Some("write"),
        "package-scan-attest requires contents: write, id-token: write, attestations: write"
    );

    for contract_file in [
        "wallet-profile.schema.json",
        "project-ledger.schema.json",
        "dir-output.schema.json",
        "crypto-test-vectors.json",
    ] {
        ensure!(
            raw.contains(contract_file),
            "package-scan-attest must stage contract file '{contract_file}'"
        );
    }

    let has_cyclonedx = steps.iter().any(|s| {
        s.get("uses")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with("aquasecurity/trivy-action@"))
            && s.get("with")
                .and_then(|w| w.get("format"))
                .and_then(Value::as_str)
                == Some("cyclonedx")
    });
    let has_trivy_gate = steps.iter().any(|s| {
        s.get("uses")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with("aquasecurity/trivy-action@"))
            && s.get("with")
                .and_then(|w| w.get("severity"))
                .and_then(Value::as_str)
                == Some("CRITICAL,HIGH")
            && s.get("with")
                .and_then(|w| w.get("exit-code"))
                .and_then(Value::as_str)
                == Some("1")
    });
    let has_attest = steps.iter().any(|s| {
        s.get("uses")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with("actions/attest-build-provenance@"))
    });
    let has_bundle_upload = steps.iter().any(|s| {
        s.get("uses")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with("actions/upload-artifact@"))
            && s.get("with")
                .and_then(|w| w.get("name"))
                .and_then(Value::as_str)
                == Some("cae-release-bundle")
    });
    let verifies_checksums = raw.contains("sha256sum --check checksums.txt");
    let verifies_attestation = raw.contains("gh attestation verify");
    let gates_release_on_dry_run = steps.iter().any(|s| {
        s.get("if")
            .and_then(Value::as_str)
            .is_some_and(|cond| cond.contains("dry_run") && cond.contains("!= 'true'"))
            && s.get("run")
                .and_then(Value::as_str)
                .is_some_and(|r| r.contains("gh release upload") && r.contains("gh release create"))
    });

    ensure!(has_cyclonedx, "must generate CycloneDX SBOM via Trivy");
    ensure!(
        has_trivy_gate,
        "must enforce blocking CRITICAL,HIGH Trivy gate"
    );
    ensure!(has_attest, "must mint actions/attest-build-provenance");
    ensure!(
        has_bundle_upload,
        "must upload cae-release-bundle workflow artifact"
    );
    ensure!(verifies_checksums, "must verify checksums.txt");
    ensure!(
        verifies_attestation,
        "must run gh attestation verify on release archives"
    );
    ensure!(
        gates_release_on_dry_run,
        "must gate GitHub Release publish/update on dry_run != 'true'"
    );

    Ok(())
}

#[test]
fn post_release_chains_release_workflow_with_required_permissions() -> Result<()> {
    // Arrange
    let (_, doc) = load_workflow(".github/workflows/post-release.yml")?;
    let jobs = mapping_get(&doc, "jobs")?;
    let post_release_job = mapping_get(jobs, "post-release")?;
    let release_artifacts_job = mapping_get(jobs, "release-artifacts")?;

    // Act
    let outputs = mapping_get(post_release_job, "outputs")?;
    let needs = as_string_set(mapping_get(release_artifacts_job, "needs")?)?;
    let uses = release_artifacts_job
        .get("uses")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("release-artifacts must call reusable workflow via 'uses'"))?;
    let perms = mapping_get(release_artifacts_job, "permissions")?;
    let with_map = mapping_get(release_artifacts_job, "with")?;

    // Assert
    ensure!(
        outputs.get("tag").is_some(),
        "post-release job must expose outputs.tag"
    );
    ensure!(
        needs.contains("post-release"),
        "release-artifacts must depend on post-release"
    );
    ensure!(
        uses == "./.github/workflows/release.yml",
        "release-artifacts must invoke ./.github/workflows/release.yml, got '{uses}'"
    );
    ensure!(
        perms.get("contents").and_then(Value::as_str) == Some("write")
            && perms.get("id-token").and_then(Value::as_str) == Some("write")
            && perms.get("attestations").and_then(Value::as_str) == Some("write"),
        "release-artifacts must grant contents: write, id-token: write, attestations: write"
    );
    ensure!(
        with_map.get("dry_run").and_then(Value::as_bool) == Some(false),
        "release-artifacts must invoke release.yml with dry_run: false"
    );
    ensure!(
        with_map.get("tag").is_some(),
        "release-artifacts must pass tag input"
    );

    Ok(())
}

#[test]
fn release_and_post_release_workflows_pin_shas_and_avoid_run_interpolation() -> Result<()> {
    // Arrange & Act & Assert
    for path in [
        ".github/workflows/release.yml",
        ".github/workflows/post-release.yml",
    ] {
        let (_, doc) = load_workflow(path)?;
        let jobs = mapping_get(&doc, "jobs")?
            .as_mapping()
            .ok_or_else(|| anyhow!("{path} jobs must be a mapping"))?;
        for (job_key, job_val) in jobs {
            let job_name = job_key.as_str().unwrap_or("unknown");
            validate_steps_security(&format!("{path}:{job_name}"), job_val)?;
        }
    }

    Ok(())
}
