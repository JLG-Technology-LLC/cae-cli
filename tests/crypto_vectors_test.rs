use cae_cli::wallet::crypto::{
    address_from_private_key_hex, decrypt_private_key_hex_with,
    encrypt_private_key_hex_with_salt_nonce, KeyMaterial, WrappingKey,
};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use zeroize::Zeroizing;

fn contracts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("contracts")
}

fn build_golden_vectors() -> Value {
    let privkey_hex = "4c0883a69102937d6231471b5dbb6204fe5129617082792ae468d01a3f362318";
    let evm_address = address_from_private_key_hex(privkey_hex).expect("valid scalar");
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
    )
    .expect("hkdf encrypt");

    let passphrase = "correct-horse-battery-staple";
    let pbkdf2_envelope = encrypt_private_key_hex_with_salt_nonce(
        privkey_hex,
        &evm_address,
        WrappingKey::Passphrase(passphrase),
        &salt,
        &nonce,
    )
    .expect("pbkdf2 encrypt");

    json!({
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
    })
}

#[test]
fn golden_crypto_vectors_match_and_roundtrip() {
    let vectors_path = contracts_dir().join("crypto-test-vectors.json");
    if std::env::var("CAE_REGENERATE_VECTORS").as_deref() == Ok("1") {
        let generated = build_golden_vectors();
        fs::write(
            &vectors_path,
            serde_json::to_string_pretty(&generated).unwrap() + "\n",
        )
        .expect("write crypto-test-vectors.json");
    }

    let raw = fs::read_to_string(&vectors_path).expect("read crypto-test-vectors.json");
    let doc: Value = serde_json::from_str(&raw).expect("parse crypto-test-vectors.json");
    let vectors = doc["vectors"].as_array().expect("vectors array");
    assert_eq!(vectors.len(), 2);

    for v in vectors {
        let name = v["name"].as_str().unwrap();
        let kdf = v["kdf"].as_str().unwrap();
        let privkey = v["private_key_hex"].as_str().unwrap();
        let addr = v["evm_address"].as_str().unwrap();
        let salt_bytes: [u8; 16] = hex::decode(v["salt_hex"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let nonce_bytes: [u8; 12] = hex::decode(v["nonce_hex"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let expected_envelope = v["envelope"].as_str().unwrap();

        assert_eq!(
            address_from_private_key_hex(privkey).unwrap(),
            addr,
            "{name}"
        );

        match kdf {
            "hkdf" => {
                let master_key: [u8; 32] = hex::decode(v["master_key_hex"].as_str().unwrap())
                    .unwrap()
                    .try_into()
                    .unwrap();
                let actual = encrypt_private_key_hex_with_salt_nonce(
                    privkey,
                    addr,
                    WrappingKey::MasterKey(&master_key),
                    &salt_bytes,
                    &nonce_bytes,
                )
                .unwrap();
                assert_eq!(actual, expected_envelope, "{name} envelope mismatch");

                let decrypted = decrypt_private_key_hex_with(expected_envelope, addr, |_| {
                    Ok(KeyMaterial::MasterKey(Zeroizing::new(master_key)))
                })
                .unwrap();
                assert_eq!(decrypted.as_str(), privkey, "{name} decrypt mismatch");

                // Wrong AAD must fail
                let wrong_addr = "0x0000000000000000000000000000000000000001";
                assert!(
                    decrypt_private_key_hex_with(expected_envelope, wrong_addr, |_| {
                        Ok(KeyMaterial::MasterKey(Zeroizing::new(master_key)))
                    })
                    .is_err(),
                    "{name} wrong AAD must fail"
                );
            }
            "pbkdf2" => {
                let passphrase = v["passphrase"].as_str().unwrap();
                let actual = encrypt_private_key_hex_with_salt_nonce(
                    privkey,
                    addr,
                    WrappingKey::Passphrase(passphrase),
                    &salt_bytes,
                    &nonce_bytes,
                )
                .unwrap();
                assert_eq!(actual, expected_envelope, "{name} envelope mismatch");

                let decrypted = decrypt_private_key_hex_with(expected_envelope, addr, |_| {
                    Ok(KeyMaterial::Passphrase(Zeroizing::new(
                        passphrase.to_string(),
                    )))
                })
                .unwrap();
                assert_eq!(decrypted.as_str(), privkey, "{name} decrypt mismatch");
            }
            other => panic!("unexpected kdf: {other}"),
        }
    }
}

#[test]
fn storage_schemas_are_valid_json_schemas() {
    for file in [
        "wallet-profile.schema.json",
        "project-ledger.schema.json",
        "dir-output.schema.json",
    ] {
        let path = contracts_dir().join(file);
        let raw = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {file}: {e}"));
        let schema: Value =
            serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {file}: {e}"));
        assert_eq!(
            schema["$schema"].as_str(),
            Some("http://json-schema.org/draft-07/schema#"),
            "{file} $schema"
        );
        assert!(schema["properties"].is_object(), "{file} properties");
    }
}

#[cfg(feature = "contracts")]
#[test]
fn exported_schemas_are_fresh() {
    use cae_cli::ledger::{DirCommandOutput, ProjectLedger};
    use cae_cli::wallet::profile::CandidateWalletProfile;
    use schemars::schema_for;

    let expected = [
        (
            "wallet-profile.schema.json",
            serde_json::to_value(schema_for!(CandidateWalletProfile)).unwrap(),
        ),
        (
            "project-ledger.schema.json",
            serde_json::to_value(schema_for!(ProjectLedger)).unwrap(),
        ),
        (
            "dir-output.schema.json",
            serde_json::to_value(schema_for!(DirCommandOutput)).unwrap(),
        ),
    ];

    for (file, generated) in expected {
        let path = contracts_dir().join(file);
        let raw = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {file}: {e}"));
        let committed: Value =
            serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {file}: {e}"));
        assert_eq!(
            committed, generated,
            "{file} is stale; re-run `just export-contracts`"
        );
    }
}
