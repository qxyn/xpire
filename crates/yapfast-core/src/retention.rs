//! A row that is deleted stays on screen, flagged: for a plugin that asked
//! for `messages.retain`, and for xpire's own keep-deleted setting.
//!
//! A conversation's timeline is what the backend last sent, and absence from
//! it proves nothing: windows move as a person scrolls, pages load around a
//! jumped-to message, the oldest rows are let go, and a sent message's
//! pending row is replaced by its echo under a new item. Flagging every row
//! a new list no longer holds marked live messages deleted — every message
//! the person sent left a red twin of itself. So a row is flagged only when
//! the backend says it was deleted: the timeline event carries the items
//! deleted since the last one (a Discord gateway delete, or this account's
//! own delete finishing), and only those rows are kept, in place, for at
//! most `KEPT_ROWS` of them. A row already flagged stays flagged on later
//! arrivals, so a second deletion or a refresh doesn't evict the first
//! tombstone. It costs one set of borrowed ids for the arriving list and
//! one pass over each, and nothing at all when nobody asked for it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use crate::chat::ChatMessage;

/// How a kept deleted row is drawn, as the retaining plugin chose with
/// `messages.retain_style`: any of these together. Red text, a soft red
/// ground and a "deleted" tag beside the time when no plugin said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub red_text: bool,
    pub red_ground: bool,
    pub strike: bool,
    pub faded: bool,
    pub tag: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            red_text: true,
            red_ground: true,
            strike: false,
            faded: false,
            tag: true,
        }
    }
}

/// The most rows one arrival keeps as deleted.
///
/// A moderator clearing a channel sends one list with a thousand rows missing,
/// and a copy of every one of them would grow the timeline by the channel's
/// whole past: past this, the oldest of them go, so what stays is the newest
/// page of what was taken away.
const KEPT_ROWS: usize = 200;

/// The arriving timeline with the rows the backend says were deleted kept,
/// flagged deleted. `deleted` is those items, as the timeline event carried
/// them; a row absent from `arriving` for any other reason simply goes.
///
/// A kept row goes where it was: after the nearest row before it that is still
/// there, so a deletion leaves a gap in the conversation rather than a message
/// at the end. Nothing is kept that the arriving list already has — the
/// backend's live row wins over a tombstone — a row that was already flagged
/// deleted stays flagged in its place on every later arrival (a second
/// deletion, or any refresh, must not evict the first tombstone), and more
/// than `KEPT_ROWS` kept rows keeps the newest of them.
pub fn keep(
    arriving: Vec<Arc<ChatMessage>>,
    current: &[Arc<ChatMessage>],
    deleted: &[String],
) -> Vec<Arc<ChatMessage>> {
    // The ids only, and borrowed from the rows themselves: a timeline arrives
    // on every message, and a copy of every id would be made and dropped each
    // time. A set rather than a list because this is asked once per row already
    // in memory.
    let present: HashSet<&str> = arriving
        .iter()
        .map(|message| message.item.as_str())
        .collect();
    let gone: HashSet<&str> = deleted.iter().map(String::as_str).collect();
    // What this arrival is about to keep, so the oldest of a mass delete are the
    // ones let go.
    let mut over = current
        .iter()
        .filter(|old| {
            !old.local
                && !present.contains(old.item.as_str())
                && (old.deleted || gone.contains(old.item.as_str()))
        })
        .count()
        .saturating_sub(KEPT_ROWS);
    let mut kept: Vec<Arc<ChatMessage>> = Vec::with_capacity(arriving.len());
    // How far into the arriving list the walk has got, so each row is taken once
    // and in the order the backend sent it.
    let mut next = 0;
    for old in current {
        if present.contains(old.item.as_str()) {
            // Everything up to and including this row, as the backend sent it.
            while let Some(row) = arriving.get(next) {
                next += 1;
                let reached = row.item == old.item;
                kept.push(Arc::clone(row));
                if reached {
                    break;
                }
            }
            continue;
        }
        if old.local {
            continue;
        }
        // Absent is not deleted. Only the backend's word, or a flag an
        // earlier arrival already set on that word, keeps a row.
        if !old.deleted && !gone.contains(old.item.as_str()) {
            continue;
        }
        if over > 0 {
            over -= 1;
            continue;
        }
        if old.deleted {
            kept.push(Arc::clone(old));
            continue;
        }
        let mut gone = (**old).clone();
        gone.deleted = true;
        gone.reactions.clear();
        gone.can_reply = false;
        gone.can_edit = false;
        gone.can_delete = false;
        gone.can_react = false;
        gone.can_forward = false;
        kept.push(Arc::new(gone));
    }
    // The ids are borrowed from the list this moves out of.
    drop(present);
    kept.extend(arriving.into_iter().skip(next));
    kept
}

/// The most deleted rows kept for one conversation across restarts; past
/// this, the oldest go.
pub const KEPT_PER_ROOM: usize = 500;

/// A kept deleted row as it is written down, so it is shown again after a
/// restart: who wrote it, when, and what it said. Its reactions, pictures and
/// embeds aren't kept; the retaining plugin keeps what it wants of those.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Saved {
    pub item: String,
    pub id: String,
    pub author: String,
    pub sender: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(default)]
    pub bot: bool,
    #[serde(default)]
    pub webhook: bool,
    pub body: String,
    #[serde(default)]
    pub formatted: bool,
    pub time: String,
    pub timestamp: u64,
    #[serde(default)]
    pub own: bool,
    #[serde(default)]
    pub edited: bool,
    /// Earlier bodies xpire saw before edits, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previous: Vec<String>,
    /// When it was seen to go, in Unix milliseconds, for its tag.
    pub deleted_at: u64,
}

impl Saved {
    fn of(message: &ChatMessage, deleted_at: u64) -> Saved {
        Saved {
            item: message.item.clone(),
            id: message.id.clone(),
            author: message.author.clone(),
            sender: message.sender.clone(),
            avatar: message.avatar.clone(),
            color: message.color,
            bot: message.bot,
            webhook: message.webhook,
            body: message.body.clone(),
            formatted: message.formatted,
            time: message.time.clone(),
            timestamp: message.timestamp,
            own: message.own,
            edited: message.edited,
            previous: message.previous.clone(),
            deleted_at,
        }
    }

    /// The row it was, flagged deleted, and nothing on it to press.
    pub fn row(&self) -> ChatMessage {
        ChatMessage {
            item: self.item.clone(),
            id: self.id.clone(),
            author: self.author.clone(),
            sender: self.sender.clone(),
            avatar: self.avatar.clone(),
            color: self.color,
            bot: self.bot,
            webhook: self.webhook,
            body: self.body.clone(),
            formatted: self.formatted,
            time: self.time.clone(),
            timestamp: self.timestamp,
            own: self.own,
            edited: self.edited,
            previous: self.previous.clone(),
            deleted: true,
            ..ChatMessage::default()
        }
    }
}

/// The deleted rows kept per conversation, written to
/// `<data>/plugins-retained/<conversation>.json` so they outlive a restart,
/// and read once per conversation per session, when it first loads while a
/// plugin holds `messages.retain`.
#[derive(Debug, Default)]
pub struct Kept {
    dir: PathBuf,
    rooms: HashMap<String, Vec<Saved>>,
}

impl Kept {
    pub fn new(dir: PathBuf) -> Kept {
        Kept {
            dir,
            rooms: HashMap::new(),
        }
    }

    /// A conversation's file: its id with anything but letters, digits, `-`
    /// and `_` written as `_`.
    fn path(&self, room: &str) -> PathBuf {
        let name: String = room
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join(format!("{name}.json"))
    }

    fn room(&mut self, room: &str) -> &mut Vec<Saved> {
        if !self.rooms.contains_key(room) {
            let read = std::fs::read(self.path(room))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Vec<Saved>>(&bytes).ok())
                .unwrap_or_default();
            self.rooms.insert(room.to_owned(), read);
        }
        self.rooms.entry(room.to_owned()).or_default()
    }

    fn write(&self, room: &str) {
        let Some(rows) = self.rooms.get(room) else {
            return;
        };
        let path = self.path(room);
        let written = if rows.is_empty() {
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        } else {
            std::fs::create_dir_all(&self.dir).and_then(|()| {
                let bytes = serde_json::to_vec(rows).map_err(std::io::Error::other)?;
                let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
                std::io::Write::write_all(&mut file, &bytes)?;
                file.persist(&path).map(|_| ()).map_err(|error| error.error)
            })
        };
        if let Err(error) = written {
            tracing::warn!(%error, "couldn't keep a conversation's deleted messages");
        }
    }

    /// The arriving timeline with the rows this conversation kept from an
    /// earlier run put back, flagged, by their time: only those inside the
    /// window that arrived (at or after its first row), and none the list
    /// already holds. Their deletion times go into `at`.
    ///
    /// A saved row the list holds live was never deleted — it was kept by
    /// the old absence-based merge, or the backend has it again — so it is
    /// forgotten for good, as is a saved pending row (`n:`/`t:` items),
    /// which no backend ever deleted: its echo replaced it. That is how
    /// false tombstones written before the fix clear themselves.
    pub fn restore(
        &mut self,
        room: &str,
        arriving: Vec<Arc<ChatMessage>>,
        at: &mut HashMap<String, u64>,
    ) -> Vec<Arc<ChatMessage>> {
        let live: HashSet<&str> = arriving
            .iter()
            .filter(|message| !message.deleted)
            .map(|message| message.item.as_str())
            .collect();
        let saved = self.room(room);
        let before = saved.len();
        saved.retain(|row| !live.contains(row.item.as_str()) && !pending_item(&row.item));
        if saved.len() != before {
            self.write(room);
        }
        let Some(first) = arriving.first().map(|message| message.timestamp) else {
            return arriving;
        };
        let saved = self.room(room);
        if saved.is_empty() {
            return arriving;
        }
        let present: HashSet<&str> = arriving
            .iter()
            .map(|message| message.item.as_str())
            .collect();
        let mut back: Vec<&Saved> = saved
            .iter()
            .filter(|row| row.timestamp >= first && !present.contains(row.item.as_str()))
            .collect();
        drop(present);
        if back.is_empty() {
            return arriving;
        }
        back.sort_by_key(|row| row.timestamp);
        let mut merged = Vec::with_capacity(arriving.len() + back.len());
        let mut back = back.into_iter().peekable();
        for message in arriving {
            while let Some(row) = back.next_if(|row| row.timestamp < message.timestamp) {
                at.entry(row.item.clone()).or_insert(row.deleted_at);
                merged.push(Arc::new(row.row()));
            }
            merged.push(message);
        }
        for row in back {
            at.entry(row.item.clone()).or_insert(row.deleted_at);
            merged.push(Arc::new(row.row()));
        }
        merged
    }

    /// Writes down the rows of `messages` flagged deleted that this
    /// conversation hasn't kept yet, the newest [`KEPT_PER_ROOM`]; nothing is
    /// written when none is new.
    pub fn remember(
        &mut self,
        room: &str,
        messages: &[Arc<ChatMessage>],
        at: &HashMap<String, u64>,
    ) {
        self.remember_capped(room, messages, at, KEPT_PER_ROOM);
    }

    /// [`remember`](Self::remember) with xpire's own per-conversation cap;
    /// a cap of zero keeps none and writes nothing new.
    pub fn remember_capped(
        &mut self,
        room: &str,
        messages: &[Arc<ChatMessage>],
        at: &HashMap<String, u64>,
        cap: usize,
    ) {
        let saved = self.room(room);
        let known: HashSet<String> = saved.iter().map(|row| row.item.clone()).collect();
        let new: Vec<Saved> = messages
            .iter()
            .filter(|message| {
                message.deleted && !pending_item(&message.item) && !known.contains(&message.item)
            })
            .map(|message| {
                Saved::of(
                    message,
                    at.get(&message.item)
                        .copied()
                        .unwrap_or_else(crate::clock::now_ms),
                )
            })
            .collect();
        if new.is_empty() {
            return;
        }
        saved.extend(new);
        saved.sort_by_key(|row| row.timestamp);
        let over = saved.len().saturating_sub(cap);
        saved.drain(..over);
        self.write(room);
    }

    /// Forgets one kept row: the person's "Hide this deleted message".
    pub fn forget(&mut self, room: &str, item: &str) {
        let saved = self.room(room);
        let before = saved.len();
        saved.retain(|row| row.item != item);
        if saved.len() != before {
            self.write(room);
        }
    }
}

/// Whether a row a plugin kept is still the one on screen, which is what the
/// interface asks when it draws a row flagged deleted.
pub fn is_kept(message: &ChatMessage) -> bool {
    message.deleted
}

/// A pending row's item: Discord's `n:<nonce>` while a send is in flight,
/// Matrix's `t:<transaction>` likewise. It is replaced by the real message
/// under a new item, so it can never be a deletion worth keeping.
fn pending_item(item: &str) -> bool {
    item.starts_with("n:") || item.starts_with("t:")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gone(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn message(item: &str, deleted: bool) -> Arc<ChatMessage> {
        Arc::new(ChatMessage {
            item: item.to_owned(),
            body: format!("body of {item}"),
            deleted,
            ..ChatMessage::default()
        })
    }

    #[test]
    fn a_row_the_backend_says_went_stays_where_it_was_and_is_flagged() {
        let current = vec![
            message("1", false),
            message("2", false),
            message("3", false),
        ];
        let arriving = vec![message("1", false), message("3", false)];
        let kept = keep(arriving, &current, &gone(&["2"]));
        let items: Vec<&str> = kept.iter().map(|message| message.item.as_str()).collect();
        assert_eq!(items, vec!["1", "2", "3"]);
        assert!(kept[1].deleted, "the one that went is flagged");
        assert!(!kept[0].deleted);
        assert!(!kept[2].deleted);
        assert_eq!(kept[1].body, "body of 2");
    }

    #[test]
    fn a_row_at_the_end_stays_at_the_end_and_nothing_is_kept_twice() {
        let current = vec![message("1", false), message("2", false)];
        let arriving = vec![message("1", false)];
        let kept = keep(arriving, &current, &gone(&["2"]));
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[1].item, "2");
        assert!(kept[1].deleted);

        // The same list again keeps nothing new: the row is already flagged,
        // and a row that arrives is never replaced by a kept copy.
        let again = keep(kept.clone(), &kept, &[]);
        assert_eq!(again.len(), 2);
    }

    #[test]
    fn sequential_deletions_and_a_refresh_keep_every_tombstone() {
        let current = vec![
            message("1", false),
            message("2", false),
            message("3", false),
            message("4", false),
        ];
        // "2" goes, then "3" goes in a later arrival, then an unrelated
        // refresh (a new row, nothing deleted) arrives. Both tombstones
        // stay, in place, through all of it.
        let first = keep(
            vec![
                message("1", false),
                message("3", false),
                message("4", false),
            ],
            &current,
            &gone(&["2"]),
        );
        let second = keep(
            vec![message("1", false), message("4", false)],
            &first,
            &gone(&["3"]),
        );
        let refreshed = keep(
            vec![
                message("1", false),
                message("4", false),
                message("5", false),
            ],
            &second,
            &[],
        );
        let items: Vec<(&str, bool)> = refreshed
            .iter()
            .map(|message| (message.item.as_str(), message.deleted))
            .collect();
        assert_eq!(
            items,
            vec![
                ("1", false),
                ("2", true),
                ("3", true),
                ("4", false),
                ("5", false)
            ]
        );
    }

    #[test]
    fn a_row_that_comes_back_is_the_backends_own() {
        let current = vec![message("1", false), message("2", true)];
        let arriving = vec![message("1", false), message("2", false)];
        let kept = keep(arriving, &current, &[]);
        assert_eq!(kept.len(), 2);
        assert!(!kept[1].deleted, "the backend's row wins over a kept copy");
    }

    #[test]
    fn a_whole_conversation_that_went_keeps_its_rows_in_order() {
        let current = vec![message("1", false), message("2", false)];
        let kept = keep(Vec::new(), &current, &gone(&["1", "2"]));
        let items: Vec<&str> = kept.iter().map(|message| message.item.as_str()).collect();
        assert_eq!(items, vec!["1", "2"]);
        assert!(kept.iter().all(|message| message.deleted));
    }

    fn at(item: &str, timestamp: u64, deleted: bool) -> Arc<ChatMessage> {
        Arc::new(ChatMessage {
            timestamp,
            ..(*message(item, deleted)).clone()
        })
    }

    #[test]
    fn kept_rows_come_back_after_a_restart_in_their_place() {
        let folder = tempfile::tempdir().expect("a folder");
        let dir = folder.path().join("plugins-retained");
        let mut times = HashMap::new();
        times.insert("d:2".to_owned(), 77);
        {
            let mut kept = Kept::new(dir.clone());
            let rows = vec![
                at("d:1", 10, false),
                at("d:2", 20, true),
                at("d:3", 30, false),
            ];
            kept.remember("discord:1:2", &rows, &times);
            // Nothing new: nothing written again, and nothing twice.
            kept.remember("discord:1:2", &rows, &times);
        }
        assert!(dir.join("discord_1_2.json").exists());

        // A new run: the backend's list doesn't have it, and it goes back
        // between its neighbours, flagged, with when it went.
        let mut kept = Kept::new(dir.clone());
        let mut restored_at = HashMap::new();
        let back = kept.restore(
            "discord:1:2",
            vec![at("d:1", 10, false), at("d:3", 30, false)],
            &mut restored_at,
        );
        let items: Vec<&str> = back.iter().map(|row| row.item.as_str()).collect();
        assert_eq!(items, vec!["d:1", "d:2", "d:3"]);
        assert!(back[1].deleted && !back[1].can_reply);
        assert_eq!(back[1].body, "body of d:2");
        assert_eq!(restored_at.get("d:2"), Some(&77));

        // A window that starts after it leaves it out, and another
        // conversation has none.
        let later = kept.restore("discord:1:2", vec![at("d:3", 30, false)], &mut restored_at);
        assert_eq!(later.len(), 1);
        let other = kept.restore("discord:1:9", vec![at("d:1", 10, false)], &mut restored_at);
        assert_eq!(other.len(), 1);

        kept.forget("discord:1:2", "d:2");
        assert!(
            !dir.join("discord_1_2.json").exists(),
            "the last one hidden"
        );
    }

    #[test]
    fn a_conversation_keeps_its_newest_rows() {
        let folder = tempfile::tempdir().expect("a folder");
        let mut kept = Kept::new(folder.path().to_owned());
        let rows: Vec<_> = (0..KEPT_PER_ROOM as u64 + 20)
            .map(|row| at(&format!("d:{row}"), row, true))
            .collect();
        kept.remember("r", &rows, &HashMap::new());
        let saved = kept.room("r");
        assert_eq!(saved.len(), KEPT_PER_ROOM);
        assert_eq!(saved[0].item, "d:20");
    }

    #[test]
    fn a_mass_delete_keeps_the_newest_page_of_what_went() {
        let current: Vec<Arc<ChatMessage>> = (0..KEPT_ROWS + 50)
            .map(|row| message(&row.to_string(), false))
            .collect();
        let deleted: Vec<String> = current.iter().map(|row| row.item.clone()).collect();
        let kept = keep(Vec::new(), &current, &deleted);
        assert_eq!(kept.len(), KEPT_ROWS, "one arrival keeps one page");
        assert!(kept.iter().all(|message| message.deleted));
        // The oldest of them went first, so what a person reads is the newest.
        let oldest_kept = kept.first().map(|message| message.item.as_str());
        assert_eq!(oldest_kept, Some("50"));
    }

    #[test]
    fn a_row_missing_from_a_later_window_is_not_deleted() {
        // The window moved: a page around an older message, the oldest rows
        // let go, another conversation's list. Nobody deleted anything, so
        // nothing is flagged and nothing is kept.
        let current = vec![
            message("d:1", false),
            message("d:2", false),
            message("d:3", false),
        ];
        let kept = keep(vec![message("d:3", false)], &current, &[]);
        let items: Vec<(&str, bool)> = kept
            .iter()
            .map(|message| (message.item.as_str(), message.deleted))
            .collect();
        assert_eq!(items, vec![("d:3", false)]);
        let emptied = keep(Vec::new(), &current, &[]);
        assert!(emptied.is_empty(), "an empty window deletes nothing");
    }

    #[test]
    fn a_pending_row_replaced_by_its_echo_is_not_deleted() {
        // Sending shows `n:<nonce>`; the echo is the same message as
        // `d:<id>`. The pending row going is not a deletion, and no red
        // twin stays above the sent message.
        let current = vec![message("d:1", false), message("n:99", false)];
        let kept = keep(
            vec![message("d:1", false), message("d:2", false)],
            &current,
            &[],
        );
        let items: Vec<(&str, bool)> = kept
            .iter()
            .map(|message| (message.item.as_str(), message.deleted))
            .collect();
        assert_eq!(items, vec![("d:1", false), ("d:2", false)]);
    }

    #[test]
    fn restore_forgets_saved_rows_that_are_live_or_were_pending() {
        // False tombstones the old absence-based merge wrote down: a live
        // message and a pending row. Seeing the message live again, and
        // any arrival at all for the pending row, forgets both for good;
        // a genuinely deleted row beside them still comes back.
        let folder = tempfile::tempdir().expect("a folder");
        let dir = folder.path().join("xpire-retained");
        {
            let mut kept = Kept::new(dir.clone());
            let rows = vec![
                at("d:1", 10, true),
                at("n:99", 20, true),
                at("d:2", 30, true),
            ];
            // Written the old way, pending row and all.
            kept.rooms.insert(
                "room".to_owned(),
                rows.iter().map(|row| Saved::of(row, 1)).collect(),
            );
            kept.write("room");
        }
        let mut kept = Kept::new(dir.clone());
        let mut at_times = HashMap::new();
        let back = kept.restore(
            "room",
            vec![at("d:1", 10, false), at("d:3", 40, false)],
            &mut at_times,
        );
        let items: Vec<(&str, bool)> = back
            .iter()
            .map(|row| (row.item.as_str(), row.deleted))
            .collect();
        assert_eq!(
            items,
            vec![("d:1", false), ("d:2", true), ("d:3", false)],
            "live and pending saved rows go, the deleted one stays"
        );
        // Forgotten on disk too, not just skipped this once.
        let mut fresh = Kept::new(dir);
        let saved = fresh.room("room");
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].item, "d:2");
    }
}
