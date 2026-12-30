//! xpire's heavy and external tools, as native toggles.
//!
//! Everything here is off until asked. Local tools never leave the
//! device. External ones name their service in Settings and send only
//! what the feature needs. The account-risk switches at the end of
//! [`super::xpire2::Xpire2`] stay behind their own master switch.

use sha2::{Digest, Sha256};

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn b64(data: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().fold(0u32, |a, b| (a << 8) | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

fn unb64(text: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::new();
    for c in text.chars() {
        vals.push(match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '-' => 62,
            '_' => 63,
            _ => return None,
        });
    }
    let mut out = Vec::new();
    for chunk in vals.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let n = chunk.iter().fold(0u32, |a, v| (a << 6) | v) << (6 * (4 - chunk.len()));
        for i in 0..chunk.len() - 1 {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

/// Stretch a passphrase into a key, the old way: many SHA-256
/// rounds. Kept only so messages written before the scrypt form
/// still decrypt.
fn derive_v1(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = sha256(&[b"xpire-secret-v1", salt, passphrase.as_bytes()]);
    for _ in 0..50_000 {
        key = sha256(&[&key, salt]);
    }
    key
}

/// Stretch a passphrase into a key with scrypt (log_n 15, r 8, p 1).
fn derive_v2(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    let params = scrypt::Params::new(15, 8, 1, 32).expect("scrypt parameters are valid");
    scrypt::scrypt(passphrase.as_bytes(), salt, &params, &mut key)
        .expect("scrypt output length is valid");
    key
}

fn keystream(key: &[u8; 32], nonce: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut counter = 0u64;
    while out.len() < len {
        out.extend_from_slice(&sha256(&[key, nonce, &counter.to_be_bytes()]));
        counter += 1;
    }
    out.truncate(len);
    out
}

/// Encrypt a message body with a passphrase. The wire form is
/// `xpire-secret2:salt.nonce.tag.cipher`, each part base64url; a
/// reader without xpire sees only that. Salt and nonce come from
/// the caller's seed, which must differ per message.
pub fn secret_encrypt(body: &str, passphrase: &str, seed: u64) -> String {
    let salt = &sha256(&[b"salt", &seed.to_be_bytes(), body.as_bytes()])[..16];
    let nonce = &sha256(&[b"nonce", &seed.to_be_bytes()])[..16];
    let key = derive_v2(passphrase, salt);
    let stream = keystream(&key, nonce, body.len());
    let cipher: Vec<u8> = body
        .bytes()
        .zip(stream)
        .map(|(byte, pad)| byte ^ pad)
        .collect();
    let tag = &sha256(&[&key, nonce, &cipher])[..16];
    format!(
        "xpire-secret2:{}.{}.{}.{}",
        b64(salt),
        b64(nonce),
        b64(tag),
        b64(&cipher)
    )
}

/// Decrypt a body [`secret_encrypt`] made, in either wire form.
/// `None` for anything else, a wrong passphrase, or a tampered body.
pub fn secret_decrypt(body: &str, passphrase: &str) -> Option<String> {
    let trimmed = body.trim();
    let (rest, v2) = match trimmed.strip_prefix("xpire-secret2:") {
        Some(rest) => (rest, true),
        None => (trimmed.strip_prefix("xpire-secret:")?, false),
    };
    let mut parts = rest.split('.');
    let salt = unb64(parts.next()?)?;
    let nonce = unb64(parts.next()?)?;
    let tag = unb64(parts.next()?)?;
    let cipher = unb64(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    // The wire form's fixed parts are 16 bytes each. Anything else
    // is not a secret message, and is refused before the expensive
    // key derivation a fake row would otherwise force.
    if salt.len() != 16 || nonce.len() != 16 || tag.len() != 16 {
        return None;
    }
    let key = if v2 {
        derive_v2(passphrase, &salt)
    } else {
        derive_v1(passphrase, &salt)
    };
    if sha256(&[&key, &nonce, &cipher])[..16] != tag[..] {
        return None;
    }
    let stream = keystream(&key, &nonce, cipher.len());
    let plain: Vec<u8> = cipher
        .iter()
        .zip(stream)
        .map(|(byte, pad)| byte ^ pad)
        .collect();
    String::from_utf8(plain).ok()
}

/// [`secret_decrypt`] with a session cache, keyed by the
/// ciphertext and a fingerprint of the passphrase, failures
/// included. The timeline re-decrypts its rows on every arrival;
/// without this, each secret row (and each fake one) would cost a
/// fresh scrypt derivation every time.
pub fn secret_decrypt_cached(body: &str, passphrase: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type SecretCache = HashMap<(String, String), Option<String>>;
    static CACHE: OnceLock<Mutex<SecretCache>> = OnceLock::new();
    if body.len() > 65_536 {
        return secret_decrypt(body, passphrase);
    }
    let key = (
        b64(&sha256(&[passphrase.as_bytes()])),
        body.trim().to_owned(),
    );
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(held) = cache.lock()
        && let Some(hit) = held.get(&key)
    {
        return hit.clone();
    }
    let plain = secret_decrypt(body, passphrase);
    if let Ok(mut held) = cache.lock() {
        if held.len() >= 512 {
            held.clear();
        }
        held.insert(key, plain.clone());
    }
    plain
}

/// Whether a body is a secret message, in either wire form.
pub fn is_secret(body: &str) -> bool {
    let body = body.trim_start();
    body.starts_with("xpire-secret2:") || body.starts_with("xpire-secret:")
}

/// Strip photo metadata: JPEG APP1 (EXIF/XMP) segments and PNG
/// eXIf/tEXt/iTXt/zTXt chunks. `Some` is a JPEG or PNG read whole
/// with those parts out, whether or not any were there. `None` is
/// anything else, or one too malformed to read whole: the caller
/// must not send the original in its place.
pub fn strip_metadata(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(&[0xff, 0xd8]) {
        strip_jpeg(bytes)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        strip_png(bytes)
    } else {
        None
    }
}

fn strip_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![0xff, 0xd8];
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xff {
            return None;
        }
        let marker = bytes[at + 1];
        if marker == 0xda {
            out.extend_from_slice(&bytes[at..]);
            return Some(out);
        }
        let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if len < 2 || at + 2 + len > bytes.len() {
            return None;
        }
        if marker != 0xe1 {
            out.extend_from_slice(&bytes[at..at + 2 + len]);
        }
        at += 2 + len;
    }
    None
}

fn strip_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes[..8].to_vec();
    let mut at = 8;
    while at + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().ok()?) as usize;
        let kind = &bytes[at + 4..at + 8];
        let end = at + 12 + len;
        if end > bytes.len() {
            return None;
        }
        if !matches!(kind, b"eXIf" | b"tEXt" | b"iTXt" | b"zTXt") {
            out.extend_from_slice(&bytes[at..end]);
        }
        at = end;
        if kind == b"IEND" {
            return Some(out);
        }
    }
    None
}

/// What metadata a photo carries, in plain words: which containers
/// are present, not their contents.
#[cfg(test)]
pub fn metadata_summary(bytes: &[u8]) -> Vec<&'static str> {
    let mut found = Vec::new();
    if bytes.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        while at + 4 <= bytes.len() && bytes[at] == 0xff {
            let marker = bytes[at + 1];
            if marker == 0xda {
                break;
            }
            let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
            if len < 2 || at + 2 + len > bytes.len() {
                break;
            }
            let segment = &bytes[at + 4..at + 2 + len];
            if marker == 0xe1 && segment.starts_with(b"Exif\0\0") {
                found.push("EXIF (camera, time, maybe location)");
            } else if marker == 0xe1 && segment.starts_with(b"http://ns.adobe.com/xap/1.0/") {
                found.push("XMP");
            } else if marker == 0xfe {
                found.push("JPEG comment");
            }
            at += 2 + len;
        }
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut at = 8;
        while at + 12 <= bytes.len() {
            let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4])) as usize;
            let kind = &bytes[at + 4..at + 8];
            match kind {
                b"eXIf" => found.push("EXIF (camera, time, maybe location)"),
                b"tEXt" | b"iTXt" | b"zTXt" => found.push("PNG text"),
                _ => {}
            }
            at += 12 + len;
            if kind == b"IEND" {
                break;
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// One entry in a zip file's central directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipEntry {
    pub name: String,
    pub size: u64,
    pub compressed: u64,
}

/// List a zip without unpacking it: read the central directory only.
/// Capped so a hostile archive can't make xpire list forever.
pub fn zip_entries(bytes: &[u8]) -> Option<Vec<ZipEntry>> {
    const EOCD: &[u8] = b"PK\x05\x06";
    let start = bytes.len().saturating_sub(65_557);
    let eocd = bytes[start..]
        .windows(4)
        .rposition(|window| window == EOCD)
        .map(|at| start + at)?;
    if eocd + 22 > bytes.len() {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]));
    let mut at = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().ok()?) as usize;
    let mut entries = Vec::new();
    for _ in 0..count.min(10_000) {
        if at + 46 > bytes.len() || &bytes[at..at + 4] != b"PK\x01\x02" {
            return None;
        }
        let compressed = u64::from(u32::from_le_bytes(bytes[at + 20..at + 24].try_into().ok()?));
        let size = u64::from(u32::from_le_bytes(bytes[at + 24..at + 28].try_into().ok()?));
        let name_len = usize::from(u16::from_le_bytes([bytes[at + 28], bytes[at + 29]]));
        let extra_len = usize::from(u16::from_le_bytes([bytes[at + 30], bytes[at + 31]]));
        let comment_len = usize::from(u16::from_le_bytes([bytes[at + 32], bytes[at + 33]]));
        let name_at = at + 46;
        if name_at + name_len > bytes.len() {
            return None;
        }
        entries.push(ZipEntry {
            name: String::from_utf8_lossy(&bytes[name_at..name_at + name_len]).into_owned(),
            size,
            compressed,
        });
        at = name_at + name_len + extra_len + comment_len;
    }
    Some(entries)
}

/// Re-encode an image smaller: cap the long edge and write JPEG.
/// `None` when it doesn't decode or wouldn't shrink.
pub fn compress_image(bytes: &[u8], max_edge: u32) -> Option<Vec<u8>> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width().max(image.height()) > max_edge {
        image.thumbnail(max_edge, max_edge)
    } else {
        image
    };
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .to_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    let out = out.into_inner();
    (out.len() < bytes.len()).then_some(out)
}

/// Stamp a short text watermark along the bottom of an image, as
/// block pixels so no font is needed. Returns JPEG bytes.
pub fn watermark_image(bytes: &[u8], text: &str) -> Option<Vec<u8>> {
    let mut image = image::load_from_memory(bytes).ok()?.to_rgb8();
    let (width, height) = image.dimensions();
    let scale = (width / 320).clamp(1, 6);
    let glyph_w = 4 * scale;
    let mut x = width.saturating_sub(glyph_w * text.chars().count() as u32 + 8 * scale);
    let y = height.saturating_sub(8 * scale);
    for c in text.chars() {
        draw_glyph(&mut image, c, x, y, scale);
        x += glyph_w;
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
    Some(out.into_inner())
}

/// A tiny 3x5 block font for the watermark: letters, digits, space.
fn draw_glyph(image: &mut image::RgbImage, c: char, x: u32, y: u32, scale: u32) {
    const FONT: &[(char, [u8; 5])] = &[
        ('a', [0b010, 0b101, 0b111, 0b101, 0b101]),
        ('b', [0b110, 0b101, 0b110, 0b101, 0b110]),
        ('c', [0b011, 0b100, 0b100, 0b100, 0b011]),
        ('d', [0b110, 0b101, 0b101, 0b101, 0b110]),
        ('e', [0b111, 0b100, 0b110, 0b100, 0b111]),
        ('f', [0b111, 0b100, 0b110, 0b100, 0b100]),
        ('g', [0b011, 0b100, 0b101, 0b101, 0b011]),
        ('h', [0b101, 0b101, 0b111, 0b101, 0b101]),
        ('i', [0b111, 0b010, 0b010, 0b010, 0b111]),
        ('j', [0b011, 0b001, 0b001, 0b101, 0b010]),
        ('k', [0b101, 0b110, 0b100, 0b110, 0b101]),
        ('l', [0b100, 0b100, 0b100, 0b100, 0b111]),
        ('m', [0b101, 0b111, 0b111, 0b101, 0b101]),
        ('n', [0b101, 0b111, 0b111, 0b111, 0b101]),
        ('o', [0b010, 0b101, 0b101, 0b101, 0b010]),
        ('p', [0b110, 0b101, 0b110, 0b100, 0b100]),
        ('q', [0b010, 0b101, 0b101, 0b110, 0b011]),
        ('r', [0b110, 0b101, 0b110, 0b101, 0b101]),
        ('s', [0b011, 0b100, 0b010, 0b001, 0b110]),
        ('t', [0b111, 0b010, 0b010, 0b010, 0b010]),
        ('u', [0b101, 0b101, 0b101, 0b101, 0b111]),
        ('v', [0b101, 0b101, 0b101, 0b101, 0b010]),
        ('w', [0b101, 0b101, 0b111, 0b111, 0b101]),
        ('x', [0b101, 0b101, 0b010, 0b101, 0b101]),
        ('y', [0b101, 0b101, 0b010, 0b010, 0b010]),
        ('z', [0b111, 0b001, 0b010, 0b100, 0b111]),
        ('0', [0b111, 0b101, 0b101, 0b101, 0b111]),
        ('1', [0b010, 0b110, 0b010, 0b010, 0b111]),
        ('2', [0b110, 0b001, 0b010, 0b100, 0b111]),
        ('3', [0b110, 0b001, 0b010, 0b001, 0b110]),
        ('4', [0b101, 0b101, 0b111, 0b001, 0b001]),
        ('5', [0b111, 0b100, 0b110, 0b001, 0b110]),
        ('6', [0b011, 0b100, 0b110, 0b101, 0b010]),
        ('7', [0b111, 0b001, 0b010, 0b010, 0b010]),
        ('8', [0b010, 0b101, 0b010, 0b101, 0b010]),
        ('9', [0b010, 0b101, 0b011, 0b001, 0b110]),
        ('@', [0b010, 0b101, 0b111, 0b100, 0b011]),
        ('.', [0, 0, 0, 0, 0b010]),
        ('-', [0, 0, 0b111, 0, 0]),
        ('_', [0, 0, 0, 0, 0b111]),
    ];
    let lower = c.to_ascii_lowercase();
    let Some((_, rows)) = FONT.iter().find(|(glyph, _)| *glyph == lower) else {
        return;
    };
    let (width, height) = image.dimensions();
    for (row, bits) in rows.iter().enumerate() {
        for col in 0..3 {
            if bits & (0b100 >> col) == 0 {
                continue;
            }
            for dy in 0..scale {
                for dx in 0..scale {
                    let px = x + col * scale + dx;
                    let py = y + row as u32 * scale + dy;
                    if px < width && py < height {
                        image.put_pixel(px, py, image::Rgb([255, 255, 255]));
                    }
                }
            }
        }
    }
}

/// One frame of an animated image as a still GIF, or an image
/// re-encoded as GIF. Video-to-GIF needs the video pipeline and is
/// not done here.
pub fn make_gif(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.thumbnail(480, 480);
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Gif).ok()?;
    Some(out.into_inner())
}

/// The DeArrow title for a YouTube link in a body, from a branding
/// response. Only a locked or non-negative-vote title counts.
pub fn dearrow_title(response: &serde_json::Value) -> Option<String> {
    let title = response.get("titles")?.as_array()?.first()?;
    let locked = title
        .get("locked")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let votes = title.get("votes").and_then(|v| v.as_i64()).unwrap_or(0);
    if !locked && votes < 0 {
        return None;
    }
    if title.get("original").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    Some(
        title
            .get("title")?
            .as_str()?
            .replace('>', "")
            .trim()
            .to_owned(),
    )
}

/// A YouTube video id from a link in a body.
pub fn youtube_id(body: &str) -> Option<String> {
    for marker in ["youtube.com/watch?v=", "youtu.be/", "youtube.com/shorts/"] {
        if let Some(at) = body.find(marker) {
            let id: String = body[at + marker.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .collect();
            if id.len() == 11 {
                return Some(id);
            }
        }
    }
    None
}

/// Review lines from a ReviewDB response, newest data as given.
pub fn review_lines(response: &serde_json::Value) -> Vec<String> {
    response
        .get("reviews")
        .and_then(|v| v.as_array())
        .map(|reviews| {
            reviews
                .iter()
                .filter_map(|review| {
                    let comment = review.get("comment")?.as_str()?;
                    let stars = review.get("star").and_then(|v| v.as_i64()).unwrap_or(0);
                    let author = review
                        .get("sender")
                        .and_then(|s| s.get("username"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("someone");
                    Some(format!("{stars} stars, {author}: {comment}"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a user-configured endpoint is one xpire will talk to:
/// https anywhere, http only on this machine. Scheme and host are
/// case-insensitive, as URLs are. Credentials in the address are
/// refused outright, so `http://localhost:80@evil.example` cannot
/// dress a remote host up as a local one.
pub fn endpoint_ok(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((host, tail)) = bracketed.split_once(']') else {
            return false;
        };
        let port = match tail.strip_prefix(':') {
            Some(port) => Some(port),
            None if tail.is_empty() => None,
            None => return false,
        };
        (host.to_ascii_lowercase(), port)
    } else {
        match authority.split_once(':') {
            Some((host, port)) => {
                if port.contains(':') {
                    return false;
                }
                (host.to_ascii_lowercase(), Some(port))
            }
            None => (authority.to_ascii_lowercase(), None),
        }
    };
    if let Some(port) = port
        && (port.is_empty()
            || !port.bytes().all(|byte| byte.is_ascii_digit())
            || port.parse::<u32>().is_ok_and(|port| port > 65_535))
    {
        return false;
    }
    if scheme == "http" {
        return matches!(
            host.as_str(),
            "127.0.0.1" | "localhost" | "localhost." | "::1"
        );
    }
    // https: a real host, name or address, nothing else.
    !host.is_empty()
        && !host.starts_with(['.', '-'])
        && !host.ends_with('-')
        && !host.contains("..")
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

/// How long to wait before the next bulk action: a floor between
/// actions, doubling after each rate-limit answer, capped.
pub fn bulk_delay_ms(consecutive_rate_limits: u32) -> u64 {
    1_200u64
        .saturating_mul(1u64 << consecutive_rate_limits.min(5))
        .min(60_000)
}

/// The own messages a bulk delete may touch: loaded, own, real, and
/// at most `cap` of them, newest first.
pub fn bulk_delete_targets(
    messages: &[std::sync::Arc<crate::chat::ChatMessage>],
    cap: usize,
) -> Vec<String> {
    messages
        .iter()
        .rev()
        .filter(|message| message.own && !message.local && !message.deleted && message.can_delete)
        .take(cap)
        .map(|message| message.item.clone())
        .collect()
}

/// Fetch one external answer on a thread and leave it in a file the
/// tick reads. Bounded time and size; https only, except a
/// user-configured local endpoint.
pub fn fetch_external(
    dir: std::path::PathBuf,
    kind: String,
    url: String,
    post_json: Option<String>,
) {
    std::thread::spawn(move || {
        let result = fetch_blocking(&url, post_json.as_deref());
        let text = match result {
            Ok(body) => format!("{kind}\n{body}"),
            Err(error) => format!("{kind}\nerror: {error}"),
        };
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("xpire-external-result.txt"), text);
    });
}

/// The client every external endpoint gets. Redirects are never
/// followed: the address was checked against [`endpoint_ok`], and
/// a redirect could walk the request (and an upload's file) to an
/// address that was not.
fn external_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .ok();
    reqwest::blocking::Client::builder()
        .user_agent(concat!("xpire/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())
}

fn fetch_blocking(url: &str, post_json: Option<&str>) -> Result<String, String> {
    if !endpoint_ok(url) {
        return Err("that address is not https".into());
    }
    let client = external_client(20)?;
    let request = match post_json {
        Some(body) => client
            .post(url)
            .header("Content-Type", "application/json")
            .body(body.to_owned()),
        None => client.get(url),
    };
    let response = request.send().map_err(|error| error.to_string())?;
    if response.status().as_u16() == 429 {
        return Err("rate limited, try later".into());
    }
    if !response.status().is_success() {
        return Err(format!("the service answered {}", response.status()));
    }
    let bytes = response.bytes().map_err(|error| error.to_string())?;
    if bytes.len() > 2_000_000 {
        return Err("the answer was too large".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Post JSON to a user-configured endpoint on a thread and forget
/// it: no result file, so it never clobbers a fetch still out.
/// Https only, except a local endpoint.
pub fn post_external(url: String, post_json: String) {
    std::thread::spawn(move || {
        let _ = fetch_blocking(&url, Some(&post_json));
    });
}

/// Upload one file to a user-configured endpoint as a multipart
/// form field named `file`, on a thread; the answer lands in the
/// external result file under kind `upload`, like a fetch's.
/// Https only, except a local endpoint. Files over 200 MB are
/// refused before anything is sent.
pub fn upload_external(
    dir: std::path::PathBuf,
    url: String,
    path: std::path::PathBuf,
    name: String,
    token: u64,
) {
    std::thread::spawn(move || {
        let result = upload_blocking(&url, &path, &name);
        let text = match result {
            Ok(body) => format!("upload {token}\n{body}"),
            Err(error) => format!("upload {token}\nerror: {error}"),
        };
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("xpire-external-result.txt"), text);
    });
}

fn upload_blocking(url: &str, path: &std::path::Path, name: &str) -> Result<String, String> {
    if !endpoint_ok(url) {
        return Err("that address is not https".into());
    }
    let size = std::fs::metadata(path)
        .map_err(|error| error.to_string())?
        .len();
    if size > 200_000_000 {
        return Err("that file is over 200 MB".into());
    }
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    // The name goes in a header, so only plain characters stay.
    let safe_name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let boundary = "xpire-upload-boundary-7f3a9c1e";
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{safe_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let tail = format!("\r\n--{boundary}--\r\n");
    let total = head.len() as u64 + size + tail.len() as u64;
    let reader = std::io::Read::chain(
        std::io::Read::chain(std::io::Cursor::new(head.into_bytes()), file),
        std::io::Cursor::new(tail.into_bytes()),
    );
    let client = external_client(120)?;
    let response = client
        .post(url)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(reqwest::blocking::Body::sized(reader, total))
        .send()
        .map_err(|error| error.to_string())?;
    if response.status().as_u16() == 429 {
        return Err("rate limited, try later".into());
    }
    if !response.status().is_success() {
        return Err(format!("the service answered {}", response.status()));
    }
    let bytes = response.bytes().map_err(|error| error.to_string())?;
    if bytes.len() > 2_000_000 {
        return Err("the answer was too large".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xpire_secret_round_trip_and_tamper() {
        let wire = secret_encrypt("meet at five", "correct horse", 42);
        assert!(is_secret(&wire));
        assert!(!wire.contains("meet"));
        assert_eq!(
            secret_decrypt(&wire, "correct horse").as_deref(),
            Some("meet at five")
        );
        assert_eq!(secret_decrypt(&wire, "wrong"), None);
        let tampered = format!("{}x", &wire[..wire.len() - 1]);
        assert_eq!(secret_decrypt(&tampered, "correct horse"), None);
        assert_eq!(secret_decrypt("plain", "correct horse"), None);
        assert!(wire.starts_with("xpire-secret2:"));
        // A message in the old wire form still decrypts.
        let salt = [7u8; 16];
        let nonce = [9u8; 16];
        let key = derive_v1("correct horse", &salt);
        let stream = keystream(&key, &nonce, 5);
        let cipher: Vec<u8> = b"hello"
            .iter()
            .zip(stream)
            .map(|(b, pad)| b ^ pad)
            .collect();
        let tag = &sha256(&[&key, &nonce, &cipher])[..16];
        let old = format!(
            "xpire-secret:{}.{}.{}.{}",
            b64(&salt),
            b64(&nonce),
            b64(tag),
            b64(&cipher)
        );
        assert!(is_secret(&old));
        assert_eq!(
            secret_decrypt(&old, "correct horse").as_deref(),
            Some("hello")
        );
    }

    #[test]
    fn xpire_secret_decrypt_is_cached() {
        let wire = secret_encrypt("cache me", "passphrase-one", 7);
        assert_eq!(
            secret_decrypt_cached(&wire, "passphrase-one").as_deref(),
            Some("cache me")
        );
        // Second reads, and failures, come from the cache: the same
        // answers with no second derivation. A passphrase change is
        // a different entry and still decrypts correctly.
        assert_eq!(
            secret_decrypt_cached(&wire, "passphrase-one").as_deref(),
            Some("cache me")
        );
        assert_eq!(secret_decrypt_cached(&wire, "wrong"), None);
        assert_eq!(secret_decrypt_cached(&wire, "wrong"), None);
        assert_eq!(
            secret_decrypt_cached(&wire, "passphrase-one").as_deref(),
            Some("cache me")
        );
        // A fake row with malformed parts is refused before any
        // key derivation, cached or not.
        assert_eq!(secret_decrypt_cached("xpire-secret2:a.b.c.d", "x"), None);
    }

    #[test]
    fn xpire_external_redirects_are_not_followed() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(
                b"HTTP/1.1 302 Found\r\nLocation: http://example.com/elsewhere\r\nContent-Length: 0\r\n\r\n",
            );
        });
        let answer = fetch_blocking(&format!("http://127.0.0.1:{port}/up"), None);
        server.join().unwrap();
        let error = answer.expect_err("a redirect is an error, not a followed hop");
        assert!(error.contains("302"), "{error}");
    }

    #[test]
    fn xpire_strip_metadata_jpeg_and_png() {
        let jpeg = [
            &[0xff, 0xd8][..],
            &[0xff, 0xe1, 0x00, 0x10][..],
            b"Exif\0\0abcdefgh",
            &[0xff, 0xda, 0x00, 0x08, 1, 1, 0, 0, 63, 0, 0x11][..],
        ]
        .concat();
        assert_eq!(metadata_summary(&jpeg).len(), 1);
        let stripped = strip_metadata(&jpeg).unwrap();
        assert!(metadata_summary(&stripped).is_empty());
        assert!(stripped.starts_with(&[0xff, 0xd8, 0xff, 0xda]));
        let png = [
            b"\x89PNG\r\n\x1a\n".as_slice(),
            &[0, 0, 0, 3][..],
            b"tEXt",
            b"a=b",
            &[0, 0, 0, 0][..],
            &[0, 0, 0, 0][..],
            b"IEND",
            &[0, 0, 0, 0][..],
        ]
        .concat();
        assert_eq!(metadata_summary(&png), vec!["PNG text"]);
        assert!(metadata_summary(&strip_metadata(&png).unwrap()).is_empty());
        assert_eq!(strip_metadata(b"plain"), None);
        // Already clean still reads whole, so it may go.
        assert_eq!(strip_metadata(&stripped), Some(stripped.clone()));
        // Truncated or unfinished files do not.
        assert_eq!(strip_metadata(&jpeg[..6]), None);
        assert_eq!(strip_metadata(&png[..png.len() - 12]), None);
    }

    #[test]
    fn xpire_zip_listing_reads_central_directory() {
        let mut zip = Vec::new();
        // One central directory entry for "a.txt", then the end record.
        zip.extend_from_slice(b"PK\x01\x02");
        zip.extend_from_slice(&[0; 16]);
        zip.extend_from_slice(&5u32.to_le_bytes());
        zip.extend_from_slice(&11u32.to_le_bytes());
        zip.extend_from_slice(&5u16.to_le_bytes());
        zip.extend_from_slice(&[0; 16]);
        zip.extend_from_slice(b"a.txt");
        let dir_at = 0u32;
        zip.extend_from_slice(b"PK\x05\x06");
        zip.extend_from_slice(&[0; 6]);
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&51u32.to_le_bytes());
        zip.extend_from_slice(&dir_at.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        let entries = zip_entries(&zip).unwrap();
        assert_eq!(
            entries,
            vec![ZipEntry {
                name: "a.txt".into(),
                size: 11,
                compressed: 5
            }]
        );
        assert_eq!(zip_entries(b"not a zip"), None);
    }

    #[test]
    fn xpire_external_parsers() {
        let branding = serde_json::json!({"titles": [{"title": "A >Calm Title", "votes": 3, "locked": false, "original": false}]});
        assert_eq!(dearrow_title(&branding).as_deref(), Some("A Calm Title"));
        let downvoted = serde_json::json!({"titles": [{"title": "Nope", "votes": -2}]});
        assert_eq!(dearrow_title(&downvoted), None);
        assert_eq!(
            youtube_id("see https://youtu.be/dQw4w9WgXcQ?t=1").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        let reviews = serde_json::json!({"reviews": [{"comment": "kind", "star": 5, "sender": {"username": "sam"}}]});
        assert_eq!(review_lines(&reviews), vec!["5 stars, sam: kind"]);
        assert!(endpoint_ok("https://ntfy.sh/topic"));
        assert!(endpoint_ok("http://127.0.0.1:8080/up"));
        assert!(!endpoint_ok("http://example.com/up"));
        assert!(!endpoint_ok("http://localhost.evil.example/up"));
        assert!(!endpoint_ok("http://127.0.0.1.evil.example/up"));
        assert!(endpoint_ok("http://localhost:8080/up"));
        assert!(endpoint_ok("http://[::1]:8080/up"));
        assert!(endpoint_ok("http://[::1]/up"));
        assert!(endpoint_ok("HTTPS://LOCALHOST/up"));
        assert!(endpoint_ok("Http://LocalHost:8080/up"));
        assert!(!endpoint_ok("http://localhost:80@evil.example/up"));
        assert!(!endpoint_ok("http://127.0.0.1@evil.example/up"));
        assert!(!endpoint_ok("https://user:pass@example.com/up"));
        assert!(!endpoint_ok("https://"));
        assert!(!endpoint_ok("https:///up"));
        assert!(!endpoint_ok("http://[::2]/up"));
        assert!(!endpoint_ok("http://localhost:99999/up"));
        assert!(!endpoint_ok("ftp://localhost/up"));
        assert_eq!(bulk_delay_ms(0), 1200);
        assert!(bulk_delay_ms(3) > bulk_delay_ms(1));
        assert_eq!(bulk_delay_ms(99), 38_400);
    }

    #[test]
    fn xpire_image_tools() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(64, 64, image::Rgb([200, 30, 40]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let marked = watermark_image(&png, "xpire").unwrap();
        assert!(marked.starts_with(&[0xff, 0xd8]));
        let gif = make_gif(&png).unwrap();
        assert!(gif.starts_with(b"GIF"));
    }
}
