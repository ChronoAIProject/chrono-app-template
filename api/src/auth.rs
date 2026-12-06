pub mod service_setup;

use super::*;
use crate::identity::{endpoint, now, one, Keys, BAD};
use axum::{
    extract::Query,
    http::{
        header::{LOCATION, SET_COOKIE},
        Method,
    },
};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64},
    Engine,
};
use mongodb::bson::{doc, DateTime};
use ring::{
    aead, digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use tokio::sync::OnceCell;
use url::Url;

const DISCOVERY: &str = "https://api.nyxid.ai/.well-known/openid-configuration";
const ORG_LOGIN: ApiError = ApiError(StatusCode::UNAUTHORIZED, "organization_sign_in_required");
const ORG_DOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "organization_unavailable");
pub struct Browser {
    pub discovery: Url,
    origin: String,
    client: String,
    secret: String,
    key: aead::LessSafeKey,
    provider: OnceCell<Provider>,
    keys: Keys,
}
#[derive(Deserialize)]
struct Provider {
    issuer: String,
    authorization_endpoint: Url,
    token_endpoint: Url,
    jwks_uri: Url,
    introspection_endpoint: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct User {
    pub subject: String,
    pub name: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Session {
    user: User,
    grant: Option<String>,
}
fn random<const N: usize>() -> [u8; N] {
    let mut data = [0; N];
    SystemRandom::new()
        .fill(&mut data)
        .expect("system randomness");
    data
}
fn secret() -> String {
    B64.encode(random::<32>())
}
fn account(lang: Option<&str>, status: Option<&str>) -> String {
    let registry: Value =
        serde_json::from_str(include_str!("../../locales.json")).expect("locale registry");
    let lang = lang
        .filter(|l| {
            registry["locales"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["code"] == *l)
        })
        .unwrap_or(registry["defaultLocale"].as_str().unwrap());
    format!(
        "/{lang}/account{}",
        status.map(|s| format!("?auth={s}")).unwrap_or_default()
    )
}
fn redirect(url: &str) -> Response {
    (StatusCode::FOUND, [(LOCATION, url)], "").into_response()
}
fn cookie(r: &mut Response, value: String) {
    r.headers_mut()
        .append(SET_COOKIE, value.parse().expect("ASCII cookie"));
}
impl Browser {
    pub fn new(env: &Settings) -> std::result::Result<Option<Self>, Box<dyn Error>> {
        if !env.keys().any(|k| k.starts_with("NYXID_OAUTH_")) {
            return Ok(None);
        }
        let field = |k: &str| {
            env.get(k)
                .filter(|v| !v.trim().is_empty())
                .cloned()
                .ok_or(format!("missing {k}"))
        };
        let origin = endpoint(&field("PUBLIC_BASE_URL")?, true)?;
        if origin.path() != "/" {
            return Err("PUBLIC_BASE_URL must be an origin".into());
        }
        let discovery = endpoint(
            env.get("NYXID_OAUTH_DISCOVERY_URL")
                .map_or(DISCOVERY, String::as_str),
            false,
        )?;
        let key = STANDARD.decode(field("NYXID_OAUTH_ENCRYPTION_KEY")?)?;
        let key = aead::UnboundKey::new(&aead::AES_256_GCM, &key)
            .map_err(|_| "invalid encryption key length")?;
        Ok(Some(Self {
            origin: origin.origin().ascii_serialization(),
            client: field("NYXID_OAUTH_CLIENT_ID")?,
            secret: field("NYXID_OAUTH_CLIENT_SECRET")?,
            discovery,
            key: aead::LessSafeKey::new(key),
            provider: OnceCell::new(),
            keys: Keys::new(),
        }))
    }
    async fn provider(&self, http: &reqwest::Client) -> Result<&Provider> {
        self.provider
            .get_or_try_init(|| async {
                let p: Provider = http
                    .get(self.discovery.clone())
                    .send()
                    .await
                    .map_err(|_| BAD)?
                    .error_for_status()
                    .map_err(|_| BAD)?
                    .json()
                    .await
                    .map_err(|_| BAD)?;
                for s in [
                    p.issuer.as_str(),
                    p.authorization_endpoint.as_str(),
                    p.token_endpoint.as_str(),
                    p.jwks_uri.as_str(),
                ] {
                    endpoint(s, false).map_err(|_| BAD)?;
                }
                Ok(p)
            })
            .await
    }
    fn hosted(&self) -> bool {
        self.discovery.as_str() == DISCOVERY
    }
    fn aad(&self, purpose: &str) -> aead::Aad<Vec<u8>> {
        aead::Aad::from(
            serde_json::to_vec(&(&self.origin, &self.client, &self.discovery, purpose)).unwrap(),
        )
    }
    fn seal<T: Serialize>(&self, purpose: &str, data: T, expires: u64) -> String {
        let nonce = random::<12>();
        let mut bytes = serde_json::to_vec(&(expires, data)).unwrap();
        self.key
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                self.aad(purpose),
                &mut bytes,
            )
            .unwrap();
        B64.encode([nonce.as_slice(), &bytes].concat())
    }
    fn open<T: serde::de::DeserializeOwned>(&self, purpose: &str, value: &str) -> Option<T> {
        let mut bytes = B64.decode(value).ok()?;
        if bytes.len() < 28 {
            return None;
        }
        let (nonce, body) = bytes.split_at_mut(12);
        let plain = self
            .key
            .open_in_place(
                aead::Nonce::try_assume_unique_for_key(nonce).ok()?,
                self.aad(purpose),
                body,
            )
            .ok()?;
        let (exp, data): (u64, T) = serde_json::from_slice(plain).ok()?;
        (exp > now()).then_some(data)
    }
    fn prefix(&self) -> &str {
        if self.origin.starts_with("https://") {
            "__Host-chrono-"
        } else {
            "chrono-"
        }
    }
    fn cookie(&self, purpose: &str, value: &str, age: u64) -> String {
        let secure = if self.origin.starts_with("https://") {
            "; Secure"
        } else {
            ""
        };
        format!(
            "{}{purpose}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{secure}",
            self.prefix()
        )
    }
    fn cookies<'a>(&self, h: &'a HeaderMap) -> impl Iterator<Item = (&'a str, &'a str)> {
        h.get_all("cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|s| s.split(';'))
            .filter_map(|p| p.trim().split_once('='))
    }
    fn read<T: serde::de::DeserializeOwned>(&self, h: &HeaderMap, purpose: &str) -> Option<T> {
        let key = format!("{}{purpose}", self.prefix());
        let mut matches = self.cookies(h).filter(|(k, _)| *k == key);
        let (_, value) = matches.next()?;
        if matches.next().is_some() || value.len() > 4096 {
            return None;
        }
        self.open(purpose, value)
    }
    fn origin(&self, h: &HeaderMap) -> Result<()> {
        if one(h, "origin")? != Some(&self.origin) {
            return Err(ApiError(StatusCode::FORBIDDEN, "invalid_origin"));
        }
        Ok(())
    }
    fn callback(&self) -> String {
        format!("{}/api/auth/nyxid/callback", self.origin)
    }
    fn flows(&self, h: &HeaderMap) -> Vec<String> {
        let prefix = format!("{}flow-", self.prefix());
        self.cookies(h)
            .filter_map(|(k, _)| k.strip_prefix(&prefix))
            .filter(|s| valid_state(s))
            .map(|s| format!("flow-{s}"))
            .collect()
    }
}
fn valid_state(s: &str) -> bool {
    s.len() == 43
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
pub async fn login(
    State(a): State<App>,
    h: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let lang = q.get("lang").map(String::as_str);
    let unavailable = || redirect(&account(lang, Some("unavailable")));
    let Some(b) = &a.browser else {
        return unavailable();
    };
    let Ok(provider) = b.provider(&a.http).await else {
        return unavailable();
    };
    let state = secret();
    let nonce = secret();
    let verifier = secret();
    let challenge = B64.encode(digest::digest(&digest::SHA256, verifier.as_bytes()));
    let mut url = provider.authorization_endpoint.clone();
    url.query_pairs_mut().extend_pairs([
        ("client_id", b.client.as_str()),
        ("response_type", "code"),
        ("scope", "openid profile"),
        ("redirect_uri", &b.callback()),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    let mut r = redirect(url.as_str());
    let purpose = format!("flow-{state}");
    let flows = b.flows(&h);
    for f in flows.iter().take(flows.len().saturating_sub(3)) {
        cookie(&mut r, b.cookie(f, "", 0));
    }
    let flow = b.seal(
        &purpose,
        (nonce, verifier, lang.filter(|l| l.len() < 24)),
        now() + 600,
    );
    cookie(&mut r, b.cookie(&purpose, &flow, 600));
    r
}
#[derive(Deserialize)]
struct Tokens {
    id_token: String,
    access_token: String,
    expires_in: Option<u64>,
    token_type: String,
}
async fn exchange(
    a: &App,
    b: &Browser,
    code: &str,
    verifier: &str,
    nonce: &str,
    response_issuer: Option<&str>,
) -> Result<String> {
    let p = b.provider(&a.http).await?;
    if response_issuer.is_some_and(|issuer| issuer != p.issuer) {
        return Err(BAD);
    }
    let tok: Tokens = a
        .http
        .post(p.token_endpoint.clone())
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &b.callback()),
            ("client_id", &b.client),
            ("client_secret", &b.secret),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|_| BAD)?
        .error_for_status()
        .map_err(|_| BAD)?
        .json()
        .await
        .map_err(|_| BAD)?;
    if !tok.token_type.eq_ignore_ascii_case("bearer") || tok.access_token.is_empty() {
        return Err(BAD);
    }
    let c = b
        .keys
        .claims(
            &a.http,
            &p.jwks_uri,
            &p.issuer,
            &b.client,
            &tok.id_token,
            false,
        )
        .await?;
    let sub = c["sub"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 255)
        .ok_or(BAD)?;
    if !access_policy::login_claims(
        c["nonce"] == nonce,
        c["iat"].as_u64(),
        now(),
        c.get("azp").map(|v| v == &b.client),
        c["aud"].as_array().is_some_and(|aud| aud.len() > 1),
    ) {
        return Err(BAD);
    }
    if c.get("at_hash").is_some_and(|v| {
        v != &B64
            .encode(&digest::digest(&digest::SHA256, tok.access_token.as_bytes()).as_ref()[..16])
    }) {
        return Err(BAD);
    }
    let now = now();
    let until = access_policy::session_end(c["exp"].as_u64().ok_or(BAD)?, now);
    if until <= now {
        return Err(BAD);
    }
    let user = User {
        subject: sub.into(),
        name: c["name"].as_str().map(|s| s.chars().take(120).collect()),
    };
    let id = secret();
    let exp = until.min(now.saturating_add(tok.expires_in.unwrap_or(3600)));
    let cipher = b.seal(&format!("grant:{sub}:{id}"), tok.access_token, exp);
    let grant=async{a.store.grants().await?.insert_one(doc!{"_id":&id,"subject":sub,"ciphertext":cipher,"expiresAt":DateTime::from_millis(exp as i64 *1000)}).await?;Ok::<_,ApiError>(id)}.await.ok();
    Ok(b.cookie(
        "session",
        &b.seal("session", Session { user, grant }, until),
        until - now,
    ))
}
pub async fn callback(
    State(a): State<App>,
    h: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(b) = &a.browser else {
        return redirect(&account(None, Some("unavailable")));
    };
    let Some(state) = q.get("state").filter(|v| valid_state(v)) else {
        return redirect(&account(None, Some("failed")));
    };
    let purpose = format!("flow-{state}");
    let Some((nonce, verifier, lang)) = b.read::<(String, String, Option<String>)>(&h, &purpose)
    else {
        return redirect(&account(None, Some("failed")));
    };
    let lang = lang.as_deref();
    let mut r = match (q.get("error"), q.get("code")) {
        (None, Some(code)) => {
            match exchange(
                &a,
                b,
                code,
                &verifier,
                &nonce,
                q.get("iss").map(String::as_str),
            )
            .await
            {
                Ok(session) => {
                    let mut r = redirect(&account(lang, None));
                    cookie(&mut r, session);
                    r
                }
                Err(_) => redirect(&account(lang, Some("failed"))),
            }
        }
        (Some(e), _) if e == "access_denied" => redirect(&account(lang, Some("cancelled"))),
        _ => redirect(&account(lang, Some("failed"))),
    };
    cookie(&mut r, b.cookie(&purpose, "", 0));
    r
}
fn expected(a: &App, h: &HeaderMap, subject: Option<&str>, proxy: bool) -> Result<()> {
    let Some(value) = one(h, "x-chrono-expected-subject")? else {
        return Ok(());
    };
    let matches = access_policy::expected_account(
        value.is_empty(),
        subject.is_some(),
        subject.is_some_and(|s| {
            let encoded = s
                .bytes()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&c) {
                        (c as char).to_string()
                    } else {
                        format!("%{c:02X}")
                    }
                })
                .collect::<String>();
            value == encoded
        }),
        proxy,
        a.browser.as_ref().is_some_and(Browser::hosted),
    );
    if matches {
        Ok(())
    } else {
        Err(ApiError(StatusCode::CONFLICT, "account_changed"))
    }
}
pub async fn session(State(a): State<App>, h: HeaderMap) -> Result<Json<Value>> {
    let s = a
        .browser
        .as_ref()
        .and_then(|b| b.read::<Session>(&h, "session"));
    expected(&a, &h, s.as_ref().map(|s| s.user.subject.as_str()), false)?;
    Ok(Json(
        json!({"enabled":a.browser.is_some(),"hostedNyxID":a.browser.as_ref().is_some_and(Browser::hosted),"user":s.map(|s|s.user)}),
    ))
}
pub async fn logout(State(a): State<App>, h: HeaderMap) -> Result<Response> {
    let mut r = Json(json!({"enabled":a.browser.is_some(),"user":null})).into_response();
    let session = a
        .browser
        .as_ref()
        .and_then(|b| b.read::<Session>(&h, "session"));
    if let Some(b) = &a.browser {
        b.origin(&h)?;
    }
    expected(
        &a,
        &h,
        session.as_ref().map(|s| s.user.subject.as_str()),
        false,
    )?;
    if let Some(b) = &a.browser {
        if let Some(Session {
            user,
            grant: Some(id),
        }) = session
        {
            a.store
                .grants()
                .await
                .map_err(|_| ORG_DOWN)?
                .delete_one(doc! {"_id":id,"subject":user.subject})
                .await
                .map_err(|_| ORG_DOWN)?;
        }
        for f in b.flows(&h) {
            cookie(&mut r, b.cookie(&f, "", 0));
        }
        cookie(&mut r, b.cookie("session", "", 0));
    }
    Ok(r)
}
const DELEGATION_HEADER: &str = "x-nyxid-delegation-token";

enum ProxyCredential {
    Bearer(String),
    Delegated(String),
}

fn valid_token(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.len() > 16384
        || !value.bytes().all(|c| c.is_ascii_graphic() && c != b',')
    {
        return Err(BAD);
    }
    Ok(value)
}

#[derive(Serialize)]
pub struct Actor {
    #[serde(flatten)]
    pub user: User,
    pub kind: &'static str,
    #[serde(skip)]
    pub(crate) permission_claims: Option<Value>,
    #[serde(skip)]
    token: Option<ProxyCredential>,
    #[serde(skip)]
    grant: Option<String>,
}
async fn service_account_actor(a: &App, token: &str, required_scope: &str) -> Result<Actor> {
    let browser = a.browser.as_ref().ok_or(BAD)?;
    let provider = browser.provider(&a.http).await?;
    let claims = browser
        .keys
        .claims(
            &a.http,
            &provider.jwks_uri,
            &provider.issuer,
            &provider.issuer,
            token,
            false,
        )
        .await?;
    if !access_policy::service_token(
        claims["sa"] == true,
        claims["token_type"] == "access",
        claims["exp"].as_u64(),
        now(),
    ) {
        return Err(BAD);
    }
    let subject = claims["sub"]
        .as_str()
        .filter(|subject| permissions::service_account_id(subject))
        .ok_or(BAD)?;
    if !claims["scope"].as_str().is_some_and(|scope| {
        scope
            .split_ascii_whitespace()
            .any(|name| name == required_scope)
    }) {
        return Err(DENIED);
    }
    let user = User {
        subject: subject.into(),
        name: None,
    };
    let profile = verify_userinfo(a, &user, token).await?;
    Ok(Actor {
        user,
        kind: "service_account",
        permission_claims: Some(profile),
        token: None,
        grant: None,
    })
}

fn forwarded_bearer(h: &HeaderMap) -> Result<Option<&str>> {
    one(h, "authorization")?
        .map(|value| {
            let (_, token) = value
                .split_once(' ')
                .filter(|(kind, _)| kind.eq_ignore_ascii_case("bearer"))
                .ok_or(BAD)?;
            valid_token(token)
        })
        .transpose()
}

pub async fn actor(a: &App, h: &HeaderMap, method: &Method) -> Result<Option<Actor>> {
    action_actor(a, h, method, None).await
}

/// Direct service credentials are accepted only by routes that pass their registered action.
pub async fn action_actor(
    a: &App,
    h: &HeaderMap,
    method: &Method,
    action: Option<&permissions::Action>,
) -> Result<Option<Actor>> {
    if let Some(scope) = action.and_then(|entry| entry.service_account_scope) {
        if h.contains_key("authorization")
            && !h.contains_key("x-nyxid-identity-token")
            && !h.contains_key(DELEGATION_HEADER)
        {
            expected(a, h, None, true)?;
            let token = forwarded_bearer(h)?.ok_or(BAD)?;
            return service_account_actor(a, token, scope).await.map(Some);
        }
    }
    let write = method != Method::GET;
    let actor = if h.contains_key("x-nyxid-identity-token")
        || h.contains_key("authorization")
        || h.contains_key(DELEGATION_HEADER)
    {
        if !h.contains_key("x-nyxid-identity-token") {
            return Err(BAD);
        }
        let c = a.identity.verify(&a.http, h).await?;
        if method == Method::DELETE {
            return Err(ApiError(StatusCode::FORBIDDEN, "browser_write_required"));
        }
        let token = if let Some(value) = one(h, DELEGATION_HEADER)? {
            Some(ProxyCredential::Delegated(valid_token(value)?.to_owned()))
        } else {
            forwarded_bearer(h)?.map(|value| ProxyCredential::Bearer(value.to_owned()))
        };
        Some(Actor {
            user: User {
                subject: c["sub"].as_str().unwrap().into(),
                name: c["name"].as_str().map(|s| s.chars().take(120).collect()),
            },
            kind: "proxy",
            permission_claims: Some(c),
            token,
            grant: None,
        })
    } else if let Some((b, s)) = a
        .browser
        .as_ref()
        .and_then(|b| b.read::<Session>(h, "session").map(|s| (b, s)))
    {
        if write {
            b.origin(h)?
        }
        Some(Actor {
            user: s.user,
            kind: "browser",
            permission_claims: None,
            token: None,
            grant: s.grant,
        })
    } else {
        None
    };
    expected(
        a,
        h,
        actor.as_ref().map(|u| u.user.subject.as_str()),
        actor.as_ref().is_some_and(|u| u.kind == "proxy"),
    )?;
    if write && actor.is_none() {
        return Err(LOGIN);
    }
    Ok(actor)
}
async fn read_org(a: &App, path: &str, token: &str, membership: bool) -> Result<Value> {
    let reply = a
        .http
        .get(a.org_base.join(path).map_err(|_| ORG_DOWN)?)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| ORG_DOWN)?;
    match reply.status().as_u16() {
        401 => Err(ORG_LOGIN),
        403 | 404 if membership => Ok(Value::Null),
        200 => reply.json().await.map_err(|_| ORG_DOWN),
        _ => Err(ORG_DOWN),
    }
}
async fn verify_userinfo(a: &App, user: &User, token: &str) -> Result<Value> {
    let profile = read_org(a, "/oauth/userinfo", token, false).await?;
    if profile["sub"] != user.subject {
        return Err(BAD);
    }
    Ok(profile)
}

async fn introspect(
    a: &App,
    browser: &Browser,
    provider: &Provider,
    token: &str,
    hint: &str,
    service: Option<&str>,
) -> Result<Value> {
    // Send credentials only to the origin that receives this OAuth client's secret.
    let remote = provider
        .introspection_endpoint
        .as_deref()
        .and_then(|value| endpoint(value, true).ok())
        .filter(|url| url.origin() == provider.token_endpoint.origin())
        .ok_or(ORG_DOWN)?;
    let mut form = vec![
        ("token", token),
        ("token_type_hint", hint),
        ("client_id", browser.client.as_str()),
        ("client_secret", browser.secret.as_str()),
    ];
    if let Some(service) = service {
        form.push(("service_id", service));
    }
    a.http
        .post(remote)
        .form(&form)
        .send()
        .await
        .map_err(|_| ORG_DOWN)?
        .error_for_status()
        .map_err(|_| ORG_DOWN)?
        .json()
        .await
        .map_err(|_| ORG_DOWN)
}

pub(crate) enum GrantCredential {
    AgentKey(String),
    ProxySubject(String),
}

pub(crate) struct GrantAdministrator {
    pub issuer: String,
    pub credential: GrantCredential,
}

pub(crate) async fn grant_administrator(
    a: &App,
    h: &HeaderMap,
    org: &str,
) -> Result<GrantAdministrator> {
    if h.contains_key("x-nyxid-identity-token") || h.contains_key(DELEGATION_HEADER) {
        grant_proxy_admin(a, h, org).await
    } else {
        agent_key_grant_admin(a, h, org).await
    }
}

async fn grant_proxy_admin(a: &App, h: &HeaderMap, org: &str) -> Result<GrantAdministrator> {
    let service = a.proxy_grant_service_id.as_deref().ok_or(MISSING)?;
    let browser = a.browser.as_ref().ok_or(ORG_DOWN)?;
    if h.contains_key("authorization") {
        return Err(BAD);
    }
    expected(a, h, None, true)?;
    let delegation = valid_token(one(h, DELEGATION_HEADER)?.ok_or(BAD)?)?;
    let assertion = a.identity.verify(&a.http, h).await?;
    if assertion["nyx_service_id"] != service {
        return Err(DENIED);
    }
    let subject = assertion["sub"]
        .as_str()
        .filter(|id| permissions::service_account_id(id))
        .ok_or(DENIED)?;
    let provider = browser.provider(&a.http).await?;
    if a.org_base.origin() != provider.token_endpoint.origin()
        || assertion["iss"] != provider.issuer
    {
        return Err(ORG_DOWN);
    }
    let claims = browser
        .keys
        .claims(
            &a.http,
            &provider.jwks_uri,
            &provider.issuer,
            &provider.issuer,
            delegation,
            false,
        )
        .await?;
    if claims["sub"] != subject
        || claims["token_type"] != "access"
        || claims["delegated"] != true
        || claims["scope"] != "account:read"
        || claims["delegation_origin"] != "service"
        || claims["exp"].as_u64().is_none_or(|exp| exp <= now())
    {
        return Err(DENIED);
    }
    let profile = read_org(a, "/api/v1/users/me", delegation, true).await?;
    if profile["id"] != subject || profile["user_type"] != "person" || profile["is_active"] != true
    {
        return Err(DENIED);
    }
    require_personal_admin_membership(a, org, subject, delegation).await?;
    Ok(GrantAdministrator {
        issuer: provider.issuer.clone(),
        credential: GrantCredential::ProxySubject(subject.into()),
    })
}

async fn agent_key_grant_admin(a: &App, h: &HeaderMap, org: &str) -> Result<GrantAdministrator> {
    let service = a.agent_key_grant_service_id.as_deref().ok_or(MISSING)?;
    let browser = a.browser.as_ref().ok_or(ORG_DOWN)?;
    expected(a, h, None, true)?;
    let key = forwarded_bearer(h)?.ok_or(LOGIN)?;
    let provider = browser.provider(&a.http).await?;
    // The same NyxID origin must verify the key and read its owner's membership.
    if a.org_base.origin() != provider.token_endpoint.origin() {
        return Err(ORG_DOWN);
    }
    let evidence = introspect(a, browser, provider, key, "api_key", Some(service)).await?;
    let subject = evidence["sub"]
        .as_str()
        .filter(|id| permissions::service_account_id(id))
        .ok_or(DENIED)?;
    let key_id = evidence["jti"]
        .as_str()
        .filter(|id| permissions::service_account_id(id))
        .ok_or(DENIED)?;
    if evidence["active"] != true
        || evidence["token_type"] != "api_key"
        || evidence["iss"] != provider.issuer
        || evidence["aud"] != service
        || !evidence["scope"]
            .as_str()
            .is_some_and(|scope| scope.split_ascii_whitespace().any(|word| word == "proxy"))
        || evidence
            .get("exp")
            .is_some_and(|exp| exp.as_u64().is_none_or(|exp| exp <= now()))
    {
        return Err(DENIED);
    }
    require_personal_admin_membership(a, org, subject, key).await?;
    Ok(GrantAdministrator {
        issuer: provider.issuer.clone(),
        credential: GrantCredential::AgentKey(key_id.into()),
    })
}

async fn require_personal_admin_membership(
    a: &App,
    org: &str,
    subject: &str,
    token: &str,
) -> Result<()> {
    // Direct organization access projects as admin at the organization endpoint.
    // A membership for this exact subject proves personal membership instead.
    let membership = read_org(
        a,
        &format!("/api/v1/orgs/{org}/members/{subject}/authorization"),
        token,
        true,
    )
    .await?;
    if membership["user_id"] != subject
        || membership["role"] != "admin"
        || membership.get("revoked_at") != Some(&Value::Null)
    {
        return Err(DENIED);
    }
    Ok(())
}

pub(crate) async fn verify_grant_target(
    a: &App,
    h: &HeaderMap,
    subject: &str,
    scope: &str,
) -> Result<()> {
    let token = valid_token(one(h, "x-chrono-service-account-token")?.ok_or(LOGIN)?)?;
    if service_account_actor(a, token, scope).await?.user.subject != subject {
        return Err(DENIED);
    }
    Ok(())
}

impl Actor {
    pub(crate) async fn verify_service_account_owner(
        &self,
        a: &App,
        org: &str,
        subject: &str,
    ) -> Result<bool> {
        let token = self.verified_token(a).await?;
        let account = read_org(
            a,
            &format!("/api/v1/admin/service-accounts/{subject}"),
            &token,
            true,
        )
        .await?;
        Ok(account["id"] == subject
            && account["owner_id"] == org
            && account["purpose"] == "general"
            && account["is_active"] == true)
    }

    pub(crate) async fn verified_account_registration_issuer(a: &App) -> Result<&str> {
        let provider = a
            .browser
            .as_ref()
            .ok_or(ORG_DOWN)?
            .provider(&a.http)
            .await?;
        if a.org_base.origin() != provider.token_endpoint.origin() {
            return Err(ORG_DOWN);
        }
        Ok(&provider.issuer)
    }

    async fn browser_grant(&self, a: &App) -> Result<String> {
        let id = self.grant.as_ref().ok_or(ORG_LOGIN)?;
        let sub = &self.user.subject;
        let row = a
            .store
            .grants()
            .await
            .map_err(|_| ORG_DOWN)?
            .find_one(doc! {"_id":id,"subject":sub,"expiresAt":{"$gt":DateTime::now()}})
            .await
            .map_err(|_| ORG_DOWN)?
            .ok_or(ORG_LOGIN)?;
        a.browser
            .as_ref()
            .and_then(|b| {
                b.open(
                    &format!("grant:{sub}:{id}"),
                    row.get_str("ciphertext").ok()?,
                )
            })
            .ok_or(ORG_LOGIN)
    }

    pub(crate) async fn introspect_browser_identity(&self, a: &App) -> Result<Value> {
        let browser = a.browser.as_ref().ok_or(LOGIN)?;
        let provider = browser.provider(&a.http).await?;
        let token = self.browser_grant(a).await?;
        let data = introspect(a, browser, provider, &token, "access_token", None).await?;
        if data["active"] != true
            || data["sub"] != self.user.subject
            || data["iss"] != provider.issuer
            || data["token_type"] != "access"
            || data["exp"].as_u64().is_none_or(|exp| exp <= now())
        {
            return Err(ORG_DOWN);
        }
        Ok(data)
    }

    async fn verified_token(&self, a: &App) -> Result<String> {
        if let Some(ProxyCredential::Delegated(token)) = &self.token {
            let account = read_org(a, "/api/v1/users/me/authorization", token, true).await?;
            if account["id"] != self.user.subject || account["is_active"] != true {
                return Err(BAD);
            }
            return Ok(token.clone());
        }
        let token = if let Some(ProxyCredential::Bearer(token)) = &self.token {
            token.clone()
        } else {
            self.browser_grant(a).await?
        };
        verify_userinfo(a, &self.user, &token).await?;
        Ok(token)
    }
    pub async fn organizations(&self, a: &App) -> Result<Vec<Value>> {
        let data = read_org(a, "/api/v1/orgs", &self.verified_token(a).await?, false).await?;
        data["orgs"]
            .as_array()
            .ok_or(ORG_DOWN)?
            .iter()
            .map(|r| {
                let name = r["display_name"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .or(r["slug"].as_str())
                    .filter(|v| !v.is_empty() && v.len() <= 1024)
                    .ok_or(ORG_DOWN)?;
                if !r["id"].as_str().is_some_and(org_id) {
                    return Err(ORG_DOWN);
                }
                Ok(json!({"id":r["id"],"role":role(r)?,"name":name}))
            })
            .collect()
    }
    pub async fn role(&self, a: &App, id: &str) -> Result<Option<String>> {
        if !org_id(id) {
            return Ok(None);
        }
        if self.kind == "proxy" && self.token.is_none() && self.user.subject == id {
            // A matching signed subject proves access to its organization’s reads.
            // Grant organizational write roles only from a live membership response.
            return Ok(Some("viewer".into()));
        }
        let row = read_org(
            a,
            &format!("/api/v1/orgs/{id}/authorization"),
            &self.verified_token(a).await?,
            true,
        )
        .await?;
        if row.is_null() {
            return Ok(None);
        }
        if row["id"] != id {
            return Err(ORG_DOWN);
        }
        Ok(Some(role(&row)?.into()))
    }
}
pub(crate) fn org_id(id: &str) -> bool {
    id.len() <= 128
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}
fn role(row: &Value) -> Result<&str> {
    row["your_role"]
        .as_str()
        .filter(|r| matches!(*r, "admin" | "member" | "viewer"))
        .ok_or(ORG_DOWN)
}

#[cfg(test)]
#[path = "../tests/behavior.rs"]
mod tests;
