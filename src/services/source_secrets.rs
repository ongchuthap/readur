//! Keeps the password of a mailbox encrypted in the database (AES-256-GCM). The key is
//! `SOURCE_SECRETS_KEY` or, without it, a random one made on first use and kept in
//! `server_secrets`. The latter hides the password from whoever sees the source, but not from
//! whoever has a copy of the whole database.

use aws_lc_rs::aead::{Aad, Nonce, RandomizedNonceKey, AES_256_GCM};
use base64ct::{Base64, Encoding};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tracing::warn;
use uuid::Uuid;

use crate::db::Database;
use crate::models::SourceType;
use crate::AppState;

const STORED_KEY_NAME: &str = "source_secrets_key";
const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 12;

/// Marks how a value was encrypted, so that another way can be added later.
const VERSION: &str = "v1:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("The stored password cannot be read, because the key it was encrypted with has changed. Enter the password again")]
pub struct SecretUnreadable;

struct Sealer {
    key: RandomizedNonceKey,
    owner: Uuid,
}

impl Sealer {
    /// The key together with the user whose secrets are handled: one user's encrypted value does
    /// not open in the source of another.
    async fn new(state: &AppState, owner: Uuid) -> anyhow::Result<Self> {
        let secret = match &state.config.security.source_secrets_key {
            Some(key) => key.clone(),
            None => stored_key(&state.db).await?,
        };
        Ok(Self::with_secret(&secret, owner))
    }

    fn with_secret(secret: &str, owner: Uuid) -> Self {
        let key = Sha256::digest(secret.as_bytes());
        let key = RandomizedNonceKey::new(&AES_256_GCM, key.as_slice())
            .expect("a SHA-256 digest is as long as an AES-256 key");
        Self { key, owner }
    }

    fn seal(&self, plain: &str) -> anyhow::Result<String> {
        let mut data = plain.as_bytes().to_vec();
        let nonce = self
            .key
            .seal_in_place_append_tag(Aad::from(self.owner.as_bytes()), &mut data)
            .map_err(|_| anyhow::anyhow!("Encrypting a password failed"))?;
        let mut sealed = nonce.as_ref().to_vec();
        sealed.append(&mut data);
        Ok(format!("{VERSION}{}", Base64::encode_string(&sealed)))
    }

    fn open(&self, sealed: &str) -> Result<String, SecretUnreadable> {
        let sealed = sealed.strip_prefix(VERSION).ok_or(SecretUnreadable)?;
        let mut data = Base64::decode_vec(sealed).map_err(|_| SecretUnreadable)?;
        if data.len() < NONCE_BYTES {
            return Err(SecretUnreadable);
        }
        let mut encrypted = data.split_off(NONCE_BYTES);
        let nonce = Nonce::try_assume_unique_for_key(&data).map_err(|_| SecretUnreadable)?;
        let plain = self
            .key
            .open_in_place(nonce, Aad::from(self.owner.as_bytes()), &mut encrypted)
            .map_err(|_| SecretUnreadable)?;
        String::from_utf8(plain.to_vec()).map_err(|_| SecretUnreadable)
    }
}

async fn stored_key(db: &Database) -> anyhow::Result<String> {
    let candidate = crate::oidc::random_urlsafe(KEY_BYTES);
    let (key, _) = db
        .server_value_or_insert(STORED_KEY_NAME, &candidate)
        .await?;
    Ok(key)
}

/// The field of a configuration that is kept encrypted. The secrets of the other types were
/// stored as they are before this existed.
fn encrypted_field(source_type: SourceType) -> Option<&'static str> {
    (source_type == SourceType::Email).then_some("password")
}

/// The configuration as it is stored.
pub async fn encrypt_config(
    state: &AppState,
    owner: Uuid,
    source_type: SourceType,
    mut config: Value,
) -> anyhow::Result<Value> {
    if let Some(Value::String(secret)) =
        encrypted_field(source_type).and_then(|field| config.get_mut(field))
    {
        if !secret.is_empty() {
            *secret = Sealer::new(state, owner).await?.seal(secret)?;
        }
    }
    Ok(config)
}

/// The configuration with its password readable. A password that no longer opens comes back
/// empty, as if none had been stored.
pub async fn decrypt_config(
    state: &AppState,
    owner: Uuid,
    source_type: SourceType,
    mut config: Value,
) -> anyhow::Result<Value> {
    if let Some(Value::String(secret)) =
        encrypted_field(source_type).and_then(|field| config.get_mut(field))
    {
        if !secret.is_empty() {
            *secret = Sealer::new(state, owner)
                .await?
                .open(secret)
                .unwrap_or_else(|error| {
                    warn!("{error}");
                    String::new()
                });
        }
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_the_same_key_and_owner_open_a_secret() {
        let owner = Uuid::new_v4();
        let sealer = Sealer::with_secret(KEY, owner);
        let sealed = sealer.seal("mật khẩu").unwrap();
        assert!(!sealed.contains("mật"));
        assert_eq!(sealer.open(&sealed).unwrap(), "mật khẩu");
        assert_ne!(sealer.seal("mật khẩu").unwrap(), sealed);

        for other in [
            Sealer::with_secret("another key", owner),
            Sealer::with_secret(KEY, Uuid::new_v4()),
        ] {
            assert_eq!(other.open(&sealed), Err(SecretUnreadable));
        }
        for broken in ["", "plain", "v1:", "v1:AAAA", &sealed[..sealed.len() - 4]] {
            assert_eq!(sealer.open(broken), Err(SecretUnreadable), "{broken}");
        }
    }
}
