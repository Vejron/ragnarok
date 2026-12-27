//! Signing in with Google, and the statistics kept for players who do (ACCOUNTS.md).
//!
//! Google is asked once, when a player signs in on the settings page: the server checks Google's ID
//! token and answers with a session token of its own, signed with a secret kept in the data
//! directory. Joining only checks that token, one HMAC, and reads the player's statistics file before
//! the game hears of them. Saving goes to a task of its own, so the game loop never waits on the disk.

use aws_lc_rs::{hmac, signature};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use crate::game::Command;
use salvo::prelude::*;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

/// How long a session token lasts before the player has to sign in again, seconds (90 days).
pub const SESSION_SECONDS: u64 = 90 * 24 * 3600;

/// Where Google publishes the keys its ID tokens are signed with.
const GOOGLE_KEYS: &str = "https://www.googleapis.com/oauth2/v3/certs";

/// How long Google's keys are kept when its answer does not say, and the shortest wait before asking
/// again for a key it did not list.
const KEYS_KEPT: Duration = Duration::from_secs(3600);
const KEYS_RETRY: Duration = Duration::from_secs(60);

/// How far a clock may be off when an ID token's expiry is checked, seconds.
const CLOCK_SLACK: u64 = 60;

/// What a signed-in player has done, kept across sessions in `<data>/stats/<account>.json`. A count that a
/// file does not have yet is none so far: unlike the rest of the game's files, this one cannot be made again.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Stats {
    /// Kills by what was killed: `player`, `bot`, `police`, `medic`, `civilian`, `zombie` or `animal`.
    pub kills: BTreeMap<String, u32>,
    /// Vehicles destroyed, by their kind's name (`VehicleDef::name`).
    pub vehicles: BTreeMap<String, u32>,
    /// Kills by the weapon that made them, by its name (`mechanics::stats::weapon_name`).
    pub weapons: BTreeMap<String, u32>,
    /// Trees felled: shot, blown up, driven or punched down.
    pub trees: u32,
    pub deaths: u32,
    /// Kills by a round to the head.
    pub headshots: u32,
    /// Kills by running someone over.
    pub roadkills: u32,
    /// The most kills in one life.
    pub best_streak: u32,
    /// Battles they were in as it ended, and how many of them their side won.
    pub battles: u32,
    pub battles_won: u32,
    /// Merit earned in battles, all of it and the most in one, which their highest rank follows from (`shared::ranks`).
    pub merit: u32,
    pub best_merit: u32,
    /// Points and bases they were in as their side took them.
    pub points_taken: u32,
    /// How often another of their side has finished what they had hurt.
    pub assists: u32,
    /// Time spent in the game, seconds.
    pub play_seconds: u64,
    /// When the account first and last played, Unix seconds.
    pub first_seen: u64,
    pub last_seen: u64,
}

/// One account's statistics to write down.
pub type Save = (String, Stats);

/// The current time, Unix seconds.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// An account id: the hex SHA-256 of Google's `sub`, so no Google id or address is kept.
pub fn account_of(sub: &str) -> String {
    Sha256::digest(sub.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Whether `id` looks like an account id, and so is safe to use as a file name.
fn plain_account(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

/// One of Google's signing keys, as its key list gives it.
#[derive(Deserialize, Clone, Debug)]
pub struct Jwk {
    pub kid: String,
    /// The modulus and exponent, base64url.
    pub n: String,
    pub e: String,
}

#[derive(Deserialize)]
struct JwkSet {
    keys: Vec<Jwk>,
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    kid: String,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    exp: u64,
    sub: String,
}

/// Why an ID token was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Malformed,
    UnknownKey,
    BadSignature,
    WrongAudience,
    WrongIssuer,
    Expired,
}

/// The Google `sub` of ID token `jwt`, if it is signed with one of `keys` (RS256), meant for
/// `client_id`, issued by Google and not expired at `now` (Unix seconds).
pub fn check_id_token(jwt: &str, keys: &[Jwk], client_id: &str, now: u64) -> Result<String, Refused> {
    let mut parts = jwt.split('.');
    let (Some(head), Some(body), Some(sig), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return Err(Refused::Malformed) };
    let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).map_err(|_| Refused::Malformed);
    let header: Header = serde_json::from_slice(&decode(head)?).map_err(|_| Refused::Malformed)?;
    if header.alg != "RS256" {
        return Err(Refused::Malformed);
    }
    let key = keys.iter().find(|key| key.kid == header.kid).ok_or(Refused::UnknownKey)?;
    let public = signature::RsaPublicKeyComponents { n: decode(&key.n)?, e: decode(&key.e)? };
    let signed = &jwt[..head.len() + 1 + body.len()];
    public.verify(&signature::RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &decode(sig)?).map_err(|_| Refused::BadSignature)?;
    let claims: Claims = serde_json::from_slice(&decode(body)?).map_err(|_| Refused::Malformed)?;
    if claims.aud != client_id {
        return Err(Refused::WrongAudience);
    }
    if !matches!(claims.iss.as_str(), "accounts.google.com" | "https://accounts.google.com") {
        return Err(Refused::WrongIssuer);
    }
    if claims.exp + CLOCK_SLACK < now {
        return Err(Refused::Expired);
    }
    if claims.sub.is_empty() {
        return Err(Refused::Malformed);
    }
    Ok(claims.sub)
}

/// Google's keys, and when they were fetched and how long they are good for.
struct Keys {
    keys: Vec<Jwk>,
    fetched: Instant,
    kept: Duration,
}

/// Sign-in and the statistics store, shared by the HTTP handlers and the sessions.
pub struct Accounts {
    /// The OAuth web client id the settings page signs in with; `None` turns sign-in off.
    pub client_id: Option<String>,
    secret: hmac::Key,
    dir: PathBuf,
    keys: Mutex<Option<Keys>>,
    http: reqwest::Client,
}

impl Accounts {
    /// Accounts kept in `dir`, its secret made there on the first start.
    pub fn open(dir: &Path, client_id: Option<String>) -> anyhow::Result<Self> {
        std::fs::create_dir_all(dir.join("stats"))?;
        let path = dir.join("secret");
        let secret = match std::fs::read(&path) {
            Ok(bytes) if bytes.len() == 32 => bytes,
            _ => {
                let mut bytes = vec![0u8; 32];
                aws_lc_rs::rand::fill(&mut bytes).map_err(|_| anyhow::anyhow!("no randomness for the session secret"))?;
                std::fs::write(&path, &bytes)?;
                bytes
            }
        };
        Ok(Self { client_id, secret: hmac::Key::new(hmac::HMAC_SHA256, &secret), dir: dir.to_path_buf(), keys: Mutex::new(None), http: reqwest::Client::new() })
    }

    /// A session token for `account`, good until `expires` (Unix seconds): `<account>.<expires>.<hmac>`.
    pub fn token(&self, account: &str, expires: u64) -> String {
        let signed = format!("{account}.{expires}");
        let tag = hmac::sign(&self.secret, signed.as_bytes());
        format!("{signed}.{}", URL_SAFE_NO_PAD.encode(tag.as_ref()))
    }

    /// The account session token `token` names, if this server signed it and it has not expired at `now`.
    pub fn check(&self, token: &str, now: u64) -> Option<String> {
        let (signed, tag) = token.rsplit_once('.')?;
        let (account, expires) = signed.split_once('.')?;
        let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
        hmac::verify(&self.secret, signed.as_bytes(), &tag).ok()?;
        (plain_account(account) && expires.parse::<u64>().ok()? > now).then(|| account.to_string())
    }

    /// Google's signing keys, fetched again once they are old or when `kid` is not among them.
    async fn google_keys(&self, kid: &str) -> anyhow::Result<Vec<Jwk>> {
        {
            let held = self.keys.lock().expect("keys lock");
            if let Some(held) = held.as_ref() {
                let age = held.fetched.elapsed();
                let knows = held.keys.iter().any(|key| key.kid == kid);
                if age < held.kept && (knows || age < KEYS_RETRY) {
                    return Ok(held.keys.clone());
                }
            }
        }
        let response = self.http.get(GOOGLE_KEYS).send().await?.error_for_status()?;
        let kept = response
            .headers()
            .get(reqwest::header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(',').find_map(|part| part.trim().strip_prefix("max-age=")?.parse::<u64>().ok()))
            .map_or(KEYS_KEPT, Duration::from_secs);
        let set: JwkSet = response.json().await?;
        *self.keys.lock().expect("keys lock") = Some(Keys { keys: set.keys.clone(), fetched: Instant::now(), kept });
        Ok(set.keys)
    }

    /// Signs in with Google ID token `jwt`: a session token for its account, or why not.
    pub async fn sign_in(&self, jwt: &str) -> anyhow::Result<String> {
        let client_id = self.client_id.as_deref().ok_or_else(|| anyhow::anyhow!("sign-in is off"))?;
        let head = jwt.split('.').next().unwrap_or_default();
        let kid = URL_SAFE_NO_PAD.decode(head).ok().and_then(|bytes| serde_json::from_slice::<Header>(&bytes).ok()).map(|header| header.kid).unwrap_or_default();
        let keys = self.google_keys(&kid).await?;
        let sub = check_id_token(jwt, &keys, client_id, now()).map_err(|refused| anyhow::anyhow!("ID token refused: {refused:?}"))?;
        let account = account_of(&sub);
        tracing::info!(account = &account[..8], "signed in");
        Ok(self.token(&account, now() + SESSION_SECONDS))
    }

    fn path(&self, account: &str) -> PathBuf {
        stats_path(&self.dir, account)
    }

    /// `account`'s statistics as last written, or none yet.
    pub async fn load(&self, account: &str) -> Stats {
        match tokio::fs::read(self.path(account)).await {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                tracing::warn!(%error, account = &account[..8], "statistics file does not read; starting afresh");
                Stats::default()
            }),
            Err(_) => Stats::default(),
        }
    }

    /// Starts the task that writes statistics down, and gives what it is sent them by.
    pub fn writer(&self) -> mpsc::UnboundedSender<Save> {
        let (sender, mut saves) = mpsc::unbounded_channel::<Save>();
        let dir = self.dir.clone();
        tokio::spawn(async move {
            while let Some((account, stats)) = saves.recv().await {
                if let Err(error) = write(&dir, &account, &stats).await {
                    tracing::warn!(%error, account = &account[..8.min(account.len())], "statistics not saved");
                }
            }
        });
        sender
    }
}

fn stats_path(dir: &Path, account: &str) -> PathBuf {
    dir.join("stats").join(format!("{account}.json"))
}

/// Writes `account`'s statistics in `dir` whole or not at all: to a file beside it, then over it.
async fn write(dir: &Path, account: &str, stats: &Stats) -> anyhow::Result<()> {
    anyhow::ensure!(plain_account(account), "not an account id");
    let path = stats_path(dir, account);
    let fresh = path.with_extension("json.tmp");
    tokio::fs::write(&fresh, serde_json::to_vec(stats)?).await?;
    tokio::fs::rename(&fresh, &path).await?;
    Ok(())
}

/// The HTTP side of accounts, for the settings page: whether sign-in is on, signing in, and a
/// player's statistics.
pub fn routes(accounts: Arc<Accounts>, commands: mpsc::Sender<Command>) -> Router {
    Router::new()
        .push(Router::with_path("auth/config").get(Config { accounts: accounts.clone() }))
        .push(Router::with_path("auth/google").post(SignIn { accounts: accounts.clone() }))
        .push(Router::with_path("stats").get(Read { accounts, commands }))
}

/// `GET /auth/config`: `{ "clientId": … }`, or `{}` when sign-in is off.
struct Config {
    accounts: Arc<Accounts>,
}

#[handler]
impl Config {
    async fn handle(&self, res: &mut Response) {
        res.render(Json(serde_json::json!({ "clientId": self.accounts.client_id })));
    }
}

/// `POST /auth/google` with `{ "credential": <Google ID token> }`: `{ "token": <session token> }`.
struct SignIn {
    accounts: Arc<Accounts>,
}

#[derive(Deserialize)]
struct Credential {
    credential: String,
}

#[handler]
impl SignIn {
    async fn handle(&self, req: &mut Request, res: &mut Response) {
        let Ok(body) = req.parse_json::<Credential>().await else {
            res.status_code(StatusCode::BAD_REQUEST);
            return;
        };
        match self.accounts.sign_in(&body.credential).await {
            Ok(token) => res.render(Json(serde_json::json!({ "token": token }))),
            Err(error) => {
                tracing::info!(%error, "sign-in refused");
                res.status_code(StatusCode::UNAUTHORIZED);
            }
        }
    }
}

/// `GET /stats` with `Authorization: Bearer <session token>`: the account's statistics, as they stand
/// in the game if the player is in it, else as last written down.
struct Read {
    accounts: Arc<Accounts>,
    commands: mpsc::Sender<Command>,
}

#[handler]
impl Read {
    async fn handle(&self, req: &mut Request, res: &mut Response) {
        let token = req.headers().get("authorization").and_then(|value| value.to_str().ok()).and_then(|value| value.strip_prefix("Bearer "));
        let Some(account) = token.and_then(|token| self.accounts.check(token, now())) else {
            res.status_code(StatusCode::UNAUTHORIZED);
            return;
        };
        let (reply, live) = oneshot::channel();
        let playing = match self.commands.send(Command::Stats { account: account.clone(), reply }).await {
            Ok(()) => live.await.ok().flatten(),
            Err(_) => None,
        };
        let stats = match playing {
            Some(stats) => stats,
            None => self.accounts.load(&account).await,
        };
        res.add_header(salvo::http::header::CACHE_CONTROL, "no-store", true).ok();
        res.render(Json(stats));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::rsa::{KeyPair, KeySize, PublicKeyComponents};
    use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ragnarok-accounts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn account() -> String {
        account_of("1234567890")
    }

    #[test]
    fn a_session_token_names_its_account_until_it_expires() {
        let accounts = Accounts::open(&scratch("token"), None).unwrap();
        let token = accounts.token(&account(), 1000);
        assert_eq!(accounts.check(&token, 999), Some(account()));
        assert_eq!(accounts.check(&token, 1000), None, "expired");
    }

    #[test]
    fn a_session_token_changed_or_signed_elsewhere_is_refused() {
        let accounts = Accounts::open(&scratch("tamper"), None).unwrap();
        let token = accounts.token(&account(), 1000);
        let later = token.replacen(".1000.", ".9999.", 1);
        assert_eq!(accounts.check(&later, 0), None);
        let other = Accounts::open(&scratch("tamper-other"), None).unwrap();
        assert_eq!(other.check(&token, 0), None);
        assert_eq!(accounts.check("nonsense", 0), None);
    }

    #[test]
    fn the_secret_is_kept_across_restarts() {
        let dir = scratch("restart");
        let token = Accounts::open(&dir, None).unwrap().token(&account(), 1000);
        assert_eq!(Accounts::open(&dir, None).unwrap().check(&token, 0), Some(account()));
    }

    /// An ID token for `claims`, signed with `pair` as key `kid`.
    fn id_token(pair: &KeyPair, kid: &str, claims: serde_json::Value) -> String {
        let head = URL_SAFE_NO_PAD.encode(serde_json::json!({ "alg": "RS256", "kid": kid }).to_string());
        let body = URL_SAFE_NO_PAD.encode(claims.to_string());
        let signed = format!("{head}.{body}");
        let mut sig = vec![0u8; pair.public_modulus_len()];
        pair.sign(&RSA_PKCS1_SHA256, &aws_lc_rs::rand::SystemRandom::new(), signed.as_bytes(), &mut sig).unwrap();
        format!("{signed}.{}", URL_SAFE_NO_PAD.encode(sig))
    }

    fn jwk(pair: &KeyPair, kid: &str) -> Jwk {
        let parts: PublicKeyComponents<Vec<u8>> = pair.public_key().into();
        Jwk { kid: kid.into(), n: URL_SAFE_NO_PAD.encode(parts.n), e: URL_SAFE_NO_PAD.encode(parts.e) }
    }

    #[test]
    fn a_google_id_token_is_checked_for_its_signature_audience_issuer_and_expiry() {
        let pair = KeyPair::generate(KeySize::Rsa2048).unwrap();
        let keys = [jwk(&pair, "k1")];
        let claims = |aud: &str, iss: &str, exp: u64| serde_json::json!({ "aud": aud, "iss": iss, "exp": exp, "sub": "1234567890" });
        let good = id_token(&pair, "k1", claims("ours", "https://accounts.google.com", 2000));
        assert_eq!(check_id_token(&good, &keys, "ours", 1000), Ok("1234567890".into()));
        assert_eq!(check_id_token(&good, &keys, "theirs", 1000), Err(Refused::WrongAudience));
        assert_eq!(check_id_token(&good, &keys, "ours", 3000), Err(Refused::Expired));
        let wrong_issuer = id_token(&pair, "k1", claims("ours", "https://evil.example", 2000));
        assert_eq!(check_id_token(&wrong_issuer, &keys, "ours", 1000), Err(Refused::WrongIssuer));
        let unknown = id_token(&pair, "k2", claims("ours", "accounts.google.com", 2000));
        assert_eq!(check_id_token(&unknown, &keys, "ours", 1000), Err(Refused::UnknownKey));
        let forger = KeyPair::generate(KeySize::Rsa2048).unwrap();
        let forged = id_token(&forger, "k1", claims("ours", "accounts.google.com", 2000));
        assert_eq!(check_id_token(&forged, &keys, "ours", 1000), Err(Refused::BadSignature));
    }

    #[tokio::test]
    async fn a_file_from_before_a_count_was_kept_still_has_the_others() {
        let dir = scratch("older");
        let accounts = Accounts::open(&dir, None).unwrap();
        tokio::fs::write(stats_path(&dir, &account()), r#"{"kills":{"bot":7},"deaths":3}"#).await.unwrap();
        let stats = accounts.load(&account()).await;
        assert_eq!((stats.kills["bot"], stats.deaths, stats.battles), (7, 3, 0));
    }

    #[tokio::test]
    async fn statistics_written_down_read_back_the_same() {
        let dir = scratch("store");
        let accounts = Accounts::open(&dir, None).unwrap();
        assert_eq!(accounts.load(&account()).await, Stats::default());
        let mut stats = Stats { deaths: 3, ..Default::default() };
        stats.kills.insert("bot".into(), 7);
        write(&dir, &account(), &stats).await.unwrap();
        assert_eq!(accounts.load(&account()).await, stats);
        assert!(write(&dir, "../escape", &stats).await.is_err(), "only account ids name files");
    }
}
