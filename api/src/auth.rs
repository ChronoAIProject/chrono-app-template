pub mod service_setup;

use super::*;
pub(crate) use crate::auth_policy::org_id;
use crate::auth_policy::{self as policy, valid_state};
use crate::identity::{endpoint, now, one, BAD};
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
use nyxid_client::{Accepted, AccessToken, Endpoint, Identity, NyxId, Secret, SignInMemory};
use ring::{
    aead,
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
    client: nyxid_client::Client,
    key: aead::LessSafeKey,
    provider: OnceCell<Provider>,
    nyxid: OnceCell<NyxId>,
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
impl Provider {
    // verus-boundary cbca164eb5e516e0579ab227736d614c68dba10254629ff7a3f6e8e1363c56cd Parses the configured endpoint with trusted_endpoint and compares URL origins before the OAuth secret can be sent.
    fn introspection(&self) -> Option<Url> {
        let remote = endpoint(self.introspection_endpoint.as_deref()?, true).ok()?;
        (remote.origin() == self.token_endpoint.origin()).then_some(remote)
    }
}
impl Browser {
    // verus-boundary 769ef50b4f96a453a4521083c99511c3fbcdf1b33224bc87f7c749497fbade45 Requires a validated discovery endpoint and translates the NyxID confirm reply to the editor response.
    async fn confirm(
        &self,
        client: &NyxId,
        token: &AccessToken,
    ) -> Result<nyxid_client::LiveToken> {
        // No client secret may go to an implicit or cross-origin endpoint.
        self.provider
            .get()
            .and_then(Provider::introspection)
            .ok_or(ORG_DOWN)?;
        client
            .confirm(&self.client, token)
            .await
            .map_err(|_| ORG_DOWN)
    }

    // verus-boundary b7c94bada685438f9e38066363bc7387a2241cff44d04e38e7b5c23768eeb4b4 Builds the sign-in client once from validated discovery and configures the app transport and token endpoints.
    async fn nyxid(&self, a: &App) -> Result<&NyxId> {
        self.nyxid
            .get_or_try_init(|| async {
                let p = self.provider(&a.http).await?;
                let mut builder = identity::client(a, &p.issuer, &p.jwks_uri)?
                    .endpoint(Endpoint::Authorization, p.authorization_endpoint.as_str())
                    .endpoint(Endpoint::Token, p.token_endpoint.as_str());
                if let Some(url) = p.introspection() {
                    builder = builder.endpoint(Endpoint::Introspection, url.as_str());
                }
                builder.build().map_err(|_| ORG_DOWN)
            })
            .await
    }

    // verus-boundary 1fe0b5f0baea73274f92f38b06430298c62caed4cb90340bffad3fe01def9894 Reads environment settings, parses endpoints through trusted_endpoint, selects cookie_flags for the parsed origin, and constructs the ring AES key from base64.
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
            client: nyxid_client::Client::confidential(
                field("NYXID_OAUTH_CLIENT_ID")?,
                field("NYXID_OAUTH_CLIENT_SECRET")?,
            ),
            discovery,
            key: aead::LessSafeKey::new(key),
            provider: OnceCell::new(),
            nyxid: OnceCell::new(),
        }))
    }
    // verus-boundary 421dc063a5bf5b8d1239b9057bf19b91dd2151c26e371e0643937102e4a96dd5 Fetches discovery through the bounded transport and checks each required URL with trusted_endpoint before caching it.
    async fn provider(&self, http: &reqwest::Client) -> Result<&Provider> {
        self.provider
            .get_or_try_init(|| async {
                use nyxid_client::Transport as _;
                let request = axum::http::Request::get(self.discovery.as_str())
                    .body(Vec::new())
                    .map_err(|_| BAD)?;
                let reply = identity::Transport(http.clone())
                    .send(request, 1024 * 1024)
                    .await
                    .map_err(|_| BAD)?;
                let p: Provider = serde_json::from_slice(reply.body()).map_err(|_| BAD)?;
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
    // verus-boundary daa92a20685bb4a9e38dda74f3830cdc7203e390bef421d42497ac3f6c23d069 Serializes the origin, client, discovery URL and cookie purpose into ring's authenticated associated data.
    fn aad(&self, purpose: &str) -> aead::Aad<Vec<u8>> {
        aead::Aad::from(
            serde_json::to_vec(&(&self.origin, &self.client.id, &self.discovery, purpose)).unwrap(),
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

// verus-boundary 776a52499c6c027761371f2875b574b000cc3266b8a7ef029e925067f7de9b9b Calls start_sign_in, uses its state to name the cookie and seals the entire memory with flow_language after flows_to_clear.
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
    let Ok(client) = b.nyxid(&a).await else {
        return unavailable();
    };
    let sign_in = client.start_sign_in(
        &b.client,
        &nyxid_client::SignInRequest::new(&b.callback()).scopes(&["profile"]),
    );
    let Some((_, state)) = sign_in
        .address
        .query_pairs()
        .find(|(name, _)| name == "state")
    else {
        return unavailable();
    };
    let mut r = redirect(sign_in.address.as_str());
    let purpose = format!("flow-{state}");
    let flows = b.flows(&h);
    for f in flows.iter().take(policy::flows_to_clear(flows.len())) {
        cookie(&mut r, b.cookie(f, "", 0));
    }
    let flow = b.seal(
        &purpose,
        (sign_in.memory, policy::flow_language(lang)),
        now() + 600,
    );
    cookie(&mut r, b.cookie(&purpose, &flow, 600));
    r
}
// verus-boundary de9a52cb4dd51a9f710cbbaca3861890f1672bdcd3cb68a8c81213682cc14315 Passes callback fields to finish_sign_in, applies login_subject, display_chars, session_end and grant_expiry, then seals the cookie and stores the MongoDB grant.
async fn start_session(
    a: &App,
    b: &Browser,
    memory: SignInMemory,
    query: HashMap<String, String>,
) -> Result<String> {
    let callback = serde_json::from_value(json!(query)).map_err(|_| BAD)?;
    let signed = b
        .nyxid(a)
        .await?
        .finish_sign_in(&b.client, memory, callback)
        .await
        .map_err(|_| BAD)?;
    let sub = signed.person.subject.as_str();
    let access = signed.tokens.access.expose();
    if !policy::login_subject(sub.len()) || access.is_empty() {
        return Err(BAD);
    }
    let now = now();
    let until = access_policy::session_end(signed.person.expires.try_into().map_err(|_| BAD)?, now);
    if !policy::unexpired(until, now) {
        return Err(BAD);
    }
    let user = User {
        subject: sub.into(),
        name: signed
            .person
            .name
            .as_deref()
            .map(|s| policy::display_chars(s).into_iter().collect()),
    };
    let id = secret();
    let exp = policy::grant_expiry(until, now, signed.tokens.expires_in.as_secs());
    let cipher = b.seal(&format!("grant:{sub}:{id}"), access, exp);
    let grant = async {
        a.store
            .grants()
            .await?
            .insert_one(doc! {
                "_id": &id, "subject": sub, "ciphertext": cipher,
                "expiresAt": DateTime::from_millis(exp as i64 * 1000)
            })
            .await?;
        Ok::<_, ApiError>(id)
    }
    .await
    .ok();
    Ok(b.cookie(
        "session",
        &b.seal("session", Session { user, grant }, until),
        until - now,
    ))
}
// verus-boundary 2611f17104ee1ee28c7fd15b5cf596c57d0e88a6a52151e60155032764d3050d Reads a flow cookie for verified valid_state, applies login_reply to OAuth callback parameters, exchanges eligible codes and clears the consumed cookie.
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
    let Some((memory, lang)) = b.read::<(SignInMemory, Option<String>)>(&h, &purpose) else {
        return redirect(&account(None, Some("failed")));
    };
    let lang = lang.as_deref();
    let code = q.contains_key("code");
    let mut r = match policy::login_reply(q.get("error").map(|e| e == "access_denied"), code) {
        policy::LoginReply::Exchange => match start_session(&a, b, memory, q).await {
            Ok(session) => {
                let mut r = redirect(&account(lang, None));
                cookie(&mut r, session);
                r
            }
            Err(_) => redirect(&account(lang, Some("failed"))),
        },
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
    Forwarded(NyxId, Box<Identity>, Secret),
    Delegated(Secret),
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
    pub(crate) permission_claims: Option<permissions::Claims>,
    #[serde(skip)]
    token: Option<ProxyCredential>,
    #[serde(skip)]
    grant: Option<String>,
}
// verus-boundary 5cf14a154cb6c64ef3c34cd7086362a9bf69ba36fa6e3d3d027cbf2b94bb2c84 Scopes the shared UserInfo deadline around the SDK call and translates the UserInfo subject check and NyxID inactivity or availability errors into HTTP errors.
async fn profile(client: &NyxId, token: &AccessToken) -> Result<nyxid_client::Profile> {
    use nyxid_client::{Error::Refused, Refusal};
    // Include the SDK queue in the transport's deadline so it can log a stalled response.
    let deadline = tokio::time::Instant::now() + identity::QUESTION_TIMEOUT;
    identity::profile_deadline()
        .scope(deadline, client.profile(token))
        .await
        .map_err(|e| match e {
            Refused(Refusal::Inactive) => ORG_LOGIN,
            Refused(Refusal::Subject) => BAD,
            _ => ORG_DOWN,
        })
}

// verus-boundary d9244ccbe70e1235d71e79831e9307a4f02ecec5f25826db6e62162940c5d9de Supplies the verified holder, service_account_id and registered scope to service_access and loads current claims with profile.
async fn service_account_actor(a: &App, token: &str, required_scope: &str) -> Result<Actor> {
    let browser = a.browser.as_ref().ok_or(BAD)?;
    let client = browser.nyxid(a).await?;
    let mut accepted = Accepted::default();
    accepted.all_service_accounts = true;
    let access = client
        .access_token(&accepted, token)
        .await
        .map_err(identity::failure)?;
    match policy::service_access(
        access.holder == nyxid_client::Holder::ServiceAccount,
        permissions::service_account_id(&access.subject),
        access.scopes.contains(required_scope),
    ) {
        None => return Err(BAD),
        Some(false) => return Err(DENIED),
        Some(true) => (),
    }
    let current = profile(client, &access).await?;
    let user = User {
        subject: access.subject,
        name: None,
    };
    Ok(Actor {
        user,
        kind: "service_account",
        permission_claims: Some(permissions::Claims {
            service_account: true,
            roles: current.roles,
            groups: current.groups,
            permissions: current.permissions,
        }),
        token: None,
        grant: None,
    })
}

// verus-boundary 05893f1772b537fe0a73dd95c2a5cdc9279070067ec01ea587053123694eb72b Parses one Authorization header and checks its Bearer value with valid_token.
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
// verus-boundary 121691e18cdc37f626e2ce5cb6da721dfa1846b9504e1d1e2be0f90e72cc9633 Applies channel and proxy_delete, retains the SDK caller classification, checks delegation against the signed identity, retains any forwarded bearer for the request and applies needs_login and expected_account.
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
            let (client, _, mut c) = a.identity.verify(a, h).await?;
            let delete_scope = policy::proxy_delete(
                method == Method::DELETE,
                registered.is_some(),
                h.contains_key(DELEGATION_HEADER) || h.contains_key("authorization"),
            );
            if matches!(delete_scope, policy::DeleteScope::BrowserOnly) {
                return Err(ApiError(StatusCode::FORBIDDEN, "browser_write_required"));
            }
            let user = User {
                subject: c.subject.clone(),
                name: c
                    .name
                    .as_deref()
                    .map(|s| policy::display_chars(s).into_iter().collect()),
            };
            let claims = permissions::Claims {
                service_account: c.caller == nyxid_client::Caller::ServiceAccount,
                roles: std::mem::take(&mut c.roles),
                groups: std::mem::take(&mut c.groups),
                permissions: std::mem::take(&mut c.permissions),
            };
            let token = if let Some(value) = one(h, DELEGATION_HEADER)? {
                let token = valid_token(value)?;
                let delegation = client.delegation(token).await.map_err(identity::failure)?;
                if !policy::service_delegation(
                    delegation.subject == c.subject,
                    delegation.origin == nyxid_client::DelegationOrigin::Service,
                ) {
                    return Err(BAD);
                }
                Some(ProxyCredential::Delegated(token.into()))
            } else {
                forwarded_bearer(h)?.map(|token| {
                    ProxyCredential::Forwarded(client.clone(), Box::new(c), token.into())
                })
            };
            if matches!(delete_scope, policy::DeleteScope::MissingCredential) {
                return Err(DENIED);
            }
            Some(Actor {
                user,
                kind: "proxy",
                permission_claims: Some(claims),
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
// verus-boundary ab9980ea507e59b2527eee00dbb88dc37a56caba33c5abdc1650522da85367c5 Attaches only the current caller’s API key or bearer to a clone of the shared anonymous management client.
async fn management(a: &App, token: &str) -> Result<nyxid_api::Client> {
    let client = a
        .management
        .get_or_try_init(|| async {
            let root = a.org_base.join("/").map_err(|_| ORG_DOWN)?;
            nyxid_api::Client::new(
                root.as_str(),
                identity::Transport(a.http.clone()),
                nyxid_api::Credential::Anonymous,
            )
            .map(|client| client.with_limits(Duration::from_secs(8), 20 * 1024 * 1024))
            .map_err(|_| ORG_DOWN)
        })
        .await?;
    let credential = if nyxid_client::is_agent_key(token) {
        nyxid_api::Credential::ApiKey(token.into())
    } else {
        nyxid_api::Credential::Bearer(token.into())
    };
    Ok(client.clone().with_credential(credential))
}

// verus-boundary 44cfe3c4bb2aff792786154a554cbdde606661f3e4fd92f8c84eb8ddcaf684c3 Converts typed NyxID success, unauthorized and unavailable responses to the app HTTP results.
fn answer<T>(reply: std::result::Result<nyxid_api::Reply<T>, nyxid_api::Error>) -> Result<T> {
    match reply {
        Ok(reply) if reply.status == StatusCode::OK => Ok(reply.body),
        Err(nyxid_api::Error::Http(e)) if e.status == StatusCode::UNAUTHORIZED => Err(ORG_LOGIN),
        _ => Err(ORG_DOWN),
    }
}

// verus-boundary ceb889e99fc0149f0acc8bff81343609fc924e62ce853a362119df828f1c6476 Maps typed HTTP 403 and 404 to absent membership and passes other responses to answer.
fn membership<T>(
    reply: std::result::Result<nyxid_api::Reply<T>, nyxid_api::Error>,
) -> Result<Option<T>> {
    match reply {
        Err(nyxid_api::Error::Http(e))
            if matches!(e.status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND) =>
        {
            Ok(None)
        }
        other => answer(other).map(Some),
    }
}

// verus-boundary 426a22d4e4bd7fdf75d8d0b3db3e5495080c12ce0c5292e9dc60433a9c1b94a9 Checks the headers, signed assertion, provider and delegation using grant_provider and delegation, then supplies fresh HTTP profile and membership facts to grant_administrator.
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
    let (client, issuer, assertion) = a.identity.verify(a, h).await?;
    let subject = assertion.subject.as_str();
    if !permissions::service_account_id(subject) {
        return Err(DENIED);
    }
    let provider = browser.provider(&a.http).await?;
    if !policy::grant_provider(
        a.org_base.origin() == provider.token_endpoint.origin(),
        policy::same_issuer(issuer, &provider.issuer),
    ) {
        return Err(ORG_DOWN);
    }
    let typed = client
        .delegation(delegation)
        .await
        .map_err(identity::failure)?;
    let trusted_delegation = policy::delegation(
        typed.subject == subject,
        typed.scopes.len() == 1 && typed.scopes.contains("account:read"),
        typed.origin == nyxid_client::DelegationOrigin::Service,
    );
    if !trusted_delegation {
        return Err(DENIED);
    }
    let api = management(a, delegation).await?;
    let Some(nyxid_api::CurrentIdentityResponse::UserProfileResponse(profile)) =
        membership(api.get_me(&Default::default()).await)?
    else {
        return Err(DENIED);
    };
    let member = membership(api.get_member_authorization(org, subject).await)?.ok_or(DENIED)?;
    // Organization keys can project admin at the organization endpoint itself.
    // Require a personal account and its exact, current membership instead.
    if permissions::decision::grant_administrator(
        trusted_delegation,
        profile.id == subject,
        profile.user_type == "person",
        profile.is_active,
        member.user_id == subject,
        member.role == "admin",
        member.revoked_at.is_none(),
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

    // verus-boundary 6cde6cbc3b7cc9ce589240476c2afe9a45fddd19a4fc1386e833b1d0667ba973 Fetches the named account over authenticated HTTP and passes the returned identity, owner, purpose and status into service_owner.
    pub(crate) async fn verify_service_account_owner(
        &self,
        a: &App,
        org: &str,
        subject: &str,
    ) -> Result<bool> {
        let token = self.verified_token(a).await?;
        let api = management(a, token.expose()).await?;
        let Some(account) = membership(api.get_service_account(subject).await)? else {
            return Ok(false);
        };
        Ok(policy::service_owner(
            account.id == subject,
            account.owner_id == org,
            account.purpose == "general",
            account.is_active,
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

    // verus-boundary 016a39070db5d6990bf701dd0d17dcac43acc3147bef4efb69929015c37a2cc0 Opens the unexpired MongoDB grant and compares the verified personal access token for this client with the sealed session subject.
    async fn browser_grant<'a>(&self, a: &'a App) -> Result<(&'a NyxId, AccessToken)> {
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
        let browser = a.browser.as_ref().ok_or(ORG_LOGIN)?;
        let raw: String = browser
            .open(
                &format!("grant:{sub}:{id}"),
                row.get_str("ciphertext").map_err(|_| ORG_LOGIN)?,
            )
            .ok_or(ORG_LOGIN)?;
        let client = browser.nyxid(a).await?;
        let accepted = Accepted::clients([&browser.client.id]);
        let token = client
            .access_token(&accepted, &raw)
            .await
            .map_err(|e| match e {
                nyxid_client::Error::Refused(_) => ORG_LOGIN,
                _ => ORG_DOWN,
            })?;
        if token.person() != Some(sub) {
            return Err(BAD);
        }
        Ok((client, token))
    }

    // verus-boundary dfead74c0adae247b2888c56f7256e4aaad5bcd2a6144f870c1499ca3e96663b Retrieves a verified browser grant and asks the configured confidential client to confirm it.
    pub(crate) async fn introspect_browser_identity(
        &self,
        a: &App,
    ) -> Result<nyxid_client::LiveToken> {
        let browser = a.browser.as_ref().ok_or(LOGIN)?;
        let (client, token) = self.browser_grant(a).await?;
        browser.confirm(client, &token).await
    }

    // verus-boundary acdf68976275b0dd3c097ba9a26e71625927591d570c11f720dabd889881b1e8 Checks live delegation or Agent Key replies with active_subject, binds forwarded access to this request’s verified identity and checks UserInfo for signed access tokens.
    async fn verified_token(&self, a: &App) -> Result<Secret> {
        if let Some(ProxyCredential::Delegated(token)) = &self.token {
            let api = management(a, token.expose()).await?;
            let account = membership(api.get_account_authorization().await)?.ok_or(BAD)?;
            if !policy::active_subject(account.id == self.user.subject, account.is_active) {
                return Err(BAD);
            }
            return Ok(token.clone());
        }
        if let Some(ProxyCredential::Forwarded(client, identity, token)) = &self.token {
            if nyxid_client::is_agent_key(token.expose()) {
                let api = management(a, token.expose()).await?;
                let query = nyxid_api::GetMeQuery {
                    view: Some("identity".into()),
                };
                let Some(nyxid_api::CurrentIdentityResponse::AgentKeyIdentityResponse(key)) =
                    membership(api.get_me(&query).await)?
                else {
                    return Err(BAD);
                };
                if !policy::active_subject(key.id == identity.subject, key.status == "active") {
                    return Err(BAD);
                }
            } else {
                let access = client
                    .forwarded_token(identity, token.expose())
                    .await
                    .map_err(|e| match e {
                        nyxid_client::Error::Refused(nyxid_client::Refusal::Subject) => BAD,
                        nyxid_client::Error::Refused(_) => ORG_LOGIN,
                        _ => ORG_DOWN,
                    })?;
                profile(client, &access).await?;
            }
            return Ok(token.clone());
        }
        let (client, token) = self.browser_grant(a).await?;
        profile(client, &token).await?;
        Ok(token.token().clone())
    }
    // verus-boundary 28a84d09af6e6388f59d63e24e27fdef2e897a319aedf7a2cf5f911da010762f Supplies each typed organization ID and name length to org_row, checks known_role and serializes the response.
    pub async fn organizations(&self, a: &App) -> Result<Vec<Value>> {
        let api = management(a, self.verified_token(a).await?.expose()).await?;
        answer(api.list_orgs().await)?
            .orgs
            .into_iter()
            .map(|r| {
                let name = r.display_name.filter(|v| !v.is_empty()).unwrap_or(r.slug);
                if !policy::org_row(name.len(), org_id(&r.id)) {
                    return Err(ORG_DOWN);
                }
                Ok(json!({"id":r.id,"role":role(r.your_role)?,"name":name}))
            })
            .collect()
    }
    // verus-boundary dae7a75a35b6ec0c9abe86a3cd96428241b00e7f9604cb2a13ea79cc2c912f1e Checks org_id, returns the signed_viewer result when applicable, otherwise fetches the named live membership and decodes its role.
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
        let api = management(a, self.verified_token(a).await?.expose()).await?;
        let Some(row) = membership(api.get_org_authorization(id).await)? else {
            return Ok(None);
        };
        if row.id != id {
            return Err(ORG_DOWN);
        }
        role(row.your_role).map(Some)
    }
}
// verus-boundary 8d5f4ec0d77dc3abb45e115b3558be7815262858cb30dd6d01ad55ed6fb1c77e Converts the typed membership role to an HTTP result through known_role.
fn role(value: String) -> Result<String> {
    policy::known_role(value == "admin", value == "member", value == "viewer")
        .then_some(value)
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
            let app = app_for(&url, &Settings::new()).await;
            let client = identity::client(&app, ISSUER, &uri)
                .unwrap()
                .build()
                .unwrap();
            let token = tests::access(ISSUER, "user", "private-token", Some("client"));
            let accepted = Accepted::clients(["client"]);
            let verify = || client.access_token(&accepted, &token);
            let start = Instant::now();
            let results = futures_util::future::join_all((0..8).map(|_| verify())).await;
            let elapsed = start.elapsed();
            assert!(
                (Duration::from_secs(4)..Duration::from_secs(5)).contains(&elapsed),
                "{elapsed:?}"
            );
            for result in results {
                assert_eq!(result.unwrap().subject, "user");
            }
            assert_eq!(verify().await.unwrap().subject, "user");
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
                && !raw.contains("eyJ")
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

    const ISSUER: &str = "https://id.example";

    async fn profile_client(url: &Url) -> (NyxId, AccessToken) {
        let keys = tests::MockServer::start(Router::new().route("/keys", get(tests::jwks))).await;
        let app = app_for(url, &Settings::new()).await;
        let client = identity::client(&app, ISSUER, &keys.url.join("keys").unwrap())
            .unwrap()
            .build()
            .unwrap();
        let raw = tests::access(ISSUER, "user", "private-token", Some("client"));
        let token = client
            .access_token(&Accepted::clients(["client"]), &raw)
            .await
            .unwrap();
        (client, token)
    }

    fn userinfo_service(client: NyxId, token: AccessToken) -> Router {
        Router::new().route(
            "/",
            get(move || async move { profile(&client, &token).await.map(|p| p.subject) }),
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
                    assert_eq!(
                        headers["authorization"],
                        format!(
                            "Bearer {}",
                            tests::access(ISSUER, "user", "private-token", Some("client"))
                        )
                    );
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
            let (client, token) = profile_client(&url).await;
            for expected in [ORG_LOGIN, ORG_DOWN, ORG_DOWN] {
                let err = profile(&client, &token).await.unwrap_err();
                assert_eq!(err.1, expected.1);
            }
            assert_eq!(calls.load(Ordering::SeqCst), 3);

            let start = Instant::now();
            let events = logged_unavailable(userinfo_service(client, token), &url).await;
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
            let app = app_for(&url, &Settings::new()).await;
            let client = identity::client(&app, ISSUER, &uri)
                .unwrap()
                .build()
                .unwrap();
            let service = Router::new().route(
                "/",
                get(move || async move { client.check_keys().await.map_err(identity::failure) }),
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
        let (client, token) = profile_client(&url).await;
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
            logged_unavailable(userinfo_service(client, token), &url)
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["operation"], "userinfo");
        assert_eq!(events[0]["http_status"], 200);
        assert_eq!(events[0]["outcome"], "body_transport");
        assert_eq!(events[0]["retry"], false);
    }

    #[tokio::test]
    async fn queued_userinfo_body_timeout_is_logged_before_the_sdk_cancels() {
        struct Queued(identity::Transport);
        impl nyxid_client::Transport for Queued {
            fn send(
                &self,
                request: Request<Vec<u8>>,
                limit: usize,
            ) -> nyxid_client::ResponseFuture<'_> {
                Box::pin(async move {
                    if request.uri().path() == "/oauth/userinfo" {
                        // The SDK has started the clock before the HTTP transport gets to run.
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    self.0.send(request, limit).await
                })
            }
        }
        let routes = Router::new().route("/keys", get(tests::jwks)).route(
            "/oauth/userinfo",
            get(|| async {
                axum::body::Body::from_stream(futures_util::stream::pending::<
                    std::result::Result<&'static str, std::io::Error>,
                >())
            }),
        );
        with_provider(routes, async |url| {
            let app = app_for(&url, &Settings::new()).await;
            let client = identity::client(&app, ISSUER, &url.join("keys").unwrap())
                .unwrap()
                .transport(Queued(identity::Transport(app.http.clone())))
                .build()
                .unwrap();
            let raw = tests::access(ISSUER, "user", "private-token", Some("client"));
            let token = client
                .access_token(&Accepted::clients(["client"]), &raw)
                .await
                .unwrap();
            let start = Instant::now();
            let events = logged_unavailable(userinfo_service(client, token), &url).await;
            assert!((Duration::from_secs(8)..Duration::from_secs(9)).contains(&start.elapsed()));
            assert_eq!(events.len(), 1);
            assert_eq!(events[0]["operation"], "userinfo");
            assert_eq!(events[0]["attempt"], 1);
            assert_eq!(events[0]["http_status"], 200);
            assert_eq!(events[0]["outcome"], "body_timeout");
            assert_eq!(events[0]["retry"], false);
        })
        .await;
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
            let (client, token) = profile_client(&url).await;
            let start = Instant::now();
            let events = logged_unavailable(userinfo_service(client, token), &url).await;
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
        let routes = Router::new().route("/keys", get(tests::jwks)).fallback(
            move |method: Method, uri: axum::http::Uri| {
                seen.lock().unwrap().push(format!("{method} {uri}"));
                async {
                    tokio::time::sleep(Duration::from_millis(4200)).await;
                    StatusCode::UNAUTHORIZED
                }
            },
        );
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
            browser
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
            let client = browser.nyxid(&app).await.unwrap();
            let access = client
                .access_token(
                    &Accepted::clients(["client"]),
                    &tests::access(ISSUER, "user", "token", Some("client")),
                )
                .await
                .unwrap();
            let flow = client.start_sign_in(
                &browser.client,
                &nyxid_client::SignInRequest::new(&browser.callback()),
            );
            let mut query: HashMap<_, _> = flow.address.query_pairs().into_owned().collect();
            query.insert("code".into(), "code".into());
            let (login, check) = tokio::join!(
                start_session(&app, browser, flow.memory, query),
                browser.confirm(client, &access)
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
