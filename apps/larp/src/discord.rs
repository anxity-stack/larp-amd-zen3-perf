//! Discord Rich Presence: the Discord desktop client shows that larp is
//! running, for how long, and at how many frames a second.
//!
//! Off unless `LARP_DISCORD_APP_ID` names a Discord application (made by the
//! user at discord.com/developers; its name is what Discord shows as
//! "Playing ..."). Talks to the client over its local pipe
//! (`\\.\pipe\discord-ipc-N`) on a thread of its own: no network access of
//! ours, nothing sent but the text below, and when Discord is not running the
//! thread just tries again later.
//!
//! - `LARP_DISCORD_DETAILS`: the first line (default `larp-amd-zen3-perf`).
//! - `LARP_DISCORD_STATE`: the second line; `{fps}` in it is replaced with
//!   the frames a second (default `{fps} fps`).
//! - `LARP_DISCORD_IMAGE`: the key of an image uploaded to the application's
//!   Rich Presence assets (none by default).

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How often the activity is sent again (Discord allows 5 updates in 20 s).
const UPDATE: Duration = Duration::from_secs(15);
/// How long to wait before trying the pipe again when Discord is not there.
const RETRY: Duration = Duration::from_secs(30);

/// Opcodes of Discord's IPC frames.
const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;

struct Settings {
    app_id: String,
    details: String,
    state: String,
    image: Option<String>,
}

fn settings() -> Option<Settings> {
    let app_id = std::env::var("LARP_DISCORD_APP_ID").ok()?.trim().to_owned();
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        if !app_id.is_empty() {
            tracing::warn!("LARP_DISCORD_APP_ID is not a Discord application ID (digits only): no Rich Presence");
        }
        return None;
    }
    let text = |name: &str, default: &str| {
        std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_owned())
    };
    Some(Settings {
        app_id,
        details: text("LARP_DISCORD_DETAILS", "larp-amd-zen3-perf"),
        state: text("LARP_DISCORD_STATE", "{fps} fps"),
        image: std::env::var("LARP_DISCORD_IMAGE").ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()),
    })
}

/// Starts the presence thread when `LARP_DISCORD_APP_ID` is set.
pub(crate) fn start() {
    let Some(settings) = settings() else { return };
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let spawned = std::thread::Builder::new().name("larp-discord".to_owned()).spawn(move || {
        tracing::info!("Discord Rich Presence: on (application {})", settings.app_id);
        loop {
            match session(&settings, started) {
                Ok(()) => {}
                Err(e) => tracing::debug!("Discord Rich Presence: {e}; trying again in {} s", RETRY.as_secs()),
            }
            std::thread::sleep(RETRY);
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("Discord Rich Presence: no thread ({e})");
    }
}

/// One connection to the Discord client: handshake, then the activity every
/// [`UPDATE`] until the pipe fails.
fn session(settings: &Settings, started: u64) -> std::io::Result<()> {
    let mut pipe = connect()?;
    send(&mut pipe, HANDSHAKE, &format!(r#"{{"v":1,"client_id":"{}"}}"#, settings.app_id))?;
    let (op, reply) = receive(&mut pipe)?;
    if op != FRAME || !reply.contains("READY") {
        return Err(std::io::Error::other(format!("Discord refused the handshake: {}", short(&reply))));
    }
    tracing::info!("Discord Rich Presence: connected");
    let mut nonce = 0u64;
    loop {
        nonce += 1;
        let fps = larp_gpu::host_fps();
        send(&mut pipe, FRAME, &activity(settings, started, fps, nonce))?;
        let (_, reply) = receive(&mut pipe)?;
        if reply.contains(r#""evt":"ERROR""#) {
            tracing::warn!("Discord Rich Presence: Discord refused the activity: {}", short(&reply));
        }
        std::thread::sleep(UPDATE);
    }
}

/// The first Discord pipe that opens.
fn connect() -> std::io::Result<File> {
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "Discord is not running");
    for n in 0..10 {
        match OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")) {
            Ok(pipe) => return Ok(pipe),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// A frame: opcode and length (little-endian `u32`s), then the JSON.
fn frame(op: u32, json: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + json.len());
    bytes.extend_from_slice(&op.to_le_bytes());
    bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
    bytes.extend_from_slice(json.as_bytes());
    bytes
}

fn send(pipe: &mut File, op: u32, json: &str) -> std::io::Result<()> {
    pipe.write_all(&frame(op, json))?;
    pipe.flush()
}

fn receive(pipe: &mut File) -> std::io::Result<(u32, String)> {
    let mut header = [0u8; 8];
    pipe.read_exact(&mut header)?;
    let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 1 << 16 {
        return Err(std::io::Error::other("a Discord reply too long"));
    }
    let mut body = vec![0u8; len];
    pipe.read_exact(&mut body)?;
    Ok((op, String::from_utf8_lossy(&body).into_owned()))
}

/// The `SET_ACTIVITY` command.
fn activity(settings: &Settings, started: u64, fps: f32, nonce: u64) -> String {
    let fps_text = if fps > 0.0 { format!("{fps:.0}") } else { "starting".to_owned() };
    let state = if fps > 0.0 { settings.state.replace("{fps}", &fps_text) } else { "Starting".to_owned() };
    let assets = match &settings.image {
        Some(key) => format!(r#","assets":{{"large_image":{},"large_text":{}}}"#, json_text(key), json_text(&settings.details)),
        None => String::new(),
    };
    format!(
        r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid},"activity":{{"details":{details},"state":{state},"timestamps":{{"start":{started}}}{assets}}}}},"nonce":"{nonce}"}}"#,
        pid = std::process::id(),
        details = json_text(&fit(&settings.details)),
        state = json_text(&fit(&state)),
    )
}

/// Discord takes 2 to 128 characters per line.
fn fit(text: &str) -> String {
    let mut text: String = text.chars().take(128).collect();
    while text.chars().count() < 2 {
        text.push(' ');
    }
    text
}

/// `text` as a JSON string.
fn json_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn short(text: &str) -> String {
    text.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(image: Option<&str>) -> Settings {
        Settings {
            app_id: "123".into(),
            details: "larp-amd-zen3-perf".into(),
            state: "{fps} fps".into(),
            image: image.map(Into::into),
        }
    }

    #[test]
    fn frames_have_a_little_endian_header() {
        let bytes = frame(1, "{}");
        assert_eq!(&bytes[..8], &[1, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(&bytes[8..], b"{}");
    }

    #[test]
    fn text_is_escaped_for_json() {
        assert_eq!(json_text(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(json_text("x\ny"), r#""x\ny""#);
        assert_eq!(json_text("\u{1}"), r#""\u0001""#);
    }

    #[test]
    fn lines_fit_discords_limits() {
        assert_eq!(fit("a"), "a ");
        assert_eq!(fit(&"x".repeat(200)).chars().count(), 128);
    }

    #[test]
    fn activity_carries_fps_and_start() {
        let json = activity(&settings(None), 1_700_000_000, 41.6, 7);
        assert!(json.contains(r#""state":"42 fps""#), "{json}");
        assert!(json.contains(r#""start":1700000000"#), "{json}");
        assert!(json.contains(r#""nonce":"7""#), "{json}");
        assert!(!json.contains("assets"), "{json}");
        let starting = activity(&settings(Some("logo")), 1, 0.0, 1);
        assert!(starting.contains(r#""state":"Starting""#), "{starting}");
        assert!(starting.contains(r#""large_image":"logo""#), "{starting}");
    }
}
