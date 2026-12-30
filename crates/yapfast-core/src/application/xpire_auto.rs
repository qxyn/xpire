//! xpire's account-risk automation: quests and profile badges.
//!
//! Both are off until their switch and the account-risk master switch
//! are on. The core drives one step at a time from the one-second tick
//! and never sees the account token: each step is a
//! [`DiscordCommand::XpireAuto`] and its answer comes back as
//! [`Event::XpireAuto`]. Turning either switch off stops its work where
//! it is, with the closing heartbeat Discord's client would send.
//!
//! Quests are enrolled and run one at a time, enrolled quests before
//! unenrolled ones and soonest to expire first within each group:
//! video quests report progress in real time, play and activity quests
//! heartbeat. Only one quest is ever in flight, and a global rest
//! follows every quest that ends, however it ends, before the next
//! one may start; turning the switch off and on clears neither the
//! rest nor the completion count, and both are kept across a
//! restart. Switching off mid-quest ends it with a failure-length
//! rest and a per-quest skip, and a quest that is running keeps a
//! provisional rest written back as it goes, so a restart mid-quest
//! rests instead of restarting with no gap. Discovery fetches are
//! paced however often the switch is flipped. Three completions in
//! six hours rest for six hours. Achievement quests are dropped at
//! discovery and never queued: their in-activity reporting is not
//! verified well enough to automate. Rewards are never claimed
//! here; the status line says to claim in Discord.
//!
//! Badges rotate one detectable game at a time, reporting it the way
//! the desktop client reports a running game, then rest between games.
//! The rest between games survives the switch being flipped, and the
//! first game after the window opens waits one out too, since a game
//! left showing by a previous run is not kept anywhere. Only live
//! rotation: no backdated play time is ever reported. The games list
//! itself is downloaded without the account token; see the Discord
//! side.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::{Value, json};

use super::xpire2::{QuestRestState, XpireSettings};
use super::{Application, Effect};
use crate::chat::{Command, DiscordCommand, XpireAutoAnswer, XpireAutoStep};

const SECOND: u64 = 1_000;
const MINUTE: u64 = 60 * SECOND;
/// How often the quest list is asked for again.
const REFETCH: u64 = 30 * MINUTE;
/// The least time between two discovery fetches, however the switch
/// is flipped: turning quests off and on must not spam discovery.
const FETCH_MIN_INTERVAL: u64 = 5 * MINUTE;
/// A quest that just completed, or failed to run, rests this long
/// before it itself could be picked again.
const DONE_REST: u64 = 10 * MINUTE;
const RUN_FAIL_REST: u64 = 30 * MINUTE;
/// An enrollment Discord answered with a refusal rests this long
/// before it itself could be picked again.
const ENROLL_FAIL_REST: u64 = 6 * 60 * MINUTE;
/// The global rest after a quest ends, before any next quest starts:
/// jittered between these bounds by how the quest ended. An
/// enrollment refusal rests at least this long, or Discord's
/// `retry_after` when that is longer.
const COMPLETE_REST: (u64, u64) = (15 * MINUTE, 25 * MINUTE);
const FAIL_REST: (u64, u64) = (10 * MINUTE, 15 * MINUTE);
const REFUSED_REST: u64 = 30 * MINUTE;
/// Completions in one window before the long rest, and that rest
/// and window: both six hours.
const QUEST_CAP: usize = 3;
const CAP_REST: u64 = 6 * 60 * MINUTE;
const OFFLINE_REST: u64 = 5 * MINUTE;
/// A step whose answer never comes is given up on after this long.
const STEP_TIMEOUT: u64 = 90 * SECOND;
/// Play heartbeats that credit nothing before the quest is left alone.
const STALL_BEATS: u32 = 5;
/// Badge rotation: a game shows about this long (long enough for the
/// half-hour activity heartbeat to land), then a rest.
const BADGE_CYCLE: u64 = 40 * MINUTE;
const BADGE_GAP: u64 = 3 * MINUTE;
const BADGE_SCIENCE: u64 = 5 * MINUTE;
const BADGE_ACTIVITY: u64 = 30 * MINUTE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Video,
    Play,
    Activity,
}

impl Kind {
    fn of(task: &str) -> Option<Kind> {
        match task {
            "WATCH_VIDEO" | "WATCH_VIDEO_ON_MOBILE" => Some(Kind::Video),
            "PLAY_ON_DESKTOP" => Some(Kind::Play),
            "PLAY_ACTIVITY" => Some(Kind::Activity),
            // Achievement quests are dropped here, at discovery, and
            // never queued: see the module doc.
            _ => None,
        }
    }

    /// Whether stopping owes Discord a terminal heartbeat.
    fn terminal(self) -> bool {
        matches!(self, Kind::Play | Kind::Activity)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Enroll,
    Exe,
    Run,
}

/// One quest from discovery, and its run state once it starts.
#[derive(Clone, Debug)]
struct Quest {
    id: String,
    name: String,
    task: String,
    kind: Kind,
    application_id: String,
    target: u64,
    progress: u64,
    expires_ms: u64,
    enrolled: bool,
    metadata_sealed: Option<String>,
    traffic_sealed: Option<String>,
    phase: Phase,
    started_ms: u64,
    start_progress: u64,
    next_ms: u64,
    sent_ms: u64,
    last_progress: u64,
    stall_beats: u32,
    beats: u32,
    final_reports: u32,
    exe: Option<String>,
}

impl Quest {
    fn status(&self) -> String {
        if self.phase == Phase::Enroll {
            return format!("Accepting {}.", self.name);
        }
        let what = match self.kind {
            Kind::Video => "Watching",
            Kind::Play => "Playing",
            Kind::Activity => "In activity",
        };
        format!(
            "{what} {}: {} of {} seconds.",
            self.name, self.progress, self.target
        )
    }
}

/// One game the badge rotation can show.
#[derive(Clone, Debug, PartialEq)]
struct Game {
    id: String,
    name: String,
    exe: String,
    /// The store the game is from, when the list names a known one.
    distributor: Option<String>,
    distributor_id: Option<String>,
}

#[derive(Clone, Debug)]
struct BadgeRun {
    game: Game,
    session_id: String,
    launch_signature: String,
    sequence: u64,
    opened_ms: u64,
    ends_ms: u64,
    next_science_ms: u64,
    next_activity_ms: u64,
    last_activity_ms: u64,
    activity_token: Option<String>,
    science_failures: u32,
    /// 0 running, 1 final heartbeat still owed, 2 close still owed.
    stop_stage: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    Fetch,
    Enroll,
    Exe,
    Video,
    Heartbeat,
    Terminal,
    Games,
    ScienceOpen,
    ActivityOpen,
    ScienceBeat,
    ActivityBeat,
    ScienceFinal,
    ActivityClose,
}

/// The automation's state. Status lines are what Settings shows under
/// the switches.
#[derive(Debug)]
pub struct Auto {
    pub quest_status: String,
    pub badge_status: String,
    seq: u64,
    in_flight: Option<(u64, Pending, u64)>,
    rng: u64,
    queue: Vec<Quest>,
    current: Option<Quest>,
    next_fetch_ms: u64,
    /// When the last discovery fetch went out, for the pacing floor
    /// between fetches. Not kept across a restart; the rest is.
    last_fetch_ms: u64,
    /// The global rest: no quest starts before this, however the last
    /// one ended. Toggling the switch does not clear it.
    quest_rest_until_ms: u64,
    /// The rest in force is the three-completions cap rest.
    quest_capped: bool,
    /// Completions in the current six-hour window. Toggling the
    /// switch does not reset it; the window passing or the cap
    /// rest ending does.
    quest_completions: usize,
    /// When that window started, wall clock; 0 with no completions.
    quest_window_start_ms: u64,
    /// The rest changed since it was last handed to the window to
    /// keep across a restart.
    quest_rest_dirty: bool,
    /// The last quest outcome, shown while nothing is running.
    quest_notice: String,
    /// A discovery fetch is out.
    quest_fetching: bool,
    blocked_until_ms: u64,
    skip_until: HashMap<String, u64>,
    exe_cache: HashMap<String, Option<String>>,
    claimable: usize,
    quest_was_on: bool,
    games: Vec<Game>,
    games_ready: bool,
    /// A note on where the games list came from, when that is worth
    /// saying beside the badge status.
    badge_list_note: String,
    played: HashSet<String>,
    badge: Option<BadgeRun>,
    /// No game opens before this: the rest after a close, kept
    /// through the switch being flipped off and on.
    badge_next_ms: u64,
    /// The games list is not asked for again before this, after a
    /// failed fetch. Separate from the rest between games, so the
    /// list can load while that rest runs.
    badge_games_next_ms: u64,
    badge_was_on: bool,
}

impl Default for Auto {
    fn default() -> Auto {
        Auto {
            quest_status: "Off.".into(),
            badge_status: "Off.".into(),
            seq: 0,
            in_flight: None,
            rng: 0,
            queue: Vec::new(),
            current: None,
            next_fetch_ms: 0,
            last_fetch_ms: 0,
            quest_rest_until_ms: 0,
            quest_capped: false,
            quest_completions: 0,
            quest_window_start_ms: 0,
            quest_rest_dirty: false,
            quest_notice: String::new(),
            quest_fetching: false,
            blocked_until_ms: 0,
            skip_until: HashMap::new(),
            exe_cache: HashMap::new(),
            claimable: 0,
            quest_was_on: false,
            games: Vec::new(),
            games_ready: false,
            badge_list_note: String::new(),
            played: HashSet::new(),
            badge: None,
            badge_next_ms: 0,
            badge_games_next_ms: 0,
            badge_was_on: false,
        }
    }
}

impl Auto {
    fn random(&mut self, now: u64) -> u64 {
        if self.rng == 0 {
            self.rng = now ^ 0x9e37_79b9_7f4a_7c15 ^ (self.seq << 32) | 1;
        }
        // xorshift64: enough for jitter and picking a game.
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    /// A span between `low` and `high` milliseconds, jittered.
    fn jitter(&mut self, now: u64, low: u64, high: u64) -> u64 {
        low + self.random(now) % (high - low + 1)
    }

    fn send(&mut self, now: u64, pending: Pending, step: XpireAutoStep) -> Effect {
        self.seq += 1;
        self.in_flight = Some((self.seq, pending, now));
        Effect::Backend(Command::Discord(DiscordCommand::XpireAuto {
            seq: self.seq,
            step,
        }))
    }

    fn request(
        &mut self,
        now: u64,
        pending: Pending,
        method: &str,
        path: String,
        body: Option<Value>,
        desktop: bool,
    ) -> Effect {
        self.send(
            now,
            pending,
            XpireAutoStep::Request {
                method: method.to_owned(),
                path,
                body: body.map(|body| body.to_string()),
                desktop,
            },
        )
    }

    /// Whether the one-second tick should keep running for this.
    pub fn waiting(&self, quest_on: bool, badge_on: bool) -> bool {
        quest_on
            || badge_on
            || self.in_flight.is_some()
            || self.current.is_some()
            || self.badge.is_some()
    }

    /// Quests waiting behind the current one, not yet expired.
    fn queued(&self, now: u64) -> usize {
        self.queue
            .iter()
            .filter(|quest| quest.expires_ms > now)
            .count()
    }

    /// The games-list note as a status suffix, or nothing.
    fn badge_note(&self) -> String {
        if self.badge_list_note.is_empty() {
            String::new()
        } else {
            format!(" {}", self.badge_list_note)
        }
    }

    /// Keeps a provisional global rest written back while a quest
    /// runs, refreshed as progress lands, so a restart mid-quest
    /// rests for most of a failure-length rest instead of starting
    /// again with no gap. The rest a quest ends with is at least as
    /// long, so this never shortens anything; it is refreshed at
    /// most about once a minute to bound the write-backs.
    fn quest_running_rest(&mut self, now: u64) {
        if !self.quest_capped && self.quest_rest_until_ms < now + FAIL_REST.0 - MINUTE {
            self.quest_rest_until_ms = now + FAIL_REST.0;
            self.quest_rest_dirty = true;
        }
    }

    /// Records a per-quest skip, never shortening one already set.
    fn quest_skip(&mut self, id: &str, until_ms: u64) {
        let skip = self.skip_until.entry(id.to_owned()).or_insert(0);
        if until_ms > *skip {
            *skip = until_ms;
            self.quest_rest_dirty = true;
        }
    }

    /// Whether `quest` may start now, apart from the global rest.
    fn ready(&self, quest: &Quest, now: u64) -> bool {
        quest.expires_ms > now + MINUTE
            && self
                .skip_until
                .get(&quest.id)
                .is_none_or(|until| *until <= now)
            && (quest.enrolled || self.blocked_until_ms <= now)
    }
}

/// How a quest ended, for the global rest that follows it.
#[derive(Clone, Copy)]
enum QuestRest {
    Completed,
    /// Failed to run, stalled, timed out, or expired.
    Failed,
    /// Discord refused enrollment; the value is its `retry_after`.
    Refused(u64),
}

impl Application {
    fn quest_on(&self) -> bool {
        self.state.xpire2.risk_master && self.state.xpire2.risk_quest_auto
    }

    fn badge_on(&self) -> bool {
        self.state.xpire2.risk_master && self.state.xpire2.risk_badge_auto
    }

    /// One tick of the automation: at most one step goes out, and only
    /// when nothing is already out. Both switches are rechecked every
    /// tick, so turning one off stops its work where it is.
    pub(super) fn xpire_auto_tick(&mut self, now: u64) -> Vec<Effect> {
        let mut effects = self.xpire_auto_tick_inner(now);
        // A rest that changed during the tick (or in the answer
        // that chained into it) goes to the window to keep, so a
        // restart rests where this run left off.
        if self.state.xpire_auto.quest_rest_dirty {
            self.state.xpire_auto.quest_rest_dirty = false;
            effects.push(Effect::XpireSettings(Box::new(XpireSettings {
                settings: self.state.xpire2.clone(),
                keep_deleted: self.state.xpire_keep_deleted,
                fake_suite: self.state.xpire_fake_suite,
                quest_rest: Some(self.quest_rest()),
            })));
        }
        effects
    }

    /// The rest as it stands, for the window to keep.
    fn quest_rest(&self) -> QuestRestState {
        let auto = &self.state.xpire_auto;
        let now = crate::clock::now_ms();
        QuestRestState {
            rest_until_ms: auto.quest_rest_until_ms,
            capped: auto.quest_capped,
            completions: auto.quest_completions,
            window_start_ms: auto.quest_window_start_ms,
            skip_until: auto
                .skip_until
                .iter()
                .filter(|(_, until)| **until > now)
                .map(|(id, until)| (id.clone(), *until))
                .collect(),
            blocked_until_ms: auto.blocked_until_ms,
            last_fetch_ms: auto.last_fetch_ms,
            badge_rest_until_ms: auto.badge_next_ms,
        }
    }

    /// The rest a previous run kept, taken in as the window opens:
    /// clamped to something sane, and already-expired cap rests
    /// and windows reset the count they were holding. Whether a
    /// badge game was left showing is not kept, so the first game
    /// waits out one rest between games from the window opening.
    pub(super) fn xpire_quest_rest(&mut self, kept: QuestRestState) {
        let now = crate::clock::now_ms();
        let auto = &mut self.state.xpire_auto;
        auto.badge_next_ms = auto
            .badge_next_ms
            .max(now + BADGE_GAP)
            .max(kept.badge_rest_until_ms.min(now + 24 * 60 * MINUTE));
        auto.skip_until = kept
            .skip_until
            .into_iter()
            .filter(|(id, until)| !id.is_empty() && *until > now)
            .map(|(id, until)| (id, until.min(now + 7 * 24 * 60 * MINUTE)))
            .collect();
        auto.blocked_until_ms = kept.blocked_until_ms.min(now + 7 * 24 * 60 * MINUTE);
        auto.last_fetch_ms = kept.last_fetch_ms.min(now);
        auto.quest_rest_until_ms = kept.rest_until_ms.min(now + 24 * 60 * MINUTE);
        auto.quest_capped = kept.capped;
        auto.quest_completions = kept.completions.min(QUEST_CAP);
        auto.quest_window_start_ms = kept.window_start_ms;
        if auto.quest_capped && auto.quest_rest_until_ms <= now {
            auto.quest_capped = false;
            auto.quest_completions = 0;
            auto.quest_window_start_ms = 0;
        } else if auto.quest_completions > 0
            && (auto.quest_window_start_ms == 0 || auto.quest_window_start_ms > now)
        {
            auto.quest_window_start_ms = now;
        } else if auto.quest_window_start_ms > 0
            && now >= auto.quest_window_start_ms + CAP_REST
            && !auto.quest_capped
        {
            auto.quest_completions = 0;
            auto.quest_window_start_ms = 0;
        }
    }

    fn xpire_auto_tick_inner(&mut self, now: u64) -> Vec<Effect> {
        let quest_on = self.quest_on();
        let badge_on = self.badge_on();
        // The cap rest ending, or the six-hour window passing,
        // is what resets the completion count: never the switch.
        {
            let auto = &mut self.state.xpire_auto;
            if auto.quest_capped && auto.quest_rest_until_ms <= now {
                auto.quest_capped = false;
                auto.quest_completions = 0;
                auto.quest_window_start_ms = 0;
                auto.quest_rest_dirty = true;
            } else if !auto.quest_capped
                && auto.quest_window_start_ms > 0
                && now >= auto.quest_window_start_ms + CAP_REST
            {
                auto.quest_completions = 0;
                auto.quest_window_start_ms = 0;
                auto.quest_rest_dirty = true;
            }
        }
        let auto = &mut self.state.xpire_auto;
        if quest_on && !auto.quest_was_on {
            // Discovery may run again once the pacing floor since
            // the last fetch has passed, and no sooner however
            // often the switch is flipped. Neither the global rest
            // nor the completion count is cleared: toggling the
            // switch must not chain straight into the next quest
            // or dodge the cap.
            auto.next_fetch_ms = auto.last_fetch_ms + FETCH_MIN_INTERVAL;
            auto.quest_notice.clear();
        }
        if badge_on && !auto.badge_was_on {
            // The rest between games is not cleared either: a game
            // that just closed keeps its gap through the flip.
            auto.badge_status = if !auto.games_ready && auto.badge_games_next_ms > now {
                "Trying the games list again later.".into()
            } else if auto.games_ready && auto.badge_next_ms > now {
                format!("Resting between games.{}", auto.badge_note())
            } else {
                "Looking for games.".into()
            };
        }
        if !quest_on && auto.quest_was_on {
            auto.quest_fetching = false;
        }
        if !badge_on && auto.badge_was_on {
            auto.badge_status = "Off.".into();
        }
        auto.quest_was_on = quest_on;
        auto.badge_was_on = badge_on;
        if let Some((_, _, sent)) = auto.in_flight {
            if now.saturating_sub(sent) < STEP_TIMEOUT {
                self.refresh_quest_status(now);
                return Vec::new();
            }
            // The answer never came. Forget the step; a late answer
            // carries an old seq and is ignored.
            auto.in_flight = None;
            auto.quest_fetching = false;
            if auto
                .current
                .as_ref()
                .is_some_and(|quest| quest.phase == Phase::Enroll)
            {
                // Enrollment may have landed without its answer
                // arriving; asking again could be refused as a
                // duplicate, so the quest rests instead.
                self.quest_done(
                    now,
                    RUN_FAIL_REST,
                    QuestRest::Failed,
                    "Discord didn't answer. Leaving that quest for now.".into(),
                );
                return self.xpire_auto_tick_inner(now);
            }
            if let Some(quest) = &mut auto.current {
                quest.next_ms = now + MINUTE;
            }
            if auto
                .badge
                .as_ref()
                .is_some_and(|badge| badge.stop_stage >= 3)
            {
                auto.badge = None;
                auto.badge_next_ms = now + BADGE_GAP;
                auto.quest_rest_dirty = true;
            }
            if auto.current.is_none() && quest_on {
                auto.next_fetch_ms = now + OFFLINE_REST;
            }
            if let Some(badge) = &mut auto.badge {
                badge.next_science_ms = now + MINUTE;
                badge.next_activity_ms = badge.next_activity_ms.max(now + MINUTE);
            }
            if auto.badge.is_none() && badge_on && !auto.games_ready {
                auto.badge_games_next_ms = now + OFFLINE_REST;
            }
        }
        if !quest_on && let Some(effect) = self.quest_stop(now) {
            self.refresh_quest_status(now);
            return vec![effect];
        }
        if !badge_on && let Some(effect) = self.badge_stop(now) {
            self.refresh_quest_status(now);
            return vec![effect];
        }
        if quest_on && let Some(effect) = self.quest_step(now) {
            self.refresh_quest_status(now);
            return vec![effect];
        }
        if badge_on && let Some(effect) = self.badge_step(now) {
            self.refresh_quest_status(now);
            return vec![effect];
        }
        self.refresh_quest_status(now);
        Vec::new()
    }

    /// The quest status line, rebuilt from state on every tick so the
    /// rest countdown and queue count stay current: the running
    /// quest and how many wait behind it, or the rest remaining with
    /// the queued and claimable counts.
    fn refresh_quest_status(&mut self, now: u64) {
        let on = self.quest_on();
        let auto = &mut self.state.xpire_auto;
        if !on {
            auto.quest_status = "Off.".into();
            return;
        }
        let queued = auto.queued(now);
        if let Some(quest) = &auto.current {
            let mut status = format!("{} {queued} more queued.", quest.status());
            if auto.claimable > 0 {
                let _ = write!(status, " {} waiting to claim.", auto.claimable);
            }
            auto.quest_status = status;
            return;
        }
        if auto.quest_rest_until_ms > now {
            let rest = rest_words(auto.quest_rest_until_ms - now);
            let mut status = String::new();
            if !auto.quest_notice.is_empty() {
                status += &auto.quest_notice;
                status += " ";
            }
            let _ = write!(
                status,
                "Resting {rest} before the next quest. {queued} queued. {} waiting to claim.",
                auto.claimable
            );
            auto.quest_status = status;
            return;
        }
        if auto.quest_fetching {
            auto.quest_status = format!("Looking for quests. {queued} queued.");
            return;
        }
        if auto.blocked_until_ms > now
            && auto.queue.iter().any(|quest| !quest.enrolled)
            && !auto.queue.iter().any(|quest| auto.ready(quest, now))
        {
            auto.quest_status =
                format!("Discord is holding new quest enrollments for a while. {queued} queued.");
            return;
        }
        if !auto.quest_notice.is_empty() {
            let mut status = auto.quest_notice.clone();
            if queued > 0 {
                let _ = write!(status, " {queued} queued.");
            }
            if auto.claimable > 0 && !status.to_lowercase().contains("claim") {
                let _ = write!(status, " {} waiting to claim.", auto.claimable);
            }
            auto.quest_status = status;
            return;
        }
        auto.quest_status = if auto.claimable > 0 {
            "A finished quest is waiting. Claim the reward in Discord.".into()
        } else {
            "No quests to run right now.".into()
        };
    }

    /// Stops quest work because its switch went off. A quest cut
    /// off mid-run ends like a failure: a failure-length global
    /// rest and a per-quest skip, both kept through the switch
    /// being flipped back on, and the rest written back so a
    /// restart keeps it too. A play or activity quest that has
    /// heartbeated owes a terminal heartbeat.
    fn quest_stop(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        auto.queue.clear();
        let quest = auto.current.take()?;
        auto.quest_skip(&quest.id, now + RUN_FAIL_REST);
        let rest = auto.jitter(now, FAIL_REST.0, FAIL_REST.1);
        auto.quest_rest_until_ms = auto.quest_rest_until_ms.max(now + rest);
        auto.quest_rest_dirty = true;
        auto.quest_status = "Off.".into();
        if quest.kind.terminal() && quest.beats > 0 {
            let path = format!("/quests/{}/heartbeat", quest.id);
            return Some(auto.request(
                now,
                Pending::Terminal,
                "POST",
                path,
                Some(json!({"terminal": true})),
                true,
            ));
        }
        None
    }

    /// A discovery fetch, when one is due and the pacing floor
    /// since the last fetch has passed.
    fn quest_fetch(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        if now < auto.next_fetch_ms || now < auto.last_fetch_ms + FETCH_MIN_INTERVAL {
            return None;
        }
        auto.quest_fetching = true;
        auto.last_fetch_ms = now;
        auto.quest_rest_dirty = true;
        Some(auto.request(
            now,
            Pending::Fetch,
            "GET",
            "/quests/@me".into(),
            None,
            false,
        ))
    }

    fn quest_step(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        if auto.current.is_none() {
            if auto.quest_rest_until_ms > now {
                // Resting between quests: no quest starts, but a
                // discovery fetch may still update the queue.
                return self.quest_fetch(now);
            }
            // Enrolled quests ready to run go before unenrolled
            // ones, soonest to expire first within each group, so
            // accepting a new quest never preempts one already in.
            let ready = auto
                .queue
                .iter()
                .enumerate()
                .filter(|(_, quest)| auto.ready(quest, now))
                .min_by_key(|(index, quest)| (!quest.enrolled, quest.expires_ms, *index))
                .map(|(index, _)| index);
            match ready {
                Some(index) => {
                    let mut quest = auto.queue.remove(index);
                    quest.started_ms = now;
                    quest.start_progress = quest.progress;
                    quest.last_progress = quest.progress;
                    quest.phase = if !quest.enrolled {
                        Phase::Enroll
                    } else if quest.kind.terminal()
                        && !auto.exe_cache.contains_key(&quest.application_id)
                    {
                        Phase::Exe
                    } else {
                        Phase::Run
                    };
                    quest.exe = auto.exe_cache.get(&quest.application_id).cloned().flatten();
                    quest.next_ms = match quest.kind {
                        Kind::Video => now + auto.jitter(now, 6 * SECOND, 8 * SECOND),
                        _ => now,
                    };
                    auto.quest_notice.clear();
                    auto.current = Some(quest);
                    auto.quest_running_rest(now);
                }
                None => return self.quest_fetch(now),
            }
        }
        let quest = auto.current.as_mut()?;
        if quest.expires_ms <= now {
            // Expired mid-run ends like any other exit: through
            // quest_done, so the global rest follows it too.
            let name = quest.name.clone();
            self.quest_done(
                now,
                RUN_FAIL_REST,
                QuestRest::Failed,
                format!("{name} expired before it finished."),
            );
            return None;
        }
        match quest.phase {
            Phase::Enroll => {
                let mut body = json!({"location": 11});
                if let Some(sealed) = &quest.metadata_sealed {
                    body["metadata_sealed"] = serde_json::from_str(sealed).unwrap_or(Value::Null);
                }
                if let Some(sealed) = &quest.traffic_sealed {
                    body["traffic_metadata_sealed"] =
                        serde_json::from_str(sealed).unwrap_or(Value::Null);
                }
                let path = format!("/quests/{}/enroll", quest.id);
                Some(auto.request(now, Pending::Enroll, "POST", path, Some(body), true))
            }
            Phase::Exe => {
                let path = format!(
                    "/applications/public?application_ids={}",
                    quest.application_id
                );
                Some(auto.request(now, Pending::Exe, "GET", path, None, false))
            }
            Phase::Run => {
                if now < quest.next_ms {
                    return None;
                }
                quest.sent_ms = now;
                match quest.kind {
                    Kind::Video => {
                        let elapsed = now.saturating_sub(quest.started_ms) / SECOND;
                        let timestamp = quest.target.min(quest.start_progress + elapsed);
                        let path = format!("/quests/{}/video-progress", quest.id);
                        Some(auto.request(
                            now,
                            Pending::Video,
                            "POST",
                            path,
                            Some(json!({"timestamp": timestamp})),
                            false,
                        ))
                    }
                    Kind::Play | Kind::Activity => {
                        quest.beats += 1;
                        let mut body = json!({
                            "application_id": quest.application_id,
                            "terminal": false,
                        });
                        if let Some(exe) = &quest.exe {
                            body["executable_path"] = json!(exe);
                        }
                        let path = format!("/quests/{}/heartbeat", quest.id);
                        Some(auto.request(now, Pending::Heartbeat, "POST", path, Some(body), true))
                    }
                }
            }
        }
    }

    /// A quest is done, failed, or left alone. The quest itself
    /// rests for `skip_rest`, and the global rest follows every exit
    /// before any next quest may start.
    fn quest_done(&mut self, now: u64, skip_rest: u64, rest: QuestRest, status: String) {
        let auto = &mut self.state.xpire_auto;
        if let Some(quest) = auto.current.take() {
            auto.quest_skip(&quest.id, now + skip_rest);
        }
        let (global, capped) = match rest {
            // The count stands through the cap rest; its ending
            // resets it, so toggling or restarting mid-rest
            // cannot dodge it.
            QuestRest::Completed if auto.quest_completions >= QUEST_CAP => (CAP_REST, true),
            QuestRest::Completed => (auto.jitter(now, COMPLETE_REST.0, COMPLETE_REST.1), false),
            QuestRest::Failed => (auto.jitter(now, FAIL_REST.0, FAIL_REST.1), false),
            QuestRest::Refused(retry_after) => (retry_after.max(REFUSED_REST), false),
        };
        auto.quest_capped = capped;
        auto.quest_rest_until_ms = auto.quest_rest_until_ms.max(now + global);
        auto.quest_rest_dirty = true;
        auto.quest_notice = status;
        if auto.queue.is_empty() {
            auto.next_fetch_ms = now + REFETCH + auto.jitter(now, 0, 5 * MINUTE);
        }
    }

    fn quest_complete(&mut self, now: u64) {
        let name = self.current_quest_name();
        let auto = &mut self.state.xpire_auto;
        auto.claimable += 1;
        if auto.quest_window_start_ms == 0 || now >= auto.quest_window_start_ms + CAP_REST {
            auto.quest_window_start_ms = now;
            auto.quest_completions = 0;
        }
        auto.quest_completions += 1;
        let status = if auto.quest_completions >= QUEST_CAP {
            format!(
                "{name} is complete. Claim the reward in Discord. \
                 That's three quests in six hours, so resting \
                 six hours before any more."
            )
        } else {
            format!("{name} is complete. Claim the reward in Discord.")
        };
        self.quest_done(now, DONE_REST, QuestRest::Completed, status);
    }

    /// Stops badge work because its switch went off, closing the
    /// showing game the way the desktop client closes one.
    fn badge_stop(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        let badge = auto.badge.as_mut()?;
        if badge.stop_stage == 0 {
            badge.stop_stage = 1;
        }
        auto.badge_status = "Off.".into();
        self.badge_close_step(now)
    }

    fn badge_close_step(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        let badge = auto.badge.as_mut()?;
        match badge.stop_stage {
            1 => {
                badge.stop_stage = 2;
                badge.sequence += 1;
                let events = science_events(badge, now, false, true, false);
                Some(auto.send(
                    now,
                    Pending::ScienceFinal,
                    XpireAutoStep::Science { events },
                ))
            }
            2 => {
                badge.stop_stage = 3;
                let body = activity_body(badge, now, true);
                Some(auto.request(
                    now,
                    Pending::ActivityClose,
                    "POST",
                    "/activities".into(),
                    Some(body),
                    true,
                ))
            }
            _ => None,
        }
    }

    fn badge_step(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        if auto.badge.is_none() {
            if !auto.games_ready {
                if now < auto.badge_games_next_ms {
                    return None;
                }
                auto.badge_status = "Looking for games.".into();
                return Some(auto.send(now, Pending::Games, XpireAutoStep::Games));
            }
            if now < auto.badge_next_ms {
                // A failure status stands through the gap; only a
                // looking or resting line becomes the rest line.
                if auto.badge_status.starts_with("Looking")
                    || auto.badge_status.starts_with("Resting")
                {
                    auto.badge_status = format!("Resting between games.{}", auto.badge_note());
                }
                return None;
            }
            let fresh: Vec<usize> = auto
                .games
                .iter()
                .enumerate()
                .filter(|(_, game)| !auto.played.contains(&game.id))
                .map(|(index, _)| index)
                .collect();
            if fresh.is_empty() {
                auto.played.clear();
                return None;
            }
            let pick = fresh[(auto.random(now) % fresh.len() as u64) as usize];
            let game = auto.games[pick].clone();
            auto.played.insert(game.id.clone());
            let cycle_ms = BADGE_CYCLE * auto.jitter(now, 850, 1250) / 1000;
            let session_id = uuid(auto.random(now), auto.random(now));
            let launch_signature = uuid(auto.random(now), auto.random(now));
            auto.badge_status = format!("Starting {}.{}", game.name, auto.badge_note());
            auto.badge = Some(BadgeRun {
                game,
                session_id,
                launch_signature,
                sequence: 0,
                opened_ms: 0,
                ends_ms: 0,
                next_science_ms: 0,
                next_activity_ms: 0,
                last_activity_ms: 0,
                activity_token: None,
                science_failures: 0,
                stop_stage: 0,
            });
            let badge = auto.badge.as_mut()?;
            badge.opened_ms = now;
            badge.ends_ms = now + cycle_ms;
            badge.next_science_ms = now + BADGE_SCIENCE;
            badge.next_activity_ms = now + BADGE_ACTIVITY;
            badge.last_activity_ms = now;
            badge.sequence += 1;
            let events = science_events(badge, now, true, false, true);
            return Some(auto.send(now, Pending::ScienceOpen, XpireAutoStep::Science { events }));
        }
        let badge = auto.badge.as_mut()?;
        if badge.stop_stage > 0 {
            return self.badge_close_step(now);
        }
        if now >= badge.ends_ms {
            badge.stop_stage = 1;
            return self.badge_close_step(now);
        }
        if now >= badge.next_science_ms {
            badge.sequence += 1;
            let events = science_events(badge, now, false, false, false);
            return Some(auto.send(now, Pending::ScienceBeat, XpireAutoStep::Science { events }));
        }
        if now >= badge.next_activity_ms {
            let body = activity_body(badge, now, false);
            return Some(auto.request(
                now,
                Pending::ActivityBeat,
                "POST",
                "/activities".into(),
                Some(body),
                true,
            ));
        }
        None
    }

    /// The answer to one automation step. Chains the next step at once
    /// where the flow has one, and rechecks the switches: an answer
    /// that arrives after its switch went off only closes things.
    pub(super) fn xpire_auto_answer(
        &mut self,
        seq: u64,
        result: Result<XpireAutoAnswer, String>,
    ) -> Vec<Effect> {
        let now = crate::clock::now_ms();
        let auto = &mut self.state.xpire_auto;
        // The seq is checked before the in-flight slot is taken:
        // a late or duplicate answer must not consume a newer
        // step that is still out.
        let Some((expected, pending, _)) = auto.in_flight else {
            return Vec::new();
        };
        if expected != seq {
            return Vec::new();
        }
        auto.in_flight = None;
        let answer = result.ok();
        let body: Value = answer
            .as_ref()
            .and_then(|answer| serde_json::from_str(&answer.body).ok())
            .unwrap_or(Value::Null);
        let status = answer.as_ref().map(|answer| answer.status);
        let ok = status.is_some_and(|status| (200..300).contains(&status));
        let retry = retry_after_ms(&body);
        match pending {
            Pending::Fetch => {
                self.state.xpire_auto.quest_fetching = false;
                if !self.quest_on() {
                    return Vec::new();
                }
                match (ok, parse_discovery(&body, now)) {
                    (true, Some(found)) => {
                        let auto = &mut self.state.xpire_auto;
                        auto.blocked_until_ms = found.blocked_until_ms;
                        auto.quest_rest_dirty = true;
                        auto.claimable = found.claimable;
                        auto.queue = found.quests;
                        auto.next_fetch_ms = now + REFETCH + auto.jitter(now, 0, 5 * MINUTE);
                        if auto.queue.is_empty() && auto.quest_rest_until_ms <= now {
                            auto.quest_notice = if auto.claimable > 0 {
                                "A finished quest is waiting. Claim the reward in Discord.".into()
                            } else if auto.blocked_until_ms > now {
                                "Discord is holding new quest enrollments for a while.".into()
                            } else {
                                "No quests to run right now.".into()
                            };
                        }
                    }
                    _ => {
                        let auto = &mut self.state.xpire_auto;
                        let rest = match status {
                            Some(_) => retry.unwrap_or(REFETCH).max(REFETCH),
                            None => OFFLINE_REST,
                        };
                        auto.next_fetch_ms = now + rest;
                        if auto.quest_rest_until_ms <= now {
                            auto.quest_notice =
                                "Discord didn't give the quest list. Trying again later.".into();
                        }
                    }
                }
                self.xpire_auto_tick(now)
            }
            Pending::Enroll => {
                if ok {
                    if !self.quest_on() {
                        // Accepted after the switch went off: the
                        // tick stops the quest where it is, with
                        // the failure-length rest and skip that
                        // stopping mid-quest carries.
                        return self.xpire_auto_tick(now);
                    }
                    let auto = &mut self.state.xpire_auto;
                    auto.quest_running_rest(now);
                    // Accepting and the first heartbeat are not in
                    // the same breath: video reports wait seconds,
                    // play and activity heartbeats half a minute to
                    // a minute, jittered.
                    let first_wait = match auto.current.as_ref().map(|quest| quest.kind) {
                        Some(Kind::Video) => auto.jitter(now, 6 * SECOND, 8 * SECOND),
                        _ => auto.jitter(now, 30 * SECOND, 60 * SECOND),
                    };
                    if let Some(quest) = &mut auto.current {
                        quest.enrolled = true;
                        if let Some(progress) = progress_value(&body, &quest.task) {
                            quest.progress = progress;
                            quest.start_progress = progress;
                            quest.last_progress = progress;
                        }
                        quest.started_ms = now;
                        quest.phase = if quest.kind.terminal()
                            && !auto.exe_cache.contains_key(&quest.application_id)
                        {
                            Phase::Exe
                        } else {
                            Phase::Run
                        };
                        quest.exe = auto.exe_cache.get(&quest.application_id).cloned().flatten();
                        quest.next_ms = now + first_wait;
                    }
                    return self.xpire_auto_tick(now);
                }
                let rest = match status {
                    Some(_) => retry.unwrap_or(0).max(ENROLL_FAIL_REST),
                    None => OFFLINE_REST,
                };
                // Switched off while the enroll was out: the
                // refusal still records its rest and per-quest
                // skip, so flipping back on cannot retry inside
                // Discord's retry_after, but it writes no status
                // over "Off.". The tick then stops the quest,
                // which can only lengthen what is recorded here.
                if !self.quest_on() || self.state.xpire_auto.current.is_none() {
                    if let Some(quest) = &self.state.xpire_auto.current {
                        let id = quest.id.clone();
                        let auto = &mut self.state.xpire_auto;
                        auto.quest_skip(&id, now + rest);
                        let global = retry.unwrap_or(0).max(REFUSED_REST);
                        auto.quest_rest_until_ms = auto.quest_rest_until_ms.max(now + global);
                        auto.quest_rest_dirty = true;
                    }
                    return self.xpire_auto_tick(now);
                }
                let name = self.current_quest_name();
                self.quest_done(
                    now,
                    rest,
                    QuestRest::Refused(retry.unwrap_or(0)),
                    format!("Discord wouldn't accept {name}. Leaving it for now."),
                );
                self.xpire_auto_tick(now)
            }
            Pending::Exe => {
                let auto = &mut self.state.xpire_auto;
                let exe = if ok { pick_executable(&body) } else { None };
                if let Some(quest) = &mut auto.current {
                    if status.is_some() {
                        auto.exe_cache
                            .insert(quest.application_id.clone(), exe.clone());
                    }
                    quest.exe = exe;
                    quest.phase = Phase::Run;
                    // The accept-to-first-heartbeat delay survives
                    // the executable lookup.
                    quest.next_ms = quest.next_ms.max(now);
                    quest.started_ms = now;
                }
                self.xpire_auto_tick(now)
            }
            Pending::Video | Pending::Heartbeat => {
                if completed(&body) {
                    self.quest_complete(now);
                    return self.xpire_auto_tick(now);
                }
                if !ok {
                    let rest = match status {
                        Some(_) => retry.unwrap_or(0).max(RUN_FAIL_REST),
                        None => OFFLINE_REST.max(RUN_FAIL_REST),
                    };
                    let name = self.current_quest_name();
                    self.quest_done(
                        now,
                        rest,
                        QuestRest::Failed,
                        format!("{name} stopped answering. Leaving it for now."),
                    );
                    return self.xpire_auto_tick(now);
                }
                let auto = &mut self.state.xpire_auto;
                auto.quest_running_rest(now);
                let video_wait = auto.jitter(now, 6 * SECOND, 8 * SECOND);
                if let Some(quest) = &mut auto.current {
                    if let Some(progress) = progress_value(&body, &quest.task) {
                        quest.progress = progress;
                    }
                    match pending {
                        Pending::Video => {
                            let elapsed = now.saturating_sub(quest.started_ms) / SECOND;
                            if quest.start_progress + elapsed >= quest.target {
                                quest.final_reports += 1;
                                if quest.final_reports >= 3 {
                                    let name = quest.name.clone();
                                    self.quest_done(
                                        now,
                                        RUN_FAIL_REST,
                                        QuestRest::Failed,
                                        format!("{name} didn't complete. Leaving it for now."),
                                    );
                                    return self.xpire_auto_tick(now);
                                }
                                quest.next_ms = now + 10 * SECOND;
                            } else {
                                quest.next_ms = quest.sent_ms + video_wait;
                            }
                        }
                        _ => {
                            if quest.progress > quest.last_progress {
                                quest.last_progress = quest.progress;
                                quest.stall_beats = 0;
                            } else if quest.beats > 1 {
                                quest.stall_beats += 1;
                            }
                            if quest.stall_beats >= STALL_BEATS {
                                let name = quest.name.clone();
                                self.quest_done(
                                    now,
                                    RUN_FAIL_REST,
                                    QuestRest::Failed,
                                    format!("{name} isn't crediting progress. Leaving it for now."),
                                );
                                return self.xpire_auto_tick(now);
                            }
                            let remaining = quest.target.saturating_sub(quest.progress);
                            let wait = if remaining == 0 {
                                15 * SECOND
                            } else if remaining <= 60 {
                                (remaining + 1) * SECOND
                            } else {
                                MINUTE
                            };
                            quest.next_ms = quest.sent_ms + wait;
                        }
                    }
                }
                self.xpire_auto_tick(now)
            }
            Pending::Terminal => Vec::new(),
            Pending::Games => {
                let badge_on = self.badge_on();
                let auto = &mut self.state.xpire_auto;
                let games = if ok { parse_games(&body) } else { Vec::new() };
                if games.len() >= 20 {
                    auto.games = games;
                    auto.games_ready = true;
                    // The rest between games stands: loading the
                    // list does not open a game inside the gap.
                    auto.badge_list_note = if body["cached"].as_bool() == Some(true) {
                        "Using the cached games list.".into()
                    } else {
                        String::new()
                    };
                } else {
                    auto.badge_games_next_ms = now + RUN_FAIL_REST;
                    auto.badge_list_note.clear();
                    // Say which way it failed: no answer at all, an
                    // HTTP refusal, or a list that couldn't be used.
                    // Switched off while it was out, the status
                    // stays "Off." instead.
                    if badge_on {
                        auto.badge_status = match (status, body["error"].as_str()) {
                            (None, _) => {
                                "Couldn't reach Discord for the games list. Trying again later."
                                    .into()
                            }
                            (_, Some("unusable")) => {
                                "Discord's games list couldn't be used. Trying again later.".into()
                            }
                            (Some(code), _) if !(200..300).contains(&code) => format!(
                                "Discord's games list answered HTTP {code}. Trying again later."
                            ),
                            _ => {
                                "Discord's games list couldn't be used. Trying again later.".into()
                            }
                        };
                    }
                }
                self.xpire_auto_tick(now)
            }
            Pending::ScienceOpen => {
                if !self.badge_on() {
                    if let Some(badge) = &mut self.state.xpire_auto.badge {
                        badge.stop_stage = 1;
                    }
                    return self.xpire_auto_tick(now);
                }
                if !ok {
                    self.badge_abort(now, "Discord didn't take the game report.");
                    return self.xpire_auto_tick(now);
                }
                let auto = &mut self.state.xpire_auto;
                if let Some(badge) = &mut auto.badge {
                    if badge.stop_stage > 0 {
                        return self.xpire_auto_tick(now);
                    }
                    let body = activity_body(badge, now, false);
                    return vec![auto.request(
                        now,
                        Pending::ActivityOpen,
                        "POST",
                        "/activities".into(),
                        Some(body),
                        true,
                    )];
                }
                Vec::new()
            }
            Pending::ActivityOpen => {
                let stage = self
                    .state
                    .xpire_auto
                    .badge
                    .as_ref()
                    .map(|badge| badge.stop_stage);
                match stage {
                    // Already closing: the tick carries the close
                    // on, and nothing claims the game is showing.
                    Some(1..) | None => self.xpire_auto_tick(now),
                    Some(_) if !ok => {
                        let on = self.badge_on();
                        self.badge_abort(now, "Discord didn't take the game report. Resting.");
                        if !on {
                            self.state.xpire_auto.badge_status = "Off.".into();
                        }
                        self.xpire_auto_tick(now)
                    }
                    Some(_) => {
                        let auto = &mut self.state.xpire_auto;
                        let note = auto.badge_note();
                        if let Some(badge) = &mut auto.badge {
                            if let Some(token) = body["token"].as_str() {
                                badge.activity_token = Some(token.to_owned());
                            }
                            badge.last_activity_ms = now;
                            badge.next_activity_ms = now + BADGE_ACTIVITY;
                            auto.badge_status = format!("Showing {}.{}", badge.game.name, note);
                        }
                        self.xpire_auto_tick(now)
                    }
                }
            }
            Pending::ActivityBeat => {
                let stage = self
                    .state
                    .xpire_auto
                    .badge
                    .as_ref()
                    .map(|badge| badge.stop_stage);
                match stage {
                    Some(1..) | None => self.xpire_auto_tick(now),
                    Some(_) if !ok => {
                        // A failed report ends the showing rather
                        // than claiming it: close the game out and
                        // rest before the next one.
                        let auto = &mut self.state.xpire_auto;
                        if let Some(badge) = &mut auto.badge {
                            badge.stop_stage = 1;
                        }
                        auto.badge_status = "Discord stopped taking game reports. Resting.".into();
                        self.xpire_auto_tick(now)
                    }
                    Some(_) => {
                        let auto = &mut self.state.xpire_auto;
                        let note = auto.badge_note();
                        if let Some(badge) = &mut auto.badge {
                            if let Some(token) = body["token"].as_str() {
                                badge.activity_token = Some(token.to_owned());
                            }
                            badge.last_activity_ms = now;
                            badge.next_activity_ms = now + BADGE_ACTIVITY;
                            auto.badge_status = format!("Showing {}.{}", badge.game.name, note);
                        }
                        self.xpire_auto_tick(now)
                    }
                }
            }
            Pending::ScienceBeat => {
                let auto = &mut self.state.xpire_auto;
                if let Some(badge) = &mut auto.badge {
                    if ok {
                        badge.science_failures = 0;
                        while badge.next_science_ms <= now {
                            badge.next_science_ms += BADGE_SCIENCE;
                        }
                    } else if status.is_some() {
                        // Discord answered and refused: close the game
                        // out rather than keep reporting it.
                        if badge.stop_stage == 0 {
                            auto.badge_status =
                                "Discord stopped taking game reports. Resting.".into();
                        }
                        badge.stop_stage = 2;
                    } else {
                        badge.science_failures += 1;
                        if badge.science_failures >= 3 {
                            badge.stop_stage = 1;
                        } else {
                            badge.next_science_ms = now + MINUTE;
                        }
                    }
                }
                self.xpire_auto_tick(now)
            }
            Pending::ScienceFinal => self.xpire_auto_tick(now),
            Pending::ActivityClose => {
                let badge_on = self.badge_on();
                let auto = &mut self.state.xpire_auto;
                auto.badge = None;
                let gap = BADGE_GAP * auto.jitter(now, 500, 1500) / 1000;
                auto.badge_next_ms = now + gap;
                auto.quest_rest_dirty = true;
                if badge_on {
                    auto.badge_status = format!("Resting between games.{}", auto.badge_note());
                }
                self.xpire_auto_tick(now)
            }
        }
    }

    fn current_quest_name(&self) -> String {
        self.state
            .xpire_auto
            .current
            .as_ref()
            .map(|quest| quest.name.clone())
            .unwrap_or_else(|| "That quest".into())
    }

    fn badge_abort(&mut self, now: u64, status: &str) {
        let auto = &mut self.state.xpire_auto;
        auto.badge = None;
        auto.badge_next_ms = now + BADGE_GAP;
        auto.quest_rest_dirty = true;
        auto.badge_status = status.into();
    }
}

/// The activity-session body, as the desktop client reports a game:
/// the token chains from one answer to the next request.
fn activity_body(badge: &BadgeRun, now: u64, closed: bool) -> Value {
    let duration = now
        .saturating_sub(badge.last_activity_ms)
        .min(BADGE_ACTIVITY)
        / SECOND;
    json!({
        "application_id": badge.game.id,
        // The activity session names a distributor even when the
        // list didn't; the analytics events below say null instead.
        "distributor": badge.game.distributor.as_deref().unwrap_or("steam"),
        "share_activity": true,
        "token": badge.activity_token,
        "duration": duration,
        "closed": closed,
        "exePath": badge.game.exe,
        "session_id": badge.session_id,
    })
}

/// Game-play events for the analytics endpoint. The token that goes
/// with them is added on the Discord side.
fn science_events(
    badge: &BadgeRun,
    now: u64,
    initial: bool,
    final_heartbeat: bool,
    launch: bool,
) -> String {
    let common = json!({
        "client_track_timestamp": now,
        "client_heartbeat_session_id": badge.session_id,
        "event_sequence_number": badge.sequence,
        "launch_signature": badge.launch_signature,
        "client_app_state": "focused",
        "client_send_timestamp": now,
    });
    let mut heartbeat = json!({
        "game_id": badge.game.id,
        "game_name": badge.game.name,
        "game_distributor": badge.game.distributor,
        "game_distributor_game_id": badge.game.distributor_id,
        "game_metadata": null,
        "game_executable": badge.game.exe,
        "game_detection_enabled": true,
        "initial_heartbeat": initial,
        "final_heartbeat": final_heartbeat,
        "game_session_id": badge.session_id,
        "duration_tracked_ms": now.saturating_sub(badge.opened_ms),
        "rtc_connection_id": null,
        "media_session_id": null,
        "discord_window_state": "hidden",
    });
    merge(&mut heartbeat, &common);
    let mut events = vec![json!({
        "type": "running_game_heartbeat",
        "properties": heartbeat,
    })];
    if launch {
        let mut launched = json!({
            "game": badge.game.name,
            "game_id": badge.game.id,
            "verified": true,
            "elevated": false,
            "is_launcher": false,
            "game_platform": "desktop",
            "detection_method": "verified_game",
            "distributor": badge.game.distributor,
            "executable_path": badge.game.exe,
        });
        merge(&mut launched, &common);
        events.push(json!({"type": "launch_game", "properties": launched}));
    }
    Value::Array(events).to_string()
}

fn merge(into: &mut Value, from: &Value) {
    if let (Some(into), Some(from)) = (into.as_object_mut(), from.as_object()) {
        for (key, value) in from {
            into.insert(key.clone(), value.clone());
        }
    }
}

fn uuid(a: u64, b: u64) -> String {
    let hex = format!("{a:016x}{b:016x}");
    format!(
        "{}-{}-4{}-8{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..32]
    )
}

/// What discovery gave: runnable quests soonest-expiring first, when
/// enrollment is blocked until, and finished quests waiting to claim.
struct Found {
    quests: Vec<Quest>,
    blocked_until_ms: u64,
    claimable: usize,
}

fn parse_discovery(body: &Value, now: u64) -> Option<Found> {
    let list = body["quests"].as_array()?;
    let blocked_until_ms = body["quest_enrollment_blocked_until"]
        .as_str()
        .and_then(parse_time_ms)
        .unwrap_or(0);
    let mut quests = Vec::new();
    let mut claimable = 0;
    for quest in list {
        let status = &quest["user_status"];
        if status["completed_at"].is_string() {
            if !status["claimed_at"].is_string() {
                claimable += 1;
            }
            continue;
        }
        if let Some(parsed) = parse_quest(quest, now) {
            quests.push(parsed);
        }
    }
    // Enrolled before unenrolled, soonest to expire within a group.
    quests.sort_by_key(|quest| (!quest.enrolled, quest.expires_ms));
    Some(Found {
        quests,
        blocked_until_ms,
        claimable,
    })
}

fn parse_quest(quest: &Value, now: u64) -> Option<Quest> {
    let id = quest["id"].as_str()?.to_owned();
    let config = &quest["config"];
    let tasks = config["task_config_v2"]["tasks"]
        .as_object()
        .or_else(|| config["task_config"]["tasks"].as_object())?;
    // The supported task with the most progress already credited, so a
    // quest half done one way is finished that way.
    let mut chosen: Option<(&str, &Value, Kind, u64)> = None;
    for (task, spec) in tasks {
        let Some(kind) = Kind::of(task) else {
            continue;
        };
        let progress = quest["user_status"]["progress"][task]["value"]
            .as_f64()
            .map(|value| value as u64)
            .unwrap_or(0);
        if chosen.is_none_or(|(_, _, _, best)| progress > best) {
            chosen = Some((task, spec, kind, progress));
        }
    }
    let (task, spec, kind, progress) = chosen?;
    let target = spec["target"]
        .as_f64()
        .map(|target| target as u64)
        .filter(|target| *target > 0)?;
    let application_id = spec["applications"][0]["id"]
        .as_str()
        .or_else(|| config["application"]["id"].as_str())?
        .to_owned();
    let name = config["messages"]["quest_name"]
        .as_str()
        .or_else(|| config["messages"]["game_title"].as_str())
        .or_else(|| config["application"]["name"].as_str())
        .unwrap_or("Quest")
        .to_owned();
    let expires_ms = config["expires_at"]
        .as_str()
        .and_then(parse_time_ms)
        .unwrap_or(now + 24 * 60 * MINUTE);
    let sealed = |value: &Value| {
        if value.is_null() {
            None
        } else {
            Some(value.to_string())
        }
    };
    Some(Quest {
        id,
        name,
        task: task.to_owned(),
        kind,
        application_id,
        target,
        progress,
        expires_ms,
        enrolled: quest["user_status"]["enrolled_at"].is_string(),
        metadata_sealed: sealed(&quest["metadata_sealed"])
            .or_else(|| sealed(&config["metadata_sealed"])),
        traffic_sealed: sealed(&quest["traffic_metadata_sealed"])
            .or_else(|| sealed(&config["traffic_metadata_sealed"])),
        phase: Phase::Run,
        started_ms: 0,
        start_progress: progress,
        next_ms: 0,
        sent_ms: 0,
        last_progress: progress,
        stall_beats: 0,
        beats: 0,
        final_reports: 0,
        exe: None,
    })
}

/// Whether an answer says the quest completed. Only this counts.
fn completed(body: &Value) -> bool {
    body["completed_at"].is_string() || body["user_status"]["completed_at"].is_string()
}

fn progress_value(body: &Value, task: &str) -> Option<u64> {
    let value = |value: &Value| value.as_f64().map(|value| value as u64);
    value(&body["user_status"]["progress"][task]["value"])
        .or_else(|| value(&body["progress"][task]["value"]))
        .or_else(|| value(&body["stream_progress_seconds"]))
}

/// A rest remaining, in words for the status line.
fn rest_words(remaining_ms: u64) -> String {
    let minutes = remaining_ms.div_ceil(MINUTE);
    if minutes >= 120 {
        let (hours, minutes) = (minutes / 60, minutes % 60);
        if minutes == 0 {
            format!("{hours} hours")
        } else {
            format!("{hours} hours {minutes} minutes")
        }
    } else if minutes == 1 {
        "1 minute".into()
    } else {
        format!("{minutes} minutes")
    }
}

fn retry_after_ms(body: &Value) -> Option<u64> {
    body["retry_after"]
        .as_f64()
        .map(|seconds| (seconds * 1000.0).ceil() as u64)
}

/// The executable a play heartbeat names: a Windows build that is not
/// a launcher or a helper, as its last two path parts, lowercase.
fn pick_executable(body: &Value) -> Option<String> {
    let app = body.as_array()?.first()?;
    let executables = app["executables"].as_array()?;
    const AVOID: [&str; 9] = [
        "test", "launcher", "crash", "helper", "setup", "update", "install", "unins", "redist",
    ];
    let mut fallback = None;
    for exe in executables {
        if exe["os"].as_str() != Some("win32") || exe["is_launcher"].as_bool() == Some(true) {
            continue;
        }
        let Some(name) = exe["name"].as_str() else {
            continue;
        };
        let lower = name.to_lowercase().replace('\\', "/");
        if !lower.ends_with(".exe") {
            continue;
        }
        let parts: Vec<&str> = lower
            .split('/')
            .filter(|part| !part.is_empty() && *part != ">")
            .collect();
        let Some(file) = parts.last() else {
            continue;
        };
        let shown = if parts.len() >= 2 {
            format!("{}/{}", parts[parts.len() - 2], file)
        } else {
            file.to_string()
        };
        if AVOID.iter().any(|word| file.contains(word)) {
            fallback.get_or_insert(shown);
            continue;
        }
        return Some(shown);
    }
    fallback
}

/// The compact games list the Discord side filtered down, in its
/// envelope with where the list came from.
fn parse_games(body: &Value) -> Vec<Game> {
    let Some(list) = body.as_array().or_else(|| body["games"].as_array()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|game| {
            Some(Game {
                id: game["id"].as_str()?.to_owned(),
                name: game["name"].as_str()?.to_owned(),
                exe: game["exe"].as_str()?.to_owned(),
                distributor: game["distributor"].as_str().map(str::to_owned),
                distributor_id: game["distributor_id"].as_str().map(str::to_owned),
            })
        })
        .collect()
}

/// An ISO 8601 timestamp as Unix milliseconds.
fn parse_time_ms(text: &str) -> Option<u64> {
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-');
    let year: i64 = date.next()?.parse().ok()?;
    let month: u32 = date.next()?.parse().ok()?;
    let day: u32 = date.next()?.parse().ok()?;
    let time = time.trim_end_matches('Z');
    let (time, offset) = match time.rfind(['+', '-']) {
        Some(index) if index > 0 => (&time[..index], &time[index..]),
        _ => (time, "+00:00"),
    };
    let mut parts = time.split(':');
    let hour: u64 = parts.next()?.parse().ok()?;
    let minute: u64 = parts.next()?.parse().ok()?;
    let second: f64 = parts.next().unwrap_or("0").parse().ok()?;
    let mut offset_parts = offset[1..].split(':');
    let offset_hour: i64 = offset_parts.next()?.parse().ok()?;
    let offset_minute: i64 = offset_parts.next().unwrap_or("0").parse().ok()?;
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour as i64 * 3600 + minute as i64 * 60
        - sign * (offset_hour * 3600 + offset_minute * 60);
    let ms = seconds * 1000 + (second.fract() * 1000.0) as i64 + second.trunc() as i64 * 1000;
    u64::try_from(ms).ok()
}

/// Days since the Unix epoch for a civil date.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = month as i64;
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quest_json(task: &str, expires: &str, status: Value) -> Value {
        json!({
            "id": "111",
            "config": {
                "expires_at": expires,
                "application": {"id": "222", "name": "Some Game"},
                "messages": {"quest_name": "Play Some Game"},
                "task_config_v2": {"tasks": {task: {
                    "target": 900,
                    "applications": [{"id": "333"}],
                }}},
            },
            "user_status": status,
            "traffic_metadata_sealed": "sealed",
        })
    }

    fn named_quest(id: &str, name: &str, task: &str, expires: &str, status: Value) -> Value {
        let mut quest = quest_json(task, expires, status);
        quest["id"] = json!(id);
        quest["config"]["messages"]["quest_name"] = json!(name);
        quest
    }

    fn enrolled(task: &str, progress: u64) -> Value {
        json!({
            "enrolled_at": "2026-12-28T00:00:00+00:00",
            "completed_at": null,
            "claimed_at": null,
            "progress": {task: {"value": progress}},
        })
    }

    /// An application with the quest switch on and discovery answered
    /// with `quests`; the effects the answer chained.
    fn quest_app(quests: Vec<Value>) -> (Application, u64, Vec<Effect>) {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_quest_auto = true;
        let now = crate::clock::now_ms();
        assert_eq!(
            backend_effects(&app.xpire_auto_tick(now)),
            1,
            "discovery goes out"
        );
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: json!({
                    "quests": quests,
                    "quest_enrollment_blocked_until": null,
                })
                .to_string(),
            }),
        );
        (app, now, effects)
    }

    /// The quest rest an effect hands the window to keep, if any.
    fn kept_rest(effects: &[Effect]) -> Option<QuestRestState> {
        effects.iter().find_map(|effect| match effect {
            Effect::XpireSettings(changed) => changed.quest_rest.clone(),
            _ => None,
        })
    }

    /// How many effects go to the backend, as opposed to the rest
    /// write-back a running quest keeps current.
    fn backend_effects(effects: &[Effect]) -> usize {
        effects
            .iter()
            .filter(|effect| matches!(effect, Effect::Backend(_)))
            .count()
    }

    fn answer(app: &mut Application, status: u16, body: Value) -> Vec<Effect> {
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status,
                body: body.to_string(),
            }),
        )
    }

    #[test]
    fn discovery_parses_supported_quests_and_skips_the_rest() {
        let now = parse_time_ms("2026-12-28T00:00:00.000Z").unwrap();
        let body = json!({
            "quest_enrollment_blocked_until": null,
            "quests": [
                quest_json("PLAY_ON_DESKTOP", "2026-12-30T00:00:00+00:00", Value::Null),
                quest_json("STREAM_ON_DESKTOP", "2026-12-29T00:00:00+00:00", Value::Null),
                quest_json("WATCH_VIDEO", "2026-12-29T12:00:00+00:00", json!({
                    "enrolled_at": "2026-12-28T00:00:00+00:00",
                    "completed_at": null,
                    "claimed_at": null,
                    "progress": {"WATCH_VIDEO": {"value": 30}},
                })),
                quest_json("PLAY_ACTIVITY", "2026-12-29T00:00:00+00:00", json!({
                    "enrolled_at": "2026-12-28T00:00:00+00:00",
                    "completed_at": "2026-12-28T01:00:00+00:00",
                    "claimed_at": null,
                })),
                // Achievement quests are dropped, not queued.
                quest_json("ACHIEVEMENT_IN_ACTIVITY", "2026-12-29T00:00:00+00:00", Value::Null),
            ],
        });
        let found = parse_discovery(&body, now).unwrap();
        assert_eq!(found.claimable, 1);
        assert_eq!(found.quests.len(), 2);
        // Soonest to expire first: the video quest.
        assert_eq!(found.quests[0].kind, Kind::Video);
        assert_eq!(found.quests[0].progress, 30);
        assert!(found.quests[0].enrolled);
        assert_eq!(found.quests[1].kind, Kind::Play);
        assert_eq!(found.quests[1].application_id, "333");
        assert_eq!(found.quests[1].target, 900);
        assert!(!found.quests[1].enrolled);
        assert_eq!(
            found.quests[1].traffic_sealed.as_deref(),
            Some("\"sealed\"")
        );
    }

    #[test]
    fn discovery_respects_enrollment_block() {
        let now = parse_time_ms("2026-12-28T00:00:00Z").unwrap();
        let body = json!({
            "quest_enrollment_blocked_until": "2026-12-28T06:00:00.000000+00:00",
            "quests": [],
        });
        let found = parse_discovery(&body, now).unwrap();
        assert_eq!(found.blocked_until_ms, now + 6 * 60 * MINUTE);
    }

    #[test]
    fn discovery_puts_enrolled_quests_before_unenrolled() {
        let now = parse_time_ms("2026-12-28T00:00:00Z").unwrap();
        let body = json!({
            "quest_enrollment_blocked_until": null,
            "quests": [
                // Unenrolled and expiring sooner: still behind.
                named_quest("1", "New", "WATCH_VIDEO", "2026-12-29T00:00:00+00:00", Value::Null),
                named_quest(
                    "2",
                    "In",
                    "PLAY_ON_DESKTOP",
                    "2026-12-31T00:00:00+00:00",
                    enrolled("PLAY_ON_DESKTOP", 0),
                ),
                named_quest(
                    "3",
                    "In sooner",
                    "PLAY_ON_DESKTOP",
                    "2026-12-30T00:00:00+00:00",
                    enrolled("PLAY_ON_DESKTOP", 0),
                ),
            ],
        });
        let found = parse_discovery(&body, now).unwrap();
        let names: Vec<&str> = found
            .quests
            .iter()
            .map(|quest| quest.name.as_str())
            .collect();
        assert_eq!(names, ["In sooner", "In", "New"]);
    }

    #[test]
    fn executable_pick_avoids_helpers_and_launchers() {
        let body = json!([{
            "id": "333",
            "executables": [
                {"name": "game/launcher.exe", "os": "win32", "is_launcher": true},
                {"name": "game/crashhelper.exe", "os": "win32", "is_launcher": false},
                {"name": "Game/Binaries/Win64/Game-Win64-Shipping.exe", "os": "win32"},
                {"name": "game/game", "os": "linux"},
            ],
        }]);
        assert_eq!(
            pick_executable(&body).as_deref(),
            Some("win64/game-win64-shipping.exe")
        );
        assert_eq!(pick_executable(&json!([])), None);
    }

    #[test]
    fn completion_and_progress_read_from_answers() {
        let body = json!({
            "user_status": {
                "completed_at": "2026-12-28T01:00:00+00:00",
                "progress": {"PLAY_ON_DESKTOP": {"value": 900}},
            },
        });
        assert!(completed(&body));
        assert_eq!(progress_value(&body, "PLAY_ON_DESKTOP"), Some(900));
        assert!(!completed(&json!({"user_status": {"completed_at": null}})));
        assert_eq!(retry_after_ms(&json!({"retry_after": 1.5})), Some(1500));
    }

    fn games_json(count: usize) -> Vec<Value> {
        (0..count)
            .map(|index| {
                json!({
                    "id": format!("{index}"),
                    "name": format!("Game {index}"),
                    "exe": "game.exe",
                    "distributor": null,
                    "distributor_id": null,
                })
            })
            .collect()
    }

    #[test]
    fn games_without_a_distributor_report_null_to_science() {
        let games = parse_games(&json!({"games": games_json(1), "cached": true}));
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].distributor, None);
        let badge = BadgeRun {
            game: games[0].clone(),
            session_id: "session".into(),
            launch_signature: "signature".into(),
            sequence: 1,
            opened_ms: 0,
            ends_ms: 0,
            next_science_ms: 0,
            next_activity_ms: 0,
            last_activity_ms: 0,
            activity_token: None,
            science_failures: 0,
            stop_stage: 0,
        };
        // Analytics says null; the activity session still names one.
        let events: Value =
            serde_json::from_str(&science_events(&badge, 1_000, true, false, true)).unwrap();
        assert!(events[0]["properties"]["game_distributor"].is_null());
        assert!(events[1]["properties"]["distributor"].is_null());
        assert_eq!(activity_body(&badge, 1_000, false)["distributor"], "steam");
    }

    #[test]
    fn games_list_failures_say_which_way_they_failed() {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_badge_auto = true;
        let now = crate::clock::now_ms();
        assert_eq!(app.xpire_auto_tick(now).len(), 1, "games list goes out");
        // No answer at all: offline.
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(seq, Err("offline".into()));
        assert!(
            app.state.xpire_auto.badge_status.contains("Couldn't reach"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        // An HTTP refusal, with its code.
        app.state.xpire_auto.badge_games_next_ms = 0;
        assert_eq!(app.xpire_auto_tick(now).len(), 1);
        answer(
            &mut app,
            503,
            json!({"games": [], "error": "http", "http_status": 503}),
        );
        assert!(
            app.state.xpire_auto.badge_status.contains("HTTP 503"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        // A list that came back but couldn't be used.
        app.state.xpire_auto.badge_games_next_ms = 0;
        assert_eq!(app.xpire_auto_tick(now).len(), 1);
        answer(&mut app, 200, json!({"games": [], "error": "unusable"}));
        assert!(
            app.state
                .xpire_auto
                .badge_status
                .contains("couldn't be used"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        // The cached list, said out loud beside the game starting.
        app.state.xpire_auto.badge_games_next_ms = 0;
        assert_eq!(app.xpire_auto_tick(now).len(), 1);
        let effects = answer(
            &mut app,
            200,
            json!({"games": games_json(30), "source": "cache", "cached": true}),
        );
        assert_eq!(effects.len(), 1, "a game starts");
        assert!(
            app.state
                .xpire_auto
                .badge_status
                .contains("Using the cached games list"),
            "{}",
            app.state.xpire_auto.badge_status
        );
    }

    #[test]
    fn badge_rotation_picks_unplayed_games_and_rests() {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_badge_auto = true;
        let now = crate::clock::now_ms();
        // The games list is asked for first.
        let effects = app.xpire_auto_tick(now);
        assert_eq!(effects.len(), 1);
        let games: Vec<Value> = (0..30)
            .map(|index| {
                json!({
                    "id": format!("{index}"),
                    "name": format!("Game {index}"),
                    "exe": "game.exe",
                    "distributor": "steam",
                    "distributor_id": format!("{index}"),
                })
            })
            .collect();
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: Value::Array(games).to_string(),
            }),
        );
        // Opening a game follows at once.
        assert_eq!(effects.len(), 1);
        assert!(app.state.xpire_auto.badge.is_some());
        let shown = app.state.xpire_auto.badge.as_ref().unwrap().game.id.clone();
        // Science open, then the activity session.
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 204,
                body: String::new(),
            }),
        );
        assert_eq!(effects.len(), 1);
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: json!({"token": "chained"}).to_string(),
            }),
        );
        assert!(app.state.xpire_auto.badge_status.starts_with("Showing"));
        // A game shows long enough for the half-hour activity
        // heartbeat to land before the rotation moves on.
        let badge = app.state.xpire_auto.badge.as_ref().unwrap();
        assert!(badge.ends_ms - badge.opened_ms > BADGE_ACTIVITY);
        // Turning the switch off closes the game, then rests.
        app.state.xpire2.risk_badge_auto = false;
        let effects = app.xpire_auto_tick(now + MINUTE);
        assert_eq!(effects.len(), 1, "final heartbeat goes out");
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 204,
                body: String::new(),
            }),
        );
        assert_eq!(effects.len(), 1, "the close follows");
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: "{}".into(),
            }),
        );
        assert!(app.state.xpire_auto.badge.is_none());
        assert!(app.state.xpire_auto.played.contains(&shown));
        assert_eq!(app.state.xpire_auto.badge_status, "Off.");
    }

    #[test]
    fn quest_run_enrolls_heartbeats_and_stops_with_terminal() {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_quest_auto = true;
        let now = crate::clock::now_ms();
        let effects = app.xpire_auto_tick(now);
        assert_eq!(backend_effects(&effects), 1, "discovery goes out");
        let expires = "2999-01-01T00:00:00+00:00";
        let body = json!({
            "quests": [quest_json("PLAY_ON_DESKTOP", expires, Value::Null)],
            "quest_enrollment_blocked_until": null,
        });
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: body.to_string(),
            }),
        );
        assert_eq!(backend_effects(&effects), 1, "enroll follows");
        assert!(
            kept_rest(&effects).is_some_and(|kept| kept.rest_until_ms >= now + 10 * MINUTE),
            "a running quest keeps a provisional rest written back"
        );
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: json!({"user_status": {"enrolled_at": "2026-12-28T00:00:00+00:00"}})
                    .to_string(),
            }),
        );
        assert_eq!(effects.len(), 1, "executable lookup follows");
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: json!([{"executables": [
                    {"name": "game/game.exe", "os": "win32"},
                ]}])
                .to_string(),
            }),
        );
        // Accepting and the first heartbeat are 30 to 60 seconds
        // apart, and the executable lookup does not eat the delay.
        assert!(effects.is_empty(), "no heartbeat straight after accepting");
        let quest = app.state.xpire_auto.current.as_ref().unwrap();
        assert!(quest.next_ms > now + 29 * SECOND);
        assert!(quest.next_ms <= now + 61 * SECOND);
        assert!(app.xpire_auto_tick(now + 29 * SECOND).is_empty());
        let effects = app.xpire_auto_tick(now + 61 * SECOND);
        assert_eq!(effects.len(), 1, "first heartbeat after the delay");
        // Progress credited; the next beat is a minute from the send.
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: json!({"user_status": {
                    "completed_at": null,
                    "progress": {"PLAY_ON_DESKTOP": {"value": 60}},
                }})
                .to_string(),
            }),
        );
        let quest = app.state.xpire_auto.current.as_ref().unwrap();
        assert_eq!(quest.progress, 60);
        assert!(quest.next_ms >= quest.sent_ms + MINUTE);
        assert!(app.xpire_auto_tick(now + 30 * SECOND).is_empty());
        // Switch off: one terminal heartbeat and the rest
        // write-back, then nothing.
        app.state.xpire2.risk_quest_auto = false;
        let effects = app.xpire_auto_tick(now + 40 * SECOND);
        assert_eq!(backend_effects(&effects), 1);
        assert!(kept_rest(&effects).is_some_and(|kept| kept.rest_until_ms > now));
        assert!(app.state.xpire_auto.current.is_none());
        let seq = app.state.xpire_auto.seq;
        assert!(
            app.xpire_auto_answer(
                seq,
                Ok(XpireAutoAnswer {
                    status: 200,
                    body: "{}".into(),
                }),
            )
            .is_empty()
        );
        assert!(app.xpire_auto_tick(now + 50 * SECOND).is_empty());
    }

    #[test]
    fn video_reports_in_real_time_and_completes_on_completed_at() {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_quest_auto = true;
        let now = crate::clock::now_ms();
        app.xpire_auto_tick(now);
        let body = json!({
            "quests": [quest_json("WATCH_VIDEO", "2999-01-01T00:00:00+00:00", json!({
                "enrolled_at": "2026-12-28T00:00:00+00:00",
                "completed_at": null,
                "progress": {"WATCH_VIDEO": {"value": 890}},
            }))],
            "quest_enrollment_blocked_until": null,
        });
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: body.to_string(),
            }),
        );
        // First report waits for real time to pass.
        assert!(app.xpire_auto_tick(now + SECOND).is_empty());
        let effects = app.xpire_auto_tick(now + 9 * SECOND);
        assert_eq!(effects.len(), 1);
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: json!({"user_status": {
                    "completed_at": "2026-12-28T01:00:00+00:00",
                    "progress": {"WATCH_VIDEO": {"value": 900}},
                }})
                .to_string(),
            }),
        );
        assert!(app.state.xpire_auto.current.is_none());
        assert!(app.state.xpire_auto.quest_status.contains("Claim"));
        // Completion rests globally for 15 to 25 minutes.
        let rest_until = app.state.xpire_auto.quest_rest_until_ms;
        assert!(rest_until >= now + 15 * MINUTE);
        assert!(rest_until <= now + 25 * MINUTE + 5 * SECOND);
        assert!(app.state.xpire_auto.quest_status.contains("Resting"));
        assert!(app.state.xpire_auto.quest_status.contains("0 queued"));
        assert!(
            app.state
                .xpire_auto
                .quest_status
                .contains("1 waiting to claim")
        );
    }

    #[test]
    fn achievement_quests_are_not_queued() {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_quest_auto = true;
        let now = crate::clock::now_ms();
        app.xpire_auto_tick(now);
        let body = json!({
            "quests": [quest_json(
                "ACHIEVEMENT_IN_ACTIVITY",
                "2999-01-01T00:00:00+00:00",
                Value::Null,
            )],
            "quest_enrollment_blocked_until": null,
        });
        let seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: body.to_string(),
            }),
        );
        // Dropped at discovery: not queued, not counted, no enroll.
        assert_eq!(backend_effects(&effects), 0);
        assert!(app.state.xpire_auto.current.is_none());
        assert!(app.state.xpire_auto.queue.is_empty());
        assert_eq!(app.state.xpire_auto.claimable, 0);
        assert_eq!(
            app.state.xpire_auto.quest_status,
            "No quests to run right now."
        );
    }

    #[test]
    fn rest_blocks_the_next_quest_but_fetch_updates_the_queue() {
        let expires = "2999-01-01T00:00:00+00:00";
        let first = named_quest(
            "1",
            "First",
            "WATCH_VIDEO",
            expires,
            enrolled("WATCH_VIDEO", 890),
        );
        let second = named_quest(
            "2",
            "Second",
            "WATCH_VIDEO",
            expires,
            enrolled("WATCH_VIDEO", 0),
        );
        let (mut app, now, _) = quest_app(vec![first, second.clone()]);
        assert_eq!(app.state.xpire_auto.current.as_ref().unwrap().name, "First");
        assert!(app.state.xpire_auto.quest_status.contains("1 more queued"));
        // First completes; Second must not chain in the same tick.
        assert_eq!(app.xpire_auto_tick(now + 9 * SECOND).len(), 1);
        let effects = answer(
            &mut app,
            200,
            json!({"user_status": {
                "completed_at": "2026-12-28T01:00:00+00:00",
                "progress": {"WATCH_VIDEO": {"value": 900}},
            }}),
        );
        assert_eq!(effects.len(), 1, "the rest write-back, no drain");
        assert!(kept_rest(&effects).is_some_and(|kept| kept.rest_until_ms > now));
        assert!(app.state.xpire_auto.current.is_none());
        assert_eq!(app.state.xpire_auto.queue.len(), 1);
        let status = &app.state.xpire_auto.quest_status;
        assert!(status.contains("Resting"), "{status}");
        assert!(status.contains("1 queued"), "{status}");
        assert!(status.contains("1 waiting to claim"), "{status}");
        // A fetch during the rest updates the queue but starts
        // nothing, once the pacing floor since the last fetch has
        // passed.
        app.state.xpire_auto.next_fetch_ms = 0;
        assert!(app.xpire_auto_tick(now + MINUTE).is_empty(), "fetch paced");
        assert_eq!(
            backend_effects(&app.xpire_auto_tick(now + FETCH_MIN_INTERVAL + MINUTE)),
            1,
            "fetch goes out"
        );
        let effects = answer(
            &mut app,
            200,
            json!({"quests": [second], "quest_enrollment_blocked_until": null}),
        );
        assert_eq!(backend_effects(&effects), 0);
        assert!(app.state.xpire_auto.current.is_none());
        assert_eq!(app.state.xpire_auto.queue.len(), 1);
        // Once the rest is over, Second may start.
        let rest_until = app.state.xpire_auto.quest_rest_until_ms;
        app.xpire_auto_tick(rest_until);
        assert_eq!(
            app.state.xpire_auto.current.as_ref().unwrap().name,
            "Second"
        );
    }

    #[test]
    fn enrollment_refusal_rests_before_any_next_quest() {
        let expires = "2999-01-01T00:00:00+00:00";
        let first = named_quest("1", "First", "PLAY_ON_DESKTOP", expires, Value::Null);
        let second = named_quest("2", "Second", "PLAY_ON_DESKTOP", expires, Value::Null);
        let (mut app, now, effects) = quest_app(vec![first, second]);
        assert_eq!(backend_effects(&effects), 1, "enroll goes out");
        // Discord refuses with an hour to wait: the global rest is
        // that long, before Second may start, and
        // First itself keeps its longer per-quest rest.
        let effects = answer(&mut app, 429, json!({"retry_after": 3600}));
        assert_eq!(effects.len(), 1, "the rest write-back");
        assert!(kept_rest(&effects).is_some_and(|kept| kept.rest_until_ms >= now + 59 * MINUTE));
        assert!(app.state.xpire_auto.current.is_none());
        assert!(app.state.xpire_auto.quest_rest_until_ms >= now + 59 * MINUTE);
        assert!(app.state.xpire_auto.skip_until["1"] >= now + 6 * 60 * MINUTE - SECOND);
        app.state.xpire_auto.next_fetch_ms = now + 2 * 60 * MINUTE;
        assert!(app.xpire_auto_tick(now + 31 * MINUTE).is_empty());
        assert!(app.state.xpire_auto.current.is_none());
        // A short retry_after still rests half an hour globally.
        let (mut app, now, _) = quest_app(vec![named_quest(
            "1",
            "First",
            "PLAY_ON_DESKTOP",
            expires,
            Value::Null,
        )]);
        answer(&mut app, 400, json!({"retry_after": 5}));
        assert!(app.state.xpire_auto.quest_rest_until_ms >= now + 30 * MINUTE - SECOND);
    }

    #[test]
    fn expired_current_quest_rests() {
        let expires = "2999-01-01T00:00:00+00:00";
        let quest = named_quest(
            "1",
            "Old",
            "PLAY_ON_DESKTOP",
            expires,
            enrolled("PLAY_ON_DESKTOP", 0),
        );
        let next = named_quest(
            "2",
            "Next",
            "PLAY_ON_DESKTOP",
            expires,
            enrolled("PLAY_ON_DESKTOP", 0),
        );
        let (mut app, now, _) = quest_app(vec![quest, next]);
        assert!(app.state.xpire_auto.current.is_some());
        app.state.xpire_auto.in_flight = None;
        app.state.xpire_auto.current.as_mut().unwrap().expires_ms = now;
        app.state.xpire_auto.next_fetch_ms = now + 60 * MINUTE;
        let effects = app.xpire_auto_tick(now + SECOND);
        assert_eq!(effects.len(), 1, "the rest write-back");
        assert!(kept_rest(&effects).is_some());
        assert!(app.state.xpire_auto.current.is_none());
        // The failure rest, 10 to 15 minutes, before Next may start.
        let rest_until = app.state.xpire_auto.quest_rest_until_ms;
        assert!(rest_until >= now + 10 * MINUTE);
        assert!(rest_until <= now + 16 * MINUTE);
        let status = &app.state.xpire_auto.quest_status;
        assert!(status.contains("expired"), "{status}");
        assert!(status.contains("Resting"), "{status}");
        assert!(status.contains("1 queued"), "{status}");
    }

    #[test]
    fn toggling_the_switch_does_not_clear_the_rest() {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        let now = crate::clock::now_ms();
        let rest_until = now + 20 * MINUTE;
        app.state.xpire_auto.quest_rest_until_ms = rest_until;
        app.state.xpire_auto.quest_completions = 2;
        app.state.xpire_auto.quest_window_start_ms = now;
        // Off, then on: the rest stands and so does the count.
        app.xpire_auto_tick(now);
        app.state.xpire2.risk_quest_auto = true;
        assert_eq!(
            backend_effects(&app.xpire_auto_tick(now)),
            1,
            "discovery goes out"
        );
        assert_eq!(app.state.xpire_auto.quest_rest_until_ms, rest_until);
        assert_eq!(app.state.xpire_auto.quest_completions, 2);
        let quest = named_quest(
            "1",
            "Waiting",
            "WATCH_VIDEO",
            "2999-01-01T00:00:00+00:00",
            enrolled("WATCH_VIDEO", 0),
        );
        let effects = answer(
            &mut app,
            200,
            json!({"quests": [quest], "quest_enrollment_blocked_until": null}),
        );
        assert_eq!(
            backend_effects(&effects),
            0,
            "the rest still blocks the start"
        );
        assert!(app.state.xpire_auto.current.is_none());
        assert_eq!(app.state.xpire_auto.queue.len(), 1);
        assert_eq!(app.state.xpire_auto.quest_rest_until_ms, rest_until);
    }

    #[test]
    fn three_completions_rest_for_six_hours() {
        let quest = named_quest(
            "1",
            "Third",
            "WATCH_VIDEO",
            "2999-01-01T00:00:00+00:00",
            enrolled("WATCH_VIDEO", 890),
        );
        let (mut app, now, _) = quest_app(vec![quest]);
        app.state.xpire_auto.quest_completions = 2;
        app.state.xpire_auto.quest_window_start_ms = now;
        assert_eq!(app.xpire_auto_tick(now + 9 * SECOND).len(), 1);
        let effects = answer(
            &mut app,
            200,
            json!({"user_status": {
                "completed_at": "2026-12-28T01:00:00+00:00",
                "progress": {"WATCH_VIDEO": {"value": 900}},
            }}),
        );
        assert_eq!(effects.len(), 1, "the rest write-back");
        let kept = kept_rest(&effects).expect("rest kept for a restart");
        assert!(kept.capped);
        assert_eq!(kept.completions, 3);
        assert!(app.state.xpire_auto.quest_capped);
        assert!(app.state.xpire_auto.quest_rest_until_ms >= now + 6 * 60 * MINUTE - SECOND);
        assert_eq!(app.state.xpire_auto.quest_completions, 3);
        let status = &app.state.xpire_auto.quest_status;
        assert!(status.contains("three quests"), "{status}");
        assert!(status.contains("Resting 6 hours"), "{status}");
        app.state.xpire_auto.next_fetch_ms = now + 7 * 60 * MINUTE;
        assert!(app.xpire_auto_tick(now + 60 * MINUTE).is_empty());
        assert!(app.state.xpire_auto.current.is_none());
        // Toggling mid-cap-rest keeps the count; the rest ending
        // is what resets it, and that reset is kept too.
        app.state.xpire2.risk_quest_auto = false;
        app.xpire_auto_tick(now + 61 * MINUTE);
        app.state.xpire2.risk_quest_auto = true;
        app.xpire_auto_tick(now + 62 * MINUTE);
        assert_eq!(app.state.xpire_auto.quest_completions, 3);
        let rest_until = app.state.xpire_auto.quest_rest_until_ms;
        let effects = app.xpire_auto_tick(rest_until);
        assert_eq!(app.state.xpire_auto.quest_completions, 0);
        assert!(!app.state.xpire_auto.quest_capped);
        assert!(kept_rest(&effects).is_some_and(|kept| kept.completions == 0 && !kept.capped));
    }

    #[test]
    fn a_kept_rest_restores_clamped_and_expired_windows_reset() {
        let now = crate::clock::now_ms();
        let mut app = Application::default();
        // A rest from before the restart stands, clamped sane.
        app.xpire_quest_rest(QuestRestState {
            rest_until_ms: now + 365 * 24 * 60 * MINUTE,
            capped: true,
            completions: 99,
            window_start_ms: now,
            ..Default::default()
        });
        assert!(app.state.xpire_auto.quest_rest_until_ms <= now + 24 * 60 * MINUTE);
        assert_eq!(app.state.xpire_auto.quest_completions, QUEST_CAP);
        assert!(app.state.xpire_auto.quest_capped);
        // A cap rest that ended while closed resets the count.
        let mut app = Application::default();
        app.xpire_quest_rest(QuestRestState {
            rest_until_ms: now - MINUTE,
            capped: true,
            completions: 3,
            window_start_ms: now - 7 * 60 * MINUTE,
            ..Default::default()
        });
        assert_eq!(app.state.xpire_auto.quest_completions, 0);
        assert!(!app.state.xpire_auto.quest_capped);
        // A window that passed while closed resets it too.
        let mut app = Application::default();
        app.xpire_quest_rest(QuestRestState {
            rest_until_ms: 0,
            capped: false,
            completions: 2,
            window_start_ms: now - 7 * 60 * MINUTE,
            ..Default::default()
        });
        assert_eq!(app.state.xpire_auto.quest_completions, 0);
        // A live window keeps its count across the restart.
        let mut app = Application::default();
        app.xpire_quest_rest(QuestRestState {
            rest_until_ms: now + 20 * MINUTE,
            capped: false,
            completions: 2,
            window_start_ms: now - 60 * MINUTE,
            ..Default::default()
        });
        assert_eq!(app.state.xpire_auto.quest_completions, 2);
        assert_eq!(app.state.xpire_auto.quest_rest_until_ms, now + 20 * MINUTE);
        // Skips, the enrollment block, the discovery pacing floor
        // and the badge rest also survive the restart, clamped.
        let mut app = Application::default();
        app.xpire_quest_rest(QuestRestState {
            skip_until: vec![
                ("1".into(), now + 6 * 60 * MINUTE),
                ("2".into(), now - MINUTE),
            ],
            blocked_until_ms: now + 60 * MINUTE,
            last_fetch_ms: now - MINUTE,
            badge_rest_until_ms: now + 4 * MINUTE,
            ..Default::default()
        });
        assert_eq!(app.state.xpire_auto.skip_until.len(), 1);
        assert_eq!(app.state.xpire_auto.skip_until["1"], now + 6 * 60 * MINUTE);
        assert_eq!(app.state.xpire_auto.blocked_until_ms, now + 60 * MINUTE);
        assert_eq!(app.state.xpire_auto.last_fetch_ms, now - MINUTE);
        assert!(app.state.xpire_auto.badge_next_ms >= now + 4 * MINUTE - SECOND);
    }

    #[test]
    fn answers_after_switching_off_rest_without_failure_status() {
        // Badge games fetch failing after the switch went off.
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_badge_auto = true;
        let now = crate::clock::now_ms();
        assert_eq!(app.xpire_auto_tick(now).len(), 1, "games list goes out");
        app.state.xpire2.risk_badge_auto = false;
        app.xpire_auto_tick(now);
        assert_eq!(app.state.xpire_auto.badge_status, "Off.");
        let seq = app.state.xpire_auto.seq;
        app.xpire_auto_answer(seq, Err("offline".into()));
        assert_eq!(app.state.xpire_auto.badge_status, "Off.");
        // Enroll refused after the switch went off: the refusal
        // still records its retry_after rest and per-quest skip,
        // written back for a restart, and the status stays off.
        let quest = named_quest(
            "1",
            "First",
            "PLAY_ON_DESKTOP",
            "2999-01-01T00:00:00+00:00",
            Value::Null,
        );
        let (mut app, now, effects) = quest_app(vec![quest]);
        assert_eq!(backend_effects(&effects), 1, "enroll goes out");
        app.state.xpire2.risk_quest_auto = false;
        app.xpire_auto_tick(now);
        assert_eq!(app.state.xpire_auto.quest_status, "Off.");
        let effects = answer(&mut app, 429, json!({"retry_after": 3600}));
        assert!(app.state.xpire_auto.current.is_none());
        assert!(
            kept_rest(&effects).is_some_and(|kept| kept.rest_until_ms >= now + 59 * MINUTE),
            "the refusal rest is written back"
        );
        assert!(app.state.xpire_auto.quest_rest_until_ms >= now + 59 * MINUTE);
        assert!(app.state.xpire_auto.skip_until["1"] >= now + 6 * 60 * MINUTE - SECOND);
        assert_eq!(app.state.xpire_auto.quest_status, "Off.");
        // Flipping back on inside the retry_after starts nothing.
        app.state.xpire2.risk_quest_auto = true;
        app.xpire_auto_tick(now + 31 * MINUTE);
        assert!(app.state.xpire_auto.current.is_none());
    }

    #[test]
    fn switching_off_mid_quest_rests_through_toggle_on() {
        let quest = named_quest(
            "1",
            "First",
            "WATCH_VIDEO",
            "2999-01-01T00:00:00+00:00",
            enrolled("WATCH_VIDEO", 0),
        );
        let (mut app, now, _) = quest_app(vec![quest.clone()]);
        assert!(app.state.xpire_auto.current.is_some());
        // The master switch off mid-quest: a failure-length rest
        // and a per-quest skip, written back for a restart.
        app.state.xpire2.risk_master = false;
        let effects = app.xpire_auto_tick(now);
        assert!(app.state.xpire_auto.current.is_none());
        let rest_until = app.state.xpire_auto.quest_rest_until_ms;
        assert!(
            rest_until >= now + FAIL_REST.0,
            "rest {rest_until} from {now}"
        );
        assert!(rest_until <= now + FAIL_REST.1);
        assert_eq!(app.state.xpire_auto.skip_until["1"], now + RUN_FAIL_REST);
        assert!(kept_rest(&effects).is_some_and(|kept| kept.rest_until_ms == rest_until));
        assert_eq!(app.state.xpire_auto.quest_status, "Off.");
        // Back on at once: no fetch inside the pacing floor, and
        // no quest inside the rest.
        app.state.xpire2.risk_master = true;
        assert!(app.xpire_auto_tick(now).is_empty());
        assert!(app.state.xpire_auto.current.is_none());
        assert!(app.state.xpire_auto.quest_status.contains("Resting"));
        // Discovery may update the queue during the rest, but the
        // quest itself waits out its skip past the global rest.
        assert_eq!(
            backend_effects(&app.xpire_auto_tick(now + 6 * MINUTE)),
            1,
            "fetch"
        );
        let effects = answer(
            &mut app,
            200,
            json!({"quests": [quest], "quest_enrollment_blocked_until": null}),
        );
        assert_eq!(backend_effects(&effects), 0);
        assert!(app.state.xpire_auto.current.is_none());
        app.xpire_auto_tick(rest_until);
        assert!(app.state.xpire_auto.current.is_none(), "skip still holds");
        app.xpire_auto_tick(now + RUN_FAIL_REST);
        assert!(
            app.state.xpire_auto.current.is_some(),
            "skip over, quest runs"
        );
    }

    #[test]
    fn enroll_accepted_after_switching_off_still_rests() {
        let quest = named_quest(
            "1",
            "First",
            "PLAY_ON_DESKTOP",
            "2999-01-01T00:00:00+00:00",
            Value::Null,
        );
        let (mut app, now, effects) = quest_app(vec![quest]);
        assert_eq!(backend_effects(&effects), 1, "enroll goes out");
        app.state.xpire2.risk_quest_auto = false;
        app.xpire_auto_tick(now);
        let effects = answer(
            &mut app,
            200,
            json!({"user_status": {"enrolled_at": "2026-12-28T00:00:00+00:00"}}),
        );
        assert_eq!(backend_effects(&effects), 0, "no heartbeat after off");
        assert!(app.state.xpire_auto.current.is_none());
        assert!(app.state.xpire_auto.quest_rest_until_ms >= now + FAIL_REST.0 - SECOND);
        assert!(app.state.xpire_auto.skip_until["1"] >= now + RUN_FAIL_REST - SECOND);
        assert!(kept_rest(&effects).is_some(), "rest written back");
        assert_eq!(app.state.xpire_auto.quest_status, "Off.");
    }

    #[test]
    fn restart_mid_quest_rests_from_the_kept_provisional_rest() {
        let quest = named_quest(
            "1",
            "First",
            "WATCH_VIDEO",
            "2999-01-01T00:00:00+00:00",
            enrolled("WATCH_VIDEO", 0),
        );
        let (app, now, effects) = quest_app(vec![quest.clone()]);
        assert!(app.state.xpire_auto.current.is_some());
        let kept = kept_rest(&effects).expect("provisional rest kept");
        assert!(kept.rest_until_ms >= now + FAIL_REST.0 - SECOND);
        // The window reopens mid-quest: discovery runs once its
        // pacing floor has passed, and the quest does not restart
        // inside the kept rest.
        let mut app = Application::default();
        app.xpire_quest_rest(kept);
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_quest_auto = true;
        assert!(
            app.xpire_auto_tick(now + MINUTE).is_empty(),
            "discovery paced"
        );
        assert_eq!(
            backend_effects(&app.xpire_auto_tick(now + FETCH_MIN_INTERVAL + MINUTE)),
            1,
            "discovery"
        );
        let effects = answer(
            &mut app,
            200,
            json!({"quests": [quest], "quest_enrollment_blocked_until": null}),
        );
        assert_eq!(backend_effects(&effects), 0);
        assert!(app.state.xpire_auto.current.is_none());
        assert_eq!(app.state.xpire_auto.queue.len(), 1);
        assert!(app.state.xpire_auto.quest_status.contains("Resting"));
    }

    #[test]
    fn discovery_fetches_are_paced_through_toggles() {
        let (mut app, now, _) = quest_app(Vec::new());
        app.state.xpire2.risk_quest_auto = false;
        app.xpire_auto_tick(now);
        app.state.xpire2.risk_quest_auto = true;
        assert!(
            app.xpire_auto_tick(now + MINUTE).is_empty(),
            "no discovery spam on toggle"
        );
        assert_eq!(
            backend_effects(&app.xpire_auto_tick(now + FETCH_MIN_INTERVAL + MINUTE)),
            1,
            "fetch once the floor has passed"
        );
        answer(
            &mut app,
            200,
            json!({"quests": [], "quest_enrollment_blocked_until": null}),
        );
        app.state.xpire2.risk_quest_auto = false;
        app.xpire_auto_tick(now + 7 * MINUTE);
        app.state.xpire2.risk_quest_auto = true;
        assert!(app.xpire_auto_tick(now + 7 * MINUTE).is_empty());
    }

    #[test]
    fn a_late_answer_does_not_eat_the_next_in_flight_step() {
        let quest = named_quest(
            "1",
            "First",
            "PLAY_ON_DESKTOP",
            "2999-01-01T00:00:00+00:00",
            Value::Null,
        );
        let (mut app, _now, effects) = quest_app(vec![quest]);
        assert_eq!(backend_effects(&effects), 1, "enroll goes out");
        let enroll_seq = app.state.xpire_auto.seq;
        // A late answer to discovery arrives while enroll is out:
        // the enroll slot stands.
        let effects = app.xpire_auto_answer(
            enroll_seq - 1,
            Ok(XpireAutoAnswer {
                status: 200,
                body: "{}".into(),
            }),
        );
        assert!(effects.is_empty());
        assert!(matches!(
            app.state.xpire_auto.in_flight,
            Some((seq, Pending::Enroll, _)) if seq == enroll_seq
        ));
        assert_eq!(
            app.state.xpire_auto.current.as_ref().unwrap().phase,
            Phase::Enroll
        );
        // The enroll answer chains the executable lookup, and a
        // duplicate enroll answer cannot eat that slot either.
        let effects = answer(
            &mut app,
            200,
            json!({"user_status": {"enrolled_at": "2026-12-28T00:00:00+00:00"}}),
        );
        assert_eq!(backend_effects(&effects), 1, "executable lookup");
        let exe_seq = app.state.xpire_auto.seq;
        let effects = app.xpire_auto_answer(
            enroll_seq,
            Ok(XpireAutoAnswer {
                status: 200,
                body: "{}".into(),
            }),
        );
        assert!(effects.is_empty());
        assert!(matches!(
            app.state.xpire_auto.in_flight,
            Some((seq, Pending::Exe, _)) if seq == exe_seq
        ));
        let effects = answer(
            &mut app,
            200,
            json!([{"executables": [{"name": "game/game.exe", "os": "win32"}]}]),
        );
        assert!(effects.is_empty(), "waiting for the first heartbeat");
        assert_eq!(
            app.state.xpire_auto.current.as_ref().unwrap().phase,
            Phase::Run
        );
    }

    /// Badges on, games list loaded, a game opening: the activity
    /// open is the step out.
    fn badge_opening() -> (Application, u64) {
        let mut app = Application::default();
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_badge_auto = true;
        let now = crate::clock::now_ms();
        assert_eq!(app.xpire_auto_tick(now).len(), 1, "games list goes out");
        let effects = answer(&mut app, 200, Value::Array(games_json(30)));
        assert_eq!(effects.len(), 1, "a game starts opening");
        let effects = answer(&mut app, 204, Value::Null);
        assert_eq!(effects.len(), 1, "activity open follows");
        (app, now)
    }

    /// Badges on with a game showing.
    fn badge_showing() -> (Application, u64) {
        let (mut app, now) = badge_opening();
        answer(&mut app, 200, json!({"token": "chained"}));
        assert!(app.state.xpire_auto.badge_status.starts_with("Showing"));
        (app, now)
    }

    #[test]
    fn badge_gap_survives_toggling_off_and_on() {
        let (mut app, now) = badge_showing();
        let shown = app.state.xpire_auto.badge.as_ref().unwrap().game.id.clone();
        app.state.xpire2.risk_badge_auto = false;
        assert_eq!(
            app.xpire_auto_tick(now + MINUTE).len(),
            1,
            "final heartbeat"
        );
        assert_eq!(answer(&mut app, 204, Value::Null).len(), 1, "close follows");
        answer(&mut app, 200, json!({}));
        assert!(app.state.xpire_auto.badge.is_none());
        let next_ms = app.state.xpire_auto.badge_next_ms;
        assert!(next_ms > now + MINUTE, "gap after the close");
        assert_eq!(app.state.xpire_auto.badge_status, "Off.");
        // Off and on inside the gap, twice: no game opens early.
        for _ in 0..2 {
            app.state.xpire2.risk_badge_auto = true;
            assert!(app.xpire_auto_tick(now + MINUTE).is_empty());
            assert!(app.state.xpire_auto.badge.is_none());
            assert!(
                app.state
                    .xpire_auto
                    .badge_status
                    .contains("Resting between games"),
                "{}",
                app.state.xpire_auto.badge_status
            );
            app.state.xpire2.risk_badge_auto = false;
            app.xpire_auto_tick(now + MINUTE);
        }
        app.state.xpire2.risk_badge_auto = true;
        assert_eq!(
            app.xpire_auto_tick(next_ms).len(),
            1,
            "next game after the gap"
        );
        let badge = app.state.xpire_auto.badge.as_ref().unwrap();
        assert_ne!(badge.game.id, shown);
    }

    #[test]
    fn first_badge_game_waits_out_a_gap_after_opening() {
        let mut app = Application::default();
        app.xpire_quest_rest(QuestRestState::default());
        app.state.xpire2.risk_master = true;
        app.state.xpire2.risk_badge_auto = true;
        let now = crate::clock::now_ms();
        assert_eq!(app.xpire_auto_tick(now).len(), 1, "games list goes out");
        let effects = answer(&mut app, 200, Value::Array(games_json(30)));
        assert!(effects.is_empty(), "no game inside the opening gap");
        assert!(app.state.xpire_auto.badge.is_none());
        assert!(
            app.state
                .xpire_auto
                .badge_status
                .contains("Resting between games"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        let next_ms = app.state.xpire_auto.badge_next_ms;
        assert!(next_ms >= now + BADGE_GAP - SECOND);
        assert_eq!(app.xpire_auto_tick(next_ms).len(), 1, "game after the gap");
        assert!(app.state.xpire_auto.badge.is_some());
    }

    #[test]
    fn activity_open_failure_does_not_report_showing() {
        let (mut app, now) = badge_opening();
        answer(&mut app, 500, json!({}));
        assert!(
            !app.state.xpire_auto.badge_status.starts_with("Showing"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        assert!(
            app.state
                .xpire_auto
                .badge_status
                .contains("didn't take the game report"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        assert!(app.state.xpire_auto.badge.is_none());
        assert!(app.state.xpire_auto.badge_next_ms >= now + BADGE_GAP - SECOND);
        assert!(app.xpire_auto_tick(now + MINUTE).is_empty(), "gap holds");
        assert!(app.state.xpire_auto.badge.is_none());
    }

    #[test]
    fn activity_beat_failure_closes_instead_of_showing() {
        let (mut app, now) = badge_showing();
        let badge = app.state.xpire_auto.badge.as_mut().unwrap();
        badge.next_science_ms = now + 60 * MINUTE;
        badge.next_activity_ms = now;
        badge.ends_ms = now + 60 * MINUTE;
        assert_eq!(app.xpire_auto_tick(now + MINUTE).len(), 1, "activity beat");
        let effects = answer(&mut app, 500, json!({}));
        assert!(
            !app.state.xpire_auto.badge_status.starts_with("Showing"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        assert!(
            app.state
                .xpire_auto
                .badge_status
                .contains("stopped taking game reports"),
            "{}",
            app.state.xpire_auto.badge_status
        );
        assert_eq!(
            backend_effects(&effects),
            1,
            "final heartbeat closes it out"
        );
        assert_eq!(answer(&mut app, 204, Value::Null).len(), 1, "close follows");
        answer(&mut app, 200, json!({}));
        assert!(app.state.xpire_auto.badge.is_none());
        assert!(
            app.state.xpire_auto.badge_next_ms > now + MINUTE,
            "gap after close"
        );
        assert!(
            app.state
                .xpire_auto
                .badge_status
                .contains("Resting between games"),
            "{}",
            app.state.xpire_auto.badge_status
        );
    }
}
