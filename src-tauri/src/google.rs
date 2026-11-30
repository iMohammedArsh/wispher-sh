//! Google sign-in on the desktop: the system browser, PKCE, and a one-time listener on
//! this computer that receives the redirect. The code is swapped by the account server,
//! so no client secret ships in the app.

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use tauri::Url;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::error::{AppError, AppResult};

const AUTHORIZE: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const WAIT: Duration = Duration::from_secs(300);

pub struct Redirect {
    pub code: String,
    pub verifier: String,
    pub redirect_uri: String,
}

fn failed(message: impl Into<String>) -> AppError {
    AppError::Other(message.into())
}

fn random() -> AppResult<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| failed(format!("no random numbers: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn authorize_url(client_id: &str, redirect_uri: &str, state: &str, verifier: &str) -> AppResult<String> {
    let url = Url::parse_with_params(
        AUTHORIZE,
        [
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("code_challenge", &challenge(verifier)),
            ("code_challenge_method", "S256"),
            ("state", state),
            ("prompt", "select_account"),
        ],
    )
    .map_err(|e| failed(e.to_string()))?;
    Ok(url.into())
}

/// What a request to the listener means: `None` for anything that isn't our redirect
/// (a favicon, or another program guessing), which leaves the listener waiting.
fn read_redirect(request: &str, state: &str) -> Option<Result<String, String>> {
    let target = request.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(target).ok()?;
    let value = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    if value("state")? != state {
        return None;
    }
    Some(match value("code") {
        Some(code) => Ok(code),
        None => Err("Google sign-in was cancelled.".into()),
    })
}

async fn request_head(stream: &mut TcpStream) -> Option<String> {
    let mut data = Vec::new();
    let mut buffer = [0u8; 1024];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") && data.len() < 16 * 1024 {
        let n = stream.read(&mut buffer).await.ok()?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buffer[..n]);
    }
    Some(String::from_utf8_lossy(&data).into_owned())
}

async fn reply(stream: &mut TcpStream, status: &str, message: &str) {
    let body = format!("<!doctype html><meta charset=\"utf-8\"><title>Hams</title><body style=\"font:16px system-ui;text-align:center;margin-top:20vh\"><p>{message}</p>");
    let response = format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn receive(listener: TcpListener, state: &str) -> AppResult<String> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        // One slow connection can't hold up the real redirect for long.
        let Ok(Some(request)) = tokio::time::timeout(Duration::from_secs(5), request_head(&mut stream)).await else { continue };
        match read_redirect(&request, state) {
            None => reply(&mut stream, "404 Not Found", "Nothing here.").await,
            Some(Ok(code)) => {
                reply(&mut stream, "200 OK", "You can close this tab and go back to Hams.").await;
                return Ok(code);
            }
            Some(Err(message)) => {
                reply(&mut stream, "200 OK", "Sign-in was cancelled. You can close this tab.").await;
                return Err(failed(message));
            }
        }
    }
}

/// Opens the browser (through `open`) and waits for Google to send the user back.
pub async fn authorize(client_id: &str, open: impl FnOnce(&str)) -> AppResult<Redirect> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let redirect_uri = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let (state, verifier) = (random()?, random()?);
    open(&authorize_url(client_id, &redirect_uri, &state, &verifier)?);
    let code = tokio::time::timeout(WAIT, receive(listener, &state))
        .await
        .map_err(|_| failed("Google sign-in took too long. Try again."))??;
    Ok(Redirect { code, verifier, redirect_uri })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_matches_the_pkce_example() {
        // RFC 7636, appendix B.
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn only_a_redirect_with_our_state_counts() {
        assert_eq!(read_redirect("GET /favicon.ico HTTP/1.1", "s"), None);
        assert_eq!(read_redirect("GET /?code=evil&state=other HTTP/1.1", "s"), None);
        assert_eq!(read_redirect("GET /?state=s&code=4%2Fabc HTTP/1.1", "s"), Some(Ok("4/abc".into())));
        assert!(matches!(read_redirect("GET /?error=access_denied&state=s HTTP/1.1", "s"), Some(Err(_))));
    }

    #[tokio::test]
    async fn the_browser_redirect_comes_back_with_the_code() {
        let mut browser = None;
        let result = authorize("client", |url| {
            let url = Url::parse(url).unwrap();
            let get = |name: &str| url.query_pairs().find(|(k, _)| k == name).unwrap().1.into_owned();
            assert_eq!(get("code_challenge_method"), "S256");
            let address = get("redirect_uri").trim_start_matches("http://").to_string();
            let state = get("state");
            browser = Some(tokio::spawn(async move {
                for target in ["/favicon.ico".to_string(), format!("/?code=abc&state={state}")] {
                    let mut stream = TcpStream::connect(&address).await.unwrap();
                    stream.write_all(format!("GET {target} HTTP/1.1\r\nhost: x\r\n\r\n").as_bytes()).await.unwrap();
                    let mut answer = String::new();
                    stream.read_to_string(&mut answer).await.unwrap();
                }
            }));
        })
        .await
        .unwrap();
        assert_eq!(result.code, "abc");
        assert!(result.redirect_uri.starts_with("http://127.0.0.1:"));
        browser.unwrap().await.unwrap();
    }
}
