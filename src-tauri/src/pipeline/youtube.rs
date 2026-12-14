//! YouTube captions, ported from youtube-transcript-api 1.2.6 (`_transcripts.py`):
//! watch page → INNERTUBE_API_KEY → `youtubei/v1/player` as the ANDROID client → caption track XML.
//! When YouTube changes something, compare against that library's latest release first.

use regex::Regex;
use serde_json::Value;
use std::sync::{Arc, OnceLock};

use super::{Error, Result};

const WATCH_URL: &str = "https://www.youtube.com/watch?v=";
const INNERTUBE_API_URL: &str = "https://www.youtube.com/youtubei/v1/player?key=";
const CLIENT_NAME: &str = "ANDROID";
const CLIENT_VERSION: &str = "20.10.38";
const CONSENT_FORM: &str = "action=\"https://consent.youtube.com/s\"";

/// Preference order, same as the Python prototype: Spanish first, English as a last resort.
pub const LANGUAGES: &[&str] = &["es", "es-419", "es-MX", "es-ES", "en"];

#[derive(Debug, Clone)]
pub struct Transcript {
    pub video_id: String,
    pub title: String,
    pub language: String,
    pub generated: bool,
    /// All caption snippets joined with single spaces.
    pub text: String,
}

pub fn video_id(url: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?:v=|youtu\.be/|shorts/|live/|embed/)([\w-]{11})").unwrap());
    let url = url.trim();
    if let Some(c) = re.captures(url) {
        return Some(c[1].to_string());
    }
    // a bare 11-character id also works
    let bare = Regex::new(r"^[\w-]{11}$").unwrap();
    bare.is_match(url).then(|| url.to_string())
}

pub fn client() -> Result<(reqwest::Client, Arc<reqwest::cookie::Jar>)> {
    let jar = Arc::new(reqwest::cookie::Jar::default());
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::ACCEPT_LANGUAGE, "en-US".parse().unwrap());
    let c = reqwest::Client::builder()
        .cookie_provider(jar.clone())
        .default_headers(headers)
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    Ok((c, jar))
}

pub async fn fetch(url: &str) -> Result<Transcript> {
    let id = video_id(url).ok_or(Error::InvalidLink)?;
    let (http, jar) = client()?;

    let html = fetch_video_html(&http, &jar, &id).await?;
    let api_key = extract_api_key(&html)?;
    let player: Value = http
        .post(format!("{INNERTUBE_API_URL}{api_key}"))
        .json(&serde_json::json!({
            "context": { "client": { "clientName": CLIENT_NAME, "clientVersion": CLIENT_VERSION } },
            "videoId": id,
        }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_playable(&player)?;
    let tracks = player
        .pointer("/captions/playerCaptionsTracklistRenderer/captionTracks")
        .and_then(Value::as_array)
        .ok_or(Error::NoCaptions)?;
    let track = pick_track(tracks).ok_or(Error::NoCaptions)?;
    if track.base_url.contains("&exp=xpe") {
        // youtube-transcript-api raises PoTokenRequired here; nothing we can do without a browser.
        return Err(Error::Blocked);
    }
    let xml = http.get(&track.base_url).send().await?.error_for_status()?.text().await?;
    let text = parse_caption_xml(&xml)?.join(" ").replace('\n', " ");
    if text.trim().is_empty() {
        return Err(Error::NoCaptions);
    }
    let title = oembed_title(&http, &id).await.unwrap_or_else(|| id.clone());
    Ok(Transcript { video_id: id, title, language: track.language, generated: track.generated, text })
}

async fn fetch_html(http: &reqwest::Client, id: &str) -> Result<String> {
    let body = http.get(format!("{WATCH_URL}{id}")).send().await?.error_for_status()?.text().await?;
    Ok(html_escape::decode_html_entities(&body).into_owned())
}

async fn fetch_video_html(http: &reqwest::Client, jar: &reqwest::cookie::Jar, id: &str) -> Result<String> {
    let html = fetch_html(http, id).await?;
    if !html.contains(CONSENT_FORM) {
        return Ok(html);
    }
    let v = Regex::new(r#"name="v" value="(.*?)""#)
        .unwrap()
        .captures(&html)
        .map(|c| c[1].to_string())
        .ok_or(Error::Blocked)?;
    let yt: reqwest::Url = "https://www.youtube.com".parse().unwrap();
    jar.add_cookie_str(&format!("CONSENT=YES+{v}; Domain=.youtube.com; Path=/"), &yt);
    let html = fetch_html(http, id).await?;
    if html.contains(CONSENT_FORM) {
        return Err(Error::Blocked);
    }
    Ok(html)
}

fn extract_api_key(html: &str) -> Result<String> {
    let re = Regex::new(r#""INNERTUBE_API_KEY":\s*"([a-zA-Z0-9_-]+)""#).unwrap();
    if let Some(c) = re.captures(html) {
        return Ok(c[1].to_string());
    }
    if html.contains("class=\"g-recaptcha\"") {
        return Err(Error::Blocked);
    }
    Err(Error::Other("YouTube cambió su página y no se pudo leer. Hay que actualizar el programa.".into()))
}

fn assert_playable(player: &Value) -> Result<()> {
    let Some(ps) = player.get("playabilityStatus") else { return Ok(()) };
    let status = ps.get("status").and_then(Value::as_str);
    let reason = ps.get("reason").and_then(Value::as_str).unwrap_or("");
    match status {
        None | Some("OK") => Ok(()),
        Some("LOGIN_REQUIRED") if reason == "Sign in to confirm you’re not a bot" => Err(Error::Blocked),
        Some("LOGIN_REQUIRED") if reason.contains("age") => {
            Err(Error::Unavailable("tiene restricción de edad".into()))
        }
        Some("ERROR") if reason == "This video is unavailable" => {
            Err(Error::Unavailable("el video no existe o es privado".into()))
        }
        Some(_) => Err(Error::Unavailable(if reason.is_empty() { "no se puede reproducir".into() } else { reason.into() })),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Track {
    base_url: String,
    language: String,
    generated: bool,
}

fn tracks_of(tracks: &[Value]) -> Vec<Track> {
    tracks
        .iter()
        .filter_map(|t| {
            Some(Track {
                base_url: t.get("baseUrl")?.as_str()?.replace("&fmt=srv3", ""),
                language: t.get("languageCode")?.as_str()?.to_string(),
                generated: t.get("kind").and_then(Value::as_str) == Some("asr"),
            })
        })
        .collect()
}

/// Manual Spanish first; then, language by language, manual before generated (Python's
/// `find_transcript`); then whatever exists.
fn pick_track(tracks: &[Value]) -> Option<Track> {
    let all = tracks_of(tracks);
    let manual_es = LANGUAGES[..4]
        .iter()
        .find_map(|l| all.iter().find(|t| !t.generated && t.language == *l));
    if let Some(t) = manual_es {
        return Some(t.clone());
    }
    for l in LANGUAGES {
        for generated in [false, true] {
            if let Some(t) = all.iter().find(|t| t.generated == generated && t.language == *l) {
                return Some(t.clone());
            }
        }
    }
    all.into_iter().next()
}

/// `<transcript><text start dur>…</text>…</transcript>` → snippet texts, double-unescaped and
/// stripped of tags exactly like the Python parser.
fn parse_caption_xml(xml: &str) -> Result<Vec<String>> {
    use quick_xml::events::Event;
    let tag = Regex::new(r"<[^>]*>").unwrap();
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut out = Vec::new();
    let mut in_text = false;
    let mut current = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == b"text" => {
                in_text = true;
                current.clear();
            }
            Ok(Event::Text(t)) if in_text => {
                let raw = String::from_utf8_lossy(t.as_ref()).into_owned();
                current.push_str(&html_escape::decode_html_entities(&raw));
            }
            Ok(Event::GeneralRef(r)) if in_text => {
                let entity = format!("&{};", String::from_utf8_lossy(r.as_ref()));
                current.push_str(&html_escape::decode_html_entities(&entity));
            }
            Ok(Event::CData(t)) if in_text => current.push_str(&String::from_utf8_lossy(t.as_ref())),
            Ok(Event::End(e)) if e.name().as_ref() == b"text" => {
                in_text = false;
                if !current.is_empty() {
                    // XML unescape happened above; Python then runs html.unescape again
                    let twice = html_escape::decode_html_entities(&current).into_owned();
                    out.push(tag.replace_all(&twice, "").into_owned());
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::other(format!("subtítulos ilegibles: {e}"))),
            _ => {}
        }
    }
    Ok(out)
}

async fn oembed_title(http: &reqwest::Client, id: &str) -> Option<String> {
    let url = format!("https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v={id}&format=json");
    let v: Value = http.get(url).send().await.ok()?.json().await.ok()?;
    v.get("title")?.as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_from_links() {
        for (url, id) in [
            ("https://www.youtube.com/watch?v=XRmUMJJrAik", "XRmUMJJrAik"),
            ("https://youtube.com/watch?v=XRmUMJJrAik&t=120s", "XRmUMJJrAik"),
            ("https://youtu.be/XRmUMJJrAik?si=abc", "XRmUMJJrAik"),
            ("https://www.youtube.com/shorts/XRmUMJJrAik", "XRmUMJJrAik"),
            ("https://www.youtube.com/live/XRmUMJJrAik?feature=share", "XRmUMJJrAik"),
            ("  XRmUMJJrAik ", "XRmUMJJrAik"),
        ] {
            assert_eq!(video_id(url).as_deref(), Some(id), "{url}");
        }
        assert_eq!(video_id("https://example.com/hola"), None);
        assert_eq!(video_id(""), None);
    }

    #[test]
    fn parses_caption_xml() {
        let xml = r#"<?xml version="1.0" encoding="utf-8" ?><transcript><text start="0.4" dur="5.9">hace poco &amp;#39;hermanos&amp;#39;</text><text start="4" dur="1"></text><text start="6" dur="2">&lt;b&gt;mi&lt;/b&gt; fe
fue</text></transcript>"#;
        let snippets = parse_caption_xml(xml).unwrap();
        assert_eq!(snippets, vec!["hace poco 'hermanos'".to_string(), "mi fe\nfue".to_string()]);
    }

    #[test]
    fn picks_manual_spanish_then_generated() {
        let t = |lang: &str, asr: bool| {
            serde_json::json!({"baseUrl": format!("u-{lang}-{asr}&fmt=srv3"), "languageCode": lang, "kind": if asr {"asr"} else {""}})
        };
        let pick = |v: Vec<Value>| pick_track(&v).map(|t| (t.language, t.generated));
        assert_eq!(pick(vec![t("es", true), t("es-419", false)]), Some(("es-419".into(), false)));
        assert_eq!(pick(vec![t("en", false), t("es", true)]), Some(("es".into(), true)));
        assert_eq!(pick(vec![t("fr", false)]), Some(("fr".into(), false)));
        assert_eq!(pick_track(&[t("es", true)]).unwrap().base_url, "u-es-true");
    }
}
