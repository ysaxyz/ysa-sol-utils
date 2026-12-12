use anyhow::{bail, Context, Result};
use ed25519_dalek::{Keypair, PublicKey, SecretKey, SignatureError};
use std::convert::TryInto;
use std::env;
use std::fs::File;
use std::path::Path;

fn load_keypair_from_json<P: AsRef<Path>>(path: P) -> Result<Keypair> {
    let file = File::open(&path).with_context(|| {
        format!(
            "Failed to open JSON keypair file: {}",
            path.as_ref().display()
        )
    })?;

    let bytes: Vec<u8> = serde_json::from_reader(file).with_context(|| {
        format!(
            "Failed to parse JSON. Expected a JSON array of 32 or 64 integers (0-255). File: {}",
            path.as_ref().display()
        )
    })?;

    match bytes.len() {
        64 => {
            let arr: [u8; 64] = bytes
                .as_slice()
                .try_into()
                .expect("Slice length already checked as 64");
            let kp = Keypair::from_bytes(&arr).map_err(|e: SignatureError| anyhow::anyhow!(e))?;
            Ok(kp)
        }
        32 => {
            let arr: [u8; 32] = bytes
                .as_slice()
                .try_into()
                .expect("Slice length already checked as 32");
            let secret =
                SecretKey::from_bytes(&arr).map_err(|e: SignatureError| anyhow::anyhow!(e))?;
            let public = PublicKey::from(&secret);
            Ok(Keypair { secret, public })
        }
        n => {
            bail!(
                "Invalid key length: {} bytes. Expected 32 (seed) or 64 (full keypair) bytes.",
                n
            )
        }
    }
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let path = match args.next() {
        Some(p) => p,
        None => {
            eprintln!("Usage: sol-keypair-viewer <path_to_keypair.json>");
            eprintln!("Example: sol-keypair-viewer ~/.config/solana/id.json");
            bail!("Missing path to JSON keypair file");
        }
    };

    let keypair = load_keypair_from_json(&path)?;

    // Private key bytes (64) in Solana convention
    let private_bytes = keypair.to_bytes();
    let private_b58 = bs58::encode(private_bytes).into_string();
    let public_b58 = bs58::encode(keypair.public.as_bytes()).into_string();

    println!("Public Key  (base58): {}", public_b58);
    println!("Private Key (base58): {}", private_b58);

    Ok(())
}
