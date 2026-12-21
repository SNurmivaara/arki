use chrono_tz::Tz;

use crate::push::Vapid;

#[derive(Clone)]
pub struct Config {
    /// Public origin without a trailing slash, e.g. https://arki.example.com
    pub public_url: String,
    pub secure_cookies: bool,
    pub tz: Tz,
    pub vapid: Option<Vapid>,
}

impl Config {
    pub fn new(
        public_url: &str,
        tz: &str,
        vapid_private_key: Option<&str>,
        vapid_subject: Option<&str>,
    ) -> anyhow::Result<Self> {
        let public_url = public_url.trim_end_matches('/').to_string();
        let tz: Tz = tz
            .parse()
            .map_err(|e| anyhow::anyhow!("invalid ARKI_TZ: {e}"))?;
        let vapid = match vapid_private_key.filter(|k| !k.is_empty()) {
            Some(key) => Some(Vapid::from_private_key(
                key,
                vapid_subject.unwrap_or(&public_url),
            )?),
            None => None,
        };
        Ok(Self {
            secure_cookies: public_url.starts_with("https://"),
            public_url,
            tz,
            vapid,
        })
    }

    pub fn today(&self) -> chrono::NaiveDate {
        chrono::Utc::now().with_timezone(&self.tz).date_naive()
    }
}
