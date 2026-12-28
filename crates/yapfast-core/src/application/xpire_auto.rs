//! xpire's account-risk automation: quests and profile badges.
//!
//! Both are off until their switch and the account-risk master switch
//! are on. The core drives one step at a time from the one-second tick
//! and never sees the account token: each step is a
//! [`DiscordCommand::XpireAuto`] and its answer comes back as
//! [`Event::XpireAuto`]. Turning either switch off stops its work where
//! it is, with the closing heartbeat Discord's client would send.
//!
//! Quests are enrolled and run one at a time, soonest to expire first:
//! video quests report progress in real time, play and activity quests
//! heartbeat. Achievement quests are left alone, with the status line
//! saying so: their in-activity reporting is not verified well enough
//! to automate. Rewards are never claimed here; the status line says
//! to claim in Discord.
//!
//! Badges rotate one detectable game at a time, reporting it the way
//! the desktop client reports a running game, then rest between games.
//! Only live rotation: no backdated play time is ever reported.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::{Application, Effect};
use crate::chat::{Command, DiscordCommand, XpireAutoAnswer, XpireAutoStep};

const SECOND: u64 = 1_000;
const MINUTE: u64 = 60 * SECOND;
/// How often the quest list is asked for again.
const REFETCH: u64 = 30 * MINUTE;
/// A quest that just completed, or failed to run, rests this long.
const DONE_REST: u64 = 10 * MINUTE;
const RUN_FAIL_REST: u64 = 30 * MINUTE;
/// An enrollment Discord answered with a refusal rests this long.
const ENROLL_FAIL_REST: u64 = 6 * 60 * MINUTE;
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
    Achievement,
}

impl Kind {
    fn of(task: &str) -> Option<Kind> {
        match task {
            "WATCH_VIDEO" | "WATCH_VIDEO_ON_MOBILE" => Some(Kind::Video),
            "PLAY_ON_DESKTOP" => Some(Kind::Play),
            "PLAY_ACTIVITY" => Some(Kind::Activity),
            "ACHIEVEMENT_IN_ACTIVITY" => Some(Kind::Achievement),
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
        let what = match self.kind {
            Kind::Video => "Watching",
            Kind::Play => "Playing",
            Kind::Activity => "In activity",
            Kind::Achievement => "Achievement",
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
    distributor: String,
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
    blocked_until_ms: u64,
    skip_until: HashMap<String, u64>,
    exe_cache: HashMap<String, Option<String>>,
    claimable: usize,
    quest_was_on: bool,
    games: Vec<Game>,
    games_ready: bool,
    played: HashSet<String>,
    badge: Option<BadgeRun>,
    badge_next_ms: u64,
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
            blocked_until_ms: 0,
            skip_until: HashMap::new(),
            exe_cache: HashMap::new(),
            claimable: 0,
            quest_was_on: false,
            games: Vec::new(),
            games_ready: false,
            played: HashSet::new(),
            badge: None,
            badge_next_ms: 0,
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
        let quest_on = self.quest_on();
        let badge_on = self.badge_on();
        let auto = &mut self.state.xpire_auto;
        if quest_on && !auto.quest_was_on {
            auto.next_fetch_ms = 0;
            auto.quest_status = "Looking for quests.".into();
        }
        if badge_on && !auto.badge_was_on {
            auto.badge_next_ms = 0;
            auto.badge_status = "Looking for games.".into();
        }
        if !quest_on && auto.quest_was_on {
            auto.quest_status = "Off.".into();
        }
        if !badge_on && auto.badge_was_on {
            auto.badge_status = "Off.".into();
        }
        auto.quest_was_on = quest_on;
        auto.badge_was_on = badge_on;
        if let Some((_, _, sent)) = auto.in_flight {
            if now.saturating_sub(sent) < STEP_TIMEOUT {
                return Vec::new();
            }
            // The answer never came. Forget the step; a late answer
            // carries an old seq and is ignored.
            auto.in_flight = None;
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
                    "Discord didn't answer. Leaving that quest for now.".into(),
                );
                return self.xpire_auto_tick(now);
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
            }
            if auto.current.is_none() && quest_on {
                auto.next_fetch_ms = now + OFFLINE_REST;
            }
            if let Some(badge) = &mut auto.badge {
                badge.next_science_ms = now + MINUTE;
                badge.next_activity_ms = badge.next_activity_ms.max(now + MINUTE);
            }
            if auto.badge.is_none() && badge_on && !auto.games_ready {
                auto.badge_next_ms = now + OFFLINE_REST;
            }
        }
        if !quest_on && let Some(effect) = self.quest_stop(now) {
            return vec![effect];
        }
        if !badge_on && let Some(effect) = self.badge_stop(now) {
            return vec![effect];
        }
        if quest_on && let Some(effect) = self.quest_step(now) {
            return vec![effect];
        }
        if badge_on && let Some(effect) = self.badge_step(now) {
            return vec![effect];
        }
        Vec::new()
    }

    /// Stops quest work because its switch went off. A play or
    /// activity quest that has heartbeated owes a terminal heartbeat.
    fn quest_stop(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        auto.queue.clear();
        let quest = auto.current.take()?;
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

    fn quest_step(&mut self, now: u64) -> Option<Effect> {
        let auto = &mut self.state.xpire_auto;
        if auto.current.is_none() {
            let ready = auto.queue.iter().position(|quest| {
                quest.expires_ms > now + MINUTE
                    && auto
                        .skip_until
                        .get(&quest.id)
                        .is_none_or(|until| *until <= now)
                    && (quest.enrolled || auto.blocked_until_ms <= now)
            });
            match ready {
                Some(index) => {
                    let mut quest = auto.queue.remove(index);
                    if quest.kind == Kind::Achievement {
                        // Not enrolled, not run: left for Discord
                        // itself, and rested so the status can say so.
                        auto.current = Some(quest);
                        let name = self.current_quest_name();
                        self.quest_done(
                            now,
                            ENROLL_FAIL_REST,
                            format!("{name} can't be run automatically. Do it in Discord."),
                        );
                        return None;
                    }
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
                    auto.quest_status = quest.status();
                    auto.current = Some(quest);
                }
                None => {
                    if auto.blocked_until_ms > now && auto.queue.iter().any(|quest| !quest.enrolled)
                    {
                        auto.quest_status =
                            "Discord is holding new quest enrollments for a while.".into();
                    }
                    if now >= auto.next_fetch_ms {
                        auto.quest_status = "Looking for quests.".into();
                        return Some(auto.request(
                            now,
                            Pending::Fetch,
                            "GET",
                            "/quests/@me".into(),
                            None,
                            false,
                        ));
                    }
                    return None;
                }
            }
        }
        let quest = auto.current.as_mut()?;
        if quest.expires_ms <= now {
            let name = quest.name.clone();
            auto.current = None;
            auto.quest_status = format!("{name} expired before it finished.");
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
                auto.quest_status = format!("Accepting {}.", quest.name);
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
                    // Achievement quests are skipped where they are
                    // picked up, so one never reaches here.
                    Kind::Achievement => None,
                }
            }
        }
    }

    /// A quest is done, failed, or left alone: rest it and move on.
    fn quest_done(&mut self, now: u64, rest: u64, status: String) {
        let auto = &mut self.state.xpire_auto;
        if let Some(quest) = auto.current.take() {
            auto.skip_until.insert(quest.id, now + rest);
        }
        auto.quest_status = status;
        if auto.queue.is_empty() {
            auto.next_fetch_ms = now + REFETCH + auto.jitter(now, 0, 5 * MINUTE);
        }
    }

    fn quest_complete(&mut self, now: u64) {
        let name = self
            .state
            .xpire_auto
            .current
            .as_ref()
            .map(|quest| quest.name.clone())
            .unwrap_or_default();
        self.state.xpire_auto.claimable += 1;
        self.quest_done(
            now,
            DONE_REST,
            format!("{name} is complete. Claim the reward in Discord."),
        );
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
            if now < auto.badge_next_ms {
                return None;
            }
            if !auto.games_ready {
                auto.badge_status = "Looking for games.".into();
                return Some(auto.send(now, Pending::Games, XpireAutoStep::Games));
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
            auto.badge_status = format!("Starting {}.", game.name);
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
        let Some((expected, pending, _)) = auto.in_flight.take() else {
            return Vec::new();
        };
        if expected != seq {
            return Vec::new();
        }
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
                if !self.quest_on() {
                    return Vec::new();
                }
                match (ok, parse_discovery(&body, now)) {
                    (true, Some(found)) => {
                        let auto = &mut self.state.xpire_auto;
                        auto.blocked_until_ms = found.blocked_until_ms;
                        auto.claimable = found.claimable;
                        auto.queue = found.quests;
                        auto.next_fetch_ms = now + REFETCH + auto.jitter(now, 0, 5 * MINUTE);
                        if auto.queue.is_empty() {
                            auto.quest_status = if auto.claimable > 0 {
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
                        auto.quest_status =
                            "Discord didn't give the quest list. Trying again later.".into();
                    }
                }
                self.xpire_auto_tick(now)
            }
            Pending::Enroll => {
                if ok {
                    let auto = &mut self.state.xpire_auto;
                    let video_wait = auto.jitter(now, 6 * SECOND, 8 * SECOND);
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
                        quest.next_ms = match quest.kind {
                            Kind::Video => now + video_wait,
                            _ => now,
                        };
                        auto.quest_status = quest.status();
                    }
                    return self.xpire_auto_tick(now);
                }
                let rest = match status {
                    Some(_) => retry.unwrap_or(0).max(ENROLL_FAIL_REST),
                    None => OFFLINE_REST,
                };
                let name = self.current_quest_name();
                self.quest_done(
                    now,
                    rest,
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
                    quest.next_ms = now;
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
                        format!("{name} stopped answering. Leaving it for now."),
                    );
                    return self.xpire_auto_tick(now);
                }
                let auto = &mut self.state.xpire_auto;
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
                    auto.quest_status = quest.status();
                }
                self.xpire_auto_tick(now)
            }
            Pending::Terminal => Vec::new(),
            Pending::Games => {
                let auto = &mut self.state.xpire_auto;
                let games = if ok { parse_games(&body) } else { Vec::new() };
                if games.len() >= 20 {
                    auto.games = games;
                    auto.games_ready = true;
                    auto.badge_next_ms = now;
                } else {
                    auto.badge_next_ms = now + RUN_FAIL_REST;
                    auto.badge_status =
                        "Discord didn't give the games list. Trying again later.".into();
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
            Pending::ActivityOpen | Pending::ActivityBeat => {
                let auto = &mut self.state.xpire_auto;
                if let Some(badge) = &mut auto.badge {
                    if ok && let Some(token) = body["token"].as_str() {
                        badge.activity_token = Some(token.to_owned());
                    }
                    badge.last_activity_ms = now;
                    badge.next_activity_ms = now + BADGE_ACTIVITY;
                    if badge.stop_stage == 0 {
                        auto.badge_status = format!("Showing {}.", badge.game.name);
                    }
                }
                self.xpire_auto_tick(now)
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
                        badge.stop_stage = 2;
                        auto.badge_status = "Discord stopped taking game reports. Resting.".into();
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
                if badge_on {
                    auto.badge_status = "Resting between games.".into();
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
        "distributor": badge.game.distributor,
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
    quests.sort_by_key(|quest| quest.expires_ms);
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

/// The compact games list the Discord side filtered down.
fn parse_games(body: &Value) -> Vec<Game> {
    let Some(list) = body.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|game| {
            Some(Game {
                id: game["id"].as_str()?.to_owned(),
                name: game["name"].as_str()?.to_owned(),
                exe: game["exe"].as_str()?.to_owned(),
                distributor: game["distributor"].as_str()?.to_owned(),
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
        assert_eq!(effects.len(), 1, "discovery goes out");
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
        assert_eq!(effects.len(), 1, "enroll follows");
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
        assert_eq!(effects.len(), 1, "first heartbeat is immediate");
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
        // Switch off: one terminal heartbeat, then nothing.
        app.state.xpire2.risk_quest_auto = false;
        let effects = app.xpire_auto_tick(now + 40 * SECOND);
        assert_eq!(effects.len(), 1);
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
    }
    #[test]
    fn achievement_quests_are_skipped_without_enrolling() {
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
        // No enroll goes out; the status says to do it in Discord.
        assert!(effects.is_empty());
        assert!(app.state.xpire_auto.current.is_none());
        assert!(app.state.xpire_auto.quest_status.contains("can't be run"));
    }
}
