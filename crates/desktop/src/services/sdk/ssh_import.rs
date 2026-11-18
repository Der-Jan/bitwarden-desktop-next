//! Key import uses the SDK's format handling and verifies private/public pairing.
use bitwarden_vault::{CipherType, CipherView};
use ssh_key::{HashAlg, PrivateKey, PublicKey};
use zeroize::Zeroizing;

pub struct ImportedKey {
    pub private: Zeroizing<String>,
    pub public: String,
    pub fingerprint: String,
}
pub fn normalize(
    private: &str,
    public: &str,
    password: Option<String>,
) -> Result<ImportedKey, String> {
    if private.len() > 128_000 || public.len() > 16_384 {
        return Err("The SSH key is too large".into());
    }
    let input = Zeroizing::new(private.trim().replace("\r\n", "\n"));
    let input = if input.starts_with("-----BEGIN RSA PRIVATE KEY-----") {
        if input.contains("ENCRYPTED") && password.is_none() {
            return Err("This private key is encrypted. Enter its passphrase and choose Decrypt / derive public key.".into());
        }
        let key = match password.as_deref() {
            Some(pass) => openssl::pkey::PKey::private_key_from_pem_passphrase(
                input.as_bytes(),
                pass.as_bytes(),
            ),
            None => openssl::pkey::PKey::private_key_from_pem(input.as_bytes()),
        }
        .map_err(|_| "Cannot read the RSA private key; check its format and passphrase")?;
        Zeroizing::new(
            String::from_utf8(
                key.private_key_to_pem_pkcs8()
                    .map_err(|_| "Cannot convert the RSA key")?,
            )
            .map_err(|_| "Invalid SSH private key encoding")?,
        )
    } else {
        input
    };
    let mut imported = bitwarden_ssh::import::import_key(input.to_string(), password)
        .map_err(|error| match error {
            bitwarden_ssh::error::SshKeyImportError::PasswordRequired => "This private key is encrypted. Enter its passphrase and choose Decrypt / derive public key.",
            bitwarden_ssh::error::SshKeyImportError::WrongPassword => "The SSH key passphrase is incorrect",
            _ => "Cannot read this SSH private key. Paste its complete OpenSSH or PEM contents.",
        })?;
    let secret = Zeroizing::new(std::mem::take(&mut imported.private_key));
    let key =
        PrivateKey::from_openssh(secret.as_bytes()).map_err(|_| "Invalid imported SSH key")?;
    // Check a supplied public key instead of silently replacing a different key.
    if !public.trim().is_empty() {
        let supplied =
            PublicKey::from_openssh(public.trim()).map_err(|_| "Invalid SSH public key")?;
        if supplied.key_data() != key.public_key().key_data() {
            return Err("The public key does not match the private key".into());
        }
    }
    Ok(ImportedKey {
        private: secret,
        public: key
            .public_key()
            .to_openssh()
            .map_err(|_| "Cannot encode the SSH public key")?,
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
    })
}
pub(super) fn normalize_view(view: &mut CipherView) -> Result<(), String> {
    if view.r#type != CipherType::SshKey {
        return Ok(());
    }
    let ssh = view.ssh_key.as_mut().ok_or("SSH key fields are missing")?;
    let key = normalize(&ssh.private_key, &ssh.public_key, None)?;
    use zeroize::Zeroize;
    ssh.private_key.zeroize();
    ssh.private_key = key.private.to_string();
    ssh.public_key = key.public;
    ssh.fingerprint = key.fingerprint;
    Ok(())
}
