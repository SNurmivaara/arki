//! Web Push without OpenSSL: aes128gcm payload encryption (RFC 8291) and VAPID
//! authentication (RFC 8292) on top of RustCrypto.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::{PublicKey, SecretKey};
use sha2::Sha256;

use crate::auth::random_bytes;

#[derive(Clone)]
pub struct Vapid {
    signing: SigningKey,
    /// Uncompressed public key, base64url. The browser needs it to subscribe.
    pub public_key: String,
    subject: String,
}

impl Vapid {
    pub fn from_private_key(private_b64: &str, subject: &str) -> anyhow::Result<Self> {
        let bytes = B64.decode(private_b64.trim())?;
        let secret = SecretKey::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("ARKI_VAPID_PRIVATE_KEY is not a P-256 key"))?;
        let public_key = B64.encode(secret.public_key().to_sec1_point(false).as_bytes());
        Ok(Self {
            signing: SigningKey::from(secret),
            public_key,
            subject: subject.to_string(),
        })
    }

    /// Returns (private, public), both base64url.
    pub fn generate() -> (String, String) {
        let secret = random_secret();
        (
            B64.encode(secret.to_bytes()),
            B64.encode(secret.public_key().to_sec1_point(false).as_bytes()),
        )
    }

    fn authorization(&self, endpoint: &reqwest::Url) -> anyhow::Result<String> {
        let audience = endpoint.origin().ascii_serialization();
        let exp = chrono::Utc::now().timestamp() + 12 * 3600;
        let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = B64.encode(serde_json::to_vec(&serde_json::json!({
            "aud": audience,
            "exp": exp,
            "sub": self.subject,
        }))?);
        let message = format!("{header}.{claims}");
        let signature: Signature = self.signing.sign(message.as_bytes());
        Ok(format!(
            "vapid t={message}.{}, k={}",
            B64.encode(signature.to_bytes()),
            self.public_key
        ))
    }
}

fn random_secret() -> SecretKey {
    loop {
        // Out-of-range scalars are astronomically rare; just retry.
        if let Ok(key) = SecretKey::from_slice(&random_bytes::<32>()) {
            return key;
        }
    }
}

pub struct Subscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, thiserror::Error)]
pub enum PushError {
    /// The subscription no longer exists and should be deleted.
    #[error("subscription gone")]
    Gone,
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub async fn send(
    http: &reqwest::Client,
    vapid: &Vapid,
    sub: &Subscription,
    payload: &[u8],
) -> Result<(), PushError> {
    let url = reqwest::Url::parse(&sub.endpoint).map_err(anyhow::Error::from)?;
    let body = encrypt(&sub.p256dh, &sub.auth, payload)?;
    let response = http
        .post(url.clone())
        .header("TTL", "86400")
        .header("Urgency", "normal")
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("Authorization", vapid.authorization(&url)?)
        .body(body)
        .send()
        .await
        .map_err(anyhow::Error::from)?;
    match response.status().as_u16() {
        200..=299 => Ok(()),
        404 | 410 => Err(PushError::Gone),
        status => {
            let text = response.text().await.unwrap_or_default();
            Err(anyhow::anyhow!("push service returned {status}: {text}").into())
        }
    }
}

const RECORD_SIZE: u32 = 4096;

pub fn encrypt(p256dh_b64: &str, auth_b64: &str, payload: &[u8]) -> anyhow::Result<Vec<u8>> {
    let salt = random_bytes::<16>();
    encrypt_with(p256dh_b64, auth_b64, payload, &random_secret(), &salt)
}

fn encrypt_with(
    p256dh_b64: &str,
    auth_b64: &str,
    payload: &[u8],
    server_secret: &SecretKey,
    salt: &[u8; 16],
) -> anyhow::Result<Vec<u8>> {
    let ua_public_bytes = B64.decode(p256dh_b64.trim_end_matches('='))?;
    let ua_public = PublicKey::from_sec1_bytes(&ua_public_bytes)
        .map_err(|_| anyhow::anyhow!("invalid p256dh key"))?;
    let auth = B64.decode(auth_b64.trim_end_matches('='))?;
    anyhow::ensure!(
        payload.len() < RECORD_SIZE as usize - 100,
        "payload too large"
    );

    let server_public = server_secret.public_key().to_sec1_point(false);
    let shared =
        p256::ecdh::diffie_hellman(server_secret.to_nonzero_scalar(), ua_public.as_affine());

    // RFC 8291 section 3.4
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(&ua_public_bytes);
    key_info.extend_from_slice(server_public.as_bytes());
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&auth), shared.raw_secret_bytes())
        .expand(&key_info, &mut ikm)
        .map_err(|_| anyhow::anyhow!("hkdf"))?;

    let prk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    prk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .map_err(|_| anyhow::anyhow!("hkdf"))?;
    prk.expand(b"Content-Encoding: nonce\0", &mut nonce)
        .map_err(|_| anyhow::anyhow!("hkdf"))?;

    // A single record: payload followed by the last-record delimiter.
    let mut plaintext = payload.to_vec();
    plaintext.push(2);
    let cipher = Aes128Gcm::new_from_slice(&cek).map_err(|_| anyhow::anyhow!("aes key"))?;
    let ciphertext = cipher
        .encrypt(&Nonce::from(nonce), plaintext.as_slice())
        .map_err(|_| anyhow::anyhow!("aes-gcm encrypt"))?;

    let mut body = Vec::with_capacity(86 + ciphertext.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(server_public.as_bytes().len() as u8);
    body.extend_from_slice(server_public.as_bytes());
    body.extend_from_slice(&ciphertext);
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test vector from RFC 8291 appendix A.
    #[test]
    fn rfc8291_example() {
        let ua_public = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
        let auth = "BTBZMqHH6r4Tts7J_aSIgg";
        let as_private = B64
            .decode("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw")
            .unwrap();
        let salt: [u8; 16] = B64
            .decode("DGv6ra1nlYgDCS1FRnbzlw")
            .unwrap()
            .try_into()
            .unwrap();
        let secret = SecretKey::from_slice(&as_private).unwrap();
        let body = encrypt_with(
            ua_public,
            auth,
            b"When I grow up, I want to be a watermelon",
            &secret,
            &salt,
        )
        .unwrap();
        assert_eq!(
            B64.encode(body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }

    #[test]
    fn vapid_roundtrip() {
        let (private, public) = Vapid::generate();
        let vapid = Vapid::from_private_key(&private, "https://example.com").unwrap();
        assert_eq!(vapid.public_key, public);
        let url = reqwest::Url::parse("https://fcm.googleapis.com/fcm/send/abc").unwrap();
        let header = vapid.authorization(&url).unwrap();
        assert!(header.starts_with("vapid t="));
        assert!(header.ends_with(&format!("k={public}")));
    }
}
