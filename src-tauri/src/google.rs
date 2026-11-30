//! Google sign-in (OAuth 2.0 for installed apps: system browser + loopback redirect + PKCE)
//! and adding events to the user's Google Calendar.

use crate::sources::Event;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration, Utc};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// OAuth client of type "Desktop app", baked in at build time (see README).
pub const CLIENT_ID: Option<&str> = option_env!("GOOGLE_CLIENT_ID");
const CLIENT_SECRET: Option<&str> = option_env!("GOOGLE_CLIENT_SECRET");
const SCOPES: &str = "openid email profile https://www.googleapis.com/auth/calendar.events";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

#[derive(Serialize, Deserialize, Clone)]
pub struct Session {
    pub name: String,
    pub email: String,
    pub picture: Option<String>,
    access_token: String,
    refresh_token: Option<String>,
    expires_at: i64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
}

fn random(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

fn with_client<'a>(form: &mut Vec<(&'a str, &'a str)>) -> Result<(), String> {
    form.push(("client_id", CLIENT_ID.ok_or("Google sign-in is not configured (GOOGLE_CLIENT_ID)")?));
    if let Some(secret) = CLIENT_SECRET {
        form.push(("client_secret", secret));
    }
    Ok(())
}

async fn token_request(client: &Client, mut form: Vec<(&str, &str)>) -> Result<TokenResponse, String> {
    with_client(&mut form)?;
    let res = client.post(TOKEN_URL).form(&form).send().await.map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("Google token request failed: {}", res.text().await.unwrap_or_default()));
    }
    res.json().await.map_err(|e| e.to_string())
}

/// Opens Google's consent page via `open_browser` and waits (max 5 min) for the redirect.
pub async fn sign_in(client: &Client, serbian: bool, open_browser: impl FnOnce(&str) -> Result<(), String>) -> Result<Session, String> {
    let client_id = CLIENT_ID.ok_or("Google sign-in is not configured (GOOGLE_CLIENT_ID)")?;
    let verifier = random(32)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random(16)?;
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());

    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPES)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    open_browser(url.as_str())?;

    let code = tokio::time::timeout(std::time::Duration::from_secs(300), wait_for_code(&listener, &state, serbian))
        .await
        .map_err(|_| "Sign-in timed out".to_string())??;
    let tok = token_request(
        client,
        vec![("grant_type", "authorization_code"), ("code", &code), ("code_verifier", &verifier), ("redirect_uri", &redirect)],
    )
    .await?;
    let info: Value = client
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .bearer_auth(&tok.access_token)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(Session {
        name: info["name"].as_str().unwrap_or_default().into(),
        email: info["email"].as_str().unwrap_or_default().into(),
        picture: info["picture"].as_str().map(String::from),
        access_token: tok.access_token,
        refresh_token: tok.refresh_token,
        expires_at: Utc::now().timestamp() + tok.expires_in,
    })
}

async fn wait_for_code(listener: &TcpListener, state: &str, serbian: bool) -> Result<String, String> {
    loop {
        let (mut sock, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 8192];
        let n = sock.read(&mut buf).await.unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req.split_whitespace().nth(1).unwrap_or("/");
        let query: HashMap<String, String> = Url::parse(&format!("http://localhost{path}"))
            .map(|u| u.query_pairs().into_owned().collect())
            .unwrap_or_default();
        if query.is_empty() {
            // e.g. /favicon.ico
            let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
            continue;
        }
        let result = match (query.get("state"), query.get("code"), query.get("error")) {
            (Some(s), Some(code), None) if s == state => Ok(code.clone()),
            (_, _, Some(err)) => Err(format!("Google sign-in was cancelled ({err})")),
            _ => Err("Sign-in response did not match this request".to_string()),
        };
        let msg = match (result.is_ok(), serbian) {
            (true, false) => "You're signed in. You can close this tab and return to G-Adventures.",
            (false, false) => "Sign-in failed. Return to G-Adventures and try again.",
            (true, true) => "Prijavljeni ste. Možete da zatvorite ovu karticu i vratite se u G-Adventures.",
            (false, true) => "Prijava nije uspela. Vratite se u G-Adventures i pokušajte ponovo.",
        };
        let body = format!(
            "<!doctype html><meta charset=utf-8><body style=\"font-family:system-ui;background:#eef2e6;color:#1d3527;display:grid;place-items:center;height:90vh\"><h2>{msg}</h2>"
        );
        let _ = sock
            .write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes())
            .await;
        return result;
    }
}

/// A valid access token, refreshing it when it is about to expire. Updates `session` in place.
async fn access_token(client: &Client, session: &mut Session) -> Result<String, String> {
    if Utc::now().timestamp() < session.expires_at - 60 {
        return Ok(session.access_token.clone());
    }
    let refresh = session.refresh_token.clone().ok_or("Session expired — please sign in again")?;
    let tok = token_request(client, vec![("grant_type", "refresh_token"), ("refresh_token", &refresh)]).await?;
    session.access_token = tok.access_token;
    session.expires_at = Utc::now().timestamp() + tok.expires_in;
    Ok(session.access_token.clone())
}

/// Adds the event as an all-day entry to the primary calendar. Returns the event's web link.
pub async fn add_to_calendar(client: &Client, session: &mut Session, e: &Event) -> Result<String, String> {
    let token = access_token(client, session).await?;
    let mut description = String::new();
    if let Some(t) = &e.time {
        description += &format!("Start: {t}\n");
    }
    for line in [e.organizer.as_deref(), e.price.as_deref(), Some(e.source.as_str()), Some(e.url.as_str())].into_iter().flatten() {
        description += &format!("{line}\n");
    }
    let body = json!({
        "summary": e.title,
        "location": e.place,
        "description": description,
        "start": { "date": e.start.to_string() },
        // all-day end dates are exclusive
        "end": { "date": (e.end + Duration::days(1)).to_string() },
        "source": { "title": e.source, "url": e.url },
    });
    let res = client
        .post("https://www.googleapis.com/calendar/v3/calendars/primary/events")
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("Google Calendar refused the event: {}", res.text().await.unwrap_or_default()));
    }
    let v: Value = res.json().await.map_err(|e| e.to_string())?;
    Ok(v["htmlLink"].as_str().unwrap_or("https://calendar.google.com").into())
}

/// Revokes the grant at Google; failures are ignored because the local session is dropped anyway.
pub async fn sign_out(client: &Client, session: &Session) {
    let token = session.refresh_token.as_ref().unwrap_or(&session.access_token);
    let _ = client.post("https://oauth2.googleapis.com/revoke").form(&[("token", token)]).send().await;
}
