#![deny(unsafe_code)]
#![deny(clippy::unwrap_used)]

//! Offline CNSA 2.0 FIPS 204 `ML-DSA-87` release artifact signing and verification CLI.
//!
//! Signs and verifies arbitrary release artifacts (such as `SHA256SUMS` / `SHA384SUMS`)
//! using domain-separated `SHA-384` digests (`STATESET_RELEASE_MLDSA87_V1`) and FIPS 204
//! `ML-DSA-87` (NIST Security Category 5).
//!
//! Usage:
//!
//! ```text
//! stateset-pqc-sign keygen [--out-seed <file>] [--out-pub <file>]
//! stateset-pqc-sign sign   --file <artifact> --out-sig <file.mldsa87.sig> [--out-pub <file.mldsa87.pub>] [--seed-file <file>]
//! stateset-pqc-sign verify --file <artifact> --sig <file.mldsa87.sig> --pub <file.mldsa87.pub>
//! ```
//!
//! For CI signing, set `RELEASE_ML_DSA_87_SEED` to a 64-char hex (32-byte) seed.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use sha2::{Digest, Sha256, Sha384};
use stateset_crypto::lms::{
    LmsAlgorithm, LmsPrivateKey, LmsPublicKey, LmsSignature, generate_lms_keypair, lms_sign,
    lms_verify,
};
use stateset_crypto::pqc::{
    AgileSignatureBundle, AgileSigningPrivateKey, AgileSigningPublicKey, ML_DSA_87_PUBLIC_KEY_LEN,
    ML_DSA_87_SIGNATURE_LEN, SignatureAlgorithm, agile_sign_event_hash,
    agile_verify_event_signature, generate_agile_signing_keypair,
};
use zeroize::Zeroizing;

const RELEASE_DOMAIN: &[u8] = b"STATESET_RELEASE_MLDSA87_V1";

/// Compute a 32-byte signing digest bound to the CNSA 2.0 SHA-384 hash of `artifact`.
///
/// Specifically: `SHA256(STATESET_RELEASE_MLDSA87_V1 || SHA384(artifact))`.
/// This binds the full 384-bit SHA-384 digest into the 32-byte ML-DSA-87 message
/// interface used by `stateset-crypto`.
fn release_signing_digest(artifact: &[u8]) -> ([u8; 48], [u8; 32]) {
    let sha384: [u8; 48] = Sha384::digest(artifact).into();
    let mut hasher = Sha256::new();
    hasher.update(RELEASE_DOMAIN);
    hasher.update(sha384);
    let digest: [u8; 32] = hasher.finalize().into();
    (sha384, digest)
}

fn ml_dsa_87_public_from_seed(seed: &[u8; 32]) -> Result<AgileSigningPublicKey, String> {
    // Reconstruct the ML-DSA-87 verifying key deterministically from the 32-byte seed.
    let kp_priv = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: seed.to_vec(),
    };
    // Use `test_vector_ml_dsa_87_public_key` deterministic FIPS 204 keygen from seed.
    let pq_public_key = stateset_crypto::pqc::test_vector_ml_dsa_87_public_key(seed);
    if pq_public_key.len() != ML_DSA_87_PUBLIC_KEY_LEN {
        return Err(format!(
            "unexpected ML-DSA-87 public key length: {} (expected {ML_DSA_87_PUBLIC_KEY_LEN})",
            pq_public_key.len()
        ));
    }
    drop(kp_priv);
    Ok(AgileSigningPublicKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_public_key: None,
        pq_public_key,
    })
}

const fn usage() -> &'static str {
    "Usage:\n  \
     stateset-pqc-sign keygen     [--out-seed <file>] [--out-pub <file>]\n  \
     stateset-pqc-sign sign       --file <artifact> --out-sig <file> [--out-pub <file>] [--seed-file <file>]\n  \
     stateset-pqc-sign verify     --file <artifact> --sig <file> --pub <file>\n  \
     stateset-pqc-sign keygen-lms [--height 5|10] --out-key <file.json> --out-pub <file.lms.pub>\n  \
     stateset-pqc-sign sign-lms   --file <artifact> --key <file.json> --out-sig <file.lms.sig>\n  \
     stateset-pqc-sign verify-lms --file <artifact> --sig <file.lms.sig> --pub <file.lms.pub>\n\n\
     Env: RELEASE_ML_DSA_87_SEED (64-char hex 32-byte seed) for non-interactive ML-DSA-87 CI signing."
}

fn parse_flag(args: &[String], name: &str) -> Result<Option<String>, String> {
    for (idx, arg) in args.iter().enumerate() {
        if arg == name {
            let val = args.get(idx + 1).ok_or_else(|| format!("missing value for {name}"))?;
            return Ok(Some(val.clone()));
        }
    }
    Ok(None)
}

fn decode_seed(raw: &str) -> Result<Zeroizing<[u8; 32]>, String> {
    let trimmed = raw.trim().strip_prefix("0x").unwrap_or(raw.trim());
    let bytes = hex::decode(trimmed).map_err(|e| format!("invalid hex seed: {e}"))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "ML-DSA-87 seed must be exactly 32 bytes (64 hex chars)".to_string())?;
    Ok(Zeroizing::new(arr))
}

fn cmd_keygen(args: &[String]) -> Result<(), String> {
    let out_seed = parse_flag(args, "--out-seed")?.map(PathBuf::from);
    let out_pub = parse_flag(args, "--out-pub")?.map(PathBuf::from);

    let kp = generate_agile_signing_keypair(SignatureAlgorithm::MlDsa87)
        .map_err(|e| format!("ML-DSA-87 keygen failed: {e}"))?;
    let seed_hex = Zeroizing::new(hex::encode(&kp.private.pq_seed));
    let pub_hex = hex::encode(&kp.public.pq_public_key);

    if let Some(path) = out_seed {
        fs::write(&path, format!("{}\n", seed_hex.as_str()))
            .map_err(|e| format!("failed to write seed {}: {e}", path.display()))?;
    } else {
        println!("RELEASE_ML_DSA_87_SEED={}", seed_hex.as_str());
    }
    if let Some(path) = out_pub {
        fs::write(&path, format!("{pub_hex}\n"))
            .map_err(|e| format!("failed to write pubkey {}: {e}", path.display()))?;
    } else {
        println!("ML_DSA_87_PUBLIC_KEY={pub_hex}");
    }
    Ok(())
}

fn cmd_sign(args: &[String]) -> Result<(), String> {
    let file =
        parse_flag(args, "--file")?.ok_or_else(|| "--file <artifact> is required".to_string())?;
    let out_sig =
        parse_flag(args, "--out-sig")?.ok_or_else(|| "--out-sig <file> is required".to_string())?;
    let out_pub = parse_flag(args, "--out-pub")?;
    let seed_file = parse_flag(args, "--seed-file")?;

    let raw_seed = if let Some(sf) = seed_file {
        Zeroizing::new(
            fs::read_to_string(&sf).map_err(|e| format!("failed to read seed file {sf}: {e}"))?,
        )
    } else {
        Zeroizing::new(env::var("RELEASE_ML_DSA_87_SEED").map_err(|_| {
            "set RELEASE_ML_DSA_87_SEED (64 hex chars) or pass --seed-file <file>".to_string()
        })?)
    };
    let seed = decode_seed(&raw_seed)?;
    let public_key = ml_dsa_87_public_from_seed(&seed)?;
    let private_key = AgileSigningPrivateKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_private_key: None,
        pq_seed: seed.to_vec(),
    };

    let artifact = fs::read(&file).map_err(|e| format!("failed to read {file}: {e}"))?;
    let (sha384, digest) = release_signing_digest(&artifact);
    let sig = agile_sign_event_hash(&digest, &private_key)
        .map_err(|e| format!("ML-DSA-87 signing failed: {e}"))?;

    if !agile_verify_event_signature(&digest, &sig, &public_key) {
        return Err("internal error: newly generated ML-DSA-87 signature failed self-check".into());
    }

    fs::write(&out_sig, format!("{}\n", hex::encode(&sig.pq_signature)))
        .map_err(|e| format!("failed to write signature {out_sig}: {e}"))?;
    if let Some(pub_path) = out_pub {
        fs::write(&pub_path, format!("{}\n", hex::encode(&public_key.pq_public_key)))
            .map_err(|e| format!("failed to write public key {pub_path}: {e}"))?;
    }

    println!(
        "Signed {file} with ML-DSA-87 (FIPS 204, NIST L5, {} B sig, sha384={})",
        sig.pq_signature.len(),
        hex::encode(sha384)
    );
    Ok(())
}

fn cmd_verify(args: &[String]) -> Result<(), String> {
    let file =
        parse_flag(args, "--file")?.ok_or_else(|| "--file <artifact> is required".to_string())?;
    let sig_path =
        parse_flag(args, "--sig")?.ok_or_else(|| "--sig <file> is required".to_string())?;
    let pub_path =
        parse_flag(args, "--pub")?.ok_or_else(|| "--pub <file> is required".to_string())?;

    let artifact = fs::read(&file).map_err(|e| format!("failed to read {file}: {e}"))?;
    let sig_hex = fs::read_to_string(&sig_path)
        .map_err(|e| format!("failed to read signature {sig_path}: {e}"))?;
    let pub_hex = fs::read_to_string(&pub_path)
        .map_err(|e| format!("failed to read public key {pub_path}: {e}"))?;

    let sig_bytes = hex::decode(sig_hex.trim())
        .map_err(|e| format!("invalid signature hex in {sig_path}: {e}"))?;
    if sig_bytes.len() != ML_DSA_87_SIGNATURE_LEN {
        return Err(format!(
            "invalid ML-DSA-87 signature length: {} (expected {ML_DSA_87_SIGNATURE_LEN})",
            sig_bytes.len()
        ));
    }
    let pub_bytes = hex::decode(pub_hex.trim())
        .map_err(|e| format!("invalid public key hex in {pub_path}: {e}"))?;
    if pub_bytes.len() != ML_DSA_87_PUBLIC_KEY_LEN {
        return Err(format!(
            "invalid ML-DSA-87 public key length: {} (expected {ML_DSA_87_PUBLIC_KEY_LEN})",
            pub_bytes.len()
        ));
    }

    let (sha384, digest) = release_signing_digest(&artifact);
    let bundle = AgileSignatureBundle {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_signature: None,
        pq_signature: sig_bytes,
    };
    let public_key = AgileSigningPublicKey {
        algorithm: SignatureAlgorithm::MlDsa87,
        ed25519_public_key: None,
        pq_public_key: pub_bytes,
    };

    if agile_verify_event_signature(&digest, &bundle, &public_key) {
        println!("VALID ML-DSA-87 signature for {file} (sha384={})", hex::encode(sha384));
        Ok(())
    } else {
        Err(format!("INVALID ML-DSA-87 signature for {file}"))
    }
}

fn cmd_keygen_lms(args: &[String]) -> Result<(), String> {
    let out_key = parse_flag(args, "--out-key")?
        .ok_or_else(|| "--out-key <file.json> is required".to_string())?;
    let out_pub = parse_flag(args, "--out-pub")?
        .ok_or_else(|| "--out-pub <file.lms.pub> is required".to_string())?;
    let height = parse_flag(args, "--height")?.unwrap_or_else(|| "5".to_string());
    let alg = match height.as_str() {
        "5" => LmsAlgorithm::LmsSha256M32H5,
        "10" => LmsAlgorithm::LmsSha256M32H10,
        other => return Err(format!("unsupported --height {other} (expected 5 or 10)")),
    };
    let kp = generate_lms_keypair(alg);
    let key_json = Zeroizing::new(
        serde_json::to_string_pretty(&kp.private)
            .map_err(|e| format!("failed to serialize LMS private key: {e}"))?,
    );
    fs::write(&out_key, format!("{}\n", key_json.as_str()))
        .map_err(|e| format!("failed to write LMS key {out_key}: {e}"))?;
    fs::write(&out_pub, format!("{}\n", hex::encode(kp.public.to_bytes())))
        .map_err(|e| format!("failed to write LMS public key {out_pub}: {e}"))?;
    println!(
        "Generated RFC 8554 / NIST SP 800-208 {} keypair ({} one-time signatures)",
        alg.as_str(),
        alg.max_signatures()
    );
    Ok(())
}

fn cmd_sign_lms(args: &[String]) -> Result<(), String> {
    let file =
        parse_flag(args, "--file")?.ok_or_else(|| "--file <artifact> is required".to_string())?;
    let key_path =
        parse_flag(args, "--key")?.ok_or_else(|| "--key <file.json> is required".to_string())?;
    let out_sig = parse_flag(args, "--out-sig")?
        .ok_or_else(|| "--out-sig <file.lms.sig> is required".to_string())?;

    let raw_key = Zeroizing::new(
        fs::read_to_string(&key_path)
            .map_err(|e| format!("failed to read LMS key {key_path}: {e}"))?,
    );
    let mut priv_key: LmsPrivateKey =
        serde_json::from_str(&raw_key).map_err(|e| format!("invalid LMS private key JSON: {e}"))?;
    let artifact = fs::read(&file).map_err(|e| format!("failed to read {file}: {e}"))?;
    let sha384: [u8; 48] = Sha384::digest(&artifact).into();
    let sig = lms_sign(&sha384, &mut priv_key).map_err(|e| format!("LMS signing failed: {e}"))?;

    // Persist advanced monotonic state BEFORE writing signature to prevent leaf reuse.
    let updated_json = Zeroizing::new(
        serde_json::to_string_pretty(&priv_key)
            .map_err(|e| format!("failed to serialize updated LMS key state: {e}"))?,
    );
    fs::write(&key_path, format!("{}\n", updated_json.as_str()))
        .map_err(|e| format!("failed to persist LMS state to {key_path}: {e}"))?;

    let sig_bytes = sig.to_bytes();
    fs::write(&out_sig, format!("{}\n", hex::encode(&sig_bytes)))
        .map_err(|e| format!("failed to write LMS signature {out_sig}: {e}"))?;
    println!(
        "Signed {file} with RFC 8554 {} (leaf q={}, {} remaining, {} B sig, sha384={})",
        priv_key.algorithm.as_str(),
        sig.leaf_index,
        priv_key.remaining_signatures(),
        sig_bytes.len(),
        hex::encode(sha384)
    );
    Ok(())
}

fn cmd_verify_lms(args: &[String]) -> Result<(), String> {
    let file =
        parse_flag(args, "--file")?.ok_or_else(|| "--file <artifact> is required".to_string())?;
    let sig_path =
        parse_flag(args, "--sig")?.ok_or_else(|| "--sig <file.lms.sig> is required".to_string())?;
    let pub_path =
        parse_flag(args, "--pub")?.ok_or_else(|| "--pub <file.lms.pub> is required".to_string())?;

    let artifact = fs::read(&file).map_err(|e| format!("failed to read {file}: {e}"))?;
    let sha384: [u8; 48] = Sha384::digest(&artifact).into();
    let sig_hex = fs::read_to_string(&sig_path)
        .map_err(|e| format!("failed to read LMS sig {sig_path}: {e}"))?;
    let pub_hex = fs::read_to_string(&pub_path)
        .map_err(|e| format!("failed to read LMS pub {pub_path}: {e}"))?;

    let sig_bytes = hex::decode(sig_hex.trim()).map_err(|e| format!("invalid LMS sig hex: {e}"))?;
    let pub_bytes = hex::decode(pub_hex.trim()).map_err(|e| format!("invalid LMS pub hex: {e}"))?;
    let sig = LmsSignature::from_bytes(&sig_bytes).map_err(|e| e.to_string())?;
    let pk = LmsPublicKey::from_bytes(&pub_bytes).map_err(|e| e.to_string())?;

    if lms_verify(&sha384, &sig, &pk) {
        println!(
            "VALID RFC 8554 {} signature for {file} (leaf q={}, sha384={})",
            pk.algorithm.as_str(),
            sig.leaf_index,
            hex::encode(sha384)
        );
        Ok(())
    } else {
        Err(format!("INVALID LMS signature for {file}"))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("{}", usage());
        return ExitCode::from(2);
    };
    let rest = &args[1..];
    let result = match cmd {
        "-h" | "--help" | "help" => {
            println!("{}", usage());
            return ExitCode::SUCCESS;
        }
        "keygen" => cmd_keygen(rest),
        "sign" => cmd_sign(rest),
        "verify" => cmd_verify(rest),
        "keygen-lms" => cmd_keygen_lms(rest),
        "sign-lms" => cmd_sign_lms(rest),
        "verify-lms" => cmd_verify_lms(rest),
        other => Err(format!("unknown subcommand: {other}\n\n{}", usage())),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("stateset-pqc-sign error: {err}");
            ExitCode::FAILURE
        }
    }
}
