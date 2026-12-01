use super::*;
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use std::time::Instant;
use tokio::sync::Mutex;
use url::Url;
pub const BAD: ApiError = ApiError(StatusCode::UNAUTHORIZED, "invalid_identity");
pub const DOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "identity_unavailable");
pub fn now() -> u64 {
    jsonwebtoken::get_current_timestamp()
}
pub fn endpoint(raw: &str, local: bool) -> std::result::Result<Url, Box<dyn Error>> {
    let u = Url::parse(raw)?;
    let loopback = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (u.scheme() != "https" && !(local && loopback && u.scheme() == "http"))
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || raw.trim() != raw
    {
        return Err("invalid trusted endpoint".into());
    }
    Ok(u)
}
pub fn one<'a>(h: &'a HeaderMap, k: &str) -> Result<Option<&'a str>> {
    let mut values = h.get_all(k).iter();
    let first = values.next();
    if values.next().is_some() {
        return Err(BAD);
    }
    first.map(|v| v.to_str().map_err(|_| BAD)).transpose()
}
pub fn ident(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}
pub struct Keys(Mutex<Option<(Instant, JwkSet)>>);
impl Keys {
    pub fn new() -> Self {
        Self(Mutex::new(None))
    }
    pub async fn claims(
        &self,
        http: &reqwest::Client,
        uri: &Url,
        issuer: &str,
        audience: &str,
        token: &str,
        proxy: bool,
    ) -> Result<Value> {
        let header = decode_header(token).map_err(|_| BAD)?;
        if header.alg != Algorithm::RS256 || (proxy && header.typ.as_deref() != Some("JWT")) {
            return Err(BAD);
        }
        let kid = header.kid.as_deref();
        if kid.is_some_and(|k| !ident(k)) || (proxy && kid.is_none()) {
            return Err(BAD);
        }
        let mut cache = self.0.lock().await;
        if cache.as_ref().is_none_or(|(at, set)| {
            at.elapsed() >= Duration::from_secs(300)
                || (kid.is_some_and(|k| set.find(k).is_none())
                    && at.elapsed() >= Duration::from_secs(5))
        }) {
            let set = http
                .get(uri.clone())
                .send()
                .await
                .map_err(|_| DOWN)?
                .error_for_status()
                .map_err(|_| DOWN)?
                .json()
                .await
                .map_err(|_| DOWN)?;
            *cache = Some((Instant::now(), set));
        }
        let keys = &cache.as_ref().unwrap().1.keys;
        let mut matching = keys.iter().filter(|k| {
            kid.is_none_or(|v| k.common.key_id.as_deref() == Some(v))
                && k.common
                    .public_key_use
                    .as_ref()
                    .is_none_or(|usage| *usage == jsonwebtoken::jwk::PublicKeyUse::Signature)
                && k.common
                    .key_algorithm
                    .is_none_or(|a| a == jsonwebtoken::jwk::KeyAlgorithm::RS256)
        });
        let key = DecodingKey::from_jwk(matching.next().ok_or(BAD)?).map_err(|_| BAD)?;
        if matching.next().is_some() {
            return Err(BAD);
        }
        drop(cache);
        let mut v = Validation::new(Algorithm::RS256);
        v.set_issuer(&[issuer]);
        v.set_audience(&[audience]);
        v.validate_nbf = true;
        v.leeway = 5;
        v.set_required_spec_claims(&["iss", "sub", "aud", "exp"]);
        Ok(decode::<Value>(token, &key, &v).map_err(|_| BAD)?.claims)
    }
}
pub struct Verifier {
    settings: Option<(String, Url, String, String)>,
    keys: Keys,
    replays: Mutex<HashMap<String, u64>>,
}
impl Verifier {
    pub fn new(env: &Settings) -> std::result::Result<Self, Box<dyn Error>> {
        let names = [
            "NYXID_JWT_ISSUER",
            "NYXID_JWKS_URL",
            "NYXID_JWT_AUDIENCE",
            "NYXID_SERVICE_ID",
        ];
        let settings = if names.iter().any(|n| env.contains_key(*n)) {
            let [issuer, url, aud, svc] =
                names.map(|n| env.get(n).map(String::as_str).unwrap_or(""));
            endpoint(issuer, false)?;
            if aud.trim().is_empty() || !ident(svc) {
                return Err("incomplete NYXID JWT settings".into());
            }
            Some((issuer.into(), endpoint(url, false)?, aud.into(), svc.into()))
        } else {
            None
        };
        Ok(Self {
            settings,
            keys: Keys::new(),
            replays: Mutex::new(HashMap::new()),
        })
    }
    pub async fn verify(&self, http: &reqwest::Client, h: &HeaderMap) -> Result<Value> {
        let (iss, url, aud, svc) = self.settings.as_ref().ok_or(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "identity_not_configured",
        ))?;
        let token = one(h, "x-nyxid-identity-token")?
            .filter(|v| v.len() <= 16384)
            .ok_or(BAD)?;
        let c = self.keys.claims(http, url, iss, aud, token, true).await?;
        let iat = c["iat"].as_u64().ok_or(BAD)?;
        let exp = c["exp"].as_u64().ok_or(BAD)?;
        let now = now();
        if c["aud"] != *aud
            || c["nyx_service_id"] != *svc
            || c.get("token_type").is_some()
            || !c["sub"].as_str().is_some_and(ident)
            || iat > now + 5
            || exp <= now
            || exp <= iat
            || exp - iat > 60
            || c.get("nbf")
                .is_some_and(|n| n.as_u64().is_none_or(|n| n >= exp))
        {
            return Err(BAD);
        }
        let id = c["jti"].as_str().filter(|v| ident(v)).ok_or(BAD)?;
        let mut used = self.replays.lock().await;
        used.retain(|_, until| *until > now);
        if used.contains_key(id) {
            return Err(BAD);
        }
        if used.len() >= 10000 {
            return Err(DOWN);
        }
        used.insert(id.into(), exp);
        Ok(c)
    }
}

#[cfg(test)]
impl Verifier {
    pub fn test_key_url(&mut self, url: Url) {
        self.settings.as_mut().unwrap().1 = url;
    }
}
