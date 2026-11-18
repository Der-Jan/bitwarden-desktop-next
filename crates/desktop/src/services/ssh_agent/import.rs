//! OpenSSH ADD_IDENTITY decoding. Constraints are honored or the request fails.
use super::protocol::{Invalid, MAX_PACKET, Reader, Result};
use crate::services::sdk::ssh_import::ImportedKey;
use signature::Verifier;
use ssh_key::{Algorithm, HashAlg, PrivateKey, Signature, encoding::Decode, private::KeypairData};
use std::time::{Duration, Instant};

pub(super) struct AddedKey {
    pub key: ImportedKey,
    pub public_blob: Vec<u8>,
    pub name: String,
    pub expires: Option<Instant>,
    pub confirm: bool,
}
pub(super) fn parse(packet: &[u8]) -> Result<AddedKey> {
    if packet.len() > MAX_PACKET {
        return Err(Invalid);
    }
    let (&kind, mut bytes) = packet.split_first().ok_or(Invalid)?;
    if !matches!(kind, 17 | 25) {
        return Err(Invalid);
    }
    let keypair = KeypairData::decode(&mut bytes).map_err(|_| Invalid)?;
    match keypair.algorithm().map_err(|_| Invalid)? {
        Algorithm::Ed25519 | Algorithm::Ecdsa { .. } => {}
        Algorithm::Rsa { .. }
            if keypair
                .rsa()
                .is_some_and(|r| (2048..=8192).contains(&r.key_size())) => {}
        _ => return Err(Invalid),
    }
    let mut reader = Reader::new(bytes);
    let comment = reader.text()?;
    if comment.len() > 1024 {
        return Err(Invalid);
    }
    let mut expires = None;
    let mut confirm = false;
    if kind == 25 {
        while !reader.finished() {
            match reader.byte()? {
                1 if expires.is_none() => {
                    let seconds = reader.u32()?;
                    if seconds == 0 {
                        return Err(Invalid);
                    }
                    expires = Some(
                        Instant::now()
                            .checked_add(Duration::from_secs(seconds.into()))
                            .ok_or(Invalid)?,
                    );
                }
                2 if !confirm => confirm = true,
                // Never silently discard destination constraints or extensions.
                _ => return Err(Invalid),
            }
        }
    }
    reader.end()?;
    let key = PrivateKey::new(keypair, "").map_err(|_| Invalid)?;
    let public_blob = key.public_key().to_bytes().map_err(|_| Invalid)?;
    let private = key
        .to_openssh(ssh_key::LineEnding::LF)
        .map_err(|_| Invalid)?;
    // Validate the private/public components, not only their encodings.
    let proof = b"Bitwarden SSH key import validation";
    let flags = if matches!(key.algorithm(), Algorithm::Rsa { .. }) {
        2
    } else {
        0
    };
    let signature =
        crate::services::sdk::ssh_agent::sign_imported(&private, &public_blob, proof, flags)
            .map_err(|_| Invalid)?;
    let signature = Signature::try_from(signature.as_slice()).map_err(|_| Invalid)?;
    key.public_key()
        .key_data()
        .verify(proof, &signature)
        .map_err(|_| Invalid)?;
    let name = crate::services::sdk::ssh_agent::clean_label(comment, 256);
    Ok(AddedKey {
        key: ImportedKey {
            private,
            public: key.public_key().to_openssh().map_err(|_| Invalid)?,
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        },
        public_blob,
        name: if name.is_empty() {
            "Imported SSH key".into()
        } else {
            name
        },
        expires,
        confirm,
    })
}
