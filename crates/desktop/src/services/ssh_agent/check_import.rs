//! Runs against the production binary with synthetic keys, without opening a profile.
use super::{
    import,
    protocol::{Invalid, Result, push_string},
};
use ssh_key::{PrivateKey, encoding::Encode};
use zeroize::Zeroizing;

pub(super) fn run() -> Result<()> {
    use bitwarden_ssh::generator::{KeyAlgorithm, generate_sshkey};
    for algorithm in [
        KeyAlgorithm::Ed25519,
        KeyAlgorithm::Rsa3072,
        KeyAlgorithm::EcdsaP256,
        KeyAlgorithm::EcdsaP384,
        KeyAlgorithm::EcdsaP521,
    ] {
        let mut generated = generate_sshkey(algorithm).map_err(|_| Invalid)?;
        let secret = Zeroizing::new(std::mem::take(&mut generated.private_key));
        let key = PrivateKey::from_openssh(secret.as_bytes()).map_err(|_| Invalid)?;
        let mut packet = Zeroizing::new(vec![17]);
        key.key_data().encode(&mut *packet).map_err(|_| Invalid)?;
        push_string(&mut packet, b"Synthetic import check");
        let added = import::parse(&packet)?;
        if added.key.public != generated.public_key || added.confirm || added.expires.is_some() {
            return Err(Invalid);
        }
        // The same normalizer used by pasted/editor keys must preserve pairing.
        let normalized =
            crate::services::sdk::ssh_import::normalize(&secret, &generated.public_key, None)
                .map_err(|_| Invalid)?;
        if normalized.fingerprint != added.key.fingerprint {
            return Err(Invalid);
        }
        if crate::services::sdk::ssh_import::normalize(&secret, "ssh-ed25519 invalid", None).is_ok()
        {
            return Err(Invalid);
        }
        // Standard lifetime and confirmation constraints.
        packet[0] = 25;
        packet.extend_from_slice(&[1, 0, 0, 0, 60, 2]);
        let constrained = import::parse(&packet)?;
        if !constrained.confirm || constrained.expires.is_none() {
            return Err(Invalid);
        }
        packet.push(255);
        if import::parse(&packet).is_ok() {
            return Err(Invalid);
        }
        packet.pop();
        packet.push(2);
        if import::parse(&packet).is_ok() {
            return Err(Invalid);
        }
        for length in [0, 1, 8, packet.len() / 2] {
            if import::parse(&packet[..length]).is_ok() {
                return Err(Invalid);
            }
        }
        packet[0] = 17;
        if import::parse(&packet).is_ok() {
            return Err(Invalid);
        }
    }
    Ok(())
}
