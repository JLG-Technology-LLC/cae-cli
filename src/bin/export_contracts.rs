#[cfg(feature = "contracts")]
fn main() -> anyhow::Result<()> {
    use anyhow::Context;
    use cae_cli::ledger::{DirCommandOutput, ProjectLedger};
    use cae_cli::wallet::crypto::{
        address_from_private_key_hex, encrypt_private_key_hex_with_salt_nonce, WrappingKey,
    };
    use cae_cli::wallet::profile::CandidateWalletProfile;
    use schemars::schema_for;
    use serde_json::json;
    use std::fs;
    use std::path::Path;

    let contracts_dir = Path::new("contracts");
    fs::create_dir_all(contracts_dir).context("Creating contracts directory")?;

    let wallet_schema = schema_for!(CandidateWalletProfile);
    fs::write(
        contracts_dir.join("wallet-profile.schema.json"),
        serde_json::to_string_pretty(&wallet_schema)? + "\n",
    )?;

    let ledger_schema = schema_for!(ProjectLedger);
    fs::write(
        contracts_dir.join("project-ledger.schema.json"),
        serde_json::to_string_pretty(&ledger_schema)? + "\n",
    )?;

    let dir_output_schema = schema_for!(DirCommandOutput);
    fs::write(
        contracts_dir.join("dir-output.schema.json"),
        serde_json::to_string_pretty(&dir_output_schema)? + "\n",
    )?;

    // Golden crypto test vectors derived directly from cae-cli's ring/k256/sha3 implementation.
    let privkey_hex = "4c0883a69102937d6231471b5dbb6204fe5129617082792ae468d01a3f362318";
    let evm_address = address_from_private_key_hex(privkey_hex)?;
    let master_key: [u8; 32] = [
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
        0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d,
        0x1e, 0x1f,
    ];
    let salt: [u8; 16] = [
        0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae,
        0xaf,
    ];
    let nonce: [u8; 12] = [
        0xb0, 0xb1, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xbb,
    ];

    let hkdf_envelope = encrypt_private_key_hex_with_salt_nonce(
        privkey_hex,
        &evm_address,
        WrappingKey::MasterKey(&master_key),
        &salt,
        &nonce,
    )?;

    let passphrase = "correct-horse-battery-staple";
    let pbkdf2_envelope = encrypt_private_key_hex_with_salt_nonce(
        privkey_hex,
        &evm_address,
        WrappingKey::Passphrase(passphrase),
        &salt,
        &nonce,
    )?;

    let vectors = json!({
        "version": 1,
        "cipher": "AES-256-GCM",
        "envelope_prefix": "enc:v1:aes256gcm:",
        "hkdf_info": "cae-cli:wallet-privkey:v1",
        "pbkdf2_iterations": 100000,
        "aad_rule": "evm_address.to_ascii_lowercase()",
        "vectors": [
            {
                "name": "hkdf-master-key-v1",
                "kdf": "hkdf",
                "private_key_hex": privkey_hex,
                "evm_address": evm_address,
                "master_key_hex": hex::encode(master_key),
                "salt_hex": hex::encode(salt),
                "nonce_hex": hex::encode(nonce),
                "envelope": hkdf_envelope
            },
            {
                "name": "pbkdf2-passphrase-v1",
                "kdf": "pbkdf2",
                "private_key_hex": privkey_hex,
                "evm_address": evm_address,
                "passphrase": passphrase,
                "salt_hex": hex::encode(salt),
                "nonce_hex": hex::encode(nonce),
                "envelope": pbkdf2_envelope
            }
        ]
    });

    fs::write(
        contracts_dir.join("crypto-test-vectors.json"),
        serde_json::to_string_pretty(&vectors)? + "\n",
    )?;

    println!("Exported contracts to {}", contracts_dir.display());
    Ok(())
}

#[cfg(not(feature = "contracts"))]
fn main() {
    eprintln!("Rebuild with `--features contracts` to export schemars JSON schemas.");
    std::process::exit(1);
}
