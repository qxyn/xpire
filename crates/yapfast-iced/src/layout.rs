//! What the window keeps in the data folder's `layout.json`: the theme and
//! the person's own themes (`theme.rs`), the rail's open folders, each
//! server's collapsed channel categories, whether the member list is
//! hidden, whether long messages fold, pinned DMs, the people settings
//! the core is told of as the window opens ([`Layout::actions`]), and what
//! the core counts of this device's use ([`Layout::remember`]). Each
//! change ([`store`]) sets its one key in the file as it's kept in memory,
//! leaving the rest as it was; a thread of its own writes the file once
//! changes have stopped for a second, and reading it, or the window ending,
//! writes what's waiting first. People's files hold these keys already, so
//! a key keeps its name and its meaning.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, mpsc},
    time::Duration,
};

use serde::Deserialize;
use yapfast_core::discord_network::Network;
use yapfast_core::{
    application::{AppState, Application, StickerUse},
    chat::Sticker,
    i18n::{Language, set_language},
    keybinds::{Binding, Shortcut},
    ring::{self, Tone},
    theme::Custom,
    themes::{Performance, media::SoundSlot},
};

use crate::custom_sounds::{self, Choice};

pub use yapfast_core::layout_file::LAYOUT;

/// What this client reads of `layout.json`.
#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct Layout {
    /// The version whose settings this person counts as having met, and
    /// the NEW settings they have looked at; see `yapfast_core::new_tags`.
    pub first_version: Option<String>,
    pub seen_new: Vec<String>,
    /// Discord account IDs that dismissed the notice above Friends.
    pub blocked_notice_closed: BTreeSet<String>,
    pub theme: Option<String>,
    /// The theme shown before [`theme`](Self::theme), for Settings →
    /// Themes' Back action. Turning a theme off keeps the one it replaced
    /// here too.
    pub previous_theme: Option<String>,
    pub custom_themes: Vec<Custom>,
    /// Each installed theme's option values, by its `installed:` id. An
    /// absent option keeps the package's default.
    pub theme_options: BTreeMap<String, yapfast_core::themes::options::Choices>,
    /// Installed themes allowed to restyle people's profiles and media.
    /// This is opt-in per package, matching the Slint build's theme behaviour.
    pub theme_content: BTreeSet<String>,
    /// Per-installed-theme sound permissions where they differ from the
    /// Slint build's defaults: notification replacements on, interface cues off,
    /// interface volume 50%.
    pub theme_sounds: BTreeMap<String, crate::themes::SoundPrefs>,
    /// How much of an installed theme runs. Colours and fonts apply at
    /// every setting.
    pub theme_performance: Performance,
    /// Reduced motion, as Settings → Accessibility (or Themes) chose it.
    /// While `sync_reduced_motion` is on, what the desktop asks for decides
    /// instead (`system_reduced_motion`, read as the window opens and each
    /// time it takes the focus), as Discord's "Sync with computer setting";
    /// [`Layout::reduced_motion`] is the one that counts.
    pub reduce_motion: bool,
    pub sync_reduced_motion: bool,
    #[serde(skip)]
    pub system_reduced_motion: bool,
    /// Whether the mouse wheel's notches glide, as Accessibility's Smooth
    /// scrolling chose; unset, they do unless motion is reduced.
    pub smooth_scroll: Option<bool>,
    /// Reduced motion came on and stilled GIFs, emoji and stickers, as
    /// Discord's client overrides its animation settings then; choosing
    /// when they play, or reduced motion going, lets go of it.
    pub animate_stilled: bool,
    /// Whether an installed theme's channel transition is allowed. Off by
    /// default, matching the Slint build.
    pub theme_transitions: bool,
    /// Settings → Appearance → Readable text: reading roles use Wired's
    /// stock face and weight while the rest of an installed theme remains.
    pub readable_text: bool,
    /// Settings → Appearance → See-through: how much of the desktop shows
    /// through the window, and whether it's blurred or frosted.
    pub see_through: crate::see_through::SeeThrough,
    /// The rail's open folders, by folder id.
    pub open_folders: BTreeSet<String>,
    /// The one folder open in a theme's server tree that opens one at a
    /// time (`expand: "one"`), kept apart so the rail's stay as they were.
    pub tree_folder: Option<String>,
    /// Each server's collapsed categories, by server id: a Discord category
    /// by its room id, any other by its heading.
    pub collapsed: HashMap<String, BTreeSet<String>>,
    /// A server tree's open and closed places where they differ from its
    /// default (the open place open, the rest closed), by server id, or
    /// [`crate::sidebar::tree::DMS`] for the direct messages.
    pub tree_open: BTreeMap<String, bool>,
    pub members_hidden: bool,
    /// Copy ID shows in menus, as Discord's Developer Mode.
    pub developer_mode: bool,
    /// Private nicknames by account, then by network user ID.
    pub user_nicknames: BTreeMap<String, BTreeMap<String, String>>,
    /// The plugin devtools show on each plugin's page (Settings → Plugins →
    /// Advanced); off until turned on.
    pub plugin_devtools: bool,
    /// The plugins whose changes to Yapfast's own interface (colours, sizes,
    /// hidden parts) are turned off, by id: each runs, and draws in its
    /// slots, without them.
    pub plugin_looks_off: BTreeSet<String>,
    /// The Installed tab's order: `name` (or nothing), `cpu` (the last ten
    /// seconds), `memory` or `total` (processor time since Yapfast started).
    pub plugin_sort: String,
    /// The marketplace's order: `name` (or nothing) or `reach`.
    pub plugin_market_sort: String,
    /// What marks a plugin heavy on its row: more than this share of one core
    /// over the last ten seconds, in percent, or more than this much memory,
    /// in MiB. Nothing chosen is the default; `u32::MAX` never marks one.
    pub plugin_heavy_cpu: Option<u32>,
    pub plugin_heavy_memory: Option<u32>,
    /// Whether a strip over the conversation says so when a plugin's Discord
    /// requests come close to Discord's rate limits; on unless turned off. The plugin's page says
    /// it either way.
    pub plugin_rate_warnings: Option<bool>,
    /// Whether what plugins draw says whose it is in a small line over it
    /// (a card under a message, a notice, a dialog, a picker tab, "Styled by"
    /// under styled words), as well as on hover. Off by default: plugins'
    /// drawings look as Yapfast's own, and say whose they are on hover.
    pub plugin_credits: bool,
    /// A marketplace plugin that asks for nothing risky installs without its
    /// review (Settings → Plugins → Options); reviewed first until turned on.
    pub plugin_skip_review: bool,
    /// A plugin installed from the marketplace or a link turns on once it's
    /// installed (Settings → Plugins → Options); on unless turned off.
    pub plugin_turn_on_installed: Option<bool>,
    /// How many plugins' rows a menu shows before the rest fold under More
    /// from plugins (`menus::PLUGIN_ROWS` when nothing's chosen, 0 for all),
    /// and the rows pinned to show whatever the count, by plugin and words
    /// (`menus::pin_key`).
    pub plugin_menu_rows: Option<u32>,
    /// Where plugins' toasts stack (`plugin_toasts::Corner::id`; bottom
    /// right when nothing's chosen), whether the newest is on top (else
    /// nearest the corner's edge), how many show at once and for how many
    /// seconds each (0 until closed).
    pub plugin_toast_corner: Option<String>,
    pub plugin_toast_newest_on_top: Option<bool>,
    pub plugin_toast_most: Option<u32>,
    pub plugin_toast_seconds: Option<u32>,
    pub plugin_menu_pins: Vec<String>,
    /// How calls are joined: unmuted unless turned off, and deafened.
    pub unmute_on_join: Option<bool>,
    pub deafen_on_join: bool,
    /// The dock lists who else is in the call under its status; off
    /// unless turned on, as Discord's "Show Voice Users".
    pub dock_people: bool,
    /// The line over a call saying it stays connected while browsing,
    /// closed for good.
    pub hide_voice_hint: bool,
    /// The preferred height of the call above DM messages, in logical pixels.
    pub dm_call_height: Option<f32>,
    /// Long messages fold to twelve lines, with Show more.
    pub collapse_long: bool,
    /// Whether a menu row's submenu opens beside the menu, or folds down
    /// inside it under its row; and whether a folding list slides open or
    /// snaps. Unset, `menus::SUBMENUS_BESIDE` decides the first (beside).
    pub submenus_beside: Option<bool>,
    pub submenus_slide: Option<bool>,
    /// Holding Alt over a channel or DM in the sidebar peeks at its newest
    /// messages; off unless turned on.
    pub peek_channels: bool,
    /// With a message's menu open, 1 to 4 add its quick reactions, each
    /// numbered in its corner; off unless turned on.
    pub reaction_digits: bool,
    /// The DM list's search is Discord's "Find or start a conversation"
    /// button, which opens the quick switcher, instead of a filter; off
    /// unless turned on.
    pub dm_search_switcher: bool,
    /// DMs pinned to the top of the list, by room id, the first pinned
    /// first.
    pub pinned: Vec<String>,
    /// A one-to-one DM's profile beside it is hidden; messages from people
    /// blocked don't show at all; a call from someone's menu starts without
    /// asking; the member list's Activity shows its header alone.
    pub profile_panel_hidden: bool,
    pub hide_blocked: bool,
    pub skip_call_prompt: bool,
    pub activity_cards_hidden: bool,
    /// How wide the sidebar and the member list were dragged; unset, each
    /// has its own width.
    pub sidebar_width: Option<f32>,
    pub members_width: Option<f32>,
    /// The widths enabled plugins give the two before they are dragged, kept
    /// here by the window, never read from the file.
    #[serde(skip)]
    pub plugin_sidebar_width: Option<f32>,
    #[serde(skip)]
    pub plugin_members_width: Option<f32>,
    /// How wide a plugin's column beside the rail is while one shows
    /// (`plugin_column`), kept here by the window for the geometry that
    /// reads the layout alone, never read from the file.
    #[serde(skip)]
    pub plugin_column_width: f32,
    /// The panes a plugin folds (`ui.fold_panes`) as the window draws them
    /// now, kept here for the geometry that reads the layout alone, never
    /// read from the file.
    #[serde(skip)]
    pub folds: crate::pane_fold::Shown,
    /// A plugin takes rows dragged beside the conversation (`row_drags`),
    /// so a row's press arms the drag; kept here for the views, never read
    /// from the file.
    #[serde(skip)]
    pub row_drags: bool,
    /// How wide the thread beside the channel was dragged.
    pub aside_width: Option<f32>,
    /// How wide a room in split view (`ui.open_beside`) was dragged, apart
    /// from the thread's; none is half the room beside the sidebar.
    pub split_width: Option<f32>,
    /// How wide the picture in the window's corner was dragged: the stream
    /// watched, this account's screen or a camera.
    pub corner_width: Option<f32>,
    /// How wide the expression picker's edge was dragged.
    #[serde(alias = "gif_picker_width")]
    pub picker_width: Option<f32>,
    /// How far the window is zoomed (`zoom::LEVELS`), and whether the
    /// desktop draws its title bar, as Appearance chose; unset, the
    /// desktop's way decides.
    pub zoom: Option<f32>,
    pub system_title_bar: Option<bool>,
    /// Discord's bar (Back and Forward, where you are, Inbox and Help)
    /// shows unless turned off: under the desktop's title bar, or in
    /// Yapfast's own, which then keeps only the window's buttons.
    pub discord_bar: Option<bool>,
    /// The window's size, its place and whether it was maximized, for the
    /// next start.
    pub placement: Option<Placement>,
    /// Each server's channel last open, by server id, which a click on the
    /// server opens again.
    pub channels: HashMap<String, String>,
    /// How often this device added each reaction, for the ones offered
    /// first; the stickers it sent, for Frequently Used, and those it
    /// keeps, for Favorites.
    pub reactions: HashMap<String, u32>,
    pub sticker_uses: Vec<KeptSticker>,
    pub sticker_favorites: Vec<KeptSticker>,
    /// The Keybinds page's keybinds, in its order.
    pub keybinds: Vec<Binding>,
    /// The plugin keybind actions whose suggested keys were offered once
    /// (`keybinds[].default`), so one the person removed isn't bound again.
    pub plugin_keybind_defaults: Vec<yapfast_core::keybinds::PluginAction>,
    /// Each place's searches, newest first, by server or DM id, as
    /// Discord's box keeps them (`search_popout::HISTORY`).
    pub search_history: HashMap<String, Vec<String>>,
    /// The inbox's last tab ("unreads" or "mentions").
    pub inbox_tab: Option<String>,
    /// The rooms folded in the inbox's Unreads tab, which Discord keeps as
    /// each channel's `collapsed_in_inbox`.
    pub inbox_folded: Vec<String>,
    /// The Mentions tab's filter, kept as `recent_mention_filter`
    /// ([`crate::window_bar::MENTION_FILTER_KEY`]).
    #[serde(rename = "recent_mention_filter")]
    pub mention_filter: crate::window_bar::MentionFilter,
    /// Streamer mode's choices; see [`crate::privacy::Prefs`].
    pub streamer_mode: crate::privacy::Prefs,
    /// What calls send and play; see [`Voice`].
    #[serde(flatten)]
    pub voice: Voice,
    /// Settings → Advanced → Network; see [`Network`].
    pub network: Network,
    /// What Settings' other pages keep; see [`Prefs`].
    #[serde(flatten)]
    pub prefs: Prefs,
}

/// The window's size while it isn't maximized, in the desktop's own units
/// (the zoom multiplies the app's into them), where it was then, and
/// whether it was maximized.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Placement {
    pub width: u32,
    pub height: u32,
    /// The frame's top left corner in the desktop's pixels, where the
    /// desktop says it and puts a window back (`Desktop::window_place`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[i32; 2]>,
    pub maximized: bool,
}

/// A sticker this device sent or keeps, as `layout.json` holds it.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct KeptSticker {
    pub id: String,
    pub name: String,
    /// Discord's `format_type`, which its picture's address takes.
    pub format: u64,
    /// Its picture at the picker's tile size.
    pub picture: String,
    /// How often it was sent; a kept one has no count.
    #[serde(skip_serializing_if = "is_zero")]
    pub uses: u32,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl KeptSticker {
    fn of(sticker: &Sticker, uses: u32) -> Self {
        Self {
            id: sticker.id.clone(),
            name: sticker.name.clone(),
            format: sticker.format,
            picture: sticker.picture.clone(),
            uses,
        }
    }

    fn is(&self, sticker: &Sticker, uses: u32) -> bool {
        self.uses == uses
            && self.id == sticker.id
            && self.name == sticker.name
            && self.format == sticker.format
            && self.picture == sticker.picture
    }

    fn sticker(&self) -> Sticker {
        Sticker {
            id: self.id.clone(),
            name: self.name.clone(),
            format: self.format,
            picture: self.picture.clone(),
            usable: true,
            tags: String::new(),
        }
    }
}

/// Polish wording's first two picks start on, as it always behaved;
/// an older layout.json without them loads with them on.
fn polish_on() -> bool {
    true
}

/// xpire switches, kept as one `xpire2` object in layout.json.
/// Everything off except the character counter and copy suite rows.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Xpire2Prefs {
    pub archive_messages: bool,
    pub profile_history: bool,
    pub friend_log: bool,
    pub voice_log: bool,
    pub audit_watch: bool,
    pub alert_removed: bool,
    pub custom_activity: bool,
    pub custom_idle: bool,
    pub device_indicators: bool,
    pub fake_deafen: bool,
    pub drafts_persist: bool,
    pub scheduled: bool,
    pub undo_send: bool,
    pub slowmode_queue: bool,
    pub show_hidden_things: bool,
    pub embed_fixes: bool,
    pub gif_collections: bool,
    pub sticky_voice: bool,
    pub join_muted: bool,
    pub voice_stats: bool,
    pub char_counter: bool,
    pub copy_suite: bool,
    pub anon_filenames: bool,
    pub silent_messages: bool,
    pub auto_spoiler: bool,
    pub remove_hidden_chars: bool,
    pub polish_wording: bool,
    #[serde(default = "polish_on")]
    pub polish_capitalize_first: bool,
    #[serde(default = "polish_on")]
    pub polish_full_stop: bool,
    #[serde(default)]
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
    pub hide_words: String,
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
    /// Mimic targets as the Settings field shows them, comma
    /// separated; an older layout's single target lives here. The
    /// field is display and editing only: editing it syncs the
    /// list, and the list is what counts.
    pub mimic_user: String,
    /// The mimic targets as a list, as commands keep them. This
    /// is authoritative over the field's text.
    #[serde(default)]
    pub mimic_users: Vec<String>,
    /// The quest automation's rest, kept across a restart: no
    /// quest starts before this wall-clock time, whether that
    /// rest is the three-completions cap, how many completions
    /// the current six-hour window holds, and when it started.
    /// The core writes these back as the rest changes; Settings
    /// never edits them.
    #[serde(default)]
    pub quest_rest_until_ms: u64,
    #[serde(default)]
    pub quest_capped: bool,
    #[serde(default)]
    pub quest_completions: usize,
    #[serde(default)]
    pub quest_window_start_ms: u64,
    #[serde(default)]
    pub quest_skip_until: Vec<(String, u64)>,
    #[serde(default)]
    pub quest_blocked_until_ms: u64,
    #[serde(default)]
    pub quest_last_fetch_ms: u64,
    #[serde(default)]
    pub badge_rest_until_ms: u64,
    pub follow_user: String,
    pub watermark_text: String,
    pub ping_url: String,
    pub upload_url: String,
    pub translate_url: String,
    pub custom_activity_text: String,
    pub rpc: yapfast_core::chat::RpcConfig,
    pub custom_idle_minutes: u64,
    pub observation_cap: usize,
    /// GIF collections: collection name to favorite GIF page links.
    pub gif_collections_map: std::collections::BTreeMap<String, Vec<String>>,
}

impl Default for Xpire2Prefs {
    fn default() -> Self {
        Self::from_core(&yapfast_core::application::Xpire2::default())
    }
}

impl Xpire2Prefs {
    /// These preferences as the core's switches say, for a command
    /// that changed them there: the window's own extras (the custom
    /// activity text, GIF collections) are not the core's to set.
    pub fn from_core(core: &yapfast_core::application::Xpire2) -> Self {
        Xpire2Prefs {
            archive_messages: core.archive_messages,
            profile_history: core.profile_history,
            friend_log: core.friend_log,
            voice_log: core.voice_log,
            audit_watch: core.audit_watch,
            alert_removed: core.alert_removed,
            custom_activity: core.custom_activity,
            custom_idle: core.custom_idle,
            device_indicators: core.device_indicators,
            fake_deafen: core.fake_deafen,
            drafts_persist: core.drafts_persist,
            scheduled: core.scheduled,
            undo_send: core.undo_send,
            slowmode_queue: core.slowmode_queue,
            show_hidden_things: core.show_hidden_things,
            embed_fixes: core.embed_fixes,
            gif_collections: core.gif_collections,
            sticky_voice: core.sticky_voice,
            join_muted: core.join_muted,
            voice_stats: core.voice_stats,
            char_counter: core.char_counter,
            copy_suite: core.copy_suite,
            anon_filenames: core.anon_filenames,
            silent_messages: core.silent_messages,
            auto_spoiler: core.auto_spoiler,
            remove_hidden_chars: core.remove_hidden_chars,
            polish_wording: core.polish_wording,
            polish_capitalize_first: core.polish_capitalize_first,
            polish_full_stop: core.polish_full_stop,
            polish_capitalize_sentences: core.polish_capitalize_sentences,
            composer_tools: core.composer_tools,
            text_shortcuts: core.text_shortcuts,
            warn_personal_info: core.warn_personal_info,
            reply_no_ping: core.reply_no_ping,
            trust_links: core.trust_links,
            skip_delete_confirm: core.skip_delete_confirm,
            private_notifications: core.private_notifications,
            hide_rich_presence: core.hide_rich_presence,
            clean_channel_names: core.clean_channel_names,
            hide_media: core.hide_media,
            reveal_spoilers: core.reveal_spoilers,
            hide_words_on: core.hide_words_on,
            pastel_names: core.pastel_names,
            clip_long_messages: core.clip_long_messages,
            hide_words: core.hide_words.clone(),
            server_notes: core.server_notes.clone(),
            compress_uploads: core.compress_uploads,
            watermark_uploads: core.watermark_uploads,
            make_gif: core.make_gif,
            strip_exif: core.strip_exif,
            zip_preview: core.zip_preview,
            translate_messages: core.translate_messages,
            reviewdb: core.reviewdb,
            dearrow: core.dearrow,
            ping_forward: core.ping_forward,
            big_upload: core.big_upload,
            call_recorder: core.call_recorder,
            history_export: core.history_export,
            secret_messages: core.secret_messages,
            risk_master: core.risk_master,
            risk_mimic: core.risk_mimic,
            risk_auto_react: core.risk_auto_react,
            risk_platform_spoof: core.risk_platform_spoof,
            risk_bulk_delete: core.risk_bulk_delete,
            risk_fast_delete: core.risk_fast_delete,
            risk_follow_voice: core.risk_follow_voice,
            risk_ghost_messages: core.risk_ghost_messages,
            risk_typing_spoofer: core.risk_typing_spoofer,
            risk_no_ptt: core.risk_no_ptt,
            risk_quest_auto: core.risk_quest_auto,
            risk_badge_auto: core.risk_badge_auto,
            secret_passphrase: core.secret_passphrase.clone(),
            mimic_user: core.mimic_users.join(", "),
            mimic_users: core.mimic_users.clone(),
            quest_rest_until_ms: 0,
            quest_capped: false,
            quest_completions: 0,
            quest_window_start_ms: 0,
            quest_skip_until: Vec::new(),
            quest_blocked_until_ms: 0,
            quest_last_fetch_ms: 0,
            badge_rest_until_ms: 0,
            follow_user: core.follow_user.clone(),
            watermark_text: core.watermark_text.clone(),
            ping_url: core.ping_url.clone(),
            upload_url: core.upload_url.clone(),
            translate_url: core.translate_url.clone(),
            custom_activity_text: String::new(),
            rpc: core.rpc.clone(),
            custom_idle_minutes: core.custom_idle_minutes,
            observation_cap: core.observation_cap,
            gif_collections_map: Default::default(),
        }
    }

    /// Takes the core's switches in, keeping the window's extras.
    pub fn apply_core(&mut self, core: &yapfast_core::application::Xpire2) {
        let text = std::mem::take(&mut self.custom_activity_text);
        let gifs = std::mem::take(&mut self.gif_collections_map);
        let quest_rest = (
            self.quest_rest_until_ms,
            self.quest_capped,
            self.quest_completions,
            self.quest_window_start_ms,
            std::mem::take(&mut self.quest_skip_until),
            self.quest_blocked_until_ms,
            self.quest_last_fetch_ms,
            self.badge_rest_until_ms,
        );
        *self = Self::from_core(core);
        self.custom_activity_text = text;
        self.gif_collections_map = gifs;
        (
            self.quest_rest_until_ms,
            self.quest_capped,
            self.quest_completions,
            self.quest_window_start_ms,
            self.quest_skip_until,
            self.quest_blocked_until_ms,
            self.quest_last_fetch_ms,
            self.badge_rest_until_ms,
        ) = quest_rest;
    }

    /// The quest rest these preferences keep, for the core as the
    /// window opens.
    pub fn quest_rest(&self) -> yapfast_core::application::QuestRestState {
        yapfast_core::application::QuestRestState {
            rest_until_ms: self.quest_rest_until_ms,
            capped: self.quest_capped,
            completions: self.quest_completions,
            window_start_ms: self.quest_window_start_ms,
            skip_until: self.quest_skip_until.clone(),
            blocked_until_ms: self.quest_blocked_until_ms,
            last_fetch_ms: self.quest_last_fetch_ms,
            badge_rest_until_ms: self.badge_rest_until_ms,
        }
    }

    /// Takes in a quest rest the core wrote back.
    pub fn apply_quest_rest(&mut self, rest: yapfast_core::application::QuestRestState) {
        self.quest_rest_until_ms = rest.rest_until_ms;
        self.quest_capped = rest.capped;
        self.quest_completions = rest.completions;
        self.quest_window_start_ms = rest.window_start_ms;
        self.quest_skip_until = rest.skip_until;
        self.quest_blocked_until_ms = rest.blocked_until_ms;
        self.quest_last_fetch_ms = rest.last_fetch_ms;
        self.badge_rest_until_ms = rest.badge_rest_until_ms;
    }
}

/// One xpire switch, for Settings rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Xpire2Field {
    ArchiveMessages,
    ProfileHistory,
    FriendLog,
    VoiceLog,
    AuditWatch,
    AlertRemoved,
    CustomActivity,
    CustomIdle,
    DeviceIndicators,
    FakeDeafen,
    DraftsPersist,
    Scheduled,
    UndoSend,
    SlowmodeQueue,
    ShowHiddenThings,
    EmbedFixes,
    GifCollections,
    StickyVoice,
    JoinMuted,
    VoiceStats,
    CharCounter,
    CopySuite,
    AnonFilenames,
    SilentMessages,
    AutoSpoiler,
    RemoveHiddenChars,
    PolishWording,
    PolishCapitalizeFirst,
    PolishFullStop,
    PolishCapitalizeSentences,
    ComposerTools,
    TextShortcuts,
    WarnPersonalInfo,
    ReplyNoPing,
    TrustLinks,
    SkipDeleteConfirm,
    PrivateNotifications,
    HideRichPresence,
    CleanChannelNames,
    HideMedia,
    RevealSpoilers,
    HideWordsOn,
    PastelNames,
    ClipLongMessages,
    CompressUploads,
    WatermarkUploads,
    MakeGif,
    StripExif,
    ZipPreview,
    TranslateMessages,
    Reviewdb,
    Dearrow,
    PingForward,
    BigUpload,
    CallRecorder,
    HistoryExport,
    SecretMessages,
    RiskMaster,
    RiskMimic,
    RiskAutoReact,
    RiskPlatformSpoof,
    RiskBulkDelete,
    RiskFastDelete,
    RiskFollowVoice,
    RiskGhostMessages,
    RiskTypingSpoofer,
    RiskNoPtt,
    RiskQuestAuto,
    RiskBadgeAuto,
}

impl Xpire2Prefs {
    pub fn get(&self, field: Xpire2Field) -> bool {
        match field {
            Xpire2Field::ArchiveMessages => self.archive_messages,
            Xpire2Field::ProfileHistory => self.profile_history,
            Xpire2Field::FriendLog => self.friend_log,
            Xpire2Field::VoiceLog => self.voice_log,
            Xpire2Field::AuditWatch => self.audit_watch,
            Xpire2Field::AlertRemoved => self.alert_removed,
            Xpire2Field::CustomActivity => self.custom_activity,
            Xpire2Field::CustomIdle => self.custom_idle,
            Xpire2Field::DeviceIndicators => self.device_indicators,
            Xpire2Field::FakeDeafen => self.fake_deafen,
            Xpire2Field::DraftsPersist => self.drafts_persist,
            Xpire2Field::Scheduled => self.scheduled,
            Xpire2Field::UndoSend => self.undo_send,
            Xpire2Field::SlowmodeQueue => self.slowmode_queue,
            Xpire2Field::ShowHiddenThings => self.show_hidden_things,
            Xpire2Field::EmbedFixes => self.embed_fixes,
            Xpire2Field::GifCollections => self.gif_collections,
            Xpire2Field::StickyVoice => self.sticky_voice,
            Xpire2Field::JoinMuted => self.join_muted,
            Xpire2Field::VoiceStats => self.voice_stats,
            Xpire2Field::CharCounter => self.char_counter,
            Xpire2Field::CopySuite => self.copy_suite,
            Xpire2Field::AnonFilenames => self.anon_filenames,
            Xpire2Field::SilentMessages => self.silent_messages,
            Xpire2Field::AutoSpoiler => self.auto_spoiler,
            Xpire2Field::RemoveHiddenChars => self.remove_hidden_chars,
            Xpire2Field::PolishWording => self.polish_wording,
            Xpire2Field::PolishCapitalizeFirst => self.polish_capitalize_first,
            Xpire2Field::PolishFullStop => self.polish_full_stop,
            Xpire2Field::PolishCapitalizeSentences => self.polish_capitalize_sentences,
            Xpire2Field::ComposerTools => self.composer_tools,
            Xpire2Field::TextShortcuts => self.text_shortcuts,
            Xpire2Field::WarnPersonalInfo => self.warn_personal_info,
            Xpire2Field::ReplyNoPing => self.reply_no_ping,
            Xpire2Field::TrustLinks => self.trust_links,
            Xpire2Field::SkipDeleteConfirm => self.skip_delete_confirm,
            Xpire2Field::PrivateNotifications => self.private_notifications,
            Xpire2Field::HideRichPresence => self.hide_rich_presence,
            Xpire2Field::CleanChannelNames => self.clean_channel_names,
            Xpire2Field::HideMedia => self.hide_media,
            Xpire2Field::RevealSpoilers => self.reveal_spoilers,
            Xpire2Field::HideWordsOn => self.hide_words_on,
            Xpire2Field::PastelNames => self.pastel_names,
            Xpire2Field::ClipLongMessages => self.clip_long_messages,
            Xpire2Field::CompressUploads => self.compress_uploads,
            Xpire2Field::WatermarkUploads => self.watermark_uploads,
            Xpire2Field::MakeGif => self.make_gif,
            Xpire2Field::StripExif => self.strip_exif,
            Xpire2Field::ZipPreview => self.zip_preview,
            Xpire2Field::TranslateMessages => self.translate_messages,
            Xpire2Field::Reviewdb => self.reviewdb,
            Xpire2Field::Dearrow => self.dearrow,
            Xpire2Field::PingForward => self.ping_forward,
            Xpire2Field::BigUpload => self.big_upload,
            Xpire2Field::CallRecorder => self.call_recorder,
            Xpire2Field::HistoryExport => self.history_export,
            Xpire2Field::SecretMessages => self.secret_messages,
            Xpire2Field::RiskMaster => self.risk_master,
            Xpire2Field::RiskMimic => self.risk_mimic,
            Xpire2Field::RiskAutoReact => self.risk_auto_react,
            Xpire2Field::RiskPlatformSpoof => self.risk_platform_spoof,
            Xpire2Field::RiskBulkDelete => self.risk_bulk_delete,
            Xpire2Field::RiskFastDelete => self.risk_fast_delete,
            Xpire2Field::RiskFollowVoice => self.risk_follow_voice,
            Xpire2Field::RiskGhostMessages => self.risk_ghost_messages,
            Xpire2Field::RiskTypingSpoofer => self.risk_typing_spoofer,
            Xpire2Field::RiskNoPtt => self.risk_no_ptt,
            Xpire2Field::RiskQuestAuto => self.risk_quest_auto,
            Xpire2Field::RiskBadgeAuto => self.risk_badge_auto,
        }
    }

    pub fn set(&mut self, field: Xpire2Field, on: bool) {
        match field {
            Xpire2Field::ArchiveMessages => self.archive_messages = on,
            Xpire2Field::ProfileHistory => self.profile_history = on,
            Xpire2Field::FriendLog => self.friend_log = on,
            Xpire2Field::VoiceLog => self.voice_log = on,
            Xpire2Field::AuditWatch => self.audit_watch = on,
            Xpire2Field::AlertRemoved => self.alert_removed = on,
            Xpire2Field::CustomActivity => self.custom_activity = on,
            Xpire2Field::CustomIdle => self.custom_idle = on,
            Xpire2Field::DeviceIndicators => self.device_indicators = on,
            Xpire2Field::FakeDeafen => self.fake_deafen = on,
            Xpire2Field::DraftsPersist => self.drafts_persist = on,
            Xpire2Field::Scheduled => self.scheduled = on,
            Xpire2Field::UndoSend => self.undo_send = on,
            Xpire2Field::SlowmodeQueue => self.slowmode_queue = on,
            Xpire2Field::ShowHiddenThings => self.show_hidden_things = on,
            Xpire2Field::EmbedFixes => self.embed_fixes = on,
            Xpire2Field::GifCollections => self.gif_collections = on,
            Xpire2Field::StickyVoice => self.sticky_voice = on,
            Xpire2Field::JoinMuted => self.join_muted = on,
            Xpire2Field::VoiceStats => self.voice_stats = on,
            Xpire2Field::CharCounter => self.char_counter = on,
            Xpire2Field::CopySuite => self.copy_suite = on,
            Xpire2Field::AnonFilenames => self.anon_filenames = on,
            Xpire2Field::SilentMessages => self.silent_messages = on,
            Xpire2Field::AutoSpoiler => self.auto_spoiler = on,
            Xpire2Field::RemoveHiddenChars => self.remove_hidden_chars = on,
            Xpire2Field::PolishWording => self.polish_wording = on,
            Xpire2Field::PolishCapitalizeFirst => self.polish_capitalize_first = on,
            Xpire2Field::PolishFullStop => self.polish_full_stop = on,
            Xpire2Field::PolishCapitalizeSentences => self.polish_capitalize_sentences = on,
            Xpire2Field::ComposerTools => self.composer_tools = on,
            Xpire2Field::TextShortcuts => self.text_shortcuts = on,
            Xpire2Field::WarnPersonalInfo => self.warn_personal_info = on,
            Xpire2Field::ReplyNoPing => self.reply_no_ping = on,
            Xpire2Field::TrustLinks => self.trust_links = on,
            Xpire2Field::SkipDeleteConfirm => self.skip_delete_confirm = on,
            Xpire2Field::PrivateNotifications => self.private_notifications = on,
            Xpire2Field::HideRichPresence => self.hide_rich_presence = on,
            Xpire2Field::CleanChannelNames => self.clean_channel_names = on,
            Xpire2Field::HideMedia => self.hide_media = on,
            Xpire2Field::RevealSpoilers => self.reveal_spoilers = on,
            Xpire2Field::HideWordsOn => self.hide_words_on = on,
            Xpire2Field::PastelNames => self.pastel_names = on,
            Xpire2Field::ClipLongMessages => self.clip_long_messages = on,
            Xpire2Field::CompressUploads => self.compress_uploads = on,
            Xpire2Field::WatermarkUploads => self.watermark_uploads = on,
            Xpire2Field::MakeGif => self.make_gif = on,
            Xpire2Field::StripExif => self.strip_exif = on,
            Xpire2Field::ZipPreview => self.zip_preview = on,
            Xpire2Field::TranslateMessages => self.translate_messages = on,
            Xpire2Field::Reviewdb => self.reviewdb = on,
            Xpire2Field::Dearrow => self.dearrow = on,
            Xpire2Field::PingForward => self.ping_forward = on,
            Xpire2Field::BigUpload => self.big_upload = on,
            Xpire2Field::CallRecorder => self.call_recorder = on,
            Xpire2Field::HistoryExport => self.history_export = on,
            Xpire2Field::SecretMessages => self.secret_messages = on,
            Xpire2Field::RiskMaster => self.risk_master = on,
            Xpire2Field::RiskMimic => self.risk_mimic = on,
            Xpire2Field::RiskAutoReact => self.risk_auto_react = on,
            Xpire2Field::RiskPlatformSpoof => self.risk_platform_spoof = on,
            Xpire2Field::RiskBulkDelete => self.risk_bulk_delete = on,
            Xpire2Field::RiskFastDelete => self.risk_fast_delete = on,
            Xpire2Field::RiskFollowVoice => self.risk_follow_voice = on,
            Xpire2Field::RiskGhostMessages => self.risk_ghost_messages = on,
            Xpire2Field::RiskTypingSpoofer => self.risk_typing_spoofer = on,
            Xpire2Field::RiskNoPtt => self.risk_no_ptt = on,
            Xpire2Field::RiskQuestAuto => self.risk_quest_auto = on,
            Xpire2Field::RiskBadgeAuto => self.risk_badge_auto = on,
        }
    }

    pub fn to_core(&self) -> yapfast_core::application::Xpire2 {
        yapfast_core::application::Xpire2 {
            archive_messages: self.archive_messages,
            profile_history: self.profile_history,
            friend_log: self.friend_log,
            voice_log: self.voice_log,
            audit_watch: self.audit_watch,
            alert_removed: self.alert_removed,
            custom_activity: self.custom_activity,
            custom_idle: self.custom_idle,
            device_indicators: self.device_indicators,
            fake_deafen: self.fake_deafen,
            drafts_persist: self.drafts_persist,
            scheduled: self.scheduled,
            undo_send: self.undo_send,
            slowmode_queue: self.slowmode_queue,
            show_hidden_things: self.show_hidden_things,
            embed_fixes: self.embed_fixes,
            gif_collections: self.gif_collections,
            sticky_voice: self.sticky_voice,
            join_muted: self.join_muted,
            voice_stats: self.voice_stats,
            char_counter: self.char_counter,
            copy_suite: self.copy_suite,
            anon_filenames: self.anon_filenames,
            silent_messages: self.silent_messages,
            auto_spoiler: self.auto_spoiler,
            remove_hidden_chars: self.remove_hidden_chars,
            polish_wording: self.polish_wording,
            polish_capitalize_first: self.polish_capitalize_first,
            polish_full_stop: self.polish_full_stop,
            polish_capitalize_sentences: self.polish_capitalize_sentences,
            composer_tools: self.composer_tools,
            text_shortcuts: self.text_shortcuts,
            warn_personal_info: self.warn_personal_info,
            reply_no_ping: self.reply_no_ping,
            trust_links: self.trust_links,
            skip_delete_confirm: self.skip_delete_confirm,
            private_notifications: self.private_notifications,
            hide_rich_presence: self.hide_rich_presence,
            clean_channel_names: self.clean_channel_names,
            hide_media: self.hide_media,
            reveal_spoilers: self.reveal_spoilers,
            hide_words_on: self.hide_words_on,
            pastel_names: self.pastel_names,
            clip_long_messages: self.clip_long_messages,
            hide_words: self.hide_words.clone(),
            server_notes: self.server_notes.clone(),
            compress_uploads: self.compress_uploads,
            watermark_uploads: self.watermark_uploads,
            make_gif: self.make_gif,
            strip_exif: self.strip_exif,
            zip_preview: self.zip_preview,
            translate_messages: self.translate_messages,
            reviewdb: self.reviewdb,
            dearrow: self.dearrow,
            ping_forward: self.ping_forward,
            big_upload: self.big_upload,
            call_recorder: self.call_recorder,
            history_export: self.history_export,
            secret_messages: self.secret_messages,
            risk_master: self.risk_master,
            risk_mimic: self.risk_mimic,
            risk_auto_react: self.risk_auto_react,
            risk_platform_spoof: self.risk_platform_spoof,
            risk_bulk_delete: self.risk_bulk_delete,
            risk_fast_delete: self.risk_fast_delete,
            risk_follow_voice: self.risk_follow_voice,
            risk_ghost_messages: self.risk_ghost_messages,
            risk_typing_spoofer: self.risk_typing_spoofer,
            risk_no_ptt: self.risk_no_ptt,
            risk_quest_auto: self.risk_quest_auto,
            risk_badge_auto: self.risk_badge_auto,
            secret_passphrase: self.secret_passphrase.clone(),
            mimic_users: {
                // The stored list is authoritative: the field's
                // text is display and editing, synced into the
                // list on every edit, so it is never re-parsed
                // here (that split spaced names and resurrected
                // cleared ones). Only an older layout with no
                // list yet migrates from its text, comma
                // separated, a single spaced name as one target.
                if !self.mimic_users.is_empty() {
                    self.mimic_users.clone()
                } else if self.mimic_user.trim().is_empty() {
                    Vec::new()
                } else {
                    yapfast_core::application::xpire_parse_mimic_users(&self.mimic_user)
                }
            },
            follow_user: self.follow_user.clone(),
            watermark_text: self.watermark_text.clone(),
            ping_url: self.ping_url.clone(),
            upload_url: self.upload_url.clone(),
            translate_url: self.translate_url.clone(),
            rpc: {
                let mut rpc = self.rpc.clone();
                if rpc.name.trim().is_empty() {
                    rpc.name.clone_from(&self.custom_activity_text);
                }
                rpc
            },
            custom_idle_minutes: self.custom_idle_minutes,
            observation_cap: self.observation_cap,
        }
    }
}

/// Settings' pages besides Voice's, each under its key in `layout.json`:
/// `None` is the default, which for most switches is on.
#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The chosen language code, or None to follow the system.
    pub interface_language: Option<String>,
    /// Messages: the clock, its seconds, the date's order (an index into
    /// `clock::DateFormat::ALL`, following the clock unless chosen; the
    /// language's own order when it isn't English), link
    /// previews, boost gems, mentioning those replied to, tracking taken out
    /// of links sent, sharing that this account types; and Accessibility's
    /// text size in chat and when animations play. The text size is
    /// `chat_text_size` in pixels; before it, older versions kept
    /// `text_size` (0 small, 1 default, 2 large), which counts while the
    /// pixels are unset ([`Prefs::text_px`]).
    /// None follows the system. Older layouts store an explicit boolean.
    pub twelve_hour_clock: Option<bool>,
    pub clock_seconds: bool,
    pub date_format: Option<i32>,
    pub text_size: Option<i32>,
    pub chat_text_size: Option<u8>,
    pub scroll_speed: Option<u16>,
    /// Accessibility's Chat Message Display and Space Between Message
    /// Groups, and Messages' Show user avatars, as Discord's client keeps
    /// them (`messageDisplayCompact`, `messageGroupSpacing`,
    /// `displayCompactAvatars`): Default (cozy) until Compact is chosen,
    /// the spacing unset (the display's own) until one is, and no avatars
    /// in Compact until they're asked for.
    pub message_display_compact: bool,
    pub message_group_spacing: Option<u8>,
    pub display_compact_avatars: bool,
    pub link_previews: Option<bool>,
    pub boost_gems: Option<bool>,
    /// The open server's boost goal over its channels; shown unless
    /// turned off.
    pub boost_goal: Option<bool>,
    pub plain_folder_icons: bool,
    /// Use the theme's colours for each kind of mention unless turned off.
    pub mention_colours: Option<bool>,
    pub reply_ping: Option<bool>,
    pub strip_tracking: Option<bool>,
    pub split_long_messages: bool,
    pub share_typing: Option<bool>,
    /// xpire: keep deleted messages, flagged, with edit history.
    pub xpire_keep_deleted: bool,
    /// xpire: the fake suite's menus and rows.
    pub xpire_fake_suite: bool,
    /// xpire: deleted rows kept per conversation on disk; none is 500.
    pub xpire_retention_cap: Option<usize>,
    /// xpire switches.
    pub xpire2: Xpire2Prefs,
    pub animate: Animate,
    pub animate_gifs: Option<bool>,
    pub animate_stickers: Option<bool>,
    pub animate_emoji: Option<bool>,
    pub animate_other_images: Option<bool>,
    /// Appearance's profile switches, and nameplates.
    pub nameplates: Option<bool>,
    pub profile_effects: Option<bool>,
    pub decorations: Option<bool>,
    pub moving_cosmetics: Option<bool>,
    pub name_styles: Option<bool>,
    /// Role colour gradients: a gradient or holographic role colour runs
    /// across the name, a span a letter; off, the role's first colour.
    pub name_colours: Option<bool>,
    pub server_tags: Option<bool>,
    /// Profile badges and the levels their tooltips name.
    pub badges: Option<bool>,
    pub profile_frames: Option<bool>,
    /// Profile backgrounds: the banner picture and its colour.
    pub profile_backgrounds: Option<bool>,
    /// Connections on the floating profile card, as the full profile
    /// shows them: the window's alone, and off until it's chosen.
    pub card_connections: bool,
    /// A theme's text glow: the soft edge it puts round text, which is
    /// drawing rather than a profile's cosmetic.
    pub text_glow: Option<bool>,
    pub application_icon_follows_theme: Option<bool>,
    pub application_icon: crate::desktop::IconChoice,
    pub tray_icon: Option<crate::desktop::IconChoice>,
    pub tray_uses_application_icon: Option<bool>,
    /// The font files Appearance's Font chose to draw the window in, in the
    /// order they were added; none keeps DM Sans.
    pub ui_font_files: Vec<String>,
    /// Font smoothing set in Appearance.
    pub font_smoothing: Option<FontSmoothing>,
    /// The previous format, kept for existing layout files.
    pub font_antialiasing: Option<bool>,
    /// Notifications: shown, saying what messages say, flashing the
    /// taskbar.
    pub notifications: Option<bool>,
    pub notification_text: Option<bool>,
    pub flash_taskbar: Option<bool>,
    /// Messages in the conversation in front sound too.
    pub sound_in_current_channel: bool,
    /// Advanced: rendering with the GPU from the next start, closing to the
    /// tray, starting another Yapfast rather than showing this one.
    pub gpu_rendering: bool,
    pub close_to_tray: Option<bool>,
    pub multiple_windows: bool,
    pub log_level: Option<yapfast_core::logging::LogLevel>,
    /// Advanced's Start minimized: the startup entry is the setting while
    /// it's on, and this keeps the choice while it's off, as Discord keeps
    /// `START_MINIMIZED` apart from opening on startup. Off until chosen.
    pub start_minimized: bool,
    /// Discord: channels this account can't see listed locked, reading
    /// marked on Discord, idle shown while away.
    pub show_hidden_channels: bool,
    pub sync_discord_reads: Option<bool>,
    pub show_idle: Option<bool>,
    /// Discord accounts that opted in to Recent Activity uploads here.
    pub discord_activity_history: Arc<BTreeSet<String>>,
    /// Game Activity's own games: an executable and what to show for it.
    pub game_executables: Vec<(String, String)>,
    /// Programs and games never shown as the game played, while each is
    /// on: an executable or the name shown after Playing.
    pub blocked_games: Vec<BlockedGame>,
    /// About: looking for releases, nightlies among them, the release
    /// skipped, and the last told of in a notification.
    pub check_for_updates: bool,
    pub update_nightlies: bool,
    pub skipped_update: Option<String>,
    pub announced_update: Option<String>,
}

/// A program or game on Game activity's list of those never shown as the game
/// played: an executable (a file name or a full path) or the name shown after
/// Playing, and whether it's hidden now. One turned off stays on the list and
/// is shown as a game again, until it's turned back on. `layout.json` keeps
/// each as `{"name": "...", "on": true}`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlockedGame {
    pub name: String,
    pub on: bool,
}

/// The names on `blocked` that are on, which is what detection leaves out.
pub fn active_blocked(blocked: &[BlockedGame]) -> Vec<String> {
    blocked
        .iter()
        .filter(|game| game.on)
        .map(|game| game.name.clone())
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub enum AnimationKind {
    Gif,
    Sticker,
    Emoji,
    Other,
}

impl AnimationKind {
    pub fn enabled(self, prefs: &Prefs) -> bool {
        match self {
            Self::Gif => prefs.animate_gifs,
            Self::Sticker => prefs.animate_stickers,
            Self::Emoji => prefs.animate_emoji,
            Self::Other => prefs.animate_other_images,
        }
        .unwrap_or(true)
    }

    pub fn set(self, prefs: &mut Prefs, on: bool) -> &'static str {
        let (key, value) = match self {
            Self::Gif => ("animate_gifs", &mut prefs.animate_gifs),
            Self::Sticker => ("animate_stickers", &mut prefs.animate_stickers),
            Self::Emoji => ("animate_emoji", &mut prefs.animate_emoji),
            Self::Other => ("animate_other_images", &mut prefs.animate_other_images),
        };
        *value = Some(on);
        key
    }
}

/// When animated images play, as chosen in Accessibility.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Animate {
    /// While Yapfast's window has the focus, as in Discord.
    #[default]
    Focused,
    Always,
    Never,
    Hover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FontSmoothing {
    None,
    Grayscale,
    Subpixel,
}

impl FontSmoothing {
    pub fn renderer_mode(self) -> iced::advanced::graphics::text::cosmic_text::FontSmoothing {
        use iced::advanced::graphics::text::cosmic_text::FontSmoothing as Mode;

        match self {
            Self::None => Mode::None,
            Self::Grayscale => Mode::Grayscale,
            Self::Subpixel => Mode::Subpixel,
        }
    }
}

/// The text sizes in chat Accessibility offers, in pixels, as Discord's
/// `FONT_SIZES`; 15 is Yapfast's default, where Discord's is 16.
pub const TEXT_SIZES: [u8; 7] = [12, 14, 15, 16, 18, 20, 24];
pub const DEFAULT_TEXT_SIZE: u8 = 15;

impl Layout {
    pub fn set_nickname(&mut self, root: &Path, state: &AppState, user: &str, text: &str) {
        let Some(owner) = state.nickname_owner(user) else {
            return;
        };
        let text = text.trim();
        if text.is_empty() {
            if let Some(people) = self.user_nicknames.get_mut(owner) {
                people.remove(user);
                if people.is_empty() {
                    self.user_nicknames.remove(owner);
                }
            }
        } else {
            self.user_nicknames
                .entry(owner.to_owned())
                .or_default()
                .insert(user.to_owned(), text.to_owned());
        }
        store(root, "user_nicknames", &self.user_nicknames);
    }

    pub fn nickname(&self, state: &AppState, user: &str) -> Option<&str> {
        // Timeline senders carry a discord: prefix. Person menus use raw IDs.
        let user = yapfast_core::discord::sender_user(user).unwrap_or(user);
        self.user_nicknames
            .get(state.nickname_owner(user)?)?
            .get(user)
            .map(String::as_str)
    }

    pub fn display_name<'a>(&'a self, state: &AppState, user: &str, fallback: &'a str) -> &'a str {
        self.nickname(state, user).unwrap_or(fallback)
    }

    /// Whether motion is reduced: the system's wish while synced to it, the
    /// person's choice otherwise.
    pub fn reduced_motion(&self) -> bool {
        if self.sync_reduced_motion {
            self.system_reduced_motion
        } else {
            self.reduce_motion
        }
    }

    /// Whether the mouse wheel's notches glide.
    pub fn smooth_scroll(&self) -> bool {
        self.smooth_scroll.unwrap_or(!self.reduced_motion())
    }

    /// When GIFs, emoji and stickers play: never while reduced motion
    /// stills them, as chosen otherwise.
    pub fn animate(&self) -> Animate {
        if self.animate_stilled && self.reduced_motion() {
            Animate::Never
        } else {
            self.prefs.animate
        }
    }
}

pub const SCROLL_SPEEDS: [u16; 7] = [25, 50, 100, 150, 200, 250, 300];

/// Space Between Message Groups' marks, in pixels, as Discord's client
/// offers them.
pub const GROUP_SPACINGS: [u8; 5] = [0, 4, 8, 16, 24];

#[test]
fn font_smoothing_reads_existing_layouts() {
    for (json, expected) in [
        (r#"{}"#, FontSmoothing::Grayscale),
        (r#"{"font_antialiasing":true}"#, FontSmoothing::Grayscale),
        (r#"{"font_antialiasing":false}"#, FontSmoothing::None),
        (
            r#"{"font_antialiasing":false,"font_smoothing":"subpixel"}"#,
            FontSmoothing::Subpixel,
        ),
    ] {
        let layout: Layout = serde_json::from_str(json).expect("valid layout");
        assert_eq!(layout.prefs.font_smoothing(), expected);
    }
}

impl Prefs {
    pub fn font_smoothing(&self) -> FontSmoothing {
        self.font_smoothing.unwrap_or(match self.font_antialiasing {
            Some(false) => FontSmoothing::None,
            Some(true) | None => FontSmoothing::Grayscale,
        })
    }

    pub fn scroll_speed(&self) -> u16 {
        self.scroll_speed
            .filter(|speed| SCROLL_SPEEDS.contains(speed))
            .unwrap_or(100)
    }

    /// The space between message groups chosen, one of Discord's marks;
    /// unset, the display's own: the theme's in Default, none in Compact.
    pub fn group_spacing(&self) -> Option<u8> {
        self.message_group_spacing
            .filter(|spacing| GROUP_SPACINGS.contains(spacing))
    }

    /// Messages' text size in pixels: the one chosen, at the nearest size
    /// offered, or what older versions' three sizes were (14, 15 and 18).
    pub fn text_px(&self) -> u8 {
        match (self.chat_text_size, self.text_size) {
            (Some(px), _) => nearest_text_size(px),
            (None, Some(0)) => 14,
            (None, Some(2)) => 18,
            (None, _) => DEFAULT_TEXT_SIZE,
        }
    }

    pub fn tray_uses_application_icon(&self) -> bool {
        use crate::desktop::IconChoice;
        self.tray_uses_application_icon.unwrap_or_else(|| {
            // Matching presets can share. Custom images are stored in
            // separate files, so two Custom choices may look different.
            self.tray_icon
                .as_ref()
                .is_none_or(|tray| *tray != IconChoice::Custom && *tray == self.application_icon)
        })
    }

    pub(crate) fn application_icon_follows_theme(&self) -> bool {
        // Older layouts have no switch. Keep a saved image or preset active.
        self.application_icon_follows_theme
            .unwrap_or(self.application_icon == crate::desktop::IconChoice::Default)
    }

    pub(crate) fn application_icon_theme(&self, theme: &str) -> Option<&'static str> {
        self.application_icon_follows_theme()
            .then(|| yapfast_core::theme::find(theme).map_or("yap", |preset| preset.id))
    }

    pub(crate) fn application_artwork(&self, theme: &str) -> Cow<'_, crate::desktop::IconChoice> {
        use crate::desktop::IconChoice;
        match self.application_icon_theme(theme) {
            None => Cow::Borrowed(&self.application_icon),
            Some("yap") => Cow::Owned(IconChoice::Default),
            Some(id) => Cow::Owned(IconChoice::Theme(id.into())),
        }
    }

    pub(crate) fn tray_artwork(
        &self,
        theme: &str,
    ) -> (
        crate::desktop::IconTarget,
        Cow<'_, crate::desktop::IconChoice>,
    ) {
        use crate::desktop::{IconChoice, IconTarget};
        if self.tray_uses_application_icon() {
            (IconTarget::Application, self.application_artwork(theme))
        } else {
            (
                IconTarget::Tray,
                Cow::Borrowed(self.tray_icon.as_ref().unwrap_or(&IconChoice::Default)),
            )
        }
    }

    /// The profile switches, each on unless turned off.
    pub fn cosmetics(&self) -> yapfast_core::application::Cosmetics {
        let default = yapfast_core::application::Cosmetics::default();
        yapfast_core::application::Cosmetics {
            effects: self.profile_effects.unwrap_or(default.effects),
            decorations: self.decorations.unwrap_or(default.decorations),
            moving: self.moving_cosmetics.unwrap_or(default.moving),
            name_styles: self.name_styles.unwrap_or(default.name_styles),
            name_colours: self.name_colours.unwrap_or(default.name_colours),
            server_tags: self.server_tags.unwrap_or(default.server_tags),
            badges: self.badges.unwrap_or(default.badges),
            frames: self.profile_frames.unwrap_or(default.frames),
            background: self.profile_backgrounds.unwrap_or(default.background),
        }
    }

    fn selected_language(&self) -> Option<Language> {
        self.interface_language
            .as_deref()
            .and_then(Language::from_code)
    }

    /// The choice Language & Time shows: 0 for the system's language while
    /// none is chosen, else the language's place among those offered, after it.
    pub fn language_place(&self) -> usize {
        self.selected_language()
            .map_or(0, |language| language.index() + 1)
    }

    /// Apply the language before resolving the default date order.
    pub fn apply_language(&self) {
        set_language(self.selected_language().unwrap_or_else(Language::system));
        self.apply_clock();
    }

    /// Tells detection which games on the list are never shown: those on.
    pub fn apply_blocked_games(&self) {
        yapfast_core::discord::set_blocked_games(&active_blocked(&self.blocked_games));
    }

    pub fn twelve_hour(&self) -> bool {
        self.twelve_hour_clock
            .unwrap_or_else(crate::system_clock::twelve_hour)
    }

    /// Hands the date's order and the clock to what formats times.
    pub fn apply_clock(&self) {
        use yapfast_core::clock;
        clock::set_date_format(self.date_format.and_then(|index| {
            clock::DateFormat::ALL
                .get(usize::try_from(index).ok()?)
                .copied()
        }));
        // After the date's order, which Discord's timestamps follow.
        clock::set_twelve_hour_clock(self.twelve_hour());
    }
}

/// The text size offered nearest to `px`, the smaller of two as near.
pub fn nearest_text_size(px: u8) -> u8 {
    TEXT_SIZES
        .into_iter()
        .min_by_key(|size| size.abs_diff(px))
        .unwrap_or(DEFAULT_TEXT_SIZE)
}

#[cfg(test)]
#[test]
fn the_text_size_carries_over_and_snaps_to_the_sizes_offered() {
    use serde_json::json;

    let size = |value| serde_json::from_value::<Prefs>(value).unwrap().text_px();
    assert_eq!(size(json!({})), 15, "today's default");
    assert_eq!(size(json!({"text_size": 0})), 14, "older Small");
    assert_eq!(size(json!({"text_size": 2})), 18, "older Large");
    assert_eq!(size(json!({"text_size": 2, "chat_text_size": 20})), 20);
    assert_eq!(size(json!({"chat_text_size": 22})), 20);
    assert_eq!(size(json!({"chat_text_size": 99})), 24);
    assert_eq!(size(json!({"chat_text_size": 1})), 12);
}

#[cfg(test)]
#[test]
fn tray_icon_follows_matching_presets_and_preserves_separate_choices() {
    use crate::desktop::{IconChoice, IconTarget};
    use serde_json::json;

    assert_eq!(
        Prefs::default().tray_artwork("yap"),
        (IconTarget::Application, Cow::Borrowed(&IconChoice::Default))
    );
    let mut prefs: Prefs = serde_json::from_value(json!({
        "application_icon": {"theme": "dracula"},
        "tray_icon": {"theme": "dracula"}
    }))
    .unwrap();
    assert_eq!(
        prefs.tray_artwork("yap"),
        (
            IconTarget::Application,
            Cow::Borrowed(&IconChoice::Theme("dracula".into()))
        )
    );

    let separate = IconChoice::Theme("nord".into());
    prefs.tray_icon = Some(separate.clone());
    assert_eq!(
        prefs.tray_artwork("yap"),
        (IconTarget::Tray, Cow::Borrowed(&separate))
    );

    prefs.application_icon = IconChoice::Custom;
    prefs.tray_icon = Some(IconChoice::Custom);
    assert_eq!(
        prefs.tray_artwork("yap"),
        (IconTarget::Tray, Cow::Borrowed(&IconChoice::Custom))
    );
    prefs.tray_uses_application_icon = Some(true);
    assert_eq!(
        prefs.tray_artwork("yap"),
        (IconTarget::Application, Cow::Borrowed(&IconChoice::Custom))
    );
    prefs.tray_uses_application_icon = Some(false);
    assert_eq!(
        prefs.tray_artwork("yap"),
        (IconTarget::Tray, Cow::Borrowed(&IconChoice::Custom))
    );
}

#[cfg(test)]
#[test]
fn new_and_stock_icons_follow_the_theme_unless_switched_off() {
    use crate::desktop::IconChoice;
    use serde_json::json;

    let stock: Prefs = serde_json::from_value(json!({"application_icon": "default"})).unwrap();
    for mut prefs in [Prefs::default(), stock] {
        assert_eq!(
            *prefs.application_artwork("nord"),
            IconChoice::Theme("nord".into())
        );
        prefs.application_icon_follows_theme = Some(false);
        assert_eq!(*prefs.application_artwork("nord"), IconChoice::Default);
    }
}

#[cfg(test)]
#[test]
fn application_icon_follows_the_theme_without_overwriting_the_manual_choice() {
    use crate::desktop::{IconChoice, IconTarget};
    use serde_json::json;

    let catppuccin = "catppuccin-latte";
    let mut saved = json!({
        "application_icon": "custom",
        "tray_icon": {"theme": "nord"}
    });
    let mut prefs: Prefs = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(*prefs.application_artwork(catppuccin), IconChoice::Custom);

    saved["application_icon_follows_theme"] = json!(true);
    prefs = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(
        *prefs.application_artwork(catppuccin),
        IconChoice::Theme(catppuccin.into())
    );
    assert_eq!(
        *prefs.application_artwork("dracula"),
        IconChoice::Theme("dracula".into())
    );
    assert_eq!(*prefs.application_artwork("yap"), IconChoice::Default);
    assert_eq!(
        *prefs.application_artwork("installed:dev.example.custom"),
        IconChoice::Default
    );
    assert_eq!(
        prefs.tray_artwork(catppuccin),
        (
            IconTarget::Tray,
            Cow::Borrowed(prefs.tray_icon.as_ref().unwrap())
        )
    );

    prefs.tray_uses_application_icon = Some(true);
    assert_eq!(
        prefs.tray_artwork(catppuccin),
        (
            IconTarget::Application,
            prefs.application_artwork(catppuccin)
        )
    );
    saved["application_icon_follows_theme"] = json!(false);
    prefs = serde_json::from_value(saved).unwrap();
    assert_eq!(*prefs.application_artwork(catppuccin), IconChoice::Custom);
}

/// Voice's settings in `layout.json`, which the core is told of as the
/// window opens ([`Voice::apply`]), and Settings' Voice & video changes.
#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct Voice {
    /// Your voice is evened out in calls; on unless turned off.
    pub level_voice: Option<bool>,
    pub noise_suppression: yapfast_core::noise::Suppressor,
    pub noise_strength: yapfast_core::noise::Strength,
    pub reduce_room_echo: bool,
    pub windows_microphone_effects: bool,
    /// Stereo, the bitrate, the boost and the raw microphone, under one
    /// key: see [`yapfast_core::voice_modules`].
    pub voice_modules: yapfast_core::voice_modules::Modules,
    pub discord_voice_qos: bool,
    /// The quietest speech Discord calls send, in dBFS.
    pub input_sensitivity: Option<i32>,
    /// Push to talk, its keybind and its release delay in ms.
    pub input_mode: InputMode,
    pub push_to_talk_key: Option<Shortcut>,
    pub push_to_talk_release_delay: Option<u32>,
    /// How loud calls send the microphone and play, as sliders'
    /// percentages from 0% to 400%; 100% unless changed.
    pub microphone_volume: Option<u16>,
    pub speaker_volume: Option<u16>,
    /// People's own volumes and their streams', by Discord or Matrix id.
    pub volumes: std::collections::BTreeMap<String, f32>,
    pub stream_volumes: std::collections::BTreeMap<String, f32>,
    /// Whose voice, stream audio or soundboard this account has muted.
    pub muted_people: BTreeSet<String>,
    pub muted_streams: BTreeSet<String>,
    pub soundboard_muted_people: BTreeSet<String>,
    /// Whose camera this account has disabled.
    pub video_disabled_people: BTreeSet<String>,
    /// Encoding a shared screen on the GPU; on unless turned off.
    pub gpu_encoding: Option<bool>,
    /// Decoding a watched stream on the GPU; on unless turned off.
    pub gpu_decoding: Option<bool>,
    /// Shows the local stream preview at the outgoing resolution.
    pub enhanced_live_preview: bool,
    /// Omit the mouse pointer from shared screens and windows.
    pub hide_share_cursor: bool,
    /// Yapfast's sounds: their instrument, how loud as a slider's
    /// percentage, and each one's own volume while adjusted.
    pub sound_set: yapfast_core::sounds::SoundSet,
    /// Discord's sounds are the set, once downloaded, in place of the
    /// instrument.
    pub discord_sounds: bool,
    pub sound_volume: Option<u8>,
    pub adjust_each_sound: bool,
    pub each_sound: std::collections::BTreeMap<yapfast_core::sounds::Sound, u8>,
    /// Sound files of the user's own in place of Yapfast's sounds and call
    /// tones, while on; off unless turned on.
    pub custom_sound_set: Option<bool>,
    /// Which sounds play their file; one with a file and no choice does.
    pub(crate) custom_sound_choices: BTreeMap<SoundSlot, Choice>,
    /// The files there are in this device's data folder.
    #[serde(skip)]
    pub(crate) custom_sounds: crate::custom_sounds::CustomSounds,
}

/// How calls decide when to send the microphone, as Discord's Input Mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    #[default]
    VoiceActivity,
    PushToTalk,
}

impl Voice {
    /// Tells the core how calls send and play.
    pub fn apply(&self) {
        use yapfast_core::{leveling, noise, push_to_talk, volume};
        leveling::set_enabled(self.level_voice.unwrap_or(true));
        noise::set(self.noise_suppression);
        noise::set_strength(self.noise_strength);
        noise::set_dereverb(self.reduce_room_echo);
        yapfast_core::set_windows_effects(self.windows_microphone_effects);
        yapfast_core::voice_modules::set(self.voice_modules);
        yapfast_core::discord_network::set_voice_priority(self.discord_voice_qos);
        let sensitivity = self
            .input_sensitivity
            .unwrap_or(noise::DEFAULT_SENSITIVITY as i32)
            .clamp(-80, 0);
        noise::set_sensitivity(sensitivity as f32);
        push_to_talk::set_on(self.input_mode == InputMode::PushToTalk);
        push_to_talk::set_release_delay(
            self.push_to_talk_release_delay
                .unwrap_or(push_to_talk::DEFAULT_RELEASE_DELAY)
                .min(push_to_talk::MOST_RELEASE_DELAY),
        );
        self.play_volumes();
        self.apply_rings();
        for (person, gain) in &self.volumes {
            volume::set(volume::Kind::Voice, person, *gain);
        }
        for (person, gain) in &self.stream_volumes {
            volume::set(volume::Kind::Stream, person, *gain);
        }
        for person in &self.muted_people {
            volume::mute(volume::Kind::Voice, person, true);
        }
        for person in &self.muted_streams {
            volume::mute(volume::Kind::Stream, person, true);
        }
        for person in &self.soundboard_muted_people {
            volume::mute_soundboard(person, true);
        }
        yapfast_core::stream_worker::set_hardware_encoding(self.gpu_encoding.unwrap_or(true));
        yapfast_core::stream_worker::set_hardware_decoding(self.gpu_decoding.unwrap_or(true));
        yapfast_core::stream_worker::set_enhanced_preview(self.enhanced_live_preview);
        yapfast_core::stream_worker::set_hide_cursor(self.hide_share_cursor);
    }

    /// Calls send the microphone and play at the volume sliders' values.
    pub fn play_volumes(&self) {
        // The tests make many windows at once, and each plays its volumes
        // as it opens: one checking them holds them meanwhile.
        #[cfg(test)]
        let _held = (!tests::HOLDING.get()).then(tests::lock);
        use yapfast_core::volume::{MAX_PERCENT, from_slider};
        let gain =
            |value: Option<u16>| from_slider(f32::from(value.unwrap_or(100).min(MAX_PERCENT)));
        yapfast_core::volume::set_microphone(gain(self.microphone_volume));
        yapfast_core::volume::set_speakers(gain(self.speaker_volume));
    }

    /// How loud one of Yapfast's sounds plays, as a gain.
    pub fn sound_gain(&self, sound: yapfast_core::sounds::Sound) -> f32 {
        use yapfast_core::sounds::gain;
        let each = if self.adjust_each_sound {
            self.each_volume(sound)
        } else {
            100
        };
        gain(self.sound_volume.unwrap_or(100)) * gain(each)
    }

    /// A sound's own volume, as its slider's percentage; until it's set, one
    /// that follows another has that one's.
    pub(crate) fn each_volume(&self, sound: yapfast_core::sounds::Sound) -> u8 {
        let kept = |sound| self.each_sound.get(&sound).copied();
        kept(sound)
            .or_else(|| kept(sound.follows()?))
            .unwrap_or(100)
    }

    pub(crate) fn uses_custom_sounds(&self) -> bool {
        self.custom_sound_set.unwrap_or(false)
    }

    pub(crate) fn sound_choice(&self, slot: SoundSlot) -> Choice {
        let choice = self.custom_sound_choices.get(&slot).copied();
        if self.custom_sounds.has_own(slot) {
            choice.unwrap_or(Choice::File)
        } else {
            Choice::Default
        }
    }

    /// Whether Discord's sounds are the set chosen.
    pub(crate) fn plays_discords(&self) -> bool {
        self.discord_sounds && self.custom_sounds.any_discords()
    }

    /// The user's own file `slot` plays.
    fn own_file(&self, slot: SoundSlot) -> Option<std::path::PathBuf> {
        let plays = self.uses_custom_sounds() && self.sound_choice(slot) == Choice::File;
        plays.then(|| self.custom_sounds.own(slot)).flatten()
    }

    /// Discord's sound for `slot`, while they're the set.
    pub(crate) fn discords_file(&self, slot: SoundSlot) -> Option<std::path::PathBuf> {
        let plays = self.discord_sounds;
        plays.then(|| self.custom_sounds.discords(slot)).flatten()
    }

    pub(crate) fn apply_rings(&self) {
        ring::set_sound_set(self.sound_set);
        ring::set_custom(Tone::ALL.map(|tone| {
            let slot = custom_sounds::ring_slot(tone);
            let custom = |gapless| move |file| ring::Custom { file, gapless };
            // Discord's repeat on their own, as its client loops them.
            (self.own_file(slot).map(custom(false)))
                .or_else(|| self.discords_file(slot).map(custom(true)))
        }));
    }

    /// Plays the user's file for `sound`, else the theme's sound or the set's.
    pub fn play_sound(&self, sound: yapfast_core::sounds::Sound, speaker: Option<&str>) {
        self.play_sound_at(sound, speaker, 1.0);
    }

    /// [`Self::play_sound`] at `share` of its loudness.
    pub fn play_sound_at(
        &self,
        sound: yapfast_core::sounds::Sound,
        speaker: Option<&str>,
        share: f32,
    ) {
        let gain = self.sound_gain(sound) * share.clamp(0.0, 1.0);
        self.play_sound_with_gain(sound, gain, speaker);
    }

    /// `sound` as the person set it (their own file for it, else the sound
    /// set), at `gain` from [`yapfast_core::sounds::gain`]: what another
    /// event's sound a plugin put in its place plays at.
    pub fn play_sound_with_gain(
        &self,
        sound: yapfast_core::sounds::Sound,
        gain: f32,
        speaker: Option<&str>,
    ) {
        use yapfast_core::sounds;
        if let Some(file) = self.custom_file(sound) {
            return sounds::play_file(file, gain, speaker);
        }
        sounds::play(self.sound_set, sound, gain, speaker);
    }

    /// The file `sound` plays in place of the theme's sound or the
    /// instrument's (Settings → Sounds): the person's own while the Custom
    /// sound set is on, else Discord's while they're the set. One that
    /// follows another plays the person's file for that one until it has a
    /// choice or a file of its own.
    pub(crate) fn custom_file(
        &self,
        sound: yapfast_core::sounds::Sound,
    ) -> Option<std::path::PathBuf> {
        let own = SoundSlot::of_sound(sound);
        let slot = match sound.follows() {
            Some(followed)
                if !self.custom_sound_choices.contains_key(&own)
                    && !self.custom_sounds.has_own(own) =>
            {
                SoundSlot::of_sound(followed)
            }
            _ => own,
        };
        self.own_file(slot).or_else(|| self.discords_file(own))
    }
}

impl Layout {
    /// What the core is told of these as the window opens.
    pub fn actions(&self) -> Vec<yapfast_core::application::Action> {
        use yapfast_core::application::Action;
        vec![
            Action::ShowProfilePanel(!self.profile_panel_hidden),
            Action::HideBlocked(self.hide_blocked),
            Action::SkipCallPrompt(self.skip_call_prompt),
            Action::ActivityCardsHidden(self.activity_cards_hidden),
            Action::SetPinned(self.pinned.clone()),
            Action::ShowHiddenChannels(self.prefs.show_hidden_channels),
            Action::SyncDiscordReads(self.prefs.sync_discord_reads.unwrap_or(true)),
            Action::ActivityHistory(self.prefs.discord_activity_history.clone()),
            Action::ReplyPing(self.prefs.reply_ping.unwrap_or(true)),
            Action::SetCosmetics(self.prefs.cosmetics()),
            Action::StripTracking(self.prefs.strip_tracking.unwrap_or(true)),
            Action::SplitLongMessages(self.prefs.split_long_messages),
            Action::HideNameplates(!self.prefs.nameplates.unwrap_or(true)),
            Action::XpireKeepDeleted(self.prefs.xpire_keep_deleted),
            Action::XpireFakeSuite(self.prefs.xpire_fake_suite),
            Action::XpireRetentionCap(self.prefs.xpire_retention_cap.unwrap_or(500)),
            // The kept quest rest first, so the switch set below
            // cannot start a quest inside it.
            Action::XpireQuestRestState(self.prefs.xpire2.quest_rest()),
            Action::Xpire2Settings(self.prefs.xpire2.to_core()),
        ]
    }
}

impl Layout {
    /// Hands the core what the last start kept of this device's use: each
    /// server's last channel, the reactions' counts, the stickers sent and
    /// kept.
    pub fn remember(&self, app: &mut Application) {
        app.remember_channels(self.channels.clone());
        app.remember_reaction_uses(self.reactions.clone());
        app.remember_sticker_favorites(
            self.sticker_favorites
                .iter()
                .map(KeptSticker::sticker)
                .collect(),
        );
        app.remember_sticker_uses(
            self.sticker_uses
                .iter()
                .map(|kept| StickerUse {
                    sticker: kept.sticker(),
                    uses: kept.uses,
                })
                .collect(),
        );
    }

    /// Keeps what the core changed of those for the next start. This runs
    /// after every event, so each is compared in place and copied only
    /// once it differs; the last channels change only as another room
    /// opens, which `switched` says.
    pub fn keep_uses(&mut self, root: &Path, app: &Application, switched: bool) {
        if app.reaction_uses() != &self.reactions {
            self.reactions.clone_from(app.reaction_uses());
            store(root, "reactions", &self.reactions);
        }
        let uses = app.sticker_uses();
        if uses.len() != self.sticker_uses.len()
            || !uses
                .iter()
                .zip(&self.sticker_uses)
                .all(|(used, kept)| kept.is(&used.sticker, used.uses))
        {
            self.sticker_uses = uses
                .iter()
                .map(|used| KeptSticker::of(&used.sticker, used.uses))
                .collect();
            store(root, "sticker_uses", &self.sticker_uses);
        }
        let favorites = app.sticker_favorites();
        if favorites.len() != self.sticker_favorites.len()
            || !favorites
                .iter()
                .zip(&self.sticker_favorites)
                .all(|(sticker, kept)| kept.is(sticker, 0))
        {
            self.sticker_favorites = favorites
                .iter()
                .map(|sticker| KeptSticker::of(sticker, 0))
                .collect();
            store(root, "sticker_favorites", &self.sticker_favorites);
        }
        // The preview's servers are no account's.
        if switched && !app.state.preview && app.state.account.is_some() {
            let mut changed = false;
            for (server, room) in app.last_channels() {
                if self.channels.get(&server) != Some(&room) {
                    self.channels.insert(server, room);
                    changed = true;
                }
            }
            if changed {
                store(root, "channels", &self.channels);
            }
        }
    }
}

impl Layout {
    /// Reads `layout.json`; a missing or unreadable file keeps nothing. A
    /// key this client can't read (of the wrong type, or from another
    /// version) loses only itself, not every other setting.
    pub fn read(root: &Path) -> Self {
        flush(root);
        let Ok(bytes) = std::fs::read(root.join(LAYOUT)) else {
            return Self::default();
        };
        let value = match serde_json::from_slice::<serde_json::Value>(&bytes) {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "layout.json isn't JSON; starting from nothing");
                return Self::default();
            }
        };
        match Self::deserialize(&value) {
            Ok(layout) => layout,
            Err(error) => {
                tracing::warn!(%error, "layout.json has keys this window can't read");
                Self::lenient(value)
            }
        }
    }

    /// The layout of every key of `value` that reads, one at a time.
    fn lenient(value: serde_json::Value) -> Self {
        let serde_json::Value::Object(keys) = value else {
            return Self::default();
        };
        let mut kept = serde_json::Map::new();
        for (key, value) in keys {
            kept.insert(key.clone(), value);
            if Self::deserialize(&serde_json::Value::Object(kept.clone())).is_err() {
                tracing::warn!(key, "a layout.json key this window can't read is left out");
                kept.remove(&key);
            }
        }
        Self::deserialize(&serde_json::Value::Object(kept)).unwrap_or_default()
    }

    /// Reads `layout.json` as the window opens: a fresh install keeps the
    /// version it has met, so no setting there now is NEW to it, and an
    /// older layout without one has met the release before NEW tags.
    pub fn open(root: &Path, running: &str) -> Self {
        let fresh = !root.join(LAYOUT).exists();
        let mut layout = Self::read(root);
        layout.voice.custom_sounds = custom_sounds::CustomSounds::open(root);
        if layout.first_version.is_none() {
            let first = yapfast_core::new_tags::first_version(fresh, running);
            if fresh {
                store(root, "first_version", &first);
            }
            layout.first_version = Some(first);
        }
        layout
    }
}

/// How long a change waits for the next before `layout.json` is written,
/// so changes that come together (a theme's colours, a drag's end, a
/// toggle's two keys) write it once.
const WRITE_AFTER: Duration = Duration::from_millis(1000);

/// Where a `layout.json` that wasn't one is kept, rather than lost under
/// the one key written next.
const SET_ASIDE: &str = "layout.json.unread";

/// Each data folder's layout with changes not yet written: the whole file
/// as it will be, and whether the folder was there (one gone since, as a
/// test's, isn't made again for it).
static PENDING: Mutex<BTreeMap<PathBuf, Waiting>> = Mutex::new(BTreeMap::new());

struct Waiting {
    layout: serde_json::Value,
    folder: bool,
}

fn pending() -> MutexGuard<'static, BTreeMap<PathBuf, Waiting>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps `value` under `key` in `layout.json`, leaving the rest as it is:
/// written a second after the changes stop.
pub fn store(root: &Path, key: &str, value: impl serde::Serialize) {
    let value = serde_json::to_value(value).expect("layout values serialize");
    pending()
        .entry(root.to_owned())
        .or_insert_with(|| Waiting {
            layout: on_disk(root),
            folder: root.is_dir(),
        })
        .layout[key] = value;
    writer().send(()).ok();
}

/// The file as it is: nothing for a missing one, and one that isn't a
/// layout set aside.
fn on_disk(root: &Path) -> serde_json::Value {
    let path = root.join(LAYOUT);
    let empty = || serde_json::Value::Object(Default::default());
    let Ok(bytes) = std::fs::read(&path) else {
        return empty();
    };
    match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(layout) if layout.is_object() => layout,
        _ => {
            tracing::warn!("layout.json isn't a layout; keeping it as {SET_ASIDE}");
            if let Err(error) = std::fs::rename(&path, root.join(SET_ASIDE)) {
                tracing::warn!(%error, "could not set layout.json aside");
            }
            empty()
        }
    }
}

/// The thread that writes the layouts a while after their last change.
fn writer() -> &'static mpsc::Sender<()> {
    static WRITER: OnceLock<mpsc::Sender<()>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let (sender, changes) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("yapfast-layout".into())
            .spawn(move || {
                while changes.recv().is_ok() {
                    // Each change waits out the next.
                    while changes.recv_timeout(WRITE_AFTER).is_ok() {}
                    flush_all();
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "no layout writer; changes are written as they're read");
        }
        sender
    })
}

/// Writes `root`'s waiting changes now.
pub fn flush(root: &Path) {
    let mut pending = pending();
    if let Some(waiting) = pending.remove(root) {
        write(root, &waiting);
    }
}

/// Writes every waiting change now, as the window ends.
pub fn flush_all() {
    // Held while writing, so a change meanwhile waits for the file it
    // goes on rather than reading the one being replaced.
    let mut pending = pending();
    for (root, waiting) in std::mem::take(&mut *pending) {
        write(&root, &waiting);
    }
}

fn write(root: &Path, waiting: &Waiting) {
    if waiting.folder && !root.is_dir() {
        return;
    }
    let bytes = serde_json::to_vec(&waiting.layout).expect("layout serializes");
    if let Err(error) = yapfast_core::layout_file::write(root, &bytes) {
        tracing::warn!(%error, "could not keep the window's layout");
    }
}

#[cfg(test)]
mod writing {
    use super::*;

    #[test]
    fn changes_together_write_once_and_reading_writes_them_first() {
        let folder = tempfile::tempdir().expect("a folder");
        let root = folder.path();
        std::fs::write(root.join(LAYOUT), r#"{"theme": "sakura"}"#).expect("the layout");
        store(root, "members_hidden", true);
        store(root, "zoom", 1.25);
        let on_disk = std::fs::read_to_string(root.join(LAYOUT)).expect("the file");
        assert_eq!(on_disk, r#"{"theme": "sakura"}"#, "not yet written");
        let layout = Layout::read(root);
        assert!(layout.members_hidden);
        assert_eq!(layout.zoom, Some(1.25));
        assert_eq!(layout.theme.as_deref(), Some("sakura"), "the rest kept");
    }

    #[test]
    fn a_file_that_isnt_a_layout_is_set_aside_not_overwritten() {
        let folder = tempfile::tempdir().expect("a folder");
        let root = folder.path();
        std::fs::write(root.join(LAYOUT), b"{\"theme\": \"sak").expect("the layout");
        store(root, "zoom", 1.25);
        flush(root);
        let aside = std::fs::read(root.join(SET_ASIDE)).expect("set aside");
        assert_eq!(aside, b"{\"theme\": \"sak");
        assert_eq!(Layout::read(root).zoom, Some(1.25));
    }

    #[test]
    fn xpire_prefs_ignore_keys_from_removed_switches() {
        let prefs: Xpire2Prefs = serde_json::from_str(
            r#"{"decor":true,"usrbg":true,"tenor_gifs":true,"proxy":true,
                "proxy_url":"http://127.0.0.1:1","risk_auto_quests":true,
                "risk_badges":true,"risk_preview_servers":true,
                "risk_queue_tuning":true,"sticky_voice":true}"#,
        )
        .expect("old keys are ignored, not an error");
        assert!(prefs.sticky_voice);
        assert!(!prefs.risk_master);
        // The removed switches' keys stay removed: their replacements
        // start off whatever an old layout says.
        assert!(!prefs.risk_quest_auto);
        assert!(!prefs.risk_badge_auto);
    }

    #[test]
    fn the_writer_writes_a_while_after_the_last_change() {
        let folder = tempfile::tempdir().expect("a folder");
        let root = folder.path();
        store(root, "zoom", 1.25);
        // Other tests' changes wait out theirs too.
        let written = (0..300).any(|_| {
            std::thread::sleep(WRITE_AFTER / 10);
            std::fs::read_to_string(root.join(LAYOUT)).is_ok_and(|file| file.contains("1.25"))
        });
        assert!(written);
    }
}

/// The process's volumes are one for every window; see [`hold_volumes`].
#[cfg(test)]
pub(crate) mod tests {
    use std::{
        cell::Cell,
        sync::{Mutex, MutexGuard, PoisonError},
    };

    static VOLUMES: Mutex<()> = Mutex::new(());

    thread_local! {
        /// This thread holds [`VOLUMES`].
        pub static HOLDING: Cell<bool> = const { Cell::new(false) };
    }

    pub fn lock() -> MutexGuard<'static, ()> {
        VOLUMES.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Held by a test that sets the volumes and reads them back: until it
    /// drops, no other window plays its own.
    pub struct Held(#[allow(dead_code, reason = "held for its drop")] MutexGuard<'static, ()>);

    impl Drop for Held {
        fn drop(&mut self) {
            HOLDING.set(false);
        }
    }

    pub fn hold_volumes() -> Held {
        let held = Held(lock());
        HOLDING.set(true);
        held
    }
}

#[cfg(test)]
mod xpire2_prefs_tests {
    use super::Xpire2Prefs;

    #[test]
    fn an_older_single_mimic_target_migrates_to_the_list() {
        let prefs: Xpire2Prefs =
            serde_json::from_str(r#"{"mimic_user": "12345"}"#).expect("older prefs load");
        assert_eq!(prefs.to_core().mimic_users, ["12345"]);
        // An older single target with spaces is one target, and a
        // comma-separated field keeps spaced names whole.
        let prefs: Xpire2Prefs = serde_json::from_str(r#"{"mimic_user": "sam smith"}"#).unwrap();
        assert_eq!(prefs.to_core().mimic_users, ["sam smith"]);
        let prefs: Xpire2Prefs =
            serde_json::from_str(r#"{"mimic_user": "sam smith, jo jones"}"#).unwrap();
        assert_eq!(prefs.to_core().mimic_users, ["sam smith", "jo jones"]);
    }

    #[test]
    fn the_stored_mimic_list_is_authoritative_and_clearing_clears() {
        // A stored spaced name is never re-split from the text.
        let prefs: Xpire2Prefs =
            serde_json::from_str(r#"{"mimic_user": "sam smith", "mimic_users": ["sam smith"]}"#)
                .unwrap();
        assert_eq!(prefs.to_core().mimic_users, ["sam smith"]);
        // Empty text and an empty list is none: nothing resurrects.
        let prefs: Xpire2Prefs =
            serde_json::from_str(r#"{"mimic_user": "", "mimic_users": []}"#).unwrap();
        assert!(prefs.to_core().mimic_users.is_empty());
        // Clearing the field syncs an empty list, as Settings does.
        let mut prefs = Xpire2Prefs {
            mimic_users: vec!["sam smith".into()],
            mimic_user: "sam smith".into(),
            ..Default::default()
        };
        prefs.mimic_users = yapfast_core::application::xpire_parse_mimic_users("");
        prefs.mimic_user = String::new();
        assert!(prefs.to_core().mimic_users.is_empty());
    }

    #[test]
    fn a_command_write_back_keeps_the_windows_extras() {
        let mut prefs = Xpire2Prefs {
            custom_activity_text: "mine".into(),
            ..Default::default()
        };
        prefs
            .gif_collections_map
            .insert("cats".into(), vec!["https://example.com/cat".into()]);
        let mut core = prefs.to_core();
        core.risk_mimic = true;
        core.mimic_users = vec!["12345".into(), "67890".into()];
        prefs.apply_core(&core);
        assert!(prefs.risk_mimic);
        assert_eq!(prefs.mimic_users, ["12345", "67890"]);
        assert_eq!(prefs.mimic_user, "12345, 67890");
        assert_eq!(prefs.custom_activity_text, "mine");
        assert!(prefs.gif_collections_map.contains_key("cats"));
        // And back to the core unchanged, so the next push agrees.
        assert_eq!(prefs.to_core(), core);
    }

    /// An older layout.json has none of polish wording's picks: the two
    /// that were its whole behaviour load on, the new one off.
    #[test]
    fn older_xpire2_prefs_load_with_polish_defaults() {
        let prefs: Xpire2Prefs =
            serde_json::from_str(r#"{"polish_wording": true}"#).expect("older prefs load");
        assert!(prefs.polish_wording);
        assert!(prefs.polish_capitalize_first);
        assert!(prefs.polish_full_stop);
        assert!(!prefs.polish_capitalize_sentences);
    }
}
