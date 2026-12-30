//! xpire's extra systems, as native toggles.
//!
//! Everything that logs, records or observes is off until asked, lives
//! only on this device under xpire's data folder, is capped, and can be
//! cleared from Settings. Nothing here is synced or sent anywhere.

use std::fmt::Write as _;
use std::path::PathBuf;

/// xpire switches. Defaults: everything off except the harmless
/// display helpers (character counter, copy suite rows).
#[derive(Clone, Debug, PartialEq)]
pub struct Xpire2 {
    // Observation store.
    pub archive_messages: bool,
    pub profile_history: bool,
    pub friend_log: bool,
    pub voice_log: bool,
    pub audit_watch: bool,
    pub alert_removed: bool,
    /// Most log entries and archived messages kept, each.
    pub observation_cap: usize,
    // Presence.
    pub custom_activity: bool,
    pub rpc: crate::chat::RpcConfig,
    pub custom_idle: bool,
    /// Minutes without input before xpire shows idle; 0 never.
    pub custom_idle_minutes: u64,
    pub device_indicators: bool,
    pub fake_deafen: bool,
    // Composer state.
    pub drafts_persist: bool,
    pub scheduled: bool,
    pub undo_send: bool,
    pub slowmode_queue: bool,
    // Server / media display.
    pub show_hidden_things: bool,
    pub embed_fixes: bool,
    pub gif_collections: bool,
    // Voice.
    pub sticky_voice: bool,
    pub join_muted: bool,
    pub voice_stats: bool,
    // Easy filler.
    pub char_counter: bool,
    pub copy_suite: bool,
    pub anon_filenames: bool,
    pub silent_messages: bool,
    pub auto_spoiler: bool,
    pub remove_hidden_chars: bool,
    pub polish_wording: bool,
    /// Polish wording's picks: what it tidies. The first two are how it
    /// always behaved, so they start on.
    pub polish_capitalize_first: bool,
    pub polish_full_stop: bool,
    pub polish_capitalize_sentences: bool,
    pub composer_tools: bool,
    pub text_shortcuts: bool,
    pub warn_personal_info: bool,
    pub reply_no_ping: bool,
    pub trust_links: bool,
    pub skip_delete_confirm: bool,
    pub private_notifications: bool,
    pub hide_rich_presence: bool,
    pub clean_channel_names: bool,
    pub hide_media: bool,
    pub reveal_spoilers: bool,
    pub hide_words_on: bool,
    pub pastel_names: bool,
    pub clip_long_messages: bool,
    /// Words whose messages are hidden, comma separated.
    pub hide_words: String,
    /// A note kept on this device, shown on the QoL page.
    pub server_notes: String,
    pub compress_uploads: bool,
    pub watermark_uploads: bool,
    pub make_gif: bool,
    pub strip_exif: bool,
    pub zip_preview: bool,
    pub translate_messages: bool,
    pub reviewdb: bool,
    pub dearrow: bool,
    pub ping_forward: bool,
    pub big_upload: bool,
    pub call_recorder: bool,
    pub history_export: bool,
    pub secret_messages: bool,
    pub risk_master: bool,
    pub risk_mimic: bool,
    pub risk_auto_react: bool,
    pub risk_platform_spoof: bool,
    pub risk_bulk_delete: bool,
    pub risk_fast_delete: bool,
    pub risk_follow_voice: bool,
    pub risk_ghost_messages: bool,
    pub risk_typing_spoofer: bool,
    pub risk_no_ptt: bool,
    pub risk_quest_auto: bool,
    pub risk_badge_auto: bool,
    pub secret_passphrase: String,
    /// Who mimic copies: user ids or exact author names.
    pub mimic_users: Vec<String>,
    /// Who follow-voice follows, by user id.
    pub follow_user: String,
    pub watermark_text: String,
    pub ping_url: String,
    pub upload_url: String,
    pub translate_url: String,
}

impl Default for Xpire2 {
    fn default() -> Self {
        Xpire2 {
            archive_messages: false,
            profile_history: false,
            friend_log: false,
            voice_log: false,
            audit_watch: false,
            alert_removed: false,
            observation_cap: 2000,
            custom_activity: false,
            rpc: crate::chat::RpcConfig::default(),
            custom_idle: false,
            custom_idle_minutes: 5,
            device_indicators: false,
            fake_deafen: false,
            drafts_persist: false,
            scheduled: false,
            undo_send: false,
            slowmode_queue: false,
            show_hidden_things: false,
            embed_fixes: false,
            gif_collections: false,
            sticky_voice: false,
            join_muted: false,
            voice_stats: false,
            char_counter: true,
            copy_suite: true,
            anon_filenames: false,
            silent_messages: false,
            auto_spoiler: false,
            remove_hidden_chars: false,
            polish_wording: false,
            polish_capitalize_first: true,
            polish_full_stop: true,
            polish_capitalize_sentences: false,
            composer_tools: false,
            text_shortcuts: false,
            warn_personal_info: false,
            reply_no_ping: false,
            trust_links: false,
            skip_delete_confirm: false,
            private_notifications: false,
            hide_rich_presence: false,
            clean_channel_names: false,
            hide_media: false,
            reveal_spoilers: false,
            hide_words_on: false,
            pastel_names: false,
            clip_long_messages: false,
            hide_words: String::new(),
            server_notes: String::new(),
            compress_uploads: false,
            watermark_uploads: false,
            make_gif: false,
            strip_exif: false,
            zip_preview: false,
            translate_messages: false,
            reviewdb: false,
            dearrow: false,
            ping_forward: false,
            big_upload: false,
            call_recorder: false,
            history_export: false,
            secret_messages: false,
            risk_master: false,
            risk_mimic: false,
            risk_auto_react: false,
            risk_platform_spoof: false,
            risk_bulk_delete: false,
            risk_fast_delete: false,
            risk_follow_voice: false,
            risk_ghost_messages: false,
            risk_typing_spoofer: false,
            risk_no_ptt: false,
            risk_quest_auto: false,
            risk_badge_auto: false,
            secret_passphrase: String::new(),
            mimic_users: Vec::new(),
            follow_user: String::new(),
            watermark_text: String::new(),
            ping_url: String::new(),
            upload_url: String::new(),
            translate_url: String::new(),
        }
    }
}

/// The quest automation's rest, as the window keeps it across a
/// restart: no quest starts before `rest_until_ms` (wall clock),
/// `capped` says that rest is the three-completions one, and
/// `completions` counts completions in the six-hour window that
/// started at `window_start_ms`. Toggling the switch resets none
/// of it; the cap rest ending or the window passing does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestRestState {
    pub rest_until_ms: u64,
    pub capped: bool,
    pub completions: usize,
    pub window_start_ms: u64,
    /// Per-quest skips: quest id to the wall-clock time it may be
    /// tried again. Kept so a restart cannot retry a refused or
    /// failed quest as soon as the global rest ends.
    pub skip_until: Vec<(String, u64)>,
    /// Enrollment is blocked until this wall-clock time, where
    /// Discord said so.
    pub blocked_until_ms: u64,
    /// When discovery last fetched, so its pacing floor also
    /// holds across a restart.
    pub last_fetch_ms: u64,
    /// No badge game starts before this wall-clock time, so the
    /// rest between games holds across a restart too.
    pub badge_rest_until_ms: u64,
}

/// xpire settings as a command left them, for the window to write
/// back to the preferences it owns: the switches, plus the two
/// xpire toggles that live beside them there. `quest_rest` rides
/// along only when the automation's rest itself changed.
#[derive(Clone, Debug, PartialEq)]
pub struct XpireSettings {
    pub settings: Xpire2,
    pub keep_deleted: bool,
    pub fake_suite: bool,
    pub quest_rest: Option<QuestRestState>,
}

impl Xpire2 {
    /// Whether anything needs the one-second tick.
    pub fn observing(&self) -> bool {
        self.archive_messages
            || self.profile_history
            || self.friend_log
            || self.voice_log
            || self.audit_watch
            || self.alert_removed
    }
}

/// One line in the local log: a friend, voice, audit, profile or
/// removal event xpire saw while the matching switch was on.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Observed {
    pub kind: String,
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub room: String,
    pub text: String,
}

/// One archived message: only messages xpire has seen in an open
/// conversation, like keep-deleted.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Archived {
    pub item: String,
    pub room: String,
    pub author: String,
    pub body: String,
    pub timestamp: u64,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
struct ObservedFile {
    #[serde(default)]
    log: Vec<Observed>,
    #[serde(default)]
    archive: Vec<Archived>,
}

/// The observation store: `<data>/xpire-observed/observed.json`,
/// plaintext like the kept-deleted store, capped, clearable.
#[derive(Debug, Default)]
pub struct ObservedStore {
    dir: PathBuf,
    file: ObservedFile,
    loaded: bool,
}

impl ObservedStore {
    pub fn new(dir: PathBuf) -> ObservedStore {
        ObservedStore {
            dir,
            file: ObservedFile::default(),
            loaded: false,
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.join("observed.json")
    }

    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.file = std::fs::read(self.path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
    }

    fn write(&self) {
        let path = self.path();
        let written = if self.file.log.is_empty() && self.file.archive.is_empty() {
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        } else {
            std::fs::create_dir_all(&self.dir).and_then(|()| {
                let bytes = serde_json::to_vec(&self.file).map_err(std::io::Error::other)?;
                let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
                std::io::Write::write_all(&mut file, &bytes)?;
                file.persist(&path).map(|_| ()).map_err(|error| error.error)
            })
        };
        if let Err(error) = written {
            tracing::warn!(%error, "couldn't write xpire's observation store");
        }
    }

    fn cap<T>(rows: &mut Vec<T>, cap: usize) {
        if cap == 0 {
            rows.clear();
        } else if rows.len() > cap {
            let over = rows.len() - cap;
            rows.drain(..over);
        }
    }

    /// A log line, unless the last line already says it (gateway
    /// repeats would otherwise fill the store with twins).
    pub fn log(&mut self, kind: &str, room: &str, text: String, at_ms: u64, cap: usize) {
        self.load();
        if self
            .file
            .log
            .last()
            .is_some_and(|last| last.kind == kind && last.room == room && last.text == text)
        {
            return;
        }
        self.file.log.push(Observed {
            kind: kind.to_owned(),
            at_ms,
            room: room.to_owned(),
            text,
        });
        Self::cap(&mut self.file.log, cap);
        self.write();
    }

    /// Archive a seen message once per item; an edit updates the body.
    pub fn archive(&mut self, message: Archived, cap: usize) {
        self.load();
        match self
            .file
            .archive
            .iter_mut()
            .find(|row| row.item == message.item && row.room == message.room)
        {
            Some(row) if row.body == message.body => return,
            Some(row) => row.body = message.body,
            None => self.file.archive.push(message),
        }
        Self::cap(&mut self.file.archive, cap);
        self.write();
    }

    pub fn log_lines(&mut self) -> Vec<Observed> {
        self.load();
        self.file.log.clone()
    }

    pub fn archived(&mut self) -> Vec<Archived> {
        self.load();
        self.file.archive.clone()
    }

    pub fn counts(&mut self) -> (usize, usize) {
        self.load();
        (self.file.log.len(), self.file.archive.len())
    }

    pub fn clear(&mut self) {
        self.load();
        self.file = ObservedFile::default();
        self.write();
    }

    /// The whole store as plain text, for export to the clipboard.
    pub fn export_text(&mut self) -> String {
        self.load();
        let mut out = String::from("xpire observation log\n");
        for row in &self.file.log {
            let _ = writeln!(out, "[{}] {} {}", row.kind, row.at_ms, row.text);
        }
        out.push_str("\nxpire message archive\n");
        for row in &self.file.archive {
            let _ = writeln!(out, "[{}] {}: {}", row.room, row.author, row.body);
        }
        out
    }
}

/// A message waiting for its time, or for a slowmode to let it go.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Scheduled {
    pub id: u64,
    pub room: String,
    pub text: String,
    pub at_ms: u64,
    /// Held by slowmode rather than chosen for later.
    #[serde(default)]
    pub slowmode: bool,
}

/// Scheduled messages on disk, so a restart doesn't eat them:
/// `<data>/xpire-scheduled.json`.
#[derive(Debug, Default)]
pub struct ScheduledStore {
    path: PathBuf,
    pub rows: Vec<Scheduled>,
    loaded: bool,
}

impl ScheduledStore {
    pub fn new(path: PathBuf) -> ScheduledStore {
        ScheduledStore {
            path,
            rows: Vec::new(),
            loaded: false,
        }
    }

    pub fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.rows = std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
    }

    pub fn write(&self) {
        let written = if self.rows.is_empty() {
            match std::fs::remove_file(&self.path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        } else {
            let dir = self.path.parent().map(|dir| dir.to_path_buf());
            match dir {
                Some(dir) => std::fs::create_dir_all(&dir).and_then(|()| {
                    let bytes = serde_json::to_vec(&self.rows).map_err(std::io::Error::other)?;
                    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
                    std::io::Write::write_all(&mut file, &bytes)?;
                    file.persist(&self.path)
                        .map(|_| ())
                        .map_err(|error| error.error)
                }),
                None => Ok(()),
            }
        };
        if let Err(error) = written {
            tracing::warn!(%error, "couldn't write xpire's scheduled messages");
        }
    }
}

/// Drafts on disk: `<data>/xpire-drafts.json`, room to text.
pub fn read_drafts(path: &std::path::Path) -> std::collections::HashMap<String, String> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn write_drafts(path: &std::path::Path, drafts: &std::collections::HashMap<String, String>) {
    let kept: std::collections::HashMap<&String, &String> = drafts
        .iter()
        .filter(|(_, text)| !text.trim().is_empty())
        .collect();
    let written = if kept.is_empty() {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    } else {
        match path.parent() {
            Some(dir) => std::fs::create_dir_all(dir).and_then(|()| {
                let bytes = serde_json::to_vec(&kept).map_err(std::io::Error::other)?;
                let mut file = tempfile::NamedTempFile::new_in(dir)?;
                std::io::Write::write_all(&mut file, &bytes)?;
                file.persist(path).map(|_| ()).map_err(|error| error.error)
            }),
            None => Ok(()),
        }
    };
    if let Err(error) = written {
        tracing::warn!(%error, "couldn't write xpire's drafts");
    }
}

/// An anonymous name for an outgoing file, keeping only its extension:
/// `photo.png` becomes `file.png`, a name with no extension `file`.
pub fn anonymous_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && !ext.is_empty()
                && ext.len() <= 10
                && ext.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            format!("file.{}", ext.to_ascii_lowercase())
        }
        _ => "file".to_owned(),
    }
}

/// Embed-fix rewrites for a link about to be sent, or shown: Spotify
/// and YouTube links get the forms Discord unfurls reliably. Only the
/// host/path shape changes; ids and timestamps stay.
pub fn fixed_embed_link(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    match host {
        "open.spotify.com" => {
            // intl-xx/ prefixes and /embed/ break some unfurls.
            let path = path.strip_prefix("embed/").unwrap_or(path);
            let path = match path.split_once('/') {
                Some((first, rest)) if first.starts_with("intl-") => rest,
                _ => path,
            };
            Some(format!("https://open.spotify.com/{path}"))
        }
        "youtu.be" => {
            let (id, query) = match path.split_once('?') {
                Some((id, query)) => (id, Some(query)),
                None => (path, None),
            };
            if id.is_empty() {
                return None;
            }
            Some(match query {
                Some(query) => format!("https://www.youtube.com/watch?v={id}&{query}"),
                None => format!("https://www.youtube.com/watch?v={id}"),
            })
        }
        "music.youtube.com" => Some(format!("https://www.youtube.com/{path}")),
        _ => None,
    }
}

/// Apply embed fixes to links in a message body, outside code spans.
pub fn fix_embed_links(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    for (index, part) in body.split('`').enumerate() {
        if index > 0 {
            out.push('`');
        }
        if index % 2 == 1 {
            out.push_str(part);
            continue;
        }
        let mut rest = part;
        while let Some(at) = rest.find("http") {
            out.push_str(&rest[..at]);
            let tail = &rest[at..];
            let end = tail
                .find(|c: char| c.is_whitespace() || c == '<' || c == '>')
                .unwrap_or(tail.len());
            let url = &tail[..end];
            let trimmed = url.trim_end_matches(['.', ',', ')', ']', '!']);
            match fixed_embed_link(trimmed) {
                Some(fixed) => {
                    out.push_str(&fixed);
                    out.push_str(&url[trimmed.len()..]);
                }
                None => out.push_str(url),
            }
            rest = &tail[end..];
        }
        out.push_str(rest);
    }
    out
}

/// Whether a timeline row was sent moments ago, so auto react and
/// mimic treat it as an arrival rather than loaded history.
/// `timestamp` is seconds since the epoch, zero when unknown;
/// `now_ms` is milliseconds. A small future skew is allowed.
pub fn arrival_is_recent(timestamp: u64, now_ms: u64) -> bool {
    if timestamp == 0 {
        return false;
    }
    let now = now_ms / 1_000;
    timestamp <= now + 60 && now <= timestamp + 120
}

/// Whether mimic's target names this sender: a raw user id, the
/// `discord:<id>` sender form, or the exact author name.
pub fn mimic_matches(who: &str, sender: &str, author: &str) -> bool {
    if who == author || who == sender {
        return true;
    }
    fn bare(value: &str) -> &str {
        value.strip_prefix("discord:").unwrap_or(value)
    }
    !bare(who).is_empty() && bare(who) == bare(sender)
}

/// Mimic targets as typed in Settings: ids or exact names, comma
/// separated, duplicates and blanks dropped. Spaces never split, so
/// a name with spaces in it stays one target between commas, and an
/// older layout's single spaced name migrates as one target.
pub fn parse_mimic_users(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split([',', '\n']) {
        let part = part.trim();
        if !part.is_empty() && !out.iter().any(|kept| kept == part) {
            out.push(part.to_owned());
        }
    }
    out
}

/// A copied body with its pings defused: `@everyone`, `@here`,
/// Matrix's `@room`, user/role mention syntax and Matrix mention
/// links come out as plain text, so mimic never re-pings a room.
/// Display mentions (`@Bob`, `#general`) need no edit here: the
/// mimic send doesn't wire them, and plain text pings nobody.
/// Visible edits only; a zero-width joiner would be stripped
/// again by the hidden-character transform.
pub fn neutralize_mentions(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while !rest.is_empty() {
        let boundary = |tail: &str| {
            tail.chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric() && c != '_')
        };
        if let Some(tail) = rest.strip_prefix("@everyone").filter(|tail| boundary(tail)) {
            out.push_str("@ everyone");
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("@here").filter(|tail| boundary(tail)) {
            out.push_str("@ here");
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("@room").filter(|tail| boundary(tail)) {
            out.push_str("@ room");
            rest = tail;
        } else if let Some(link) = ["](https://matrix.to/#/@", "](http://matrix.to/#/@"]
            .iter()
            .find(|link| rest.starts_with(**link))
        {
            // A Matrix mention link, broken so the send path no
            // longer counts the person it names as mentioned.
            out.push_str("] (");
            out.push_str(&link[2..]);
            rest = &rest[link.len()..];
        } else if rest.starts_with("<@")
            && let Some(end) = rest.find('>')
            && end <= 24
            && rest[2..end]
                .trim_start_matches(['!', '&'])
                .bytes()
                .all(|byte| byte.is_ascii_digit())
            && rest[2..end].bytes().any(|byte| byte.is_ascii_digit())
        {
            out.push('@');
            out.push_str(rest[2..end].trim_start_matches(['!', '&']));
            rest = &rest[end + 1..];
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

/// A ghost pending key for an attachment-only send, which no real
/// message body can start with.
const GHOST_FILE_PREFIX: &str = "\u{1}file\u{1}";

fn ghost_file_key(name: &str, size: u64) -> String {
    format!("{GHOST_FILE_PREFIX}{name}\u{1}{size}")
}

/// Whether a ghost pending key names this own row: the wire body,
/// the link a GIF row leaves out of its body, or an attachment's
/// name and size for an attachment-only send.
fn ghost_key_matches(key: &str, message: &crate::chat::ChatMessage) -> bool {
    if let Some(rest) = key.strip_prefix(GHOST_FILE_PREFIX) {
        let Some((name, size)) = rest.rsplit_once('\u{1}') else {
            return false;
        };
        let size: u64 = size.parse().unwrap_or(0);
        return message.body.trim().is_empty()
            && message.attachments.iter().any(|attachment| {
                !attachment.from_embed
                    && attachment.name == name
                    && (size == 0 || attachment.size == Some(size))
            });
    }
    message.body == key || message.left_out == key
}

/// Wrap a whole message as a spoiler, unless it already is one.
pub fn auto_spoiler(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() || (trimmed.starts_with("||") && trimmed.ends_with("||")) {
        return body.to_owned();
    }
    format!("||{trimmed}||")
}

/// Drop zero-width and bidi-control characters.
pub fn remove_hidden_chars(body: &str) -> String {
    body.chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2064}'
                    | '\u{feff}'
            )
        })
        .collect()
}

/// What polish wording tidies, as picked in its settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolishOptions {
    pub capitalize_first: bool,
    pub full_stop: bool,
    pub capitalize_sentences: bool,
}

impl Default for PolishOptions {
    /// How polish wording behaved before it had picks.
    fn default() -> Self {
        PolishOptions {
            capitalize_first: true,
            full_stop: true,
            capitalize_sentences: false,
        }
    }
}

impl Xpire2 {
    pub fn polish_options(&self) -> PolishOptions {
        PolishOptions {
            capitalize_first: self.polish_capitalize_first,
            full_stop: self.polish_full_stop,
            capitalize_sentences: self.polish_capitalize_sentences,
        }
    }
}

/// Tidy a sent message as picked: capitalize its first letter, capitalize
/// after a sentence ends, and end it with a full stop. Commands, quotes
/// and code go as written, and with nothing picked so does everything.
pub fn polish_wording(body: &str, options: PolishOptions) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty()
        || trimmed.starts_with(['/', '=', '<', '>', '|', '`'])
        || !(options.capitalize_first || options.full_stop || options.capitalize_sentences)
    {
        return body.to_owned();
    }
    let mut out = String::with_capacity(trimmed.len() + 1);
    // A sentence end (.!?) has been seen and only whitespace since:
    // the next character, if it is a letter, starts a sentence. A
    // digit or anything else there ends that, so "done. 3 cats"
    // keeps its c, and a full stop after a single letter is an
    // abbreviation ("e.g. cats"), not a sentence end.
    let mut sentence_start = false;
    let mut after_end = false;
    let mut previous: Option<char> = None;
    let mut before_previous: Option<char> = None;
    for (at, ch) in trimmed.chars().enumerate() {
        if at == 0 && options.capitalize_first && ch.is_alphabetic() {
            out.extend(ch.to_uppercase());
        } else if sentence_start && ch.is_alphabetic() {
            out.extend(ch.to_uppercase());
            sentence_start = false;
            after_end = false;
        } else {
            out.push(ch);
            if matches!(ch, '.' | '!' | '?') {
                let abbreviation = ch == '.'
                    && previous.is_some_and(|letter| letter.is_alphabetic())
                    && before_previous.is_none_or(|letter| !letter.is_alphabetic());
                after_end = !abbreviation;
                sentence_start = false;
            } else if ch.is_whitespace() {
                if after_end && options.capitalize_sentences {
                    sentence_start = true;
                }
            } else {
                after_end = false;
                sentence_start = false;
            }
        }
        before_previous = previous;
        previous = Some(ch);
    }
    if options.full_stop && !out.ends_with(['.', '!', '?', '…']) {
        out.push('.');
    }
    out
}

/// Emoticon shortcuts.
pub fn text_shortcuts(body: &str) -> String {
    const TABLE: &[(&str, &str)] = &[
        ("(shrug)", "¯\\_(ツ)_/¯"),
        ("(tableflip)", "(╯°□°)╯︵ ┻━┻"),
        ("(unflip)", "┬─┬ ノ( ゜-゜ノ)"),
        ("(lenny)", "( ͡° ͜ʖ ͡°)"),
        ("(disapprove)", "ಠ_ಠ"),
        ("(bear)", "ʕ•ᴥ•ʔ"),
    ];
    let mut out = body.to_owned();
    for (from, to) in TABLE {
        out = out.replace(from, to);
    }
    out
}

/// Whether a message looks like it carries personal info: an email
/// address or a long digit run.
pub fn looks_personal(body: &str) -> bool {
    for word in body.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '@' && c != '.');
        if let Some((local, domain)) = word.split_once('@')
            && !local.is_empty()
            && domain.contains('.')
            && domain.len() > 3
        {
            return true;
        }
    }
    let mut digits = 0usize;
    for c in body.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            if digits >= 10 {
                return true;
            }
        } else if !matches!(c, ' ' | '-' | '(' | ')' | '+') {
            digits = 0;
        }
    }
    false
}

fn eval_arith(expr: &str) -> Option<f64> {
    let tokens: Vec<&str> = expr
        .split_inclusive(['+', '-', '*', '/', '(', ')'])
        .flat_map(|part| {
            let (head, tail) = part.split_at(part.len().saturating_sub(1));
            if tail.chars().all(|c| "+-*/()".contains(c)) && !head.is_empty() {
                vec![head.trim(), tail]
            } else {
                vec![part.trim()]
            }
        })
        .filter(|t| !t.is_empty())
        .collect();
    fn parse(tokens: &[&str], at: &mut usize) -> Option<f64> {
        let mut value = term(tokens, at)?;
        while matches!(tokens.get(*at), Some(&"+") | Some(&"-")) {
            let op = tokens[*at];
            *at += 1;
            let rhs = term(tokens, at)?;
            value = if op == "+" { value + rhs } else { value - rhs };
        }
        Some(value)
    }
    fn term(tokens: &[&str], at: &mut usize) -> Option<f64> {
        let mut value = factor(tokens, at)?;
        while matches!(tokens.get(*at), Some(&"*") | Some(&"/")) {
            let op = tokens[*at];
            *at += 1;
            let rhs = factor(tokens, at)?;
            value = if op == "*" { value * rhs } else { value / rhs };
        }
        Some(value)
    }
    fn factor(tokens: &[&str], at: &mut usize) -> Option<f64> {
        match tokens.get(*at) {
            Some(&"(") => {
                *at += 1;
                let value = parse(tokens, at)?;
                if tokens.get(*at) == Some(&")") {
                    *at += 1;
                    Some(value)
                } else {
                    None
                }
            }
            Some(&"-") => {
                *at += 1;
                factor(tokens, at).map(|v| -v)
            }
            Some(text) => {
                *at += 1;
                text.parse().ok()
            }
            None => None,
        }
    }
    let mut at = 0;
    let value = parse(&tokens, &mut at)?;
    (at == tokens.len() && value.is_finite()).then_some(value)
}

fn b64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n =
            chunk.iter().fold(0u32, |acc, b| (acc << 8) | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn b64_decode(text: &str) -> Option<String> {
    let mut values = Vec::new();
    for c in text.trim().trim_end_matches('=').chars() {
        let value = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' => 62,
            '/' => 63,
            _ => return None,
        };
        values.push(value);
    }
    let mut bytes = Vec::new();
    for chunk in values.chunks(4) {
        let n = chunk.iter().fold(0u32, |acc, v| (acc << 6) | v) << (6 * (4 - chunk.len()));
        for i in 0..chunk.len().saturating_sub(1) {
            bytes.push((n >> (16 - 8 * i)) as u8);
        }
    }
    String::from_utf8(bytes).ok()
}

/// Composer tools: a whole message that is one tool call becomes its
/// result. `=2+3`, `/roll 2d6`, `/b64e text`, `/b64d text`, `/ts`,
/// `/convert 5 km mi`. Anything else goes as written.
pub fn composer_tool(body: &str, now_unix: u64, seed: u64) -> Option<String> {
    let trimmed = body.trim();
    if let Some(expr) = trimmed.strip_prefix('=') {
        let expr = expr.trim();
        let value = eval_arith(expr)?;
        let shown = if value.fract() == 0.0 && value.abs() < 1e15 {
            format!("{}", value as i64)
        } else {
            format!("{value:.6}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        return Some(format!("{expr} = {shown}"));
    }
    let (command, rest) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
    match command {
        "/ts" => Some(format!("<t:{now_unix}:f>")),
        "/b64e" if !rest.is_empty() => Some(b64_encode(rest.as_bytes())),
        "/b64d" if !rest.is_empty() => b64_decode(rest),
        "/roll" => {
            let (count, sides) = rest.trim().split_once('d')?;
            let count: u32 = if count.is_empty() {
                1
            } else {
                count.parse().ok()?
            };
            let sides: u32 = sides.parse().ok()?;
            if !(1..=100).contains(&count) || !(2..=1000).contains(&sides) {
                return None;
            }
            let mut state = seed ^ now_unix.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut rolls = Vec::new();
            for _ in 0..count {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                rolls.push(state % u64::from(sides) + 1);
            }
            let total: u64 = rolls.iter().sum();
            Some(format!(
                "Rolled {count}d{sides}: {} (total {total})",
                rolls
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
        "/convert" => {
            let mut parts = rest.split_whitespace();
            let amount: f64 = parts.next()?.parse().ok()?;
            let from = parts.next()?;
            let to = parts.next()?;
            let factor = match (from, to) {
                ("km", "mi") => 0.621_371,
                ("mi", "km") => 1.609_34,
                ("kg", "lb") => 2.204_62,
                ("lb", "kg") => 0.453_592,
                ("m", "ft") => 3.280_84,
                ("ft", "m") => 0.304_8,
                ("c", "f") => {
                    return Some(format!("{amount}°C = {:.1}°F", amount * 9.0 / 5.0 + 32.0));
                }
                ("f", "c") => {
                    return Some(format!("{amount}°F = {:.1}°C", (amount - 32.0) * 5.0 / 9.0));
                }
                _ => return None,
            };
            Some(format!("{amount} {from} = {:.3} {to}", amount * factor))
        }
        _ => None,
    }
}

/// Channel names without decorative emoji and separators.
pub fn clean_channel_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .collect();
    let kept = kept.trim_matches(['-', '_', ' ']).to_owned();
    if kept.is_empty() {
        name.to_owned()
    } else {
        kept
    }
}

/// Whether a message body hits the hidden-words list.
pub fn hits_hidden_words(body: &str, words: &str) -> bool {
    let body = body.to_lowercase();
    words
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .any(|word| body.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xpire2_defaults_are_off_except_display_helpers() {
        let settings = Xpire2::default();
        assert!(!settings.archive_messages);
        assert!(!settings.friend_log);
        assert!(!settings.custom_activity);
        assert!(!settings.fake_deafen);
        assert!(!settings.scheduled);
        assert!(!settings.undo_send);
        assert!(settings.char_counter);
        assert!(settings.copy_suite);
    }

    #[test]
    fn xpire_rpc_full_field_set_validates() {
        let rpc = crate::chat::RpcConfig {
            kind: 2,
            application_id: "123456789012345678".into(),
            name: "Song".into(),
            details: "Album".into(),
            state: "Artist".into(),
            large_image: "cover".into(),
            large_text: "Cover".into(),
            small_image: "https://example.com/s.png".into(),
            small_text: "Small".into(),
            button1_label: "Site".into(),
            button1_url: "https://example.com".into(),
            button2_label: "Two".into(),
            button2_url: "https://example.org".into(),
            party_id: "party".into(),
            party_current: "2".into(),
            party_max: "5".into(),
            timestamp_mode: 1,
            start_minutes_ago: "30".into(),
            ..Default::default()
        };
        let shown = rpc.validate(10_000_000, 10_000_000).unwrap();
        assert_eq!(shown.kind, 2);
        assert_eq!(shown.buttons.len(), 2);
        assert_eq!(shown.party_size, Some((2, 5)));
        assert_eq!(shown.start_ms, Some(10_000_000 - 30 * 60_000));
        assert_eq!(shown.large_image.as_deref(), Some("cover"));
    }

    #[test]
    fn xpire_rpc_rejects_bad_fields() {
        let base = crate::chat::RpcConfig {
            name: "Game".into(),
            ..Default::default()
        };
        assert!(base.validate(0, 0).is_ok());
        let mut bad = base.clone();
        bad.application_id = "123".into();
        assert!(bad.validate(0, 0).is_err());
        bad = base.clone();
        bad.large_image = "cover".into();
        assert!(bad.validate(0, 0).is_err(), "pictures need an app id");
        bad = base.clone();
        bad.button1_label = "Site".into();
        assert!(bad.validate(0, 0).is_err());
        bad = base.clone();
        bad.kind = 1;
        assert!(bad.validate(0, 0).is_err(), "streaming needs a stream link");
        bad.stream_url = "https://twitch.tv/you".into();
        assert!(bad.validate(0, 0).is_ok());
        bad = base.clone();
        bad.timestamp_mode = 3;
        bad.start_unix = "200".into();
        bad.end_unix = "100".into();
        assert!(bad.validate(0, 0).is_err());
        bad.end_unix = "300".into();
        let shown = bad.validate(0, 0).unwrap();
        assert_eq!(shown.start_ms, Some(200_000));
        assert_eq!(shown.end_ms, Some(300_000));
        bad = base;
        bad.kind = 4;
        bad.name = String::new();
        assert!(bad.validate(0, 0).is_err());
        bad.state = "vibing".into();
        assert_eq!(bad.validate(0, 0).unwrap().name, "Custom Status");
    }

    #[test]
    fn xpire_rpc_show_build_appends_the_build_line() {
        let mut rpc = crate::chat::RpcConfig {
            name: "xpire".into(),
            state: "vibing".into(),
            show_build: true,
            ..Default::default()
        };
        let shown = rpc.validate(0, 0).unwrap();
        assert_eq!(
            shown.state.as_deref(),
            Some(crate::chat::rpc_state_with_build("vibing", true).as_str())
        );
        assert!(shown.state.as_deref().unwrap().starts_with("vibing · "));
        rpc.state = String::new();
        assert_eq!(
            rpc.validate(0, 0).unwrap().state.as_deref(),
            Some(crate::chat::rpc_build_label().as_str())
        );
        rpc.state = "x".repeat(128);
        assert!(rpc.validate(0, 0).is_err(), "state plus build is too long");
        rpc.show_build = false;
        assert_eq!(
            rpc.validate(0, 0).unwrap().state.as_deref(),
            Some(&*"x".repeat(128))
        );
    }

    #[test]
    fn anonymous_names_keep_only_the_extension() {
        assert_eq!(anonymous_name("IMG_4021.PNG"), "file.png");
        assert_eq!(anonymous_name("my taxes 2026.pdf"), "file.pdf");
        assert_eq!(anonymous_name("README"), "file");
        assert_eq!(anonymous_name(".hidden"), "file");
        assert_eq!(anonymous_name("archive.tar.gz"), "file.gz");
    }

    #[test]
    fn embed_fixes_rewrite_spotify_and_youtube() {
        assert_eq!(
            fixed_embed_link("https://open.spotify.com/intl-de/track/abc?si=x").as_deref(),
            Some("https://open.spotify.com/track/abc?si=x")
        );
        assert_eq!(
            fixed_embed_link("https://youtu.be/abc123?t=42").as_deref(),
            Some("https://www.youtube.com/watch?v=abc123&t=42")
        );
        assert_eq!(fixed_embed_link("https://example.com/x"), None);
        let body = "see https://youtu.be/abc and `https://youtu.be/keep`";
        assert_eq!(
            fix_embed_links(body),
            "see https://www.youtube.com/watch?v=abc and `https://youtu.be/keep`"
        );
    }

    #[test]
    fn observation_store_caps_dedupes_and_clears() {
        let dir = std::env::temp_dir().join(format!("xpire2-test-{}", std::process::id()));
        let mut store = ObservedStore::new(dir.clone());
        store.log("friend", "", "sam came online".into(), 1, 2);
        store.log("friend", "", "sam came online".into(), 2, 2);
        store.log("voice", "room", "sam joined voice".into(), 3, 2);
        store.log("voice", "room", "sam left voice".into(), 4, 2);
        assert_eq!(store.counts(), (2, 0));
        store.archive(
            Archived {
                item: "d:1".into(),
                room: "room".into(),
                author: "sam".into(),
                body: "hello".into(),
                timestamp: 1,
            },
            10,
        );
        store.archive(
            Archived {
                item: "d:1".into(),
                room: "room".into(),
                author: "sam".into(),
                body: "hello again".into(),
                timestamp: 1,
            },
            10,
        );
        assert_eq!(store.counts(), (2, 1));
        assert_eq!(store.archived()[0].body, "hello again");
        assert!(store.export_text().contains("sam: hello again"));
        store.clear();
        assert_eq!(store.counts(), (0, 0));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn xpire_easy_transforms() {
        // Mimic targets split on commas only: a spaced name is one.
        assert_eq!(parse_mimic_users("sam smith"), ["sam smith"]);
        assert_eq!(
            parse_mimic_users("sam smith, jo jones, 12345"),
            ["sam smith", "jo jones", "12345"]
        );
        assert!(parse_mimic_users("").is_empty());
        assert!(parse_mimic_users(" , ").is_empty());
        assert_eq!(auto_spoiler("hi"), "||hi||");
        assert_eq!(auto_spoiler("||hi||"), "||hi||");
        assert_eq!(remove_hidden_chars("a\u{200b}b\u{202e}c"), "abc");
        let polish = PolishOptions::default();
        assert_eq!(polish_wording("hello there", polish), "Hello there.");
        assert_eq!(polish_wording("already done!", polish), "Already done!");
        // Each pick on its own, and none of them.
        let only = |first, stop, sentences| PolishOptions {
            capitalize_first: first,
            full_stop: stop,
            capitalize_sentences: sentences,
        };
        assert_eq!(
            polish_wording("hello there", only(true, false, false)),
            "Hello there"
        );
        assert_eq!(
            polish_wording("hello there", only(false, true, false)),
            "hello there."
        );
        assert_eq!(
            polish_wording("hello there. how are you? fine", only(false, false, true)),
            "hello there. How are you? Fine"
        );
        assert_eq!(
            polish_wording("hello there. how are you", only(true, true, true)),
            "Hello there. How are you."
        );
        assert_eq!(
            polish_wording("  hello there  ", only(false, false, false)),
            "  hello there  "
        );
        assert_eq!(polish_wording("/roll 2d6", polish), "/roll 2d6");
        // A decimal point is not a sentence end.
        assert_eq!(
            polish_wording("it is 3.5 or so", only(false, false, true)),
            "it is 3.5 or so"
        );
        // A sentence starting with a digit keeps the word after it.
        assert_eq!(
            polish_wording("done. 3 cats", only(false, false, true)),
            "done. 3 cats"
        );
        assert_eq!(
            polish_wording("done! 3 cats. more here", only(false, false, true)),
            "done! 3 cats. More here"
        );
        // A single-letter abbreviation is not a sentence end, but a
        // real end after one still counts.
        assert_eq!(
            polish_wording("use e.g. cats, i.e. pets", only(false, false, true)),
            "use e.g. cats, i.e. pets"
        );
        assert_eq!(
            polish_wording("e.g. cats are done. more here", only(false, false, true)),
            "e.g. cats are done. More here"
        );
        // No space after the end, no capital.
        assert_eq!(
            polish_wording("done.next one", only(false, false, true)),
            "done.next one"
        );
        assert!(text_shortcuts("(shrug)").contains('ツ'));
        assert!(looks_personal("mail me at a@b.co"));
        assert!(looks_personal("call 5551234567"));
        assert!(!looks_personal("see you at 5"));
        assert_eq!(clean_channel_name("✨・general-chat"), "general-chat");
        assert!(hits_hidden_words("this SPAM here", "spam, eggs"));
        assert!(!hits_hidden_words("ham", "spam"));
    }

    #[test]
    fn xpire_composer_tools() {
        assert_eq!(composer_tool("=2+3*4", 0, 1).unwrap(), "2+3*4 = 14");
        assert_eq!(composer_tool("=(2+3)*4", 0, 1).unwrap(), "(2+3)*4 = 20");
        assert_eq!(composer_tool("/ts", 42, 1).unwrap(), "<t:42:f>");
        assert_eq!(composer_tool("/b64e hello", 0, 1).unwrap(), "aGVsbG8=");
        assert_eq!(composer_tool("/b64d aGVsbG8=", 0, 1).unwrap(), "hello");
        let roll = composer_tool("/roll 2d6", 7, 9).unwrap();
        assert!(roll.starts_with("Rolled 2d6:"), "{roll}");
        assert!(
            composer_tool("/convert 5 km mi", 0, 1)
                .unwrap()
                .contains("3.107")
        );
        assert!(composer_tool("just text", 0, 1).is_none());
    }

    #[test]
    fn xpire_risk_timeline_queues_ghost_react_and_mimic() {
        use std::sync::Arc;
        let mut app = super::super::Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_auto_react = true;
        app.state.xpire2.risk_mimic = true;
        app.state.xpire2.risk_ghost_messages = true;
        app.state.xpire2.mimic_users = vec!["12345".into()];
        app.state.selected = Some("room".into());
        // As turning the switches on seeds it.
        app.state.xpire_seen_room = Some("room".into());
        let theirs = Arc::new(crate::chat::ChatMessage {
            item: "d:1".into(),
            author: "sam".into(),
            sender: "discord:12345".into(),
            body: "hello there".into(),
            timestamp: crate::clock::now_ms() / 1_000,
            can_react: true,
            ..Default::default()
        });
        app.xpire_risk_timeline("room", std::slice::from_ref(&theirs));
        assert_eq!(app.state.xpire_react_queue.len(), 1);
        assert_eq!(app.state.xpire_mimic_queue.len(), 1);
        // The same arrival again queues nothing twice.
        app.xpire_risk_timeline("room", std::slice::from_ref(&theirs));
        assert_eq!(app.state.xpire_react_queue.len(), 1);
        assert_eq!(app.state.xpire_mimic_queue.len(), 1);
        // A ghost send seen back queues its delete.
        app.xpire_ghost_sent("room", "boo");
        let mine = Arc::new(crate::chat::ChatMessage {
            item: "d:2".into(),
            own: true,
            body: "boo".into(),
            timestamp: crate::clock::now_ms() / 1_000,
            ..Default::default()
        });
        app.xpire_risk_timeline("room", &[mine]);
        assert_eq!(app.state.xpire_ghost_queue.len(), 1);
        assert!(app.state.xpire_ghost_pending.is_empty());
        // The original still stands in the loaded timeline.
        app.state.messages = Arc::new(vec![theirs]);
        // The tick sends all three, once their waits pass.
        let effects = app.xpire2_tick(crate::clock::now_ms() + 20_000);
        use super::super::Effect;
        use crate::chat::Command;
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::Backend(Command::Delete { .. })))
        );
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::Backend(Command::React { .. })))
        );
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::Backend(Command::Send { .. })))
        );
        // The mimic send is an own send, so ghost remembers it too.
        assert_eq!(app.state.xpire_ghost_pending.len(), 1);
        // Turning the master off clears what waits, and nothing new
        // is remembered.
        app.state.xpire2.risk_master = false;
        app.xpire2_tick(crate::clock::now_ms() + 30_000);
        app.xpire_ghost_sent("room", "boo");
        assert!(app.state.xpire_ghost_pending.is_empty());
    }

    #[test]
    fn xpire_history_is_not_an_arrival() {
        use std::sync::Arc;
        let mut app = super::super::Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_auto_react = true;
        app.state.xpire2.risk_mimic = true;
        app.state.xpire2.risk_ghost_messages = true;
        app.state.xpire2.mimic_users = vec!["12345".into()];
        app.state.selected = Some("room".into());
        app.state.xpire_seen_room = Some("room".into());
        let now = crate::clock::now_ms() / 1_000;
        let row = |item: &str, timestamp: u64| {
            Arc::new(crate::chat::ChatMessage {
                item: item.into(),
                author: "sam".into(),
                sender: "discord:12345".into(),
                body: "old news".into(),
                timestamp,
                can_react: true,
                ..Default::default()
            })
        };
        // Pagination and jump load unseen ids that are not new, and
        // an unknown timestamp proves nothing either.
        app.xpire_risk_timeline("room", &[row("d:old", now - 3_600), row("d:unknown", 0)]);
        assert!(app.state.xpire_react_queue.is_empty());
        assert!(app.state.xpire_mimic_queue.is_empty());
        // A genuinely new row still queues both.
        app.xpire_risk_timeline("room", &[row("d:new", now)]);
        assert_eq!(app.state.xpire_react_queue.len(), 1);
        assert_eq!(app.state.xpire_mimic_queue.len(), 1);
        // Ghost never takes an older identical own message, even in
        // a room that was not selected when the send went out.
        app.xpire_ghost_sent("elsewhere", "boo");
        let older = Arc::new(crate::chat::ChatMessage {
            item: "d:older".into(),
            own: true,
            body: "boo".into(),
            timestamp: now - 3_600,
            ..Default::default()
        });
        app.xpire_risk_timeline("elsewhere", &[older]);
        assert!(app.state.xpire_ghost_queue.is_empty());
        assert_eq!(app.state.xpire_ghost_pending.len(), 1);
        let mine = Arc::new(crate::chat::ChatMessage {
            item: "d:mine".into(),
            own: true,
            body: "boo".into(),
            timestamp: now,
            ..Default::default()
        });
        app.xpire_risk_timeline("elsewhere", &[mine]);
        assert_eq!(app.state.xpire_ghost_queue.len(), 1);
        // Back in the open room, as opening it seeds it.
        app.state.xpire_seen_room = Some("room".into());
        // Blocked, ignored, notice and unreactable rows are skipped.
        let mut blocked = (*row("d:blocked", now)).clone();
        blocked.blocked = true;
        let mut ignored = (*row("d:ignored", now)).clone();
        ignored.ignored = true;
        let mut notice = (*row("d:notice", now)).clone();
        notice.notice = Some(crate::chat::Notice {
            kind: crate::chat::NoticeKind::Joined,
            text: "joined".into(),
        });
        let mut plain = (*row("d:plain", now)).clone();
        plain.can_react = false;
        app.xpire_risk_timeline(
            "room",
            &[
                Arc::new(blocked),
                Arc::new(ignored),
                Arc::new(notice),
                Arc::new(plain),
            ],
        );
        assert_eq!(app.state.xpire_react_queue.len(), 1);
        // Only the unreactable row is mimicked; the rest are not.
        assert_eq!(app.state.xpire_mimic_queue.len(), 2);
    }

    #[test]
    fn xpire_mimic_matching_and_mention_neutralizing() {
        assert!(mimic_matches("12345", "discord:12345", "sam"));
        assert!(mimic_matches("discord:12345", "discord:12345", "sam"));
        assert!(mimic_matches("sam", "discord:12345", "sam"));
        assert!(!mimic_matches("1234", "discord:12345", "sam"));
        assert!(!mimic_matches("sam2", "discord:12345", "sam"));
        assert_eq!(
            neutralize_mentions("@everyone hi @here <@&999> <@!111> <@222>"),
            "@ everyone hi @ here @999 @111 @222"
        );
        assert_eq!(
            neutralize_mentions("@hereford @everyone2"),
            "@hereford @everyone2"
        );
        assert!(arrival_is_recent(1_000, 1_060_000));
        assert!(!arrival_is_recent(1_000, 1_121_000));
        assert!(!arrival_is_recent(0, 1_000_000));
    }

    #[test]
    fn xpire_mimic_copy_never_re_pings() {
        use std::sync::Arc;
        // Raw ping syntax is defused in the copied body itself.
        assert_eq!(
            neutralize_mentions("@room [@Bob](https://matrix.to/#/@bob:example)"),
            "@ room [@Bob] (https://matrix.to/#/@bob:example)"
        );
        // Display mentions stay display text: the mimic send
        // doesn't wire them, so @Bob, @Role, #general and a plain
        // @sam all leave as plain text that pings nobody, while
        // @everyone and raw syntax are defused.
        let mut app = super::super::Application::default();
        app.state.selected = Some("discord:10:21".into());
        let body = app.outgoing_body_wiring(
            "discord:10:21",
            "@Bob @Role #general @sam @everyone @here <@111> <@&222>",
            Vec::new(),
            false,
        );
        assert_eq!(body, "@Bob @Role #general @sam @ everyone @ here @111 @222");
        // And through the queue: a target's message mentioning
        // people is copied with no ping syntax in the send.
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_mimic = true;
        app.state.xpire2.mimic_users = vec!["12345".into()];
        app.state.selected = Some("room".into());
        app.state.xpire_seen_room = Some("room".into());
        let theirs = Arc::new(crate::chat::ChatMessage {
            item: "d:1".into(),
            author: "sam".into(),
            sender: "discord:12345".into(),
            body: "hey @Bob and @everyone in #general".into(),
            timestamp: crate::clock::now_ms() / 1_000,
            ..Default::default()
        });
        app.xpire_risk_timeline("room", std::slice::from_ref(&theirs));
        assert_eq!(app.state.xpire_mimic_queue.len(), 1);
        app.state.messages = Arc::new(vec![theirs]);
        let effects = app.xpire2_tick(crate::clock::now_ms() + 1_000);
        let sent: Vec<&str> = effects
            .iter()
            .filter_map(|effect| match effect {
                super::super::Effect::Backend(crate::chat::Command::Send { body, .. }) => {
                    Some(body.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(sent, ["hey @Bob and @ everyone in #general"]);
    }

    #[test]
    fn xpire_mimic_queue_rechecks_target_block_and_original() {
        use std::sync::Arc;
        let mut app = super::super::Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_mimic = true;
        app.state.xpire2.mimic_users = vec!["12345".into()];
        app.state.selected = Some("room".into());
        app.state.xpire_seen_room = Some("room".into());
        let now = crate::clock::now_ms();
        let row = |item: &str| {
            Arc::new(crate::chat::ChatMessage {
                item: item.into(),
                author: "sam".into(),
                sender: "discord:12345".into(),
                body: "copy me".into(),
                timestamp: now / 1_000,
                ..Default::default()
            })
        };
        let sends = |effects: &[super::super::Effect]| {
            effects
                .iter()
                .filter(|effect| {
                    matches!(
                        effect,
                        super::super::Effect::Backend(crate::chat::Command::Send { .. })
                    )
                })
                .count()
        };
        // Removed from the targets while queued: the copy goes
        // with the target, through the settings path commands use.
        app.xpire_risk_timeline("room", &[row("d:1")]);
        assert_eq!(app.state.xpire_mimic_queue.len(), 1);
        let mut settings = app.state.xpire2.clone();
        settings.mimic_users.clear();
        app.xpire2_settings(settings);
        assert!(app.state.xpire_mimic_queue.is_empty());
        // Blocked while queued: dropped at the tick.
        app.state.xpire2.mimic_users = vec!["12345".into()];
        app.xpire_risk_timeline("room", &[row("d:2")]);
        let mut blocked = (*row("d:2")).clone();
        blocked.blocked = true;
        app.state.messages = Arc::new(vec![Arc::new(blocked)]);
        assert_eq!(sends(&app.xpire2_tick(now + 60_000)), 0);
        assert!(app.state.xpire_mimic_queue.is_empty());
        // Original deleted while queued: absent from the loaded
        // timeline, so dropped at the tick.
        app.xpire_risk_timeline("room", &[row("d:3")]);
        app.state.messages = Arc::new(vec![]);
        assert_eq!(sends(&app.xpire2_tick(now + 60_000)), 0);
        // Still copied and still standing: sent.
        app.xpire_risk_timeline("room", &[row("d:4")]);
        app.state.messages = Arc::new(vec![row("d:4")]);
        assert_eq!(sends(&app.xpire2_tick(now + 60_000)), 1);
    }

    #[test]
    fn xpire_recent_history_older_than_the_timeline_is_not_an_arrival() {
        use std::sync::Arc;
        let mut app = super::super::Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_auto_react = true;
        app.state.xpire2.risk_mimic = true;
        app.state.xpire2.mimic_users = vec!["12345".into()];
        app.state.selected = Some("room".into());
        app.state.xpire_seen_room = Some("room".into());
        let now = crate::clock::now_ms() / 1_000;
        let row = |item: &str, timestamp: u64| {
            Arc::new(crate::chat::ChatMessage {
                item: item.into(),
                author: "sam".into(),
                sender: "discord:12345".into(),
                body: "news".into(),
                timestamp,
                can_react: true,
                ..Default::default()
            })
        };
        // The timeline already holds a row from now; a page of
        // history loaded behind it, half a minute old and unseen,
        // is recent but not an arrival.
        app.state.messages = Arc::new(vec![row("d:seen", now)]);
        app.state.xpire_seen_items.insert("d:seen".into());
        app.xpire_risk_timeline("room", &[row("d:history", now - 30)]);
        assert!(app.state.xpire_react_queue.is_empty());
        assert!(app.state.xpire_mimic_queue.is_empty());
        // A row no older than the timeline queues as before.
        app.xpire_risk_timeline("room", &[row("d:new", now)]);
        assert_eq!(app.state.xpire_react_queue.len(), 1);
        assert_eq!(app.state.xpire_mimic_queue.len(), 1);
    }

    #[test]
    fn xpire_ghost_covers_files_gifs_and_failed_sends() {
        use std::sync::Arc;
        let mut app = super::super::Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_ghost_messages = true;
        app.state.selected = Some("room".into());
        let now = crate::clock::now_ms() / 1_000;
        // Attachment-only: matched by wire name and size.
        app.xpire_ghost_sent_file("room", "file.png", 123);
        let mut with_file = crate::chat::ChatMessage {
            item: "d:file".into(),
            own: true,
            timestamp: now,
            ..Default::default()
        };
        with_file.attachments.push(crate::chat::Attachment {
            name: "file.png".into(),
            description: None,
            size: Some(123),
            image: true,
            dimensions: None,
            preview: None,
            preview_failed: false,
            placement: crate::chat::Placement::Message,
            from_embed: false,
            gif: None,
            spoiler: false,
            video: false,
            audio: false,
            url: None,
        });
        app.xpire_risk_timeline("room", &[Arc::new(with_file)]);
        assert_eq!(app.state.xpire_ghost_queue.len(), 1);
        // GIF picker: the row leaves the link out of its body.
        app.xpire_ghost_sent("room", "https://example.com/cat.gif");
        let gif = Arc::new(crate::chat::ChatMessage {
            item: "d:gif".into(),
            own: true,
            left_out: "https://example.com/cat.gif".into(),
            timestamp: now,
            ..Default::default()
        });
        app.xpire_risk_timeline("room", &[gif]);
        assert_eq!(app.state.xpire_ghost_queue.len(), 2);
        // A failed send's entry goes, so a later identical manual
        // send is not deleted in its place.
        app.xpire_ghost_sent("room", "boo");
        app.xpire_ghost_send_failed("room", "boo");
        assert!(app.state.xpire_ghost_pending.is_empty());
        let manual = Arc::new(crate::chat::ChatMessage {
            item: "d:manual".into(),
            own: true,
            body: "boo".into(),
            timestamp: now,
            ..Default::default()
        });
        app.xpire_risk_timeline("room", &[manual]);
        assert_eq!(app.state.xpire_ghost_queue.len(), 2);
    }

    #[test]
    fn xpire_typing_spoofer_ticks_in_the_open_room() {
        let mut app = super::super::Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_typing_spoofer = true;
        app.state.selected = Some("room".into());
        assert!(app.xpire2_waiting());
        let now = crate::clock::now_ms();
        let effects = app.xpire2_tick(now);
        assert_eq!(effects.len(), 1);
        // Not again inside the backend's eight-second throttle;
        // again at eight and a half, before the indicator lapses.
        assert!(app.xpire2_tick(now + 1_000).is_empty());
        assert!(app.xpire2_tick(now + 8_000).is_empty());
        assert_eq!(app.xpire2_tick(now + 8_500).len(), 1);
    }

    #[test]
    fn xpire_upload_result_joins_the_draft_and_unstages() {
        let mut app = super::super::Application::default();
        app.state.xpire_upload_pending =
            Some(("room".into(), std::path::PathBuf::from("/tmp/big.bin")));
        app.state.drafts.insert("room".into(), "see".into());
        app.xpire_upload_result("https://example.com/big.bin\nextra");
        assert_eq!(
            app.state.drafts.get("room").map(String::as_str),
            Some("see https://example.com/big.bin")
        );
        // An answer without a link adds nothing.
        app.state.xpire_upload_pending =
            Some(("room".into(), std::path::PathBuf::from("/tmp/big.bin")));
        app.xpire_upload_result("done");
        assert_eq!(
            app.state.drafts.get("room").map(String::as_str),
            Some("see https://example.com/big.bin")
        );
    }
}

use super::{Application, Effect};
use crate::chat::Command;

/// A button on xpire's settings page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Forget the whole observation store.
    ClearObserved,
    /// Write the observation store to a text file in the data folder.
    ExportObserved,
    /// Schedule the open room's draft this many minutes from now.
    ScheduleDraft(u64),
    /// Cancel one scheduled or slowmode-held message.
    CancelScheduled(u64),
    /// Take back the send undo-send is holding; the draft returns.
    UndoHeld,
    /// Join the last voice room again.
    RejoinVoice,
    /// Write the open conversation's loaded messages to a text file.
    ExportLoaded,
    /// Write the open server's emoji list (names and picture links)
    /// to a text file in the data folder.
    ExportEmojis,
    /// Clone one custom emoji into the open room's server.
    CloneEmoji {
        name: String,
        id: String,
        animated: bool,
    },
    /// Write the friends list to a text file in the data folder.
    ExportFriends,
    /// A local reminder this many minutes from now.
    RemindMe(u64),
    /// Export loaded plus archived messages, capped, to a local file.
    ExportHistory,
    /// Queue own loaded messages for slow deletion. Account-risk.
    BulkDeleteOwn,
    /// Stop a bulk delete queue.
    CancelBulkDelete,
    /// Start or stop the call recorder: a local WAV of what is heard.
    ToggleRecording,
    /// One external fetch: reviews, dearrow, translate, ping.
    External(&'static str),
    /// Upload the first staged file to the user's upload host.
    UploadStaged,
    /// Show a notice, for a settings button with nothing to do.
    Notice(&'static str),
    /// List the staged zip files' contents in a notice.
    ZipPreview,
}

impl Application {
    pub(super) fn xpire2_settings(&mut self, settings: Xpire2) -> Vec<Effect> {
        let was = std::mem::replace(&mut self.state.xpire2, settings);
        let now = self.state.xpire2.clone();
        // A fetch whose switch went off while it was out is dropped:
        // its answer never shows.
        if self
            .state
            .xpire_external_pending
            .is_some_and(|(kind, _, _)| !self.xpire_external_on(kind))
        {
            self.state.xpire_external_pending = None;
            self.state.xpire_upload_pending = None;
        }
        if now.drafts_persist
            && !was.drafts_persist
            && let Some(root) = self.state.xpire_data_dir.clone()
        {
            for (room, text) in read_drafts(&root.join("xpire-drafts.json"))
                .into_iter()
                .filter(|(_, text)| !super::xpire_commands::is_command_draft(text))
            {
                self.state.drafts.entry(room).or_insert(text);
            }
        }
        let mut effects = Vec::new();
        if now.hide_words_on != was.hide_words_on || now.hide_words != was.hide_words {
            let all = match self.with_blocked.take() {
                Some((all, shown)) if std::sync::Arc::ptr_eq(&shown, &self.state.messages) => all,
                _ => self.state.messages.clone(),
            };
            self.state.messages = self.without_blocked(all);
        }
        // Custom activity and fake deafen change what others see, so
        // they are told at once when they change.
        if now.custom_activity != was.custom_activity
            || now.rpc != was.rpc
            || now.hide_rich_presence != was.hide_rich_presence
        {
            let shown = if now.custom_activity && !now.hide_rich_presence {
                let since = *self
                    .state
                    .xpire_rpc_since
                    .get_or_insert_with(crate::clock::now_ms);
                now.rpc.validate(crate::clock::now_ms(), since).ok()
            } else {
                self.state.xpire_rpc_since = None;
                None
            };
            if shown.is_none() && now.custom_activity {
                // Invalid for now; elapsed time starts when it applies.
                self.state.xpire_rpc_since = None;
            }
            effects.push(Effect::Backend(Command::Discord(
                crate::chat::DiscordCommand::XpireActivity(shown),
            )));
        }
        if now.fake_deafen != was.fake_deafen {
            crate::discord_voice::set_fake_deafen(now.fake_deafen);
            effects.push(Effect::Backend(Command::Voice(
                crate::voice::Command::FakeDeafen(now.fake_deafen),
            )));
        }
        if (now.custom_idle != was.custom_idle
            || now.custom_idle_minutes != was.custom_idle_minutes)
            && let Some((since, show_idle)) = self.state.away_told
        {
            effects.extend(self.tell_discord_away(since, show_idle));
        }
        // Sticky voice and voice stats only record while on.
        // Turning sticky on while already in voice remembers that
        // room at once, not only the next join.
        if now.sticky_voice && !was.sticky_voice {
            self.state.xpire_last_voice = self.state.voice.room.clone();
        }
        if !now.sticky_voice {
            self.state.xpire_last_voice = None;
        }
        if now.voice_stats
            && !was.voice_stats
            && self.state.xpire_voice_since.is_none()
            && let Some(room) = self.state.voice.room.clone()
        {
            self.state.xpire_voice_since = Some((room, crate::clock::now_ms()));
        }
        if !now.voice_stats {
            self.state.xpire_voice_since = None;
        }
        // Turning the recorder off stops a recording where it is.
        if !now.call_recorder && self.state.xpire_recording_since.is_some() {
            self.xpire_stop_recording("Recording stopped.");
        }
        if !now.big_upload {
            self.state.xpire_upload_pending = None;
        }
        // Account-risk switches: master and their own, both.
        let platform = now.risk_master && now.risk_platform_spoof;
        if platform != (was.risk_master && was.risk_platform_spoof) {
            effects.push(Effect::Backend(Command::Discord(
                crate::chat::DiscordCommand::XpirePlatformSpoof(platform),
            )));
            self.state.notice = Some("Platform spoof applies on next reconnect.".into());
        }
        let no_ptt = now.risk_master && now.risk_no_ptt;
        if no_ptt != (was.risk_master && was.risk_no_ptt) {
            crate::push_to_talk::set_override(no_ptt);
        }
        if !now.risk_master || !now.risk_ghost_messages {
            self.state.xpire_ghost_pending.clear();
            self.state.xpire_ghost_queue.clear();
        }
        if !now.risk_master || !now.risk_auto_react {
            self.state.xpire_react_queue.clear();
        }
        if !now.risk_master || !now.risk_mimic {
            self.state.xpire_mimic_queue.clear();
        }
        // A target removed or cleared, by command or in Settings,
        // takes its queued copies with it: they were copied under
        // a target list that no longer names their sender.
        if now.mimic_users != was.mimic_users {
            self.state
                .xpire_mimic_queue
                .retain(|(_, _, _, sender, author, _)| {
                    now.mimic_users
                        .iter()
                        .any(|who| mimic_matches(who.trim(), sender, author))
                });
        }
        // Toggling either bulk-delete switch, or either being
        // off, cancels an arm: a confirm after a toggle must not
        // run an arm made under the old switch state.
        if now.risk_master != was.risk_master
            || now.risk_bulk_delete != was.risk_bulk_delete
            || !now.risk_master
            || !now.risk_bulk_delete
        {
            self.state.xpire_bulk_armed = None;
        }
        // Auto react and mimic only act on messages arriving after
        // they are turned on: seed what is already loaded.
        let react_on = now.risk_master && now.risk_auto_react;
        let mimic_on = now.risk_master && now.risk_mimic;
        let was_react = was.risk_master && was.risk_auto_react;
        let was_mimic = was.risk_master && was.risk_mimic;
        if (react_on && !was_react)
            || (mimic_on && (!was_mimic || now.mimic_users != was.mimic_users))
        {
            self.state.xpire_seen_items = self
                .state
                .messages
                .iter()
                .map(|message| message.item.clone())
                .collect();
            self.state.xpire_seen_room = self.state.selected.clone();
        }
        // Quest and badge automation starts, or closes out, at once
        // when its switches change.
        effects.extend(self.xpire_auto_tick(crate::clock::now_ms()));
        effects
    }

    /// A message xpire is about to send, remembered for ghost
    /// messages: when it shows back as a real own message, it is
    /// queued for deletion. Own messages already loaded with the
    /// same body are excluded, so an older twin is never taken.
    pub(super) fn xpire_ghost_sent(&mut self, room: &str, body: &str) {
        if body.trim().is_empty() {
            return;
        }
        let exclude: Vec<String> = if self.state.selected.as_deref() == Some(room) {
            self.state
                .messages
                .iter()
                .filter(|message| {
                    message.own
                        && !message.local
                        && (message.body == body || message.left_out == body)
                })
                .map(|message| message.item.clone())
                .collect()
        } else {
            Vec::new()
        };
        self.xpire_ghost_register(room, body.to_owned(), exclude);
    }

    /// An attachment-only send, remembered by the file's wire name
    /// and size: its row has no body to match on.
    pub(super) fn xpire_ghost_sent_file(&mut self, room: &str, name: &str, size: u64) {
        let key = ghost_file_key(name, size);
        let exclude: Vec<String> = if self.state.selected.as_deref() == Some(room) {
            self.state
                .messages
                .iter()
                .filter(|message| message.own && !message.local && ghost_key_matches(&key, message))
                .map(|message| message.item.clone())
                .collect()
        } else {
            Vec::new()
        };
        self.xpire_ghost_register(room, key, exclude);
    }

    fn xpire_ghost_register(&mut self, room: &str, key: String, exclude: Vec<String>) {
        let xp = &self.state.xpire2;
        if !xp.risk_master || !xp.risk_ghost_messages {
            return;
        }
        if self.state.xpire_ghost_pending.len() >= 20 {
            return;
        }
        let sent_at = crate::clock::now_ms();
        self.state.xpire_ghost_pending.push((
            room.to_owned(),
            key,
            exclude,
            sent_at,
            sent_at + 300_000,
        ));
    }

    /// A send failed: its ghost entry goes, so a later identical
    /// manual send is never deleted in its place. An empty body
    /// was an attachment-only send, whose file entries go.
    pub(super) fn xpire_ghost_send_failed(&mut self, room: &str, body: &str) {
        if let Some(at) =
            self.state
                .xpire_ghost_pending
                .iter()
                .position(|(pending_room, key, _, _, _)| {
                    pending_room == room
                        && if body.trim().is_empty() {
                            key.starts_with(GHOST_FILE_PREFIX)
                        } else {
                            key == body
                        }
                })
        {
            self.state.xpire_ghost_pending.remove(at);
        }
    }

    /// New rows in the open room, for the account-risk switches
    /// that act on arrivals: ghost matching, auto react, mimic.
    /// Only messages arriving after a switch turned on count; a
    /// room opened since seeds without acting.
    pub(super) fn xpire_risk_timeline(
        &mut self,
        room: &str,
        messages: &[std::sync::Arc<crate::chat::ChatMessage>],
    ) {
        let xp = self.state.xpire2.clone();
        if !xp.risk_master {
            return;
        }
        let now = crate::clock::now_ms();
        if xp.risk_ghost_messages && !self.state.xpire_ghost_pending.is_empty() {
            for message in messages
                .iter()
                .filter(|message| message.own && !message.local && !message.deleted)
            {
                if let Some(at) = self.state.xpire_ghost_pending.iter().position(
                    |(pending_room, body, exclude, sent_at, _)| {
                        pending_room == room
                            && ghost_key_matches(body, message)
                            && !exclude.contains(&message.item)
                            // Only the send itself, never an older twin
                            // history loaded later: its timestamp is at
                            // or after the send, to the second. An
                            // unknown timestamp cannot prove that.
                            && message.timestamp != 0
                            && message.timestamp >= sent_at / 1_000
                    },
                ) {
                    self.state.xpire_ghost_pending.remove(at);
                    if self.state.xpire_ghost_queue.len() < 20
                        && !self
                            .state
                            .xpire_ghost_queue
                            .iter()
                            .any(|(_, item, _)| item == &message.item)
                    {
                        self.state.xpire_ghost_queue.push((
                            room.to_owned(),
                            message.item.clone(),
                            now + 10_000,
                        ));
                    }
                }
            }
        }
        let react_on = xp.risk_auto_react;
        let mimic_on = xp.risk_mimic;
        if !react_on && !mimic_on {
            return;
        }
        if self.state.xpire_seen_room.as_deref() != Some(room) {
            self.state.xpire_seen_items = messages
                .iter()
                .map(|message| message.item.clone())
                .collect();
            self.state.xpire_seen_room = Some(room.to_owned());
            return;
        }
        // The newest row the timeline held before this arrival.
        // An unseen row older than it came from history — a page
        // loaded by scrolling or a jump — however recent it is;
        // a live arrival is never older than what already showed.
        let previous_newest = if self.state.selected.as_deref() == Some(room) {
            self.state
                .messages
                .iter()
                .filter(|message| !message.local)
                .map(|message| message.timestamp)
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        for message in messages {
            if !self.state.xpire_seen_items.insert(message.item.clone()) {
                continue;
            }
            if message.own || message.local || message.deleted {
                continue;
            }
            // History loaded by pagination or a jump is not an
            // arrival: only messages sent moments ago, and no
            // older than the timeline already held, count. An
            // unknown timestamp cannot prove it is new.
            if !arrival_is_recent(message.timestamp, now) || message.timestamp < previous_newest {
                continue;
            }
            if message.blocked || message.ignored || message.notice.is_some() {
                continue;
            }
            if react_on
                && message.can_react
                && !message
                    .reactions
                    .iter()
                    .any(|reaction| reaction.mine && reaction.key == "👍")
                && self.state.xpire_react_queue.len() < 20
            {
                let due = self
                    .state
                    .xpire_react_queue
                    .last()
                    .map_or(now, |(_, _, due)| (due + 2_000).max(now));
                self.state
                    .xpire_react_queue
                    .push((room.to_owned(), message.item.clone(), due));
            }
            if mimic_on
                && xp
                    .mimic_users
                    .iter()
                    .any(|who| mimic_matches(who.trim(), &message.sender, &message.author))
                && !message.body.trim().is_empty()
                && message.body.len() <= 2_000
                && !super::xpire3::is_secret(&message.body)
                && self.state.xpire_mimic_queue.len() < 5
            {
                let due = self
                    .state
                    .xpire_mimic_queue
                    .last()
                    .map_or(now, |(_, _, due, ..)| (due + 5_000).max(now));
                self.state.xpire_mimic_queue.push((
                    room.to_owned(),
                    neutralize_mentions(&message.body),
                    due,
                    message.sender.clone(),
                    message.author.clone(),
                    message.item.clone(),
                ));
            }
        }
        if self.state.xpire_seen_items.len() > 5_000 {
            self.state.xpire_seen_items = messages
                .iter()
                .map(|message| message.item.clone())
                .collect();
        }
    }

    pub(super) fn xpire2_refresh_log(&mut self) {
        if let Some(store) = self.state.xpire_observed.as_mut() {
            let lines = store.log_lines();
            let start = lines.len().saturating_sub(30);
            self.state.xpire_log_recent = lines[start..].to_vec();
        }
    }

    /// A log line, if that kind is being watched.
    pub(super) fn xpire2_log(&mut self, kind: &str, room: &str, text: String) {
        let on = match kind {
            "friend" => self.state.xpire2.friend_log,
            "voice" => self.state.xpire2.voice_log,
            "audit" => self.state.xpire2.audit_watch,
            "profile" => self.state.xpire2.profile_history,
            "removed" => self.state.xpire2.alert_removed,
            _ => false,
        };
        if !on {
            return;
        }
        let cap = self.state.xpire2.observation_cap;
        if let Some(store) = self.state.xpire_observed.as_mut() {
            store.log(kind, room, text, crate::clock::now_ms(), cap);
        }
        self.xpire2_refresh_log();
    }

    /// Archive the arriving timeline's real rows, when asked. Only
    /// rows xpire has seen, like keep-deleted; fake rows never enter.
    pub(super) fn xpire2_archive(
        &mut self,
        room: &str,
        messages: &[std::sync::Arc<crate::chat::ChatMessage>],
    ) {
        if !self.state.xpire2.archive_messages {
            return;
        }
        let cap = self.state.xpire2.observation_cap;
        if let Some(store) = self.state.xpire_observed.as_mut() {
            for message in messages.iter().filter(|m| !m.local && !m.deleted) {
                store.archive(
                    Archived {
                        item: message.item.clone(),
                        room: room.to_owned(),
                        author: message.author.clone(),
                        body: message.body.clone(),
                        timestamp: message.timestamp,
                    },
                    cap,
                );
            }
        }
    }

    /// Whether this account is deafened, by itself or by the
    /// server: either way it is not hearing the call.
    fn xpire_deafened(&self) -> bool {
        self.state.voice.deafened
            || self
                .state
                .voice
                .participants
                .iter()
                .any(|person| person.local && person.server_deafened)
    }

    /// Stop the call recording, waiting for its file to finalize,
    /// and say honestly how it ended: saved, or the writer's
    /// failure with whatever part was written.
    pub(super) fn xpire_stop_recording(&mut self, done: &str) {
        let path = self.state.xpire_recording_path.take();
        self.state.xpire_recording_since = None;
        self.state.xpire_recording_room = None;
        self.state.notice = Some(match crate::recorder::stop() {
            Ok(_) => match path {
                Some(path) => format!("{done} Saved to {}.", path.display()),
                None => done.to_owned(),
            },
            Err(error) => match path {
                Some(path) => format!(
                    "Recording failed: {error}. What was written is in {}.",
                    path.display()
                ),
                None => format!("Recording failed: {error}."),
            },
        });
    }

    pub(super) fn xpire2_act(&mut self, act: Act) -> Vec<Effect> {
        match act {
            Act::ClearObserved => {
                if let Some(store) = self.state.xpire_observed.as_mut() {
                    store.clear();
                }
                self.state.xpire_log_recent.clear();
                self.state.notice = Some("xpire's local log and archive are cleared.".into());
                vec![]
            }
            Act::ExportObserved => {
                let text = self
                    .state
                    .xpire_observed
                    .as_mut()
                    .map(|store| store.export_text())
                    .unwrap_or_default();
                self.xpire2_write_export("xpire-observed.txt", &text)
            }
            Act::ExportLoaded => {
                let mut text = String::from("xpire loaded messages\n");
                for message in self.state.messages.iter() {
                    let _ = writeln!(text, "{}: {}", message.author, message.body);
                }
                self.xpire2_write_export("xpire-messages.txt", &text)
            }
            Act::ExportEmojis => self.xpire2_export_emojis(),
            Act::ExportFriends => {
                let mut text = String::from("xpire friends\n");
                for friend in &self.state.friends {
                    let _ = writeln!(text, "{} ({})", friend.name, friend.id);
                }
                self.xpire2_write_export("xpire-friends.txt", &text)
            }
            Act::ExportHistory => {
                if !self.state.xpire2.history_export {
                    self.state.notice = Some("Turn on channel history export first.".into());
                    return vec![];
                }
                let cap = self.state.xpire2.observation_cap.max(1);
                let mut text = String::from("xpire channel history export\n");
                for message in self.state.messages.iter().take(cap) {
                    let _ = writeln!(text, "{}: {}", message.author, message.body);
                }
                if let Some(store) = self.state.xpire_observed.as_mut() {
                    text.push_str("\narchived\n");
                    for row in store.archived().iter().take(cap) {
                        let _ = writeln!(text, "[{}] {}: {}", row.room, row.author, row.body);
                    }
                }
                self.xpire2_write_export("xpire-history.txt", &text)
            }
            Act::BulkDeleteOwn => {
                if !self.state.xpire2.risk_master || !self.state.xpire2.risk_bulk_delete {
                    self.state.notice =
                        Some("Turn on account-risk features and bulk delete first.".into());
                    return vec![];
                }
                let Some(room) = self.state.selected.clone() else {
                    return vec![];
                };
                let targets = super::xpire3::bulk_delete_targets(&self.state.messages, 100);
                let now = crate::clock::now_ms();
                self.state.xpire_bulk_queue = targets
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        (
                            room.clone(),
                            item.clone(),
                            now + index as u64 * super::xpire3::bulk_delay_ms(0),
                        )
                    })
                    .collect();
                self.state.notice = Some(format!(
                    "Deleting {} of your messages slowly. Cancel on the QoL page.",
                    targets.len()
                ));
                vec![]
            }
            Act::CancelBulkDelete => {
                self.state.xpire_bulk_queue.clear();
                self.state.xpire_bulk_armed = None;
                self.state.notice = Some("Bulk delete stopped.".into());
                vec![]
            }
            Act::ToggleRecording => {
                if self.state.xpire_recording_since.is_some() {
                    self.xpire_stop_recording("Recording stopped.");
                    return vec![];
                }
                if !self.state.xpire2.call_recorder {
                    self.state.notice = Some("Turn on the call recorder first.".into());
                    return vec![];
                }
                // Only a Discord call this account is in, hearing:
                // deafened or elsewhere, nothing would be recorded
                // and the indicator would be a false claim.
                let Some(room) = self.state.voice.room.clone() else {
                    self.state.notice =
                        Some("Join a call first. The recorder records a call you are in.".into());
                    return vec![];
                };
                if crate::network::Network::of(&room) != crate::network::Network::Discord {
                    self.state.notice = Some(
                        "The call recorder only records Discord calls, so nothing started.".into(),
                    );
                    return vec![];
                }
                if self.state.voice.phase != crate::voice::Phase::Connected {
                    self.state.notice = Some(
                        "The call is not connected yet. Start recording once you are in it.".into(),
                    );
                    return vec![];
                }
                if self.xpire_deafened() {
                    self.state.notice = Some(
                        "You are deafened, so there is nothing to record. Undeafen first.".into(),
                    );
                    return vec![];
                }
                let Some(root) = self.state.xpire_data_dir.clone() else {
                    self.state.notice = Some("xpire doesn't know its data folder yet.".into());
                    return vec![];
                };
                match crate::recorder::start(&root, crate::clock::now_ms()) {
                    Ok(path) => {
                        self.state.xpire_recording_since = Some(crate::clock::now_ms());
                        self.state.xpire_recording_room = Some(room);
                        self.state.notice = Some(format!(
                            "Recording what you hear to {}. Tell the call. It stops when you leave, and the bar at the top of the window stops it too.",
                            path.display()
                        ));
                        self.state.xpire_recording_path = Some(path);
                    }
                    Err(error) => {
                        self.state.xpire_recording_since = None;
                        self.state.xpire_recording_path = None;
                        self.state.xpire_recording_room = None;
                        self.state.notice = Some(format!("Recording could not start: {error}"));
                    }
                }
                vec![]
            }
            Act::Notice(text) => {
                self.state.notice = Some(text.into());
                vec![]
            }
            Act::UploadStaged => self.xpire_upload_staged(),
            Act::External(kind) => self.xpire3_external(kind),
            Act::ZipPreview => {
                if !self.state.xpire2.zip_preview {
                    self.state.notice = Some("Turn on preview zip files first.".into());
                    return vec![];
                }
                let Some(room) = self.state.selected.clone() else {
                    return vec![];
                };
                let mut lines = Vec::new();
                if let Some(files) = self.state.staged.get(&room) {
                    for file in files {
                        if let Ok(bytes) = std::fs::read(&file.path)
                            && let Some(entries) = super::xpire3::zip_entries(&bytes)
                        {
                            for entry in entries.iter().take(50) {
                                lines.push(format!("{} ({} bytes)", entry.name, entry.size));
                            }
                        }
                    }
                }
                self.state.notice = Some(if lines.is_empty() {
                    "Stage a zip file first, then preview it.".into()
                } else {
                    lines.join(", ")
                });
                vec![]
            }
            Act::RemindMe(minutes) => {
                let due = minutes
                    .checked_mul(60_000)
                    .and_then(|span| crate::clock::now_ms().checked_add(span));
                match due {
                    Some(due) if minutes > 0 && minutes <= 10_080 => {
                        self.state.xpire_reminder = Some(due);
                        self.state.xpire_reminder_text.clear();
                        self.state.notice =
                            Some(format!("Reminder set for {minutes} minutes from now."));
                    }
                    _ => {
                        self.state.notice =
                            Some("A reminder is between 1 minute and a week.".into());
                    }
                }
                vec![]
            }
            Act::CloneEmoji { name, id, animated } => match self.state.selected.clone() {
                Some(server) => {
                    self.state.notice = Some(format!("Cloning :{name}: into this server."));
                    vec![Effect::Backend(Command::Discord(
                        crate::chat::DiscordCommand::XpireCloneEmoji {
                            server,
                            name,
                            id,
                            animated,
                        },
                    ))]
                }
                None => {
                    self.state.notice = Some("Open a server channel first, then clone.".into());
                    vec![]
                }
            },
            Act::ScheduleDraft(minutes) => self.xpire2_schedule_draft(minutes),
            Act::CancelScheduled(id) => {
                if let Some(store) = self.state.xpire_scheduled.as_mut() {
                    store.rows.retain(|row| row.id != id);
                    store.write();
                }
                vec![]
            }
            Act::UndoHeld => {
                if let Some((room, draft, compose, _files, _due)) = self.state.xpire_undo.take() {
                    self.state.drafts.insert(room.clone(), draft);
                    if let Some(compose) = compose {
                        self.state.compose.insert(room, compose);
                    }
                    self.state.notice = Some("Send taken back. The draft is yours again.".into());
                }
                vec![]
            }
            Act::RejoinVoice => {
                if !self.state.xpire2.sticky_voice {
                    self.state.notice = Some("Turn on sticky voice first.".into());
                    return vec![];
                }
                match self.state.xpire_last_voice.clone() {
                    Some(room) => vec![Effect::Backend(Command::Voice(
                        crate::voice::Command::Join(room),
                    ))],
                    None => {
                        self.state.notice =
                            Some("No voice channel to rejoin yet this session.".into());
                        vec![]
                    }
                }
            }
        }
    }

    /// xpire's permissions viewer: what this account may do in the
    /// open room, by name. Read-only; unknown stays unknown because
    /// `may` answers false for what it cannot compute.
    pub fn xpire2_permissions(&self) -> Vec<&'static str> {
        use crate::chat::Permission as P;
        let Some(room) = self.state.selected.as_deref() else {
            return Vec::new();
        };
        [
            (P::ViewChannel, "View Channel"),
            (P::SendMessages, "Send Messages"),
            (P::ReadHistory, "Read Message History"),
            (P::CreatePublicThreads, "Create Public Threads"),
            (P::CreatePrivateThreads, "Create Private Threads"),
            (P::ManageMessages, "Manage Messages"),
            (P::SendPolls, "Send Polls"),
            (P::SendVoiceMessages, "Send Voice Messages"),
            (P::ManageThreads, "Manage Threads"),
            (P::Connect, "Connect"),
            (P::CreateInvite, "Create Invite"),
            (P::ChangeNickname, "Change Nickname"),
            (P::ManageNicknames, "Manage Nicknames"),
            (P::Kick, "Kick Members"),
            (P::Ban, "Ban Members"),
            (P::Moderate, "Timeout Members"),
            (P::ManageRoles, "Manage Roles"),
            (P::ManageChannels, "Manage Channels"),
            (P::ManageServer, "Manage Server"),
            (P::ManageExpressions, "Manage Expressions"),
            (P::MuteMembers, "Mute Members"),
            (P::DeafenMembers, "Deafen Members"),
            (P::MoveMembers, "Move Members"),
            (P::ViewAuditLog, "View Audit Log"),
            (P::Settings, "Open Server Settings"),
        ]
        .into_iter()
        .filter(|(permission, _)| self.may(room, *permission))
        .map(|(_, name)| name)
        .collect()
    }

    fn xpire2_export_emojis(&mut self) -> Vec<Effect> {
        let room = self.state.selected.clone();
        let sets = self.emoji_sets_as(room.as_deref(), true);
        let mut text = String::from("xpire emoji export\n");
        for set in &sets {
            let _ = writeln!(text, "\n{} ({})", set.server, set.id);
            for emoji in &set.emoji {
                let ext = if emoji.animated { "gif" } else { "png" };
                let _ = writeln!(
                    text,
                    "{} {} https://cdn.discordapp.com/emojis/{}.{}?size=128",
                    emoji.text, emoji.id, emoji.id, ext
                );
            }
        }
        if sets.is_empty() {
            self.state.notice = Some("No server emoji to export yet.".into());
            return vec![];
        }
        self.xpire2_write_export("xpire-emojis.txt", &text)
    }

    fn xpire2_write_export(&mut self, name: &str, text: &str) -> Vec<Effect> {
        match self.state.xpire_data_dir.clone() {
            Some(root) => {
                let path = root.join(name);
                match std::fs::create_dir_all(&root).and_then(|()| std::fs::write(&path, text)) {
                    Ok(()) => {
                        self.state.notice = Some(format!("Written to {}.", path.display()));
                    }
                    Err(error) => {
                        self.state.notice = Some(format!("Couldn't write it: {error}"));
                    }
                }
            }
            None => {
                self.state.notice = Some("xpire doesn't know its data folder yet.".into());
            }
        }
        vec![]
    }

    fn xpire2_schedule_draft(&mut self, minutes: u64) -> Vec<Effect> {
        if !self.state.xpire2.scheduled {
            self.state.notice = Some("Turn on scheduled messages first.".into());
            return vec![];
        }
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        let text = self.state.drafts.get(&room).cloned().unwrap_or_default();
        if text.trim().is_empty() {
            self.state.notice = Some("Write the message first, then schedule it.".into());
            return vec![];
        }
        if super::xpire_commands::is_command_draft(&text) {
            self.state.notice =
                Some("That's an xpire command; it runs locally and can't be scheduled.".into());
            return vec![];
        }
        if self.secret_blocked(&text) {
            self.state.notice = Some(super::compose::secret_notice());
            return vec![];
        }
        self.state.drafts.remove(&room);
        self.xpire2_persist_drafts();
        self.state.xpire_scheduled_next += 1;
        let id = self.state.xpire_scheduled_next;
        let at_ms = crate::clock::now_ms() + minutes * 60_000;
        if let Some(store) = self.state.xpire_scheduled.as_mut() {
            store.rows.push(Scheduled {
                id,
                room,
                text,
                at_ms,
                slowmode: false,
            });
            store.write();
        }
        self.state.notice = Some(format!("Scheduled for {minutes} minutes from now."));
        vec![]
    }

    /// Queue a message slowmode is holding, or a scheduled one.
    pub(super) fn xpire2_queue(&mut self, room: String, text: String, at_ms: u64, slowmode: bool) {
        self.state.xpire_scheduled_next += 1;
        let id = self.state.xpire_scheduled_next;
        if let Some(store) = self.state.xpire_scheduled.as_mut() {
            store.rows.push(Scheduled {
                id,
                room,
                text,
                at_ms,
                slowmode,
            });
            store.write();
        }
    }

    pub(super) fn xpire2_persist_drafts(&mut self) {
        if !self.state.xpire2.drafts_persist {
            return;
        }
        // At most one small write every two seconds while typing.
        let now = crate::clock::now_ms();
        if now.saturating_sub(self.state.xpire_drafts_written) < 2000
            && self.state.xpire_drafts_written != 0
        {
            return;
        }
        self.state.xpire_drafts_written = now;
        if let Some(root) = self.state.xpire_data_dir.clone() {
            // A command draft is never kept: it may hold a passphrase.
            // Neither is a command name still being typed.
            let kept: std::collections::HashMap<String, String> = self
                .state
                .drafts
                .iter()
                .filter(|(_, text)| {
                    !super::xpire_commands::is_command_draft(text)
                        && !super::xpire_commands::is_command_prefix(text)
                })
                .map(|(room, text)| (room.clone(), text.clone()))
                .collect();
            write_drafts(&root.join("xpire-drafts.json"), &kept);
        }
    }

    /// The one-second tick: due scheduled and slowmode-held messages
    /// go, an undo-send hold expires into a real send, voice time
    /// counts up. Nothing here runs unless something waits.
    pub(super) fn xpire2_tick(&mut self, now: u64) -> Vec<Effect> {
        let mut effects = Vec::new();
        // The recorder's writer can die between presses: surface
        // it and clear the indicator instead of claiming a
        // recording that already ended. And a recording no call
        // audio reaches (no output device) stops saying so.
        if let Some(since) = self.state.xpire_recording_since {
            if !crate::recorder::active() {
                let path = self.state.xpire_recording_path.take();
                self.state.xpire_recording_since = None;
                self.state.xpire_recording_room = None;
                let error = crate::recorder::take_failure()
                    .unwrap_or_else(|| "the recording writer stopped".into());
                self.state.notice = Some(match path {
                    Some(path) => format!(
                        "Recording failed: {error}. What was written is in {}.",
                        path.display()
                    ),
                    None => format!("Recording failed: {error}."),
                });
            } else if now >= since + 5_000 && crate::recorder::frames() == 0 {
                self.xpire_stop_recording(
                    "Recording stopped: no call audio reached the recorder. Check your output device and deafen state.",
                );
            }
        }
        if let Some((room, draft, compose, files, due)) = self.state.xpire_undo.take() {
            if now >= due {
                effects.extend(self.send_composed(room, draft, compose, files));
            } else {
                self.state.xpire_undo = Some((room, draft, compose, files, due));
            }
        }
        let due: Vec<Scheduled> = match self.state.xpire_scheduled.as_mut() {
            Some(store) => {
                let (due, kept): (Vec<_>, Vec<_>) =
                    store.rows.drain(..).partition(|row| row.at_ms <= now);
                store.rows = kept;
                if !due.is_empty() {
                    store.write();
                }
                due
            }
            None => Vec::new(),
        };
        for row in due {
            if self.state.slowmode_wait(&row.room, now) > 0 {
                // Slowmode still holds it: back in the queue for when
                // the wait ends, chosen or not.
                let at = self
                    .state
                    .slowmode_until
                    .get(&row.room)
                    .copied()
                    .unwrap_or(now + 1000);
                self.xpire2_queue(row.room, row.text, at, true);
                continue;
            }
            effects.extend(self.send_composed(row.room, row.text, None, Vec::new()));
        }
        if self.state.xpire_reminder.is_some_and(|due| now >= due) {
            self.state.xpire_reminder = None;
            let words = std::mem::take(&mut self.state.xpire_reminder_text);
            self.state.notice = Some(if words.is_empty() {
                "Reminder: the time you set has passed.".into()
            } else {
                format!("Reminder: {words}")
            });
        }
        // The risk switches are rechecked every tick: turning either
        // off stops the queue where it is.
        if !self.state.xpire_bulk_queue.is_empty()
            && (!self.state.xpire2.risk_master || !self.state.xpire2.risk_bulk_delete)
        {
            self.state.xpire_bulk_queue.clear();
            self.state.notice = Some("Bulk delete stopped: its account-risk switch is off.".into());
        }
        if let Some((room, item, due)) = self.state.xpire_bulk_queue.first().cloned()
            && now >= due
        {
            self.state.xpire_bulk_queue.remove(0);
            effects.push(Effect::Backend(Command::Delete { room, item }));
        }
        // Account-risk queues, rechecked every tick like bulk delete:
        // master or their own switch off stops them where they are.
        let xp = self.state.xpire2.clone();
        if !xp.risk_master || !xp.risk_ghost_messages {
            self.state.xpire_ghost_pending.clear();
            self.state.xpire_ghost_queue.clear();
        }
        self.state
            .xpire_ghost_pending
            .retain(|(_, _, _, _, give_up)| now < *give_up);
        if let Some((room, item, due)) = self.state.xpire_ghost_queue.first().cloned()
            && now >= due
        {
            self.state.xpire_ghost_queue.remove(0);
            effects.push(Effect::Backend(Command::Delete { room, item }));
        }
        if !xp.risk_master || !xp.risk_auto_react {
            self.state.xpire_react_queue.clear();
        }
        if let Some((room, item, due)) = self.state.xpire_react_queue.first().cloned()
            && now >= due
        {
            self.state.xpire_react_queue.remove(0);
            effects.push(Effect::Backend(Command::React {
                room,
                item,
                key: "👍".into(),
            }));
        }
        if !xp.risk_master || !xp.risk_mimic {
            self.state.xpire_mimic_queue.clear();
        }
        if let Some((room, body, due, sender, author, item)) =
            self.state.xpire_mimic_queue.first().cloned()
            && now >= due
        {
            self.state.xpire_mimic_queue.remove(0);
            // Rechecked at the send, not just when queued: the
            // target may have been removed, the sender blocked,
            // or the original deleted while the copy waited. The
            // original is checked where its room's timeline is
            // loaded — absent there, it was deleted; a room no
            // longer loaded can't say, and the target recheck
            // still applies.
            let still_copied = xp
                .mimic_users
                .iter()
                .any(|who| mimic_matches(who.trim(), &sender, &author));
            let loaded: Option<&[std::sync::Arc<crate::chat::ChatMessage>]> =
                if self.state.selected.as_deref() == Some(room.as_str()) {
                    Some(&self.state.messages)
                } else if let Some(aside) =
                    self.state.aside.as_ref().filter(|aside| aside.room == room)
                {
                    Some(&aside.messages)
                } else {
                    None
                };
            let original_stands = loaded.is_none_or(|messages| {
                messages.iter().any(|message| {
                    message.item == item && !message.deleted && !message.blocked && !message.ignored
                })
            });
            if still_copied && original_stands {
                // No mention wiring: the copy's `@Bob` stays plain
                // text and pings nobody.
                effects.extend(self.send_composed_wiring(room, body, None, Vec::new(), false));
            }
        }
        if xp.risk_master
            && xp.risk_typing_spoofer
            // Past the backend's eight-second typing throttle, so
            // no send is dropped by it, and inside Discord's
            // ten-second typing indicator, so it never lapses.
            && now >= self.state.xpire_typing_last + 8_500
            && let Some(room) = self.state.selected.clone()
        {
            self.state.xpire_typing_last = now;
            effects.push(Effect::Backend(Command::Typing {
                room,
                typing: true,
                force: true,
            }));
        }
        if !xp.risk_master || !xp.risk_follow_voice {
            self.state.xpire_follow_room = None;
        }
        if xp.risk_master
            && xp.risk_follow_voice
            && !xp.follow_user.trim().is_empty()
            && now >= self.state.xpire_follow_last + 10_000
        {
            let who = xp.follow_user.trim();
            let target = self
                .state
                .rooms
                .iter()
                .find(|room| {
                    room.voice
                        && !room.join_locked
                        && room
                            .voice_limit
                            .is_none_or(|limit| room.people.len() < usize::from(limit.get()))
                        && room
                            .people
                            .iter()
                            .any(|person| mimic_matches(who, &person.id, &person.name))
                })
                .map(|room| room.id.clone());
            match target {
                // The target went somewhere new: move with them.
                // The room follow last moved to is not a move, so
                // leaving it by hand is never dragged back.
                Some(room) if self.state.xpire_follow_room.as_deref() != Some(room.as_str()) => {
                    // Only a room this account may join, and a move
                    // leaves the current call first: a bare join
                    // from inside another channel is refused.
                    if self.state.can_join_voice(&room) {
                        self.state.xpire_follow_room = Some(room.clone());
                        if self.state.voice.room.as_deref() != Some(room.as_str()) {
                            self.state.xpire_follow_last = now;
                            if self.state.voice.active() {
                                effects.extend(self.voice_command(crate::voice::Command::Leave));
                            }
                            effects.extend(self.voice_command(crate::voice::Command::Join(room)));
                        }
                    }
                }
                // Nowhere joinable: the next appearance is a move.
                None => self.state.xpire_follow_room = None,
                _ => {}
            }
        }
        if let Some(root) = self.state.xpire_data_dir.clone() {
            let path = root.join("xpire-external-result.txt");
            match self.state.xpire_external_pending {
                Some((_, due, _)) if now > due => {
                    // The fetch outlived its bound. Drop it and any
                    // late answer, so neither surfaces later.
                    self.state.xpire_external_pending = None;
                    self.state.xpire_upload_pending = None;
                    let _ = std::fs::remove_file(&path);
                    self.state.notice = Some("That service didn't answer in time.".into());
                }
                Some((kind, _, token)) => {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        let _ = std::fs::remove_file(&path);
                        self.state.xpire_external_pending = None;
                        // Only the answer that was asked for, token
                        // and all, and only while its switch is on.
                        // A late answer to an earlier request is
                        // dropped here, and an upload slot it leaves
                        // behind goes with it.
                        if text.split('\n').next() == Some(&format!("{kind} {token}"))
                            && self.xpire_external_on(kind)
                        {
                            self.xpire3_external_result(&text);
                        } else if kind == "upload" {
                            self.state.xpire_upload_pending = None;
                        }
                    }
                }
                // No fetch is out, so a result file is stale: clear it
                // without showing it.
                None => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        effects.extend(self.xpire_auto_tick(now));
        if self.state.xpire2.voice_stats
            && let Some((room, since)) = self.state.xpire_voice_since.clone()
        {
            let minutes = now.saturating_sub(since) / 60_000;
            if minutes > 0 {
                self.state.xpire_voice_minutes += minutes;
                self.state.xpire_voice_since = Some((room, since + minutes * 60_000));
            }
        }
        effects
    }

    /// Whether the tick subscription should run.
    pub fn xpire2_waiting(&self) -> bool {
        self.state.xpire_undo.is_some()
            || self.state.xpire_reminder.is_some()
            || self
                .state
                .xpire_scheduled
                .as_ref()
                .is_some_and(|store| !store.rows.is_empty())
            || self.state.xpire_voice_since.is_some()
            || !self.state.xpire_bulk_queue.is_empty()
            || !self.state.xpire_ghost_queue.is_empty()
            || !self.state.xpire_react_queue.is_empty()
            || !self.state.xpire_mimic_queue.is_empty()
            || (self.state.xpire2.risk_master
                && (self.state.xpire2.risk_typing_spoofer || self.state.xpire2.risk_follow_voice))
            || self.state.xpire_auto.waiting(
                self.state.xpire2.risk_master && self.state.xpire2.risk_quest_auto,
                self.state.xpire2.risk_master && self.state.xpire2.risk_badge_auto,
            )
            || self.state.xpire_recording_since.is_some()
            || self.state.xpire_external_pending.is_some()
    }

    /// Whether an external fetch kind's own switch is on.
    fn xpire_external_on(&self, kind: &str) -> bool {
        let xp = &self.state.xpire2;
        match kind {
            "reviews" => xp.reviewdb,
            "dearrow" => xp.dearrow,
            "upload" => xp.big_upload,
            "translate" => xp.translate_messages,
            "ping" => xp.ping_forward,
            _ => false,
        }
    }
}

impl Application {
    /// Diff the server and friend lists against last time: removals
    /// alert, friend changes log. The first list only seeds.
    pub(super) fn xpire2_observe_lists(&mut self) {
        if !self.state.xpire2.observing() {
            return;
        }
        let servers: std::collections::HashMap<String, String> = self
            .state
            .servers
            .iter()
            .map(|server| (server.id.clone(), server.name.clone()))
            .collect();
        if !self.state.xpire_seen_servers.is_empty() {
            let gone: Vec<String> = self
                .state
                .xpire_seen_servers
                .iter()
                .filter(|(id, _)| !servers.contains_key(*id))
                .map(|(_, name)| name.clone())
                .collect();
            for name in gone {
                self.xpire2_log(
                    "removed",
                    "",
                    format!("You are no longer in {name} (removed, banned, or it was deleted)."),
                );
                if self.state.xpire2.alert_removed {
                    self.state.notice = Some(format!("You are no longer in {name}."));
                }
            }
            let joined: Vec<String> = servers
                .iter()
                .filter(|(id, _)| !self.state.xpire_seen_servers.contains_key(*id))
                .map(|(_, name)| name.clone())
                .collect();
            for name in joined {
                self.xpire2_log("friend", "", format!("Joined server {name}."));
            }
        }
        self.state.xpire_seen_servers = servers;

        let friends: std::collections::HashMap<String, String> = self
            .state
            .friends
            .iter()
            .map(|friend| {
                (
                    friend.id.clone(),
                    format!("{} {:?}", friend.name, friend.presence),
                )
            })
            .collect();
        if !self.state.xpire_seen_friends.is_empty() {
            let mut lines = Vec::new();
            for (id, desc) in &friends {
                match self.state.xpire_seen_friends.get(id) {
                    None => lines.push(format!("{desc} is now your friend.")),
                    Some(old) if old != desc => lines.push(format!("{old} became {desc}.")),
                    _ => {}
                }
            }
            for (id, desc) in &self.state.xpire_seen_friends {
                if !friends.contains_key(id) {
                    lines.push(format!("{desc} is no longer your friend."));
                }
            }
            for line in lines {
                self.xpire2_log("friend", "", line);
            }
        }
        self.state.xpire_seen_friends = friends;
    }

    /// Voice room and participant changes, sticky voice, stats.
    pub(super) fn xpire2_observe_voice(&mut self, old_room: Option<&str>, new_room: Option<&str>) {
        // A recording belongs to the call it started in: leaving,
        // moving, or deafening stops it where it is, so a second
        // call is never appended under the first call's consent
        // and a deafened stretch is never claimed as recorded.
        if self.state.xpire_recording_since.is_some()
            && (self.state.xpire_recording_room.as_deref() != new_room || self.xpire_deafened())
        {
            let done = if self.xpire_deafened()
                && self.state.xpire_recording_room.as_deref() == new_room
            {
                "Recording stopped: you deafened."
            } else {
                "Recording stopped: you left the call."
            };
            self.xpire_stop_recording(done);
        }
        if old_room != new_room {
            match new_room {
                Some(room) => {
                    if self.state.xpire2.sticky_voice {
                        self.state.xpire_last_voice = Some(room.to_owned());
                    }
                    if self.state.xpire2.voice_stats {
                        self.state.xpire_voice_since =
                            Some((room.to_owned(), crate::clock::now_ms()));
                    }
                    self.xpire2_log("voice", room, "You joined voice.".into());
                }
                None => {
                    self.state.xpire_voice_since = None;
                    if let Some(room) = old_room {
                        self.xpire2_log("voice", room, "You left voice.".into());
                    }
                }
            }
        }
        if !self.state.xpire2.voice_log {
            return;
        }
        let now: Vec<String> = self
            .state
            .voice
            .participants
            .iter()
            .filter(|person| !person.local)
            .map(|person| person.user.clone())
            .collect();
        let room = new_room.unwrap_or_default().to_owned();
        let mut lines = Vec::new();
        for user in &now {
            if !self.state.xpire_seen_voice.contains(user) {
                lines.push(format!("{user} joined voice."));
            }
        }
        for user in &self.state.xpire_seen_voice {
            if !now.contains(user) {
                lines.push(format!("{user} left voice."));
            }
        }
        self.state.xpire_seen_voice = now;
        for line in lines {
            self.xpire2_log("voice", &room, line);
        }
    }

    /// A fetched profile against the last one seen for that person.
    pub(super) fn xpire2_observe_profile(&mut self, profile: &crate::chat::Profile) {
        if !self.state.xpire2.profile_history {
            return;
        }
        let desc = format!(
            "{} (@{}) pronouns={} bio={} avatar={}",
            profile.name,
            profile.handle,
            profile.pronouns,
            profile.bio,
            profile.avatar.as_deref().unwrap_or("")
        );
        match self.state.xpire_seen_profiles.get(&profile.id) {
            Some(old) if old != &desc => {
                let line = format!("Profile changed: {old} -> {desc}");
                self.xpire2_log("profile", "", line);
            }
            None => {
                self.xpire2_log("profile", "", format!("First saw profile: {desc}"));
            }
            _ => {}
        }
        self.state
            .xpire_seen_profiles
            .insert(profile.id.clone(), desc);
    }
}

impl Application {
    /// One external action at a time: they share one answer slot,
    /// so a second start would lose the first one's result. True
    /// when one is already out, with the notice saying so.
    fn xpire_external_busy(&mut self) -> bool {
        if self.state.xpire_external_pending.is_some() {
            self.state.notice =
                Some("Another service request is still out. Wait for its answer first.".into());
            true
        } else {
            false
        }
    }

    /// A fresh token for one external request's answer.
    fn xpire_external_token() -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) ^ crate::clock::now_ms()
    }

    /// Upload the open room's first staged file to the user's
    /// upload host; its answer comes back through the tick.
    fn xpire_upload_staged(&mut self) -> Vec<Effect> {
        if self.xpire_external_busy() {
            return vec![];
        }
        if !self.state.xpire2.big_upload {
            self.state.notice = Some("Turn on the big-file upload host first.".into());
            return vec![];
        }
        if !super::xpire3::endpoint_ok(&self.state.xpire2.upload_url) {
            self.state.notice = Some("That upload address needs to be https.".into());
            return vec![];
        }
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        let Some(file) = self
            .state
            .staged
            .get(&room)
            .and_then(|files| files.first())
            .map(|file| (file.path.clone(), file.name.clone(), file.size))
        else {
            self.state.notice = Some("Stage a file in the open room first.".into());
            return vec![];
        };
        if file.2 > 200_000_000 {
            self.state.notice = Some("That file is over 200 MB.".into());
            return vec![];
        }
        let Some(root) = self.state.xpire_data_dir.clone() else {
            self.state.notice = Some("xpire doesn't know its data folder yet.".into());
            return vec![];
        };
        // The same outgoing transforms a Discord send gets:
        // anonymous name, metadata strip, watermark. A refusal
        // there refuses the upload too; the raw staged file never
        // goes out in their place.
        let mut out = crate::chat::OutgoingFile {
            path: file.0.clone(),
            name: file.1.clone(),
            spoiler: false,
        };
        if self.state.xpire2.anon_filenames {
            out.name = anonymous_name(&out.name);
        }
        if let Err(notice) = self.xpire3_transform_file(&mut out) {
            self.state.notice = Some(notice);
            return vec![];
        }
        let _ = std::fs::remove_file(root.join("xpire-external-result.txt"));
        let token = Self::xpire_external_token();
        self.state.xpire_external_pending =
            Some(("upload", crate::clock::now_ms() + 150_000, token));
        // The staged path, not the transformed copy's, so the
        // answer unstages the file that was staged.
        self.state.xpire_upload_pending = Some((room, file.0));
        super::xpire3::upload_external(
            root,
            self.state.xpire2.upload_url.clone(),
            out.path,
            out.name,
            token,
        );
        self.state.notice = Some("Uploading the staged file to your host.".into());
        vec![]
    }

    /// The upload host answered: its first line, when it looks like
    /// a link, joins that room's draft and the file unstages.
    fn xpire_upload_result(&mut self, body: &str) {
        let pending = self.state.xpire_upload_pending.take();
        let link = body
            .lines()
            .next()
            .map(str::trim)
            .filter(|line| line.starts_with("https://") || line.starts_with("http://"));
        let (Some((room, path)), Some(link)) = (pending, link) else {
            self.state.notice =
                Some("The upload host answered without a link, so nothing was added.".into());
            return;
        };
        let draft = self.state.drafts.entry(room.clone()).or_default();
        if !draft.is_empty() && !draft.ends_with(char::is_whitespace) {
            draft.push(' ');
        }
        draft.push_str(link);
        if let Some(files) = self.state.staged.get_mut(&room) {
            files.retain(|file| file.path != path);
        }
        self.state.notice = Some("Uploaded. The link is in that room's draft.".into());
    }

    /// One opt-in external fetch, on a thread; the answer lands in a
    /// notice through the tick. Each kind checks its own switch.
    fn xpire3_external(&mut self, kind: &'static str) -> Vec<Effect> {
        if self.xpire_external_busy() {
            return vec![];
        }
        let xp = self.state.xpire2.clone();
        let (on, url, post) = match kind {
            "reviews" => {
                let id = self
                    .state
                    .messages
                    .last()
                    .map(|message| {
                        message
                            .sender
                            .rsplit(':')
                            .next()
                            .unwrap_or_default()
                            .to_owned()
                    })
                    .unwrap_or_default();
                (
                    xp.reviewdb,
                    format!("https://manti.vendicated.dev/api/reviewdb/users/{id}/reviews"),
                    None,
                )
            }
            "dearrow" => {
                let draft = self
                    .state
                    .selected
                    .as_ref()
                    .and_then(|room| self.state.drafts.get(room))
                    .cloned()
                    .unwrap_or_default();
                let id = super::xpire3::youtube_id(&draft).unwrap_or_default();
                (
                    xp.dearrow,
                    format!("https://sponsor.ajay.app/api/branding?videoID={id}"),
                    None,
                )
            }
            "translate" => {
                let draft = self
                    .state
                    .selected
                    .as_ref()
                    .and_then(|room| self.state.drafts.get(room))
                    .cloned()
                    .unwrap_or_default();
                let body = serde_json::json!({"q": draft, "source": "auto", "target": "en", "format": "text"});
                (
                    xp.translate_messages,
                    format!("{}/translate", xp.translate_url.trim_end_matches('/')),
                    Some(body.to_string()),
                )
            }
            "ping" => (
                xp.ping_forward,
                xp.ping_url,
                Some(serde_json::json!({"title": "xpire ping test", "message": "ping forwarding works"}).to_string()),
            ),
            _ => (false, String::new(), None),
        };
        if !on {
            self.state.notice = Some("Turn that service on first.".into());
            return vec![];
        }
        if !super::xpire3::endpoint_ok(&url) {
            self.state.notice = Some("That service address needs to be https.".into());
            return vec![];
        }
        match self.state.xpire_data_dir.clone() {
            Some(root) => {
                // Clear any stale answer first, then mark the fetch
                // pending so the tick runs until its answer lands.
                // The fetch itself times out well inside this bound.
                let _ = std::fs::remove_file(root.join("xpire-external-result.txt"));
                let token = Self::xpire_external_token();
                self.state.xpire_external_pending =
                    Some((kind, crate::clock::now_ms() + 30_000, token));
                super::xpire3::fetch_external(root, format!("{kind} {token}"), url, post);
                self.state.notice = Some("Asking the service. The answer shows here.".into());
            }
            None => {
                self.state.notice = Some("xpire doesn't know its data folder yet.".into());
            }
        }
        vec![]
    }

    fn xpire3_external_result(&mut self, text: &str) {
        let (head, body) = text.split_once('\n').unwrap_or((text, ""));
        let kind = head.split(' ').next().unwrap_or_default();
        if let Some(error) = body.strip_prefix("error: ") {
            if kind == "upload" {
                self.state.xpire_upload_pending = None;
            }
            self.state.notice = Some(format!("That service couldn't be reached: {error}"));
            return;
        }
        if kind == "upload" {
            self.xpire_upload_result(body);
            return;
        }
        let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        self.state.notice = Some(match kind {
            "reviews" => {
                let lines = super::xpire3::review_lines(&value);
                if lines.is_empty() {
                    "No reviews for them.".into()
                } else {
                    lines.into_iter().take(5).collect::<Vec<_>>().join(" · ")
                }
            }
            "dearrow" => match super::xpire3::dearrow_title(&value) {
                Some(title) => format!("DeArrow title: {title}"),
                None => "No DeArrow title for that video.".into(),
            },
            "translate" => value
                .get("translatedText")
                .and_then(|text| text.as_str())
                .map(|text| format!("Translation: {text}"))
                .unwrap_or_else(|| "No translation came back.".into()),
            "ping" => "Ping sent to your address.".into(),
            _ => "Done.".into(),
        });
    }
}
