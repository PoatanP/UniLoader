//! Microsoft account sign-in (device code flow) -> Xbox Live -> Minecraft.
//!
//! Needs an Azure app (client) id that Mojang has approved for the Minecraft
//! API. Users paste their own into Settings.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{read_json, write_json, Error, Result};
use crate::http::client;

/// UniLoader's own Azure app (client) id. It's public by design: every
/// launcher ships its id. Users can still set their own in Settings.
pub const DEFAULT_CLIENT_ID: &str = "cb1f9fae-2719-45a7-a232-88dd8010cf59";

const MS_BASE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub expires_at: u64,
    pub refresh_token: String,
    #[serde(default)]
    pub xuid: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceCode {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

#[derive(Deserialize)]
struct MsToken {
    access_token: String,
    refresh_token: String,
}

#[derive(Deserialize)]
struct MsError {
    error: String,
    #[serde(default)]
    error_description: String,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn start_device_code(client_id: &str) -> Result<DeviceCode> {
    let resp =
        client().post(format!("{MS_BASE}/devicecode")).form(&[("client_id", client_id), ("scope", SCOPE)]).send()?;
    if !resp.status().is_success() {
        let e: MsError = resp.json().unwrap_or(MsError { error: "unknown".into(), error_description: String::new() });
        return Err(Error::Other(format!("Microsoft sign-in failed: {} {}", e.error, e.error_description)));
    }
    Ok(resp.json()?)
}

/// Where Microsoft sends the browser after sign-in. The Azure app needs this
/// redirect URI under "Mobile and desktop applications".
pub const REDIRECT_URI: &str = "https://login.microsoftonline.com/common/oauth2/nativeclient";

/// A sign-in page to show in a window (authorization code flow with PKCE).
#[derive(Debug, Clone)]
pub struct LoginRequest {
    pub url: String,
    verifier: String,
    state: String,
}

fn random_token(bytes: usize) -> String {
    use base64::Engine;
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("system random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// Build the Microsoft sign-in URL for a sign-in window.
pub fn begin_login(client_id: &str) -> LoginRequest {
    use base64::Engine;
    use sha2::Digest;
    let verifier = random_token(48);
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let state = random_token(16);
    let mut url = url::Url::parse(&format!("{MS_BASE}/authorize")).expect("valid url");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("scope", SCOPE)
        .append_pair("prompt", "select_account")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);
    LoginRequest { url: url.into(), verifier, state }
}

/// Finish sign-in with the URL the sign-in window was redirected to.
pub fn finish_login(client_id: &str, req: &LoginRequest, redirected: &str) -> Result<Account> {
    let url = url::Url::parse(redirected.trim()).map_err(|e| Error::Other(format!("Sign-in failed: {e}")))?;
    let q: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
    if let Some(e) = q.get("error") {
        let d = q.get("error_description").cloned().unwrap_or_default();
        return Err(Error::Other(format!("Microsoft sign-in failed: {e} {d}")));
    }
    if q.get("state") != Some(&req.state) {
        return Err(Error::Other("Sign-in failed: the reply didn't match the request. Try again.".into()));
    }
    let code = q.get("code").ok_or_else(|| Error::Other("Sign-in failed: no code in the reply.".into()))?;
    let resp = client()
        .post(format!("{MS_BASE}/token"))
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code.as_str()),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", req.verifier.as_str()),
            ("scope", SCOPE),
        ])
        .send()?;
    if !resp.status().is_success() {
        let e: MsError = resp.json().unwrap_or(MsError { error: "unknown".into(), error_description: String::new() });
        return Err(Error::Other(format!("Microsoft sign-in failed: {} {}", e.error, e.error_description)));
    }
    let t: MsToken = resp.json()?;
    minecraft_login(&t.access_token, t.refresh_token)
}

/// Wait until the user finishes signing in in their browser.
pub fn finish_device_code(client_id: &str, dc: &DeviceCode) -> Result<Account> {
    let deadline = now() + dc.expires_in;
    let mut interval = dc.interval.max(1);
    loop {
        std::thread::sleep(Duration::from_secs(interval));
        if now() > deadline {
            return Err(Error::Other("Sign-in timed out. Try again.".into()));
        }
        let resp = client()
            .post(format!("{MS_BASE}/token"))
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", dc.device_code.as_str()),
            ])
            .send()?;
        if resp.status().is_success() {
            let t: MsToken = resp.json()?;
            return minecraft_login(&t.access_token, t.refresh_token);
        }
        let e: MsError = resp.json()?;
        match e.error.as_str() {
            "authorization_pending" => continue,
            "slow_down" => interval += 5,
            _ => return Err(Error::Other(format!("Microsoft sign-in failed: {}", e.error_description))),
        }
    }
}

/// Refresh the Minecraft token if it's close to expiring.
pub fn refresh_if_needed(client_id: &str, acc: &Account) -> Result<Account> {
    if acc.expires_at > now() + 300 {
        return Ok(acc.clone());
    }
    let resp = client()
        .post(format!("{MS_BASE}/token"))
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", acc.refresh_token.as_str()),
            ("scope", SCOPE),
        ])
        .send()?;
    if !resp.status().is_success() {
        return Err(Error::Other("Your Microsoft sign-in expired. Sign in again in Settings.".into()));
    }
    let t: MsToken = resp.json()?;
    minecraft_login(&t.access_token, t.refresh_token)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XblResponse {
    token: String,
    display_claims: XblClaims,
}

#[derive(Deserialize)]
struct XblClaims {
    xui: Vec<Xui>,
}

#[derive(Deserialize)]
struct Xui {
    uhs: String,
    #[serde(default)]
    xid: Option<String>,
}

#[derive(Deserialize)]
struct McLogin {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct McProfile {
    id: String,
    name: String,
}

fn minecraft_login(ms_token: &str, refresh_token: String) -> Result<Account> {
    let xbl: XblResponse = client()
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_token}") },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()?
        .error_for_status()?
        .json()?;
    let resp = client()
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl.token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()?;
    if resp.status().as_u16() == 401 {
        let body: serde_json::Value = resp.json().unwrap_or_default();
        let msg = match body.get("XErr").and_then(|v| v.as_u64()) {
            Some(2148916233) => {
                "This Microsoft account has no Xbox profile. Sign in once at minecraft.net to create one."
            }
            Some(2148916238) => "This is a child account. An adult has to add it to a Microsoft family first.",
            _ => "Xbox Live refused the sign-in.",
        };
        return Err(Error::Other(msg.into()));
    }
    let xsts: XblResponse = resp.error_for_status()?.json()?;
    let uhs = xsts.display_claims.xui.first().map(|x| x.uhs.clone()).unwrap_or_default();
    let xuid = xsts.display_claims.xui.first().and_then(|x| x.xid.clone()).unwrap_or_default();

    let resp = client()
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({ "identityToken": format!("XBL3.0 x={uhs};{}", xsts.token) }))
        .send()?;
    if resp.status().as_u16() == 403 {
        return Err(Error::Other(
            "Minecraft didn't accept UniLoader's sign-in yet: Mojang still has to approve the app. Your Microsoft account is fine; try again later.".into(),
        ));
    }
    let mc: McLogin = resp.error_for_status()?.json()?;
    let resp =
        client().get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(&mc.access_token).send()?;
    if resp.status().as_u16() == 404 {
        return Err(Error::Other("This Microsoft account doesn't own Minecraft: Java Edition.".into()));
    }
    let profile: McProfile = resp.error_for_status()?.json()?;
    Ok(Account {
        name: profile.name,
        uuid: profile.id,
        access_token: mc.access_token,
        expires_at: now() + mc.expires_in,
        refresh_token,
        xuid,
    })
}

/// Signed-in accounts, kept in the UniLoader data folder.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Accounts {
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub active: Option<String>,
}

impl Accounts {
    fn path() -> PathBuf {
        crate::paths::data_dir().join("accounts.json")
    }
    pub fn load() -> Self {
        read_json(&Self::path()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<()> {
        std::fs::create_dir_all(crate::paths::data_dir()).ok();
        write_json(&Self::path(), self)
    }
    pub fn active(&self) -> Option<&Account> {
        let id = self.active.as_ref()?;
        self.accounts.iter().find(|a| &a.uuid == id)
    }
    pub fn upsert(&mut self, acc: Account) {
        self.active = Some(acc.uuid.clone());
        self.accounts.retain(|a| a.uuid != acc.uuid);
        self.accounts.push(acc);
    }
    pub fn remove(&mut self, uuid: &str) {
        self.accounts.retain(|a| a.uuid != uuid);
        if self.active.as_deref() == Some(uuid) {
            self.active = self.accounts.first().map(|a| a.uuid.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_url_has_pkce_and_state() {
        let r = begin_login("abc");
        let u = url::Url::parse(&r.url).unwrap();
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["client_id"], "abc");
        assert_eq!(q["redirect_uri"], REDIRECT_URI);
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["state"], r.state);
        let bad = format!("{REDIRECT_URI}?code=x&state=nope");
        assert!(finish_login("abc", &r, &bad).is_err());
        let denied = format!("{REDIRECT_URI}?error=access_denied&state={}", r.state);
        assert!(finish_login("abc", &r, &denied).unwrap_err().to_string().contains("access_denied"));
    }
}
