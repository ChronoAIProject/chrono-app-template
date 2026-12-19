pub mod service_setup;

use super::*;
pub(crate) use crate::auth_policy::org_id;
use crate::auth_policy::{self as policy, valid_state};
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
    cookie_flags: policy::CookieFlags,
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
// verus-boundary b3183c24f3050a4dc93b2f6b104b2a754d7fd431bf780fd6a6b0b2ec28150d92 Fills the requested array with operating-system randomness through ring::SystemRandom.
fn random<const N: usize>() -> [u8; N] {
    let mut data = [0; N];
    SystemRandom::new()
        .fill(&mut data)
        .expect("system randomness");
    data
}
// verus-boundary c87f4ac7e5b134651389356694db8bad5f71a007a72eabcdc69f2a06b47488a0 Encodes 32 system-random bytes using the base64 URL-safe encoder.
fn secret() -> String {
    B64.encode(random::<32>())
}
// verus-boundary 40d1aa125b48f743eaf8f79a05cbd50ea11c59b4385ca25f39714564bb83a468 Loads the shipped locales.json and uses account_language to choose its requested code or configured default.
fn account_locale(lang: Option<&str>) -> String {
    let registry: Value =
        serde_json::from_str(include_str!("../../locales.json")).expect("locale registry");
    let registered = lang.is_some_and(|l| {
        registry["locales"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["code"] == l)
    });
    policy::account_language(
        lang,
        registered,
        registry["defaultLocale"].as_str().unwrap(),
    )
    .to_owned()
}
// verus-boundary db54891800f934bbeb95162a6d773617193c778fb64d854e59c2c77daa2a2aad Formats the localized browser return path and optional authentication status.
fn account(lang: Option<&str>, status: Option<&str>) -> String {
    let lang = account_locale(lang);
    format!(
        "/{lang}/account{}",
        status.map(|s| format!("?auth={s}")).unwrap_or_default()
    )
}
// verus-boundary e3dad32ba6432f3dddcbc1e173941a31c3bf28285075406bd8c64d623fcff360 Constructs an Axum 302 response and its Location header.
fn redirect(url: &str) -> Response {
    (StatusCode::FOUND, [(LOCATION, url)], "").into_response()
}
// verus-boundary 03684e0f814f5058f038ae0d3e146ba61271a9b7ab2e7b6ca95dea3edd59e343 Parses the serialized cookie as an HTTP header and appends it to Axum's response.
fn cookie(r: &mut Response, value: String) {
    r.headers_mut()
        .append(SET_COOKIE, value.parse().expect("ASCII cookie"));
}
impl Browser {
    // verus-boundary b9035b68e2cbb9ea7b07fc86767db08736229b8e3953b484cbf9d6897090397d Reads environment settings, parses endpoints through trusted_endpoint, selects cookie_flags for the parsed origin, and constructs the ring AES key from base64.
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
            identity::LOCAL_CLUSTER,
        )?;
        let key = STANDARD.decode(field("NYXID_OAUTH_ENCRYPTION_KEY")?)?;
        let key = aead::UnboundKey::new(&aead::AES_256_GCM, &key)
            .map_err(|_| "invalid encryption key length")?;
        Ok(Some(Self {
            cookie_flags: policy::cookie_flags(origin.scheme() == "https"),
            origin: origin.origin().ascii_serialization(),
            client: field("NYXID_OAUTH_CLIENT_ID")?,
            secret: field("NYXID_OAUTH_CLIENT_SECRET")?,
            discovery,
            key: aead::LessSafeKey::new(key),
            provider: OnceCell::new(),
            keys: Keys::new(),
        }))
    }
    // verus-boundary ec13a7b59f4e23826e743dca6632bef1eb21d72d5b106c63029a90b6d4d756c0 Fetches the discovery JSON in a Tokio OnceCell and validates the issuer, authorization endpoint, token endpoint and JWKS URL individually through endpoint/trusted_endpoint; any invalid URL aborts initialization.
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
                    endpoint(s, identity::LOCAL_CLUSTER).map_err(|_| BAD)?;
                }
                Ok(p)
            })
            .await
    }
    // verus-boundary f77bc7cdab4e41844396b4f3f5b24a38a808d1eb2c227d1cdf9c188e9913cb6a Compares the serialized discovery URL from the url crate with the hosted NyxID discovery endpoint.
    fn hosted(&self) -> bool {
        self.discovery.as_str() == DISCOVERY
    }
    // verus-boundary a50898d118b706b5d2ef6a9e8e72c41ea965cd63400bc40ae2eacba3b9b2cfa7 Serializes the origin, client, discovery URL and cookie purpose into ring's authenticated associated data.
    fn aad(&self, purpose: &str) -> aead::Aad<Vec<u8>> {
        aead::Aad::from(
            serde_json::to_vec(&(&self.origin, &self.client, &self.discovery, purpose)).unwrap(),
        )
    }
    // verus-boundary 8b11ea3f66bd24d3837448d15e78899f4fd23e1a5c00e56b7a418656403b08fe Serializes expiry and payload, draws a nonce from the OS, and calls ring's authenticated encryption before base64 encoding.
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
    // verus-boundary f18f51148f4f5a3005107349915ebc8c4ba6a651517c1c33eb47a6061612c8e3 Passes decoded length to sealed_cookie, opens authenticated ciphertext with ring and admits deserialized data using unexpired and the live clock.
    fn open<T: serde::de::DeserializeOwned>(&self, purpose: &str, value: &str) -> Option<T> {
        let mut bytes = B64.decode(value).ok()?;
        if !policy::sealed_cookie(bytes.len()) {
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
        policy::unexpired(exp, now()).then_some(data)
    }
    // verus-boundary 9ca20225db719e57f1a4fceea2e3240b418830f7ea56f81b485bdfbc594495ba Renders the prefix and Secure attribute from cookie_flags along with the path, age, and value in a Set-Cookie header.
    fn cookie(&self, purpose: &str, value: &str, age: u64) -> String {
        let secure = self.cookie_flags.secure;
        format!(
            "{}{purpose}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{secure}",
            self.cookie_flags.prefix
        )
    }
    // verus-boundary c01ee42db8b9add1e77aebce8354a4e8c10bec4ee6fcce50ad1781e46b0ffeaf Decodes Axum Cookie header values and splits their serialized name/value pairs.
    fn cookies<'a>(&self, h: &'a HeaderMap) -> impl Iterator<Item = (&'a str, &'a str)> {
        h.get_all("cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|s| s.split(';'))
            .filter_map(|p| p.trim().split_once('='))
    }
    // verus-boundary 35f69eafd021e3acd94c9c9dc0d66d4142ae13df4de6490aa45e47fa582acc77 Enumerates matching Cookie headers and decrypts the sole value accepted by readable_cookie.
    fn read<T: serde::de::DeserializeOwned>(&self, h: &HeaderMap, purpose: &str) -> Option<T> {
        let key = format!("{}{purpose}", self.cookie_flags.prefix);
        let mut matches = self.cookies(h).filter(|(k, _)| *k == key);
        let (_, value) = matches.next()?;
        if !policy::readable_cookie(matches.next().is_some(), value.len()) {
            return None;
        }
        self.open(purpose, value)
    }
    // verus-boundary 9f2647f52b5a1e02ec4bf01cd137dede8e21f4626d6e2760d55fe0f3968706c7 Reads the single HTTP Origin header and compares it to the configured serialized origin.
    fn origin(&self, h: &HeaderMap) -> Result<()> {
        if one(h, "origin")? != Some(&self.origin) {
            return Err(ApiError(StatusCode::FORBIDDEN, "invalid_origin"));
        }
        Ok(())
    }
    // verus-boundary 6ac2ee7420f457f028a3128ae42e60469cde1fd86c8614d699c146a7938d8860 Formats the OAuth callback URL against the configured public origin.
    fn callback(&self) -> String {
        format!("{}/api/auth/nyxid/callback", self.origin)
    }
    // verus-boundary 755c52d29690cd6898904a6a3d19e9cf29dc00ec2943700ab1995da0715a041f Enumerates matching serialized flow cookies and filters their state suffixes using verified valid_state.
    fn flows(&self, h: &HeaderMap) -> Vec<String> {
        let prefix = format!("{}flow-", self.cookie_flags.prefix);
        self.cookies(h)
            .filter_map(|(k, _)| k.strip_prefix(&prefix))
            .filter(|s| valid_state(s))
            .map(|s| format!("flow-{s}"))
            .collect()
    }
}
pub(crate) const AUTHORIZE_PATH: &str = "/api/auth/nyxid/authorize";

// verus-boundary 8d6eca8c7a1445eb47f52fe341122778f2477135844a9954fd3890c3d49e0e82 Maps configured browser availability and normalized UI locale into the HTTP authorization redirect.
pub async fn login(State(a): State<App>, Query(q): Query<HashMap<String, String>>) -> Response {
    let lang = q.get("lang").map(String::as_str);
    let Some(b) = &a.browser else {
        return redirect(&account(lang, Some("unavailable")));
    };
    // Establish the callback origin before issuing its host-only flow cookie.
    let lang = account_locale(lang);
    redirect(&format!("{}{AUTHORIZE_PATH}?lang={lang}", b.origin))
}

// verus-boundary c3a73ff94542cd79b43c5a46189fa28de2932e1358dd1c73cf0d0db42d38f956 Queries OIDC discovery, draws state, nonce and PKCE verifier, sets protocol parameters and encrypted flow cookies using flows_to_clear. flow_language retains the requested language only below 24 UTF-8 bytes.
pub async fn authorize(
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
    for f in flows.iter().take(policy::flows_to_clear(flows.len())) {
        cookie(&mut r, b.cookie(f, "", 0));
    }
    let flow = b.seal(
        &purpose,
        (nonce, verifier, policy::flow_language(lang)),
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
// verus-boundary 20382069202f5bd2e92f4ea1113e7dab568601aa586a99e0e2dd4ed042df37a8 Posts to the OAuth provider, reads cryptographically signed claims, checks OIDC values, stores the encrypted MongoDB grant, and issues the session using exchange_token, login_subject, login_claims, session_end and grant_expiry. display_chars selects at most the first 120 Unicode scalar values of the signed name.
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
    if !policy::exchange_token(
        tok.token_type.eq_ignore_ascii_case("bearer"),
        tok.access_token.len(),
    ) {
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
        .filter(|s| policy::login_subject(s.len()))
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
    if !policy::unexpired(until, now) {
        return Err(BAD);
    }
    let user = User {
        subject: sub.into(),
        name: c["name"]
            .as_str()
            .map(|s| policy::display_chars(s).into_iter().collect()),
    };
    let id = secret();
    let exp = policy::grant_expiry(until, now, tok.expires_in);
    let cipher = b.seal(&format!("grant:{sub}:{id}"), tok.access_token, exp);
    let grant=async{a.store.grants().await?.insert_one(doc!{"_id":&id,"subject":sub,"ciphertext":cipher,"expiresAt":DateTime::from_millis(exp as i64 *1000)}).await?;Ok::<_,ApiError>(id)}.await.ok();
    Ok(b.cookie(
        "session",
        &b.seal("session", Session { user, grant }, until),
        until - now,
    ))
}
// verus-boundary 7f96c2b8bc5c7d60efa2a9916baba7a166af52fd84344fb445ef211db19df4f1 Reads a flow cookie for verified valid_state, applies login_reply to OAuth callback parameters, exchanges eligible codes and clears the consumed cookie.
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
    let code = q.get("code");
    let mut r = match policy::login_reply(q.get("error").map(|e| e == "access_denied"), code) {
        policy::LoginReply::Exchange(code) => {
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
        policy::LoginReply::Cancelled => redirect(&account(lang, Some("cancelled"))),
        policy::LoginReply::Failed => redirect(&account(lang, Some("failed"))),
    };
    cookie(&mut r, b.cookie(&purpose, "", 0));
    r
}
// verus-boundary f8cfe20f2015d869572db7c2aa127aa3841d89278dafb020a17becb27102ba62 Percent-encodes the current subject and passes the expected-subject header and actor facts to expected_account before mapping its result to HTTP.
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
// verus-boundary 82c13aaf52827dcbca3e8abaeabecfe2241a6c4ad22adbf7115a201d7895ec89 Reads the sealed cookie, applies expected-account validation, and serializes the session summary to JSON.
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
// verus-boundary 55e198808e81fcd5fd7a135fc1320cf4f9e25e954f4f1c03b6bdbce988730ec0 Checks the HTTP origin and expected account, revokes the exact session grant in MongoDB and expires browser cookies.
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

// verus-boundary daaa178197647ebb94b48c6431a06c85d78166761ec1ed92a20402efc6ccd65f Converts the complete Bearer byte grammar checked by valid_text into the HTTP identity error or a borrowed header value.
fn valid_token(value: &str) -> Result<&str> {
    if !policy::valid_text(policy::Text::Bearer, value.as_bytes()) {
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
// verus-boundary 806851956029ee2da765c9640befe61df8744c858fd99057b66467b5836e2426 Validates the signed service token, reads its subject via service_account_id and its textual scope, then confirms identity against provider userinfo.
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

// verus-boundary 05893f1772b537fe0a73dd95c2a5cdc9279070067ec01ea587053123694eb72b Parses the singleton Authorization header's case-insensitive Bearer scheme and passes the value to valid_token.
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

// verus-boundary 1d8daa5bab96bea3b98efa29653c03a06bc3cb7e2c8be4f1a6c0242ce3b8913e Forwards the HTTP request to action_actor without a registered service action.
pub async fn actor(a: &App, h: &HeaderMap, method: &Method) -> Result<Option<Actor>> {
    action_actor(a, h, method, None).await
}

/// Direct service credentials are accepted only by routes that pass their registered action.
// verus-boundary 39fec4ead755dd32cce448c2d771b4f8af70b2feb24203a7d9aed35a675ecb4a Executes channel, proxy_delete and needs_login against actual headers, verified signatures, the browser cookie and expected account, preserving the route's error order. The proxy name uses the same display_chars prefix as browser login.
pub async fn action_actor(
    a: &App,
    h: &HeaderMap,
    method: &Method,
    action: Option<&permissions::Action>,
) -> Result<Option<Actor>> {
    let registered = action.filter(|action| a.actions.iter().any(|entry| entry.id == action.id));
    let channel = policy::channel(
        registered.is_some(),
        h.contains_key("authorization"),
        h.contains_key("x-nyxid-identity-token"),
        h.contains_key(DELEGATION_HEADER),
    );
    let write = method != Method::GET;
    let actor = match channel {
        policy::Channel::Service => {
            expected(a, h, None, true)?;
            let token = forwarded_bearer(h)?.ok_or(BAD)?;
            let action = registered.ok_or(BAD)?;
            return service_account_actor(a, token, &action.scope(a))
                .await
                .map(Some);
        }
        policy::Channel::Invalid => return Err(BAD),
        policy::Channel::Proxy => {
            let c = a.identity.verify(&a.http, h).await?;
            let delete_scope = policy::proxy_delete(
                method == Method::DELETE,
                registered.is_some(),
                h.contains_key(DELEGATION_HEADER) || h.contains_key("authorization"),
            );
            if matches!(delete_scope, policy::DeleteScope::BrowserOnly) {
                return Err(ApiError(StatusCode::FORBIDDEN, "browser_write_required"));
            }
            let token = if let Some(value) = one(h, DELEGATION_HEADER)? {
                Some(ProxyCredential::Delegated(valid_token(value)?.to_owned()))
            } else {
                forwarded_bearer(h)?.map(|value| ProxyCredential::Bearer(value.to_owned()))
            };
            if matches!(delete_scope, policy::DeleteScope::MissingCredential) {
                return Err(DENIED);
            }
            Some(Actor {
                user: User {
                    subject: c["sub"].as_str().unwrap().into(),
                    name: c["name"]
                        .as_str()
                        .map(|s| policy::display_chars(s).into_iter().collect()),
                },
                kind: "proxy",
                permission_claims: Some(c),
                token,
                grant: None,
            })
        }
        policy::Channel::Browser => {
            if let Some((b, s)) = a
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
            }
        }
    };
    expected(
        a,
        h,
        actor.as_ref().map(|u| u.user.subject.as_str()),
        actor.as_ref().is_some_and(|u| u.kind == "proxy"),
    )?;
    if policy::needs_login(write, actor.is_some()) {
        return Err(LOGIN);
    }
    Ok(actor)
}
// verus-boundary 3088750dee74a29aa893f33a98cf1c67241e3aae267e336e7b7b45b4bc162205 Makes the bearer-authenticated HTTP request and translates the response with org_reply before decoding its JSON.
async fn read_org(
    a: &App,
    operation: &'static str,
    path: &str,
    token: &str,
    membership: bool,
) -> Result<Value> {
    let url = a.org_base.join(path).map_err(|_| ORG_DOWN)?;
    let (status, body) =
        identity::read_headers(&a.http, &url, Some(token), operation, ORG_DOWN).await?;
    match policy::org_reply(status.as_u16(), membership) {
        policy::OrgReply::SignIn => Err(ORG_LOGIN),
        policy::OrgReply::NoMembership => Ok(Value::Null),
        policy::OrgReply::Read => body.await,
        policy::OrgReply::Unavailable => Err(ORG_DOWN),
    }
}
// verus-boundary 51ba7c5666a9c688f80212908d2d36d3047f6a52c20e395da99dc8a1405db81c Fetches the provider's userinfo JSON and requires its subject to match the current user.
async fn verify_userinfo(a: &App, user: &User, token: &str) -> Result<Value> {
    let profile = read_org(a, "userinfo", "/oauth/userinfo", token, false).await?;
    if profile["sub"] != user.subject {
        return Err(BAD);
    }
    Ok(profile)
}

// verus-boundary 50b601e001a354091f94f63cff59a12e3e34362ca1249ba7bcd190fd41a76856 Parses the provider introspection URL with trusted_endpoint and posts the OAuth client secret only to the token endpoint's origin.
async fn introspect(a: &App, browser: &Browser, provider: &Provider, token: &str) -> Result<Value> {
    // Send credentials only to the origin that receives this OAuth client's secret.
    let remote = provider
        .introspection_endpoint
        .as_deref()
        .and_then(|value| endpoint(value, true).ok())
        .filter(|url| url.origin() == provider.token_endpoint.origin())
        .ok_or(ORG_DOWN)?;
    let form = [
        ("token", token),
        ("token_type_hint", "access_token"),
        ("client_id", browser.client.as_str()),
        ("client_secret", browser.secret.as_str()),
    ];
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

// verus-boundary 130e8c85de79fd5ea55746c46a6368d8613dca4e12d21c81cfd891c515d9092f Checks the headers, signed assertion, provider and delegation using grant_provider and delegation, then supplies fresh HTTP profile and membership facts to grant_administrator.
pub(crate) async fn grant_administrator<'a>(
    a: &'a App,
    h: &HeaderMap,
    org: &str,
) -> Result<&'a str> {
    let browser = a.browser.as_ref().ok_or(ORG_DOWN)?;
    if h.contains_key("authorization") {
        return Err(BAD);
    }
    expected(a, h, None, true)?;
    let delegation = valid_token(one(h, DELEGATION_HEADER)?.ok_or(LOGIN)?)?;
    let assertion = a.identity.verify(&a.http, h).await?;
    let subject = assertion["sub"]
        .as_str()
        .filter(|id| permissions::service_account_id(id))
        .ok_or(DENIED)?;
    let provider = browser.provider(&a.http).await?;
    if !policy::grant_provider(
        a.org_base.origin() == provider.token_endpoint.origin(),
        assertion["iss"] == provider.issuer,
    ) {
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
    let trusted_delegation = policy::delegation(
        claims["sub"] == subject,
        claims["token_type"] == "access",
        claims["delegated"] == true,
        claims["scope"] == "account:read",
        claims["delegation_origin"] == "service",
        claims["exp"].as_u64(),
        now(),
    );
    if !trusted_delegation {
        return Err(DENIED);
    }
    let profile = read_org(a, "profile", "/api/v1/users/me", delegation, true).await?;
    let membership = read_org(
        a,
        "membership",
        &format!("/api/v1/orgs/{org}/members/{subject}/authorization"),
        delegation,
        true,
    )
    .await?;
    // Organization keys can project admin at the organization endpoint itself.
    // Require a personal account and its exact, current membership instead.
    if permissions::decision::grant_administrator(
        trusted_delegation,
        profile["id"] == subject,
        profile["user_type"] == "person",
        profile["is_active"] == true,
        membership["user_id"] == subject,
        membership["role"] == "admin",
        membership.get("revoked_at") == Some(&Value::Null),
    ) {
        Ok(&provider.issuer)
    } else {
        Err(DENIED)
    }
}

impl Actor {
    // verus-boundary d1c9da6c44af1a60066a8bd1cf0842b72fc4567ff1a09bcd3925b8bd0ed131c8 Maps the verified principal classification to the permissions API's concrete borrowed role or account identifier.
    pub fn organization_principal<'a>(&'a self, role: &'a str) -> permissions::Principal<'a> {
        match policy::principal(self.kind == "browser", self.kind == "proxy") {
            policy::Principal::Organization => permissions::Principal::OrganizationRole(role),
            policy::Principal::Agent => permissions::Principal::AgentRole(role),
            policy::Principal::Service => {
                permissions::Principal::ServiceAccount(&self.user.subject)
            }
        }
    }

    // verus-boundary 762ffa073a5499b4c1aedba12eb5446acb8e4968b1122387acb94fa8a9922d20 Fetches the named account over authenticated HTTP and passes the returned identity, owner, purpose and status into service_owner.
    pub(crate) async fn verify_service_account_owner(
        &self,
        a: &App,
        org: &str,
        subject: &str,
    ) -> Result<bool> {
        let token = self.verified_token(a).await?;
        let account = read_org(
            a,
            "service_account",
            &format!("/api/v1/admin/service-accounts/{subject}"),
            &token,
            true,
        )
        .await?;
        Ok(policy::service_owner(
            account["id"] == subject,
            account["owner_id"] == org,
            account["purpose"] == "general",
            account["is_active"] == true,
        ))
    }

    // verus-boundary df79288855b0314e38cff47d0f6686fd7083f00412913769d5ceb3b931379acd Loads OIDC discovery and passes its issuer and the organization/token URL origin comparison to registration_issuer.
    pub(crate) async fn verified_account_registration_issuer(a: &App) -> Result<&str> {
        let provider = a
            .browser
            .as_ref()
            .ok_or(ORG_DOWN)?
            .provider(&a.http)
            .await?;
        policy::registration_issuer(
            &provider.issuer,
            a.org_base.origin() == provider.token_endpoint.origin(),
        )
        .ok_or(ORG_DOWN)
    }

    // verus-boundary 096aacc3d1bf36c0098c9d4cf48f217c3e5095a37faf8dfb87e7f74dfcd261cd Queries MongoDB by grant, subject and database expiry, then opens the ciphertext bound to that subject and grant.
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

    // verus-boundary c669c4a20b3d5467a9cfcd435d665a2aec65537b3e800875531f032d3ab82e5f Opens the current browser grant and passes live token-introspection fields and current time to introspected.
    pub(crate) async fn introspect_browser_identity(&self, a: &App) -> Result<Value> {
        let browser = a.browser.as_ref().ok_or(LOGIN)?;
        let provider = browser.provider(&a.http).await?;
        let token = self.browser_grant(a).await?;
        let data = introspect(a, browser, provider, &token).await?;
        if !policy::introspected(
            data["active"] == true,
            data["sub"] == self.user.subject,
            data["iss"] == provider.issuer,
            data["token_type"] == "access",
            data["exp"].as_u64(),
            now(),
        ) {
            return Err(ORG_DOWN);
        }
        Ok(data)
    }

    // verus-boundary 54575d6d1e8f21869cb4a7062dbd06d862186faf0203d9c99d25a69ac8ee2fa2 Checks delegated accounts with delegated_profile, loads browser grants when needed, and verifies other token subjects through provider userinfo.
    async fn verified_token(&self, a: &App) -> Result<String> {
        if let Some(ProxyCredential::Delegated(token)) = &self.token {
            let account = read_org(
                a,
                "authorization",
                "/api/v1/users/me/authorization",
                token,
                true,
            )
            .await?;
            if !policy::delegated_profile(
                account["id"] == self.user.subject,
                account["is_active"] == true,
            ) {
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
    // verus-boundary e3376cbeea4083cdd4cf510762a32f13310bc2be0380ca7669fa1026b4848135 Parses the organizations API response, validates each identifier and role and serializes the public rows.
    pub async fn organizations(&self, a: &App) -> Result<Vec<Value>> {
        let data = read_org(
            a,
            "orgs",
            "/api/v1/orgs",
            &self.verified_token(a).await?,
            false,
        )
        .await?;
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
    // verus-boundary 0905de223e948523b86b232787bb8c9d1fb6e265e05d50c2ddd51e2cd404f0e3 Checks org_id, returns the signed_viewer result when applicable, otherwise fetches the named live membership and decodes its role.
    pub async fn role(&self, a: &App, id: &str) -> Result<Option<String>> {
        if !org_id(id) {
            return Ok(None);
        }
        if policy::signed_viewer(
            self.kind == "proxy",
            self.token.is_some(),
            self.user.subject == id,
        ) {
            // A matching signed subject proves access to its organization’s reads.
            // Grant organizational write roles only from a live membership response.
            return Ok(Some("viewer".into()));
        }
        let row = read_org(
            a,
            "org_role",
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
// verus-boundary 8206219cc9ca8308a8ba673e47b425ea1fe49a0488b6c35b0ce73d80f30fde2a Reads the provider's your_role JSON string and applies known_role to its three supported spellings.
fn role(row: &Value) -> Result<&str> {
    row["your_role"]
        .as_str()
        .filter(|r| policy::known_role(*r == "admin", *r == "member", *r == "viewer"))
        .ok_or(ORG_DOWN)
}

#[cfg(test)]
#[path = "../tests/behavior.rs"]
pub(crate) mod tests;

#[cfg(test)]
mod identity_reads {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn with_provider(routes: Router, check: impl AsyncFnOnce(Url)) {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", socket.local_addr().unwrap())).unwrap();
        tokio::select! {
            result = axum::serve(socket, routes) => panic!("provider exited: {result:?}"),
            () = check(url) => {}
        }
    }

    async fn app_for(url: &Url, settings: &Settings) -> App {
        let config =
            json!({"name":"Studio","permissionNamespace":"fixture","layout":"focus","theme":"nyx"});
        let mut app = Application::new(config, settings).await.unwrap();
        Arc::get_mut(&mut app).unwrap().org_base = url.clone();
        app
    }

    #[tokio::test]
    async fn stalled_jwks_read_recovers_once_for_concurrent_callers() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let routes = Router::new().route(
            "/keys",
            get(move || {
                let first = count.fetch_add(1, Ordering::SeqCst) == 0;
                async move {
                    if first {
                        std::future::pending::<()>().await;
                    }
                    tests::jwks().await
                }
            }),
        );
        with_provider(routes, async |url| {
            let uri = url.join("keys").unwrap();
            let http = reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .build()
                .unwrap();
            let keys = Keys::new();
            let claims = json!({"sub":"user","iss":"issuer","aud":"service","exp":now()+60});
            let token = tests::signed_with_kid(&claims, "test");
            let verify = || keys.claims(&http, &uri, "issuer", "service", &token, true);
            let start = Instant::now();
            let results = futures_util::future::join_all((0..8).map(|_| verify())).await;
            let elapsed = start.elapsed();
            assert!(
                (Duration::from_secs(4)..Duration::from_secs(5)).contains(&elapsed),
                "{elapsed:?}"
            );
            for result in results {
                assert_eq!(result.unwrap()["sub"], "user");
            }
            assert_eq!(verify().await.unwrap()["sub"], "user");
            assert_eq!(calls.load(Ordering::SeqCst), 2);
        })
        .await;
    }

    async fn logged_unavailable(service: Router, url: &Url) -> Vec<Value> {
        use std::io::{self, Write};
        use summer::tracing::instrument::WithSubscriber;
        use tower::ServiceExt;

        #[derive(Clone, Default)]
        struct Capture(Arc<std::sync::Mutex<Vec<u8>>>);
        impl Write for Capture {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().write(buf)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let output = Capture::default();
        let writer = output.clone();
        let subscriber = tracing_subscriber::fmt()
            .json()
            .with_writer(move || writer.clone())
            .finish();
        let response = tokio::time::timeout(
            Duration::from_secs(9),
            service
                .layer(axum::middleware::from_fn(crate::request_latency))
                .oneshot(Request::new(axum::body::Body::empty()))
                .with_subscriber(subscriber),
        )
        .await
        .expect("identity read exceeded its budget")
        .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let id = response.headers()["x-request-id"].to_str().unwrap();
        let raw = String::from_utf8(output.0.lock().unwrap().clone()).unwrap();
        assert!(
            !raw.contains("private-")
                && !raw.contains(url.as_str())
                && !raw.contains("/oauth/userinfo")
        );
        let events: Vec<Value> = raw
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["fields"].take())
            .filter(|fields| fields["event"] == "identity_read")
            .collect();
        for fields in &events {
            assert_eq!(fields["request_id"], id);
        }
        events
    }

    fn userinfo_service(app: App, user: User) -> Router {
        Router::new().route(
            "/",
            get(move || async move {
                verify_userinfo(&app, &user, "private-token")
                    .await
                    .map(Json)
            }),
        )
    }

    #[tokio::test]
    async fn userinfo_stops_on_denial_and_logs_a_stall_under_the_response_id() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let routes = Router::new().route(
            "/oauth/userinfo",
            get(move |headers: HeaderMap| {
                let n = count.fetch_add(1, Ordering::SeqCst);
                async move {
                    assert_eq!(headers["authorization"], "Bearer private-token");
                    match n {
                        0 => StatusCode::UNAUTHORIZED,
                        1 => StatusCode::FORBIDDEN,
                        2 => StatusCode::SERVICE_UNAVAILABLE,
                        _ => std::future::pending().await,
                    }
                }
            }),
        );
        with_provider(routes, async |url| {
            let app = app_for(&url, &Settings::new()).await;
            let user = User {
                subject: "user".into(),
                name: None,
            };
            for expected in [ORG_LOGIN, ORG_DOWN, ORG_DOWN] {
                let err = verify_userinfo(&app, &user, "private-token")
                    .await
                    .unwrap_err();
                assert_eq!(err.1, expected.1);
            }
            assert_eq!(calls.load(Ordering::SeqCst), 3);

            let start = Instant::now();
            let events = logged_unavailable(userinfo_service(app, user), &url).await;
            let elapsed = start.elapsed();
            assert!(
                (Duration::from_secs(8)..Duration::from_secs(9)).contains(&elapsed),
                "{elapsed:?}"
            );
            assert_eq!(calls.load(Ordering::SeqCst), 5);

            assert_eq!(events.len(), 2);
            for (i, fields) in events.iter().enumerate() {
                assert_eq!(fields["operation"], "userinfo");
                assert_eq!(fields["attempt"], i + 1);
                assert_eq!(fields["retry"], i == 0);
            }
            assert_eq!(events[0]["outcome"], "header_timeout");
        })
        .await;
    }

    #[tokio::test]
    async fn malformed_jwks_body_is_logged_once_without_retry() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let routes = Router::new().route(
            "/private-keys",
            get(move || {
                count.fetch_add(1, Ordering::SeqCst);
                async { "private-body" }
            }),
        );
        with_provider(routes, async |url| {
            let uri = url.join("private-keys").unwrap();
            let token = tests::signed_with_kid(&json!({"sub":"user"}), "test");
            let service = Router::new().route(
                "/",
                get(move || async move {
                    Keys::new()
                        .claims(
                            &reqwest::Client::new(),
                            &uri,
                            "issuer",
                            "service",
                            &token,
                            true,
                        )
                        .await
                        .map(Json)
                }),
            );
            let events = logged_unavailable(service, &url).await;
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            assert_eq!(events.len(), 1);
            assert_eq!(events[0]["operation"], "jwks");
            assert_eq!(events[0]["attempt"], 1);
            assert_eq!(events[0]["http_status"], 200);
            assert_eq!(events[0]["outcome"], "body_decode");
            assert_eq!(events[0]["retry"], false);
        })
        .await;
    }

    #[tokio::test]
    async fn truncated_userinfo_body_is_a_transport_error_without_retry() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let app = app_for(&url, &Settings::new()).await;
        let user = User {
            subject: "user".into(),
            name: None,
        };
        let provider = async {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = BufReader::new(&mut socket).lines();
            while let Some(line) = request.next_line().await.unwrap() {
                if line.is_empty() {
                    break;
                }
            }
            socket.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 64\r\nConnection: close\r\n\r\n{\"sub\":\"private-body",
            ).await.unwrap();
            socket.shutdown().await.unwrap();
        };
        let (_, events) = tokio::join!(
            provider,
            logged_unavailable(userinfo_service(app, user), &url)
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["operation"], "userinfo");
        assert_eq!(events[0]["http_status"], 200);
        assert_eq!(events[0]["outcome"], "body_transport");
        assert_eq!(events[0]["retry"], false);
    }

    #[tokio::test]
    async fn stalled_userinfo_body_after_retry_keeps_the_original_deadline() {
        use futures_util::StreamExt;
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let routes = Router::new().route(
            "/oauth/userinfo",
            get(move || {
                let first = count.fetch_add(1, Ordering::SeqCst) == 0;
                async move {
                    if first {
                        std::future::pending::<()>().await;
                    }
                    let partial = futures_util::stream::iter([Ok::<_, std::io::Error>(
                        r#"{"sub":"private-body"#,
                    )]);
                    axum::body::Body::from_stream(partial.chain(futures_util::stream::pending()))
                }
            }),
        );
        with_provider(routes, async |url| {
            let app = app_for(&url, &Settings::new()).await;
            let user = User {
                subject: "user".into(),
                name: None,
            };
            let start = Instant::now();
            let events = logged_unavailable(userinfo_service(app, user), &url).await;
            let elapsed = start.elapsed();
            assert!(
                (Duration::from_secs(8)..Duration::from_secs(9)).contains(&elapsed),
                "{elapsed:?}"
            );
            assert_eq!(calls.load(Ordering::SeqCst), 2);
            assert_eq!(events.len(), 2);
            assert_eq!(events[0]["outcome"], "header_timeout");
            assert_eq!(events[0]["retry"], true);
            let last = events.last().unwrap();
            assert_eq!(last["operation"], "userinfo");
            assert_eq!(last["attempt"], 2);
            assert_eq!(last["http_status"], 200);
            assert_eq!(last["outcome"], "body_timeout");
            assert_eq!(last["retry"], false);
        })
        .await;
    }

    #[tokio::test]
    async fn slow_token_exchange_and_introspection_are_each_posted_once() {
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = calls.clone();
        let routes = Router::new().fallback(move |method: Method, uri: axum::http::Uri| {
            seen.lock().unwrap().push(format!("{method} {uri}"));
            async {
                tokio::time::sleep(Duration::from_millis(4200)).await;
                StatusCode::UNAUTHORIZED
            }
        });
        with_provider(routes, async |url| {
            let settings = Settings::from([
                ("PUBLIC_BASE_URL".into(), "https://app.example".into()),
                ("NYXID_OAUTH_CLIENT_ID".into(), "client".into()),
                ("NYXID_OAUTH_CLIENT_SECRET".into(), "secret".into()),
                (
                    "NYXID_OAUTH_ENCRYPTION_KEY".into(),
                    STANDARD.encode([7; 32]),
                ),
            ]);
            let app = app_for(&url, &settings).await;
            let browser = app.browser.as_ref().unwrap();
            let provider = browser
                .provider
                .get_or_init(|| async {
                    Provider {
                        issuer: "https://id.example".into(),
                        authorization_endpoint: url.join("authorize").unwrap(),
                        token_endpoint: url.join("token").unwrap(),
                        jwks_uri: url.join("keys").unwrap(),
                        introspection_endpoint: Some(url.join("introspect").unwrap().to_string()),
                    }
                })
                .await;
            let (login, check) = tokio::join!(
                exchange(&app, browser, "code", "verifier", "nonce", None),
                introspect(&app, browser, provider, "token")
            );
            assert_eq!(login.unwrap_err().1, BAD.1);
            assert_eq!(check.unwrap_err().1, ORG_DOWN.1);
            let mut calls = calls.lock().unwrap();
            calls.sort();
            assert_eq!(&*calls, &["POST /introspect", "POST /token"]);
        })
        .await;
    }
}
