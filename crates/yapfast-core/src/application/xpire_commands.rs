//! xpire's inline commands, typed in the composer and run locally.
//!
//! A defined name (`/mimic`, `/secret`, …) or the `/x` namespace is
//! intercepted before anything is sent: it never reaches a backend,
//! never shows typing, and is never kept as a draft, so a passphrase
//! typed into `/secret pass:…` stays on this device. Feedback is the
//! notice strip. The feature a command switches is the real one: a
//! mimic target added here copies messages exactly as the Settings
//! switch does, through the same queue and the same send.
//!
//! An unknown bare `/foo` is not xpire's: it is left to apps' and
//! plugins' commands, and to being sent as text where none claims
//! it. An unknown `/x foo` is an error notice and is never posted:
//! the namespace fails closed. So does a near miss of a defined
//! name — a close typo, a punctuation variant, a leading space,
//! `//name`, `/ name`, `@silent /name` — because a typo'd
//! `/secret pass:…` posted as text would give the passphrase away.
//! Only the exact form runs; a near miss is a local error.

use super::*;

/// Every command, canonical name first, then its other names.
const NAMES: &[(&str, &[&str])] = &[
    ("mimic", &[]),
    ("react", &["autoreact", "auto-react"]),
    ("ghost", &[]),
    ("typing", &[]),
    ("follow", &[]),
    ("fake", &[]),
    ("faketype", &["fake-type", "faketyping"]),
    ("keepdeleted", &["keep-deleted"]),
    ("secret", &[]),
    ("schedule", &["scheduled"]),
    ("remind", &["reminder"]),
    ("quests", &["quest"]),
    ("badges", &["badge"]),
    ("hidewords", &["hide-words"]),
    ("bulkdelete", &["bulk-delete"]),
    ("risk", &[]),
    ("tools", &[]),
    ("status", &[]),
    ("help", &[]),
    ("xpire", &[]),
];

fn canonical(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    NAMES
        .iter()
        .find(|(canonical, aliases)| *canonical == name || aliases.contains(&name.as_str()))
        .map(|(canonical, _)| *canonical)
}

/// What a draft is, as a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
    /// A defined command and everything after its name.
    Known { name: &'static str, args: String },
    /// `/x` with a name xpire doesn't define. Never posted.
    UnknownX(String),
    /// Close to a defined name but not its exact form: a typo, a
    /// punctuation variant, or a defined name behind leading
    /// whitespace, extra slashes, or `@silent`. Never posted and
    /// never run; the notice names the command it looks like.
    NearMiss { typed: String, name: &'static str },
    /// Not xpire's: an unknown bare `/foo`, or ordinary text.
    NotCommand,
}

/// Splits `/name rest`, also `/name:rest` and `/name=rest`, into the
/// name as typed and the rest. `None` where the text isn't slash-led
/// or the name has characters a command name can't.
fn split_slash(text: &str) -> Option<(String, String)> {
    let text = text.strip_prefix('/')?;
    let end = text
        .find(|c: char| c.is_whitespace() || c == ':' || c == '=')
        .unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let rest = rest
        .strip_prefix([':', '='])
        .unwrap_or(rest)
        .trim_start()
        .to_owned();
    Some((name.to_owned(), rest))
}

pub fn parse_command(text: &str) -> Parsed {
    let text = text.trim_end();
    match parse_exact(text) {
        Parsed::NotCommand => near_miss(text).unwrap_or(Parsed::NotCommand),
        parsed => parsed,
    }
}

/// The exact forms only: `/name`, `/x name`, `/xpire name`, at the
/// very start of the draft.
fn parse_exact(text: &str) -> Parsed {
    let Some((name, rest)) = split_slash(text) else {
        return Parsed::NotCommand;
    };
    if name.eq_ignore_ascii_case("x") {
        if rest.is_empty() {
            return Parsed::Known {
                name: "help",
                args: String::new(),
            };
        }
        let Some((inner, args)) = split_slash(&format!("/{rest}")) else {
            return Parsed::UnknownX(rest);
        };
        return match canonical(&inner) {
            Some(name) => Parsed::Known { name, args },
            None => Parsed::UnknownX(inner),
        };
    }
    match canonical(&name) {
        // `/xpire mimic on` is `/mimic on`; `/xpire` alone lists.
        Some("xpire") if !rest.is_empty() => {
            let Some((inner, args)) = split_slash(&format!("/{rest}")) else {
                return Parsed::UnknownX(rest);
            };
            match canonical(&inner) {
                Some(name) if name != "xpire" => Parsed::Known { name, args },
                _ => Parsed::UnknownX(inner),
            }
        }
        Some(name) => Parsed::Known { name, args: rest },
        None => Parsed::NotCommand,
    }
}

/// Invisible characters that can sit before a slash without the
/// eye seeing them.
fn invisible(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{feff}')
}

/// The draft with the wrappers a command can hide behind taken
/// off: leading whitespace, `@silent`, extra slashes, whitespace
/// after the slash. What is left is the name and its arguments,
/// without the slash. `None` where no slash leads at all; the
/// flag says whether any wrapper was there, which is what makes
/// an otherwise exact name a near miss instead of a command.
fn unwrapped(text: &str) -> Option<(&str, bool)> {
    let mut rest = text;
    let mut wrapped = false;
    loop {
        let stripped = rest.trim_start_matches(invisible);
        wrapped |= stripped.len() != rest.len();
        rest = stripped;
        // Discord's silent prefix, which the send path strips:
        // `@silent /secret …` would post the command silently.
        let silent = rest
            .get(..7)
            .is_some_and(|head| head.eq_ignore_ascii_case("@silent"))
            && rest[7..].chars().next().is_none_or(invisible);
        if !silent {
            break;
        }
        wrapped = true;
        rest = &rest[7..];
    }
    let slashes = rest.chars().take_while(|c| *c == '/').count();
    if slashes == 0 {
        return None;
    }
    wrapped |= slashes > 1;
    rest = &rest[slashes..];
    let stripped = rest.trim_start_matches(invisible);
    wrapped |= stripped.len() != rest.len();
    Some((stripped, wrapped))
}

/// A draft that looks like an attempt at a defined command but is
/// not its exact form. It stays local with an error, so a
/// passphrase or a target in it is never posted; an unknown bare
/// name behind the same wrappers (` /foo`, `//shrug`) is still
/// ordinary text.
fn near_miss(text: &str) -> Option<Parsed> {
    let (inner, wrapped) = unwrapped(text)?;
    // A namespaced form behind a wrapper: `//x mimic on`,
    // `@silent /xpire secret off`. The namespace already fails
    // closed on its own, so an unknown inner name keeps that.
    match parse_exact(&format!("/{inner}")) {
        Parsed::Known { name, .. } if wrapped => {
            let typed = inner
                .split(|c: char| c.is_whitespace() || c == ':' || c == '=')
                .next()
                .unwrap_or_default()
                .to_owned();
            return Some(Parsed::NearMiss { typed, name });
        }
        Parsed::UnknownX(name) if wrapped => return Some(Parsed::UnknownX(name)),
        _ => {}
    }
    let end = inner
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(inner.len());
    let (typed, rest) = inner.split_at(end);
    if typed.is_empty() {
        return None;
    }
    // Punctuation straight after the name: `/secret!`, `/mimic.`
    // The separators `/secret:pass:…` and `/secret=…` are exact
    // forms and never reach here.
    let punct = rest
        .chars()
        .next()
        .is_some_and(|c| !c.is_whitespace() && c != ':' && c != '=');
    let args = rest.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let has_args = !args.is_empty();
    if let Some(name) = canonical(typed) {
        // Exact behind a wrapper, or with punctuation after it.
        // The bare exact form was handled before this.
        return (wrapped || punct).then(|| Parsed::NearMiss {
            typed: typed.to_owned(),
            name,
        });
    }
    if typed.eq_ignore_ascii_case("x") {
        // `/x! mimic on` and its kin.
        return (wrapped || punct).then(|| Parsed::NearMiss {
            typed: typed.to_owned(),
            name: "help",
        });
    }
    close_name(typed, has_args).map(|name| Parsed::NearMiss {
        typed: typed.to_owned(),
        name,
    })
}

/// Bare words a letter away from a defined name that are ordinary
/// slash text, not typos: `/guest`, `/hell`, `/tool`. With
/// arguments after them they fail closed like any near miss,
/// since a typo'd command usually carries its argument.
const BARE_WORDS: &[&str] = &[
    "guest", "statue", "reach", "fellow", "tying", "hell", "host", "tool", "disk", "heap", "held",
    "cake", "take", "make", "lake", "face", "fate",
];

/// The defined name `typed` is a close typo of, if any: one edit
/// (a letter wrong, missing, extra, or swapped with its
/// neighbour) for most names, two for the long ones. The short
/// names (`fake`, `risk`, `help`) only count with arguments or
/// at their full length, so a name still being typed (`/fak`)
/// and bare words a letter away (`/cake`) stay sendable. A name
/// run into its verb (`/secretpass:…`, `/mimic-add:@sam`) counts
/// too, where the same run into an ordinary word (`/secretary`,
/// `/follow-up`) does not.
fn close_name(typed: &str, has_args: bool) -> Option<&'static str> {
    let typed = typed.to_ascii_lowercase();
    if !has_args && BARE_WORDS.contains(&typed.as_str()) {
        return None;
    }
    const VERBS: &[&str] = &[
        "pass",
        "passphrase",
        "on",
        "off",
        "add",
        "remove",
        "clear",
        "arm",
        "confirm",
        "cancel",
        "status",
        "list",
        "toggle",
        "set",
        "send",
    ];
    let mut best: Option<(usize, &'static str)> = None;
    for (canonical, aliases) in NAMES {
        for candidate in std::iter::once(*canonical).chain(aliases.iter().copied()) {
            let run_in = typed
                .strip_prefix(candidate)
                .map(|tail| tail.trim_start_matches(['-', '_']))
                .is_some_and(|tail| VERBS.contains(&tail));
            let limit = if candidate.len() >= 8 {
                2
            } else if candidate.len() >= 5 || has_args || typed.len() == candidate.len() {
                1
            } else {
                0
            };
            let edits = if run_in {
                0
            } else if limit > 0 {
                edit_distance(&typed, candidate)
            } else {
                usize::MAX
            };
            if edits <= limit && best.is_none_or(|(kept, _)| edits < kept) {
                best = Some((edits, canonical));
            }
        }
    }
    best.map(|(_, name)| name)
}

/// Edits between two names, a swapped pair of neighbours counting
/// as one: `secert` is one edit from `secret`, not two.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut rows: Vec<Vec<usize>> = (0..=a.len())
        .map(|i| (0..=b.len()).map(|j| if i == 0 { j } else { i }).collect())
        .collect();
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let swap = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            rows[i][j] = (rows[i - 1][j] + 1)
                .min(rows[i][j - 1] + 1)
                .min(rows[i - 1][j - 1] + swap);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                rows[i][j] = rows[i][j].min(rows[i - 2][j - 2] + 1);
            }
        }
    }
    rows[a.len()][b.len()]
}

/// Whether this draft is xpire's to run rather than a message: a
/// defined name, anything in the `/x` namespace, or a near miss
/// of either. All three stay local: no typing, no saved draft,
/// no draft file.
pub fn is_command_draft(text: &str) -> bool {
    !matches!(parse_command(text), Parsed::NotCommand)
}

/// Whether this draft is on its way to a defined name: `/secre`
/// while `/secret` is being typed, or the same inside `/x` or
/// `/xpire`, or behind a wrapper (` /secre`, `@silent /secre`).
/// Nothing has been typed after the name yet, so it holds no
/// argument; it is kept local like a command draft, so typing
/// the name itself never shows as typing or a saved draft.
pub fn is_command_prefix(text: &str) -> bool {
    let Some((name, _)) = unwrapped(text.trim_end()) else {
        return false;
    };
    let name = match name.split_once(char::is_whitespace) {
        // `/x secre` and `/xpire secre`: the inner name is the one
        // being typed. Any other space means arguments have begun.
        Some((outer, inner))
            if (outer.eq_ignore_ascii_case("x") || outer.eq_ignore_ascii_case("xpire"))
                && !inner.contains(char::is_whitespace) =>
        {
            inner
        }
        Some(_) => return false,
        None => name,
    };
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && NAMES.iter().any(|(canonical, aliases)| {
            canonical.starts_with(&lower) || aliases.iter().any(|alias| alias.starts_with(&lower))
        })
        && canonical(name).is_none()
}

fn parse_bool(word: &str) -> Option<bool> {
    match word.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "yes" | "enable" | "enabled" => Some(true),
        "off" | "false" | "0" | "no" | "disable" | "disabled" => Some(false),
        _ => None,
    }
}

/// The first verb of `args` and what follows it: `add:@sam`,
/// `add @sam` and `add=@sam` all give (`add`, `@sam`), and a value
/// with spaces (`add:John Smith`) stays whole.
fn split_verb(args: &str) -> (String, String) {
    let args = args.trim();
    let end = args
        .find(|c: char| c.is_whitespace() || c == ':' || c == '=')
        .unwrap_or(args.len());
    let (verb, rest) = args.split_at(end);
    let rest = rest
        .strip_prefix([':', '='])
        .unwrap_or(rest)
        .trim_start()
        .to_owned();
    (verb.to_ascii_lowercase(), rest)
}

/// What `args` asks of a switch: `None` for a bare command or
/// `status` (which only reports), `Some(Ok(on))` for an explicit
/// value in any of its forms, `Some(Err)` for anything else. A bare
/// `toggle` is an error, never a flip.
fn switch_arg(args: &str) -> Option<Result<bool, String>> {
    let args = args.trim();
    if args.is_empty() {
        return None;
    }
    if let Some(on) = parse_bool(args) {
        return Some(Ok(on));
    }
    let (verb, rest) = split_verb(args);
    match verb.as_str() {
        "status" if rest.is_empty() => None,
        "toggle" | "set" => match parse_bool(&rest) {
            Some(on) => Some(Ok(on)),
            None => Some(Err("say toggle:on or toggle:off".into())),
        },
        _ => Some(Err(format!("unknown argument \"{verb}\""))),
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// One line of syntax per command, for `/help <name>` and errors.
fn syntax(name: &str) -> &'static str {
    match name {
        "mimic" => {
            "/mimic [status] · /mimic on|off · /mimic add:@user|add:<id>|add <name> · /mimic remove:<who> · /mimic list|clear"
        }
        "react" => "/react [status] · /react on|off (auto react)",
        "ghost" => "/ghost [status] · /ghost on|off (ghost messages)",
        "typing" => "/typing [status] · /typing on|off (typing spoofer)",
        "follow" => {
            "/follow [status] · /follow on|off · /follow target:@user|target:<id> · /follow clear"
        }
        "fake" => "/fake [status] · /fake on|off · /fake clear (fake suite)",
        "faketype" => "/faketype [status] · /faketype send (one fake typing notice)",
        "keepdeleted" => "/keepdeleted [status] · /keepdeleted on|off",
        "secret" => {
            "/secret [status] · /secret on|off · /secret pass:<passphrase> · /secret pass clear"
        }
        "schedule" => "/schedule [list] · /schedule cancel:<id>",
        "remind" => "/remind <minutes>[m|h] [words] · /remind status|cancel",
        "quests" => "/quests [status] · /quests on|off",
        "badges" => "/badges [status] · /badges on|off",
        "hidewords" => {
            "/hidewords [list] · /hidewords on|off · /hidewords add:<word> · /hidewords remove:<word> · /hidewords clear"
        }
        "bulkdelete" => {
            "/bulkdelete [status] · /bulkdelete on|off · /bulkdelete arm [count] then /bulkdelete confirm · /bulkdelete cancel"
        }
        "risk" => "/risk [status] · /risk on|off (the account-risk master switch)",
        "tools" => "/tools [status] · /tools on|off · /tools list (composer tools)",
        "status" => "/status (what xpire has on)",
        _ => "/help [command] · /xpire [command] · /x <command> …",
    }
}

fn help_text(only: Option<&str>) -> String {
    if let Some(name) = only {
        return syntax(name).to_owned();
    }
    let mut out = String::from(
        "xpire commands run locally and are never posted. /x <command> works too; an unknown bare /name is left to apps and plugins.\n",
    );
    for (name, _) in NAMES {
        out.push_str(syntax(name));
        out.push('\n');
    }
    out.trim_end().to_owned()
}

impl Application {
    /// The draft in `room` is xpire's command: run it, clear the
    /// composer, and say what happened in the notice. `None` where
    /// the draft isn't xpire's, so sending goes on as usual. Called
    /// at the top of `send_in`, before `can_send_in`: a command
    /// works in a room this account can't post in, and while secret
    /// messages block ordinary sends.
    pub(super) fn xpire_command_in(&mut self, room: &str) -> Option<Vec<Effect>> {
        let draft = self.state.drafts.get(room)?.clone();
        let parsed = parse_command(&draft);
        if matches!(parsed, Parsed::NotCommand) {
            return None;
        }
        // The command leaves the composer. No draft file, and
        // whatever draft or typing an earlier text left behind is
        // cleared: nothing about the command is told to anyone, and
        // no stale draft of what came before it stays saved either.
        self.state.drafts.remove(room);
        // A staged reply or files belong to the message the
        // command replaced: they go with it, so they neither ride
        // along with the command nor attach to the next message.
        self.state.compose.remove(room);
        self.state.staged.remove(room);
        self.state.close_slash_picker();
        self.state.mention_query = None;
        self.xpire2_persist_drafts();
        let mut effects = if self.state.preview {
            Vec::new()
        } else {
            vec![
                Effect::Backend(Command::Typing {
                    room: room.to_owned(),
                    typing: false,
                    force: false,
                }),
                Effect::Backend(Command::SaveDraft {
                    room: room.to_owned(),
                    body: String::new(),
                }),
            ]
        };
        effects.extend(match parsed {
            Parsed::UnknownX(name) => {
                self.state.notice = Some(format!(
                    "xpire has no /x {name} command, so nothing was posted. /help lists them."
                ));
                vec![]
            }
            Parsed::Known { name, args } => self.run_xpire_command(room, name, &args),
            Parsed::NearMiss { name, .. } => {
                // The typed text is never echoed: it may hold a
                // passphrase. Only the command it looks like.
                self.state.notice = Some(format!(
                    "That looks like /{name} but isn't its exact form, so nothing was posted. Type /{name} at the very start to run it."
                ));
                vec![]
            }
            Parsed::NotCommand => unreachable!(),
        });
        Some(effects)
    }

    fn notice(&mut self, text: String) -> Vec<Effect> {
        self.state.notice = Some(text);
        vec![]
    }

    fn command_error(&mut self, name: &str, why: &str) -> Vec<Effect> {
        self.notice(format!("{why}. Nothing was posted. {}", syntax(name)))
    }

    /// Clone-mutate the settings through `xpire2_settings`, so every
    /// side effect a Settings change has (queues cleared, arrivals
    /// seeded, automation ticked) happens here too, then hand the
    /// result to the window to write back to its preferences. Only
    /// a change that actually changed something writes back.
    fn command_settings(
        &mut self,
        mutate: impl FnOnce(&mut Xpire2, &mut bool, &mut bool),
    ) -> Vec<Effect> {
        let mut settings = self.state.xpire2.clone();
        let mut keep_deleted = self.state.xpire_keep_deleted;
        let mut fake_suite = self.state.xpire_fake_suite;
        mutate(&mut settings, &mut keep_deleted, &mut fake_suite);
        if settings == self.state.xpire2
            && keep_deleted == self.state.xpire_keep_deleted
            && fake_suite == self.state.xpire_fake_suite
        {
            return vec![];
        }
        let mut effects = self.xpire2_settings(settings);
        self.state.xpire_keep_deleted = keep_deleted;
        if fake_suite != self.state.xpire_fake_suite {
            self.state.xpire_fake_suite = fake_suite;
            // As the Settings switch does: fakes made under the old
            // setting go, whichever way it flipped.
            effects.extend(self.xpire_fake(FakeAct::Clear, None));
        }
        effects.push(Effect::XpireSettings(Box::new(XpireSettings {
            settings: self.state.xpire2.clone(),
            keep_deleted: self.state.xpire_keep_deleted,
            fake_suite: self.state.xpire_fake_suite,
            quest_rest: None,
        })));
        effects
    }

    /// A risk switch's status line: its own switch, and whether the
    /// master leaves it inert.
    fn risk_status(&self, label: &str, on: bool, extra: &str) -> String {
        let master = self.state.xpire2.risk_master;
        let inert = if on && !master {
            " (inert: /risk is off)"
        } else {
            ""
        };
        format!("{label} is {}{inert}.{extra}", on_off(on))
    }

    /// Set one risk switch (never the master) from `args`, or report
    /// it. `get` reads it back for the status line.
    fn risk_switch(
        &mut self,
        name: &str,
        label: &str,
        args: &str,
        get: fn(&Xpire2) -> bool,
        set: fn(&mut Xpire2, bool),
        extra: &str,
    ) -> Vec<Effect> {
        match switch_arg(args) {
            None => {
                let text = self.risk_status(label, get(&self.state.xpire2), extra);
                self.notice(text)
            }
            Some(Ok(on)) => {
                let effects = self.command_settings(|settings, _, _| set(settings, on));
                let text = self.risk_status(label, get(&self.state.xpire2), extra);
                self.state.notice = Some(text);
                effects
            }
            Some(Err(why)) => self.command_error(name, &why),
        }
    }

    /// Who `raw` names in `room`, as the id to store: a `<@id>`
    /// mention, a raw id, or an exact name or username among the
    /// room's mention candidates. Unknown and ambiguous are errors,
    /// never a guess.
    fn resolve_user(&self, room: &str, raw: &str) -> Result<String, String> {
        let raw = raw.trim();
        let mention = raw
            .strip_prefix("<@")
            .and_then(|rest| rest.strip_suffix('>'))
            .map(|id| id.trim_start_matches('!'));
        let bare = mention.unwrap_or(raw);
        let bare = bare.strip_prefix("discord:").unwrap_or(bare);
        if !bare.is_empty() && bare.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(bare.to_owned());
        }
        let name = raw.trim_start_matches('@').trim();
        if name.is_empty() {
            return Err("name who: @mention, a user id, or an exact name".into());
        }
        let mut found: Vec<String> = Vec::new();
        for candidate in self.state.mention_candidates_in(room) {
            if candidate.group || candidate.channel {
                continue;
            }
            if candidate.name.eq_ignore_ascii_case(name)
                || candidate
                    .username
                    .as_deref()
                    .is_some_and(|username| username.eq_ignore_ascii_case(name))
            {
                let id = candidate_id(&candidate.mention).unwrap_or(candidate.name.clone());
                if !found.contains(&id) {
                    found.push(id);
                }
            }
        }
        match found.len() {
            1 => Ok(found.remove(0)),
            0 => Err(format!("no one here is exactly \"{name}\"")),
            _ => Err(format!(
                "\"{name}\" names {} people here; use @mention or the user id",
                found.len()
            )),
        }
    }

    fn run_xpire_command(&mut self, room: &str, name: &'static str, args: &str) -> Vec<Effect> {
        match name {
            "help" | "xpire" => {
                let only = args.trim();
                if only.is_empty() {
                    let text = help_text(None);
                    self.notice(text)
                } else {
                    match canonical(only.trim_start_matches('/')) {
                        Some(name) => {
                            let text = help_text(Some(name));
                            self.notice(text)
                        }
                        None => {
                            self.command_error("help", &format!("xpire has no \"{only}\" command"))
                        }
                    }
                }
            }
            "status" => {
                if args.trim().is_empty() || args.trim().eq_ignore_ascii_case("status") {
                    let text = self.xpire_status_text();
                    self.notice(text)
                } else {
                    self.command_error(name, "unknown argument")
                }
            }
            "risk" => match switch_arg(args) {
                None => {
                    let on = self.state.xpire2.risk_master;
                    self.notice(format!(
                        "Account-risk features are {}. Only /risk on|off changes that.",
                        on_off(on)
                    ))
                }
                Some(Ok(on)) => {
                    let effects = self.command_settings(|settings, _, _| settings.risk_master = on);
                    self.state.notice = Some(format!(
                        "Account-risk features are {}.",
                        on_off(self.state.xpire2.risk_master)
                    ));
                    effects
                }
                Some(Err(why)) => self.command_error(name, &why),
            },
            "mimic" => self.command_mimic(room, args),
            "react" => self.risk_switch(
                name,
                "Auto react",
                args,
                |xp| xp.risk_auto_react,
                |xp, on| xp.risk_auto_react = on,
                "",
            ),
            "ghost" => self.risk_switch(
                name,
                "Ghost messages",
                args,
                |xp| xp.risk_ghost_messages,
                |xp, on| xp.risk_ghost_messages = on,
                "",
            ),
            "typing" => self.risk_switch(
                name,
                "Typing spoofer",
                args,
                |xp| xp.risk_typing_spoofer,
                |xp, on| xp.risk_typing_spoofer = on,
                "",
            ),
            "quests" => {
                let extra = format!(" {}", self.state.xpire_auto.quest_status);
                self.risk_switch(
                    name,
                    "Auto quests",
                    args,
                    |xp| xp.risk_quest_auto,
                    |xp, on| xp.risk_quest_auto = on,
                    &extra,
                )
            }
            "badges" => {
                let extra = format!(" {}", self.state.xpire_auto.badge_status);
                self.risk_switch(
                    name,
                    "Auto badges",
                    args,
                    |xp| xp.risk_badge_auto,
                    |xp, on| xp.risk_badge_auto = on,
                    &extra,
                )
            }
            "follow" => self.command_follow(room, args),
            "fake" => {
                let (verb, rest) = split_verb(args);
                if verb == "clear" && rest.is_empty() {
                    let effects = self.xpire_fake(FakeAct::Clear, None);
                    self.state.notice = Some("Fake rows and edits cleared.".into());
                    effects
                } else {
                    match switch_arg(args) {
                        None => self.notice(format!(
                            "Fake suite is {}.",
                            on_off(self.state.xpire_fake_suite)
                        )),
                        Some(Ok(on)) => {
                            let effects = self.command_settings(|_, _, fake| *fake = on);
                            self.state.notice = Some(format!(
                                "Fake suite is {}.",
                                on_off(self.state.xpire_fake_suite)
                            ));
                            effects
                        }
                        Some(Err(why)) => self.command_error(name, &why),
                    }
                }
            }
            "faketype" => {
                let (verb, rest) = split_verb(args);
                match verb.as_str() {
                    "" | "status" if rest.is_empty() => self.notice(format!(
                        "Fake suite is {}; /faketype send sends one typing notice others see.",
                        on_off(self.state.xpire_fake_suite)
                    )),
                    "send" | "now" if rest.is_empty() => {
                        if !self.state.xpire_fake_suite {
                            return self.notice(
                                "Fake suite is off, so no typing notice was sent. /fake on first."
                                    .into(),
                            );
                        }
                        // In the room it was typed in, beside or open.
                        let effects = if self.state.selected.as_deref() == Some(room) {
                            self.xpire_fake(FakeAct::Typing, None)
                        } else {
                            vec![Effect::Backend(crate::chat::Command::Typing {
                                room: room.to_owned(),
                                typing: true,
                                force: true,
                            })]
                        };
                        self.state.notice =
                            Some("Fake typing sent; it shows for about ten seconds.".into());
                        effects
                    }
                    _ => self.command_error(name, "unknown argument"),
                }
            }
            "keepdeleted" => match switch_arg(args) {
                None => self.notice(format!(
                    "Keep deleted is {}.",
                    on_off(self.state.xpire_keep_deleted)
                )),
                Some(Ok(on)) => {
                    let effects = self.command_settings(|_, keep, _| *keep = on);
                    self.state.notice = Some(format!(
                        "Keep deleted is {}.",
                        on_off(self.state.xpire_keep_deleted)
                    ));
                    effects
                }
                Some(Err(why)) => self.command_error(name, &why),
            },
            "secret" => self.command_secret(args),
            "schedule" => self.command_schedule(args),
            "remind" => self.command_remind(args),
            "hidewords" => self.command_hidewords(args),
            "bulkdelete" => self.command_bulkdelete(room, args),
            "tools" => {
                let (verb, rest) = split_verb(args);
                if verb == "list" && rest.is_empty() {
                    self.notice(format!(
                        "Composer tools are {}. With them on, a message that is =2+3, /ts, /b64e text, /b64d text, /roll 2d6 or /convert 5 km mi is sent as its answer.",
                        on_off(self.state.xpire2.composer_tools)
                    ))
                } else {
                    match switch_arg(args) {
                        None => self.notice(format!(
                            "Composer tools are {}.",
                            on_off(self.state.xpire2.composer_tools)
                        )),
                        Some(Ok(on)) => {
                            let effects = self
                                .command_settings(|settings, _, _| settings.composer_tools = on);
                            self.state.notice = Some(format!(
                                "Composer tools are {}.",
                                on_off(self.state.xpire2.composer_tools)
                            ));
                            effects
                        }
                        Some(Err(why)) => self.command_error(name, &why),
                    }
                }
            }
            _ => self.command_error(name, "unknown command"),
        }
    }

    fn command_mimic(&mut self, room: &str, args: &str) -> Vec<Effect> {
        let (verb, rest) = split_verb(args);
        let targets = self.state.xpire2.mimic_users.clone();
        let list = if targets.is_empty() {
            "no targets".to_owned()
        } else {
            format!("targets: {}", targets.join(", "))
        };
        match verb.as_str() {
            "" | "status" if rest.is_empty() => {
                let text =
                    self.risk_status("Mimic", self.state.xpire2.risk_mimic, &format!(" {list}"));
                self.notice(text)
            }
            "list" if rest.is_empty() => self.notice(format!("Mimic {list}.")),
            "clear" if rest.is_empty() => {
                let effects = self.command_settings(|settings, _, _| settings.mimic_users.clear());
                self.state.notice = Some("Mimic targets cleared.".into());
                effects
            }
            "add" => {
                if rest.is_empty() {
                    return self.command_error("mimic", "add who");
                }
                // One target, or several ids/mentions comma or space
                // separated; a name with spaces stays one target.
                let parts: Vec<&str> = if rest.contains(',') {
                    rest.split(',')
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                        .collect()
                } else if rest.split_whitespace().count() > 1
                    && rest.split_whitespace().all(|part| {
                        part.starts_with('@')
                            || part.starts_with("<@")
                            || part.bytes().all(|byte| byte.is_ascii_digit())
                    })
                {
                    rest.split_whitespace().collect()
                } else {
                    vec![rest.as_str()]
                };
                let mut ids: Vec<String> = Vec::new();
                for part in parts {
                    match self.resolve_user(room, part) {
                        Ok(id) => {
                            if !ids.contains(&id) {
                                ids.push(id);
                            }
                        }
                        Err(why) => return self.command_error("mimic", &why),
                    }
                }
                let fresh: Vec<String> = ids
                    .iter()
                    .filter(|id| !targets.contains(id))
                    .cloned()
                    .collect();
                if fresh.is_empty() {
                    return self.notice(format!("Mimic already copies {}.", ids.join(", ")));
                }
                if targets.len() + fresh.len() > 20 {
                    return self.command_error("mimic", "mimic copies at most 20 targets");
                }
                let effects = self.command_settings(|settings, _, _| {
                    settings.mimic_users.extend(fresh.iter().cloned());
                });
                let inert = if self.state.xpire2.risk_master && self.state.xpire2.risk_mimic {
                    ""
                } else {
                    " Mimic is off or inert until /risk on and /mimic on."
                };
                self.state.notice = Some(format!("Mimic now copies {}.{inert}", fresh.join(", ")));
                effects
            }
            "remove" | "rm" | "del" => {
                if rest.is_empty() {
                    return self.command_error("mimic", "remove who");
                }
                // A stored target goes by its stored form even where
                // the room can't resolve it any more.
                let stored = targets
                    .iter()
                    .find(|target| {
                        *target == &rest
                            || target.eq_ignore_ascii_case(rest.trim_start_matches('@'))
                    })
                    .cloned();
                let id = match stored {
                    Some(id) => Ok(id),
                    None => self.resolve_user(room, &rest),
                };
                match id {
                    Ok(id) if targets.contains(&id) => {
                        let effects = self.command_settings(|settings, _, _| {
                            settings.mimic_users.retain(|target| target != &id);
                        });
                        self.state.notice = Some(format!("Mimic no longer copies {id}."));
                        effects
                    }
                    Ok(id) => self.notice(format!("Mimic wasn't copying {id}.")),
                    Err(why) => self.command_error("mimic", &why),
                }
            }
            _ => self.risk_switch(
                "mimic",
                "Mimic",
                args,
                |xp| xp.risk_mimic,
                |xp, on| xp.risk_mimic = on,
                &format!(" {list}"),
            ),
        }
    }

    fn command_follow(&mut self, room: &str, args: &str) -> Vec<Effect> {
        let (verb, rest) = split_verb(args);
        let target = self.state.xpire2.follow_user.clone();
        let shown = if target.trim().is_empty() {
            "no target".to_owned()
        } else {
            format!("target: {target}")
        };
        match verb.as_str() {
            "" | "status" if rest.is_empty() => {
                let text = self.risk_status(
                    "Follow voice",
                    self.state.xpire2.risk_follow_voice,
                    &format!(" {shown}"),
                );
                self.notice(text)
            }
            "clear" | "remove" if rest.is_empty() => {
                let effects = self.command_settings(|settings, _, _| settings.follow_user.clear());
                self.state.xpire_follow_room = None;
                self.state.notice = Some("Follow target cleared.".into());
                effects
            }
            "target" | "add" | "set" => {
                if rest.is_empty() {
                    return self.command_error("follow", "follow who");
                }
                match self.resolve_user(room, &rest) {
                    Ok(id) => {
                        let effects = self.command_settings(|settings, _, _| {
                            settings.follow_user.clone_from(&id);
                        });
                        self.state.xpire_follow_room = None;
                        let inert = if self.state.xpire2.risk_master
                            && self.state.xpire2.risk_follow_voice
                        {
                            ""
                        } else {
                            " Follow is off or inert until /risk on and /follow on."
                        };
                        self.state.notice = Some(format!("Follow target is {id}.{inert}"));
                        effects
                    }
                    Err(why) => self.command_error("follow", &why),
                }
            }
            _ => self.risk_switch(
                "follow",
                "Follow voice",
                args,
                |xp| xp.risk_follow_voice,
                |xp, on| xp.risk_follow_voice = on,
                &format!(" {shown}"),
            ),
        }
    }

    fn command_secret(&mut self, args: &str) -> Vec<Effect> {
        let (verb, rest) = split_verb(args);
        match verb.as_str() {
            "" | "status" if rest.is_empty() => {
                let xp = &self.state.xpire2;
                self.notice(format!(
                    "Secret messages are {}; a passphrase is {}.",
                    on_off(xp.secret_messages),
                    if xp.secret_passphrase.is_empty() {
                        "not set"
                    } else {
                        "set"
                    }
                ))
            }
            "pass" | "passphrase" => {
                // The passphrase itself is never echoed back, in the
                // notice or anywhere else.
                if rest.eq_ignore_ascii_case("clear") {
                    let effects =
                        self.command_settings(|settings, _, _| settings.secret_passphrase.clear());
                    self.state.notice = Some(if self.state.xpire2.secret_messages {
                        "Passphrase cleared. Secret messages are on with none set, so sends are refused until one is set or /secret off.".into()
                    } else {
                        "Passphrase cleared.".into()
                    });
                    return effects;
                }
                let pass = rest
                    .strip_prefix("set")
                    .filter(|tail| tail.starts_with(char::is_whitespace) || tail.starts_with(':'))
                    .map(|tail| tail.trim_start_matches([':', ' ', '\t']))
                    .unwrap_or(&rest);
                if pass.is_empty() {
                    return self.command_error("secret", "give the passphrase after pass:");
                }
                let pass = pass.to_owned();
                let effects = self.command_settings(|settings, _, _| {
                    settings.secret_passphrase = pass;
                });
                self.state.notice = Some(format!(
                    "Passphrase set. Secret messages are {}.",
                    on_off(self.state.xpire2.secret_messages)
                ));
                effects
            }
            _ => match switch_arg(args) {
                None => unreachable!(),
                Some(Ok(on)) => {
                    let effects =
                        self.command_settings(|settings, _, _| settings.secret_messages = on);
                    self.state.notice = Some(
                        if on && self.state.xpire2.secret_passphrase.is_empty() {
                            "Secret messages are on but no passphrase is set, so sends are refused. /secret pass:<passphrase> sets one.".into()
                        } else {
                            format!("Secret messages are {}.", on_off(on))
                        },
                    );
                    effects
                }
                Some(Err(why)) => self.command_error("secret", &why),
            },
        }
    }

    fn command_schedule(&mut self, args: &str) -> Vec<Effect> {
        let (verb, rest) = split_verb(args);
        match verb.as_str() {
            "" | "list" | "status" if rest.is_empty() => {
                let rows: Vec<String> = self
                    .state
                    .xpire_scheduled
                    .as_ref()
                    .map(|store| {
                        store
                            .rows
                            .iter()
                            .map(|row| {
                                format!(
                                    "#{} in {} min{}: {}",
                                    row.id,
                                    row.at_ms
                                        .saturating_sub(crate::clock::now_ms())
                                        .div_ceil(60_000),
                                    if row.slowmode { " (slowmode)" } else { "" },
                                    row.text.chars().take(60).collect::<String>()
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if rows.is_empty() {
                    self.notice("Nothing scheduled.".into())
                } else {
                    self.notice(format!("Scheduled: {}", rows.join(" · ")))
                }
            }
            "cancel" | "remove" | "rm" => {
                let Ok(id) = rest.trim().trim_start_matches('#').parse::<u64>() else {
                    return self.command_error("schedule", "cancel which id");
                };
                let known = self
                    .state
                    .xpire_scheduled
                    .as_ref()
                    .is_some_and(|store| store.rows.iter().any(|row| row.id == id));
                if !known {
                    return self.notice(format!("No scheduled message #{id}."));
                }
                let effects = self.xpire2_act(xpire2::Act::CancelScheduled(id));
                self.state.notice = Some(format!("Scheduled #{id} cancelled."));
                effects
            }
            _ => self.command_error("schedule", "unknown argument"),
        }
    }

    fn command_remind(&mut self, args: &str) -> Vec<Effect> {
        let args = args.trim();
        let (verb, rest) = split_verb(args);
        match verb.as_str() {
            "" | "status" if rest.is_empty() => match self.state.xpire_reminder {
                Some(due) => {
                    let minutes = due.saturating_sub(crate::clock::now_ms()).div_ceil(60_000);
                    let words = &self.state.xpire_reminder_text;
                    self.notice(if words.is_empty() {
                        format!("Reminder in {minutes} min.")
                    } else {
                        format!("Reminder in {minutes} min: {words}")
                    })
                }
                None => self.notice("No reminder set.".into()),
            },
            "cancel" | "clear" | "off" if rest.is_empty() => {
                self.state.xpire_reminder = None;
                self.state.xpire_reminder_text.clear();
                self.notice("Reminder cancelled.".into())
            }
            _ => {
                let mut words = args.splitn(2, char::is_whitespace);
                let first = words.next().unwrap_or_default();
                let (amount, unit) = if first.eq_ignore_ascii_case("in") {
                    let mut rest = words
                        .next()
                        .unwrap_or_default()
                        .splitn(2, char::is_whitespace);
                    let amount = rest.next().unwrap_or_default();
                    (amount, rest.next().unwrap_or_default())
                } else {
                    (first, words.next().unwrap_or_default())
                };
                let Some(minutes) = parse_remind_minutes(amount) else {
                    return self.command_error("remind", "how many minutes");
                };
                if minutes == 0 || minutes > 10_080 {
                    return self.command_error("remind", "between 1 minute and a week");
                }
                let Some(due) = minutes
                    .checked_mul(60_000)
                    .and_then(|span| crate::clock::now_ms().checked_add(span))
                else {
                    return self.command_error("remind", "between 1 minute and a week");
                };
                self.state.xpire_reminder = Some(due);
                let unit = unit.trim();
                let unit = ["minutes", "minute", "mins", "min", "hours", "hour", "hrs"]
                    .iter()
                    .find_map(|word| {
                        unit.strip_prefix(word)
                            .filter(|tail| tail.is_empty() || tail.starts_with(char::is_whitespace))
                            .map(str::trim_start)
                    })
                    .unwrap_or(unit);
                unit.clone_into(&mut self.state.xpire_reminder_text);
                self.notice(format!("Reminder set for {minutes} minutes from now."))
            }
        }
    }

    fn command_hidewords(&mut self, args: &str) -> Vec<Effect> {
        let (verb, rest) = split_verb(args);
        let words: Vec<String> = self
            .state
            .xpire2
            .hide_words
            .split(',')
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        let list = if words.is_empty() {
            "no words".to_owned()
        } else {
            words.join(", ")
        };
        match verb.as_str() {
            "" | "list" | "status" if rest.is_empty() => self.notice(format!(
                "Hidden words are {}: {list}.",
                on_off(self.state.xpire2.hide_words_on)
            )),
            "clear" if rest.is_empty() => {
                let effects = self.command_settings(|settings, _, _| settings.hide_words.clear());
                self.state.notice = Some("Hidden words cleared.".into());
                effects
            }
            "add" => {
                let word = rest.trim().trim_matches(',').trim();
                if word.is_empty() || word.contains(',') {
                    return self.command_error("hidewords", "add one word or phrase, no commas");
                }
                if words.iter().any(|kept| kept.eq_ignore_ascii_case(word)) {
                    return self.notice(format!("\"{word}\" is already hidden."));
                }
                let word = word.to_owned();
                let effects = self.command_settings(|settings, _, _| {
                    if !settings.hide_words.trim().is_empty() {
                        settings.hide_words.push_str(", ");
                    }
                    settings.hide_words.push_str(&word);
                });
                self.state.notice = Some(format!(
                    "\"{word}\" added.{}",
                    if self.state.xpire2.hide_words_on {
                        ""
                    } else {
                        " Hidden words are off; /hidewords on turns them on."
                    }
                ));
                effects
            }
            "remove" | "rm" | "del" => {
                let word = rest.trim();
                if !words.iter().any(|kept| kept.eq_ignore_ascii_case(word)) {
                    return self.notice(format!("\"{word}\" wasn't in the list."));
                }
                let kept: Vec<String> = words
                    .into_iter()
                    .filter(|kept| !kept.eq_ignore_ascii_case(word))
                    .collect();
                let joined = kept.join(", ");
                let effects = self.command_settings(|settings, _, _| settings.hide_words = joined);
                self.state.notice = Some(format!("\"{word}\" removed."));
                effects
            }
            _ => match switch_arg(args) {
                None => unreachable!(),
                Some(Ok(on)) => {
                    let effects =
                        self.command_settings(|settings, _, _| settings.hide_words_on = on);
                    self.state.notice = Some(format!(
                        "Hidden words are {}: {list}.",
                        on_off(self.state.xpire2.hide_words_on)
                    ));
                    effects
                }
                Some(Err(why)) => self.command_error("hidewords", &why),
            },
        }
    }

    fn command_bulkdelete(&mut self, room: &str, args: &str) -> Vec<Effect> {
        let (verb, rest) = split_verb(args);
        match verb.as_str() {
            "" | "status" if rest.is_empty() => {
                let queued = self.state.xpire_bulk_queue.len();
                let armed = match &self.state.xpire_bulk_armed {
                    Some((armed_room, targets, _)) if armed_room == room => {
                        format!(
                            " Armed for {} here; /bulkdelete confirm runs it.",
                            targets.len()
                        )
                    }
                    _ => String::new(),
                };
                let text = self.risk_status(
                    "Bulk delete",
                    self.state.xpire2.risk_bulk_delete,
                    &format!(" {queued} queued.{armed}"),
                );
                self.notice(text)
            }
            "arm" => {
                // A failed arm leaves nothing armed: an earlier arm
                // must not stay live behind the error.
                if !self.state.xpire2.risk_master || !self.state.xpire2.risk_bulk_delete {
                    self.state.xpire_bulk_armed = None;
                    return self.notice(
                        "Bulk delete is off or inert, so nothing was armed. /risk on and /bulkdelete on first."
                            .into(),
                    );
                }
                let cap = if rest.is_empty() {
                    100
                } else {
                    match rest.trim().parse::<usize>() {
                        Ok(cap) if (1..=100).contains(&cap) => cap,
                        _ => {
                            self.state.xpire_bulk_armed = None;
                            return self.command_error("bulkdelete", "arm at most 100, at least 1");
                        }
                    }
                };
                // The arm holds the messages themselves, picked in
                // this room now: confirm deletes exactly these,
                // never a recount that could take messages sent or
                // loaded since the arm.
                let targets = xpire3::bulk_delete_targets(self.messages_in(room), cap);
                let count = targets.len();
                self.state.xpire_bulk_armed =
                    Some((room.to_owned(), targets, crate::clock::now_ms() + 60_000));
                self.notice(format!(
                    "Bulk delete armed: {count} of your loaded messages here (up to {cap}), slowly, one at a time. /bulkdelete confirm within a minute runs it; anything else leaves it."
                ))
            }
            "confirm" => {
                // Taking the arm first means every confirm, valid
                // or not, leaves nothing armed behind it.
                let armed = self.state.xpire_bulk_armed.take();
                if !rest.is_empty() {
                    return self.command_error("bulkdelete", "confirm takes no argument");
                }
                match armed {
                    Some((armed_room, targets, expires))
                        if armed_room == room && crate::clock::now_ms() <= expires =>
                    {
                        if !self.state.xpire2.risk_master
                            || !self.state.xpire2.risk_bulk_delete
                        {
                            return self.notice(
                                "Bulk delete went off since it was armed, so nothing was deleted."
                                    .into(),
                            );
                        }
                        // A target already deleted by hand, or no
                        // longer this account's in the loaded
                        // timeline, is left alone; one merely out
                        // of the loaded window is still the armed
                        // message and still goes.
                        let loaded = self.messages_in(room);
                        let targets: Vec<String> = targets
                            .into_iter()
                            .filter(|item| {
                                !loaded.iter().any(|message| {
                                    &message.item == item && (message.deleted || !message.own)
                                })
                            })
                            .collect();
                        let now = crate::clock::now_ms();
                        self.state.xpire_bulk_queue = targets
                            .iter()
                            .enumerate()
                            .map(|(index, item)| {
                                (
                                    room.to_owned(),
                                    item.clone(),
                                    now + index as u64 * xpire3::bulk_delay_ms(0),
                                )
                            })
                            .collect();
                        self.notice(format!(
                            "Deleting {} of your messages slowly. /bulkdelete cancel stops it.",
                            targets.len()
                        ))
                    }
                    _ => self.notice(
                        "Nothing armed here, or the arm lapsed. /bulkdelete arm first; nothing was deleted."
                            .into(),
                    ),
                }
            }
            "cancel" | "stop" if rest.is_empty() => {
                self.state.xpire_bulk_armed = None;
                self.xpire2_act(xpire2::Act::CancelBulkDelete)
            }
            _ => {
                // An argument that isn't a switch value is an
                // error, and it disarms: nothing armed survives a
                // mistyped bulkdelete command.
                if matches!(switch_arg(args), Some(Err(_))) {
                    self.state.xpire_bulk_armed = None;
                }
                self.risk_switch(
                    "bulkdelete",
                    "Bulk delete",
                    args,
                    |xp| xp.risk_bulk_delete,
                    |xp, on| xp.risk_bulk_delete = on,
                    "",
                )
            }
        }
    }

    /// The loaded timeline of the room a command was typed in: the
    /// open room's, or the thread beside it.
    fn messages_in(&self, room: &str) -> &[Arc<ChatMessage>] {
        if self.state.selected.as_deref() == Some(room) {
            &self.state.messages
        } else if let Some(aside) = self.state.aside.as_ref().filter(|aside| aside.room == room) {
            &aside.messages
        } else {
            &[]
        }
    }

    fn xpire_status_text(&self) -> String {
        let xp = &self.state.xpire2;
        let mut on: Vec<&str> = Vec::new();
        if xp.risk_mimic {
            on.push("mimic");
        }
        if xp.risk_auto_react {
            on.push("react");
        }
        if xp.risk_ghost_messages {
            on.push("ghost");
        }
        if xp.risk_typing_spoofer {
            on.push("typing");
        }
        if xp.risk_follow_voice {
            on.push("follow");
        }
        if xp.risk_bulk_delete {
            on.push("bulkdelete");
        }
        if xp.risk_quest_auto {
            on.push("quests");
        }
        if xp.risk_badge_auto {
            on.push("badges");
        }
        let scheduled = self
            .state
            .xpire_scheduled
            .as_ref()
            .map_or(0, |store| store.rows.len());
        format!(
            "xpire: risk {}, risk switches on: {}. keepdeleted {}, fake {}, secret {} (passphrase {}), hidewords {}, tools {}. mimic targets {}, scheduled {}, reminder {}.",
            on_off(xp.risk_master),
            if on.is_empty() {
                "none".to_owned()
            } else {
                on.join(", ")
            },
            on_off(self.state.xpire_keep_deleted),
            on_off(self.state.xpire_fake_suite),
            on_off(xp.secret_messages),
            if xp.secret_passphrase.is_empty() {
                "not set"
            } else {
                "set"
            },
            on_off(xp.hide_words_on),
            on_off(xp.composer_tools),
            xp.mimic_users.len(),
            scheduled,
            if self.state.xpire_reminder.is_some() {
                "set"
            } else {
                "none"
            },
        )
    }
}

/// The id a mention candidate carries: `<@id>` on Discord, the
/// Matrix id inside its link.
fn candidate_id(mention: &str) -> Option<String> {
    if let Some(id) = mention
        .strip_prefix("<@")
        .and_then(|rest| rest.strip_suffix('>'))
    {
        return Some(id.trim_start_matches('!').to_owned());
    }
    mention
        .rsplit_once("/#/")
        .map(|(_, id)| id.trim_end_matches(')').to_owned())
}

/// `5`, `5m`, `2h`, `90s` as minutes, rounding seconds up.
fn parse_remind_minutes(word: &str) -> Option<u64> {
    let word = word.trim().to_ascii_lowercase();
    let (digits, factor) = if let Some(digits) = word.strip_suffix('h') {
        (digits, 60)
    } else if let Some(digits) = word.strip_suffix('m') {
        (digits, 1)
    } else if let Some(digits) = word.strip_suffix('s') {
        return digits
            .parse::<u64>()
            .ok()
            .map(|seconds| seconds.div_ceil(60));
    } else {
        (word.as_str(), 1)
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|amount| amount.checked_mul(factor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_knows_bare_and_namespaced_forms() {
        assert_eq!(
            parse_command("/mimic toggle:on"),
            Parsed::Known {
                name: "mimic",
                args: "toggle:on".into()
            }
        );
        assert_eq!(
            parse_command("/x mimic add:@sam"),
            Parsed::Known {
                name: "mimic",
                args: "add:@sam".into()
            }
        );
        assert_eq!(
            parse_command("/MIMIC add:12345"),
            Parsed::Known {
                name: "mimic",
                args: "add:12345".into()
            }
        );
        assert_eq!(
            parse_command("/xpire secret off"),
            Parsed::Known {
                name: "secret",
                args: "off".into()
            }
        );
        assert_eq!(parse_command("/x"), parse_command("/help"));
        assert!(matches!(
            parse_command("/xpire"),
            Parsed::Known { name: "xpire", .. }
        ));
        // Unknown bare names are not xpire's; unknown /x fails closed.
        assert_eq!(parse_command("/foo bar"), Parsed::NotCommand);
        assert_eq!(parse_command("/shrug"), Parsed::NotCommand);
        assert_eq!(parse_command("hello /mimic"), Parsed::NotCommand);
        assert_eq!(parse_command("/x foo bar"), Parsed::UnknownX("foo".into()));
        assert!(is_command_draft("/secret pass:hunter2"));
        assert!(is_command_draft("/x whatever"));
        assert!(!is_command_draft("/ts"));
    }

    #[test]
    fn near_misses_fail_closed_and_legit_slash_words_stay_sendable() {
        // Every way a defined command can be mistyped or wrapped
        // is local: never posted, never run.
        for draft in [
            " /secret pass:hunter2",
            "\t/secret pass:hunter2",
            "\n/mimic add:@sam",
            "/secret! pass:hunter2",
            "/secret. pass:hunter2",
            "/mimic, add:@sam",
            "//mimic add:@sam",
            "/ mimic add:@sam",
            "/\tmimic add:@sam",
            "@silent /mimic add:@sam",
            "@silent /secret pass:hunter2",
            " @silent //secret pass:hunter2",
            "//x mimic add:@sam",
            "/ x mimic add:@sam",
            " /xpire secret off",
            "/secert pass:hunter2",
            "/secrt pass:hunter2",
            "/secrett pass:hunter2",
            "/secretpass:hunter2",
            "/secret-pass:hunter2",
            "/mimci add:@sam",
            "/mimic-add:@sam",
            "/ghsot on",
            "/bulkdelet arm",
            "/bulk-delete-arm",
            "/keep_deleted on",
            "/riks on",
            "/hlep",
            "/fkae clear",
        ] {
            assert!(is_command_draft(draft), "{draft:?} must stay local");
            assert!(
                !matches!(parse_command(draft), Parsed::Known { .. }),
                "{draft:?} must not run"
            );
        }
        // The exact forms still run, namespaced included.
        assert!(matches!(
            parse_command("/secret pass:hunter2"),
            Parsed::Known { name: "secret", .. }
        ));
        assert!(matches!(
            parse_command("/x secret pass:hunter2"),
            Parsed::Known { name: "secret", .. }
        ));
        // Ordinary slash text is not xpire's, wrapped or not.
        for draft in [
            "/foo bar",
            "/shrug",
            "/tableflip",
            "/me waves",
            "/nick sam",
            "/join general",
            "/ping",
            "/roll 2d6",
            "/guest",
            "/hell",
            "/tool",
            " /foo bar",
            "//shrug",
            "/ shrug",
            "@silent /foo bar",
            "@silent hello",
            "hello /mimic",
            "/secretary",
            "/follow-up",
            "/mimicry",
        ] {
            assert_eq!(parse_command(draft), Parsed::NotCommand, "{draft:?}");
            assert!(!is_command_draft(draft), "{draft:?}");
        }
        // A name being typed behind a wrapper is a prefix too.
        for draft in [
            " /secre",
            "//secre",
            "/ secre",
            "@silent /secre",
            " /x secre",
        ] {
            assert!(is_command_prefix(draft), "{draft:?}");
        }
    }

    #[test]
    fn near_miss_notice_never_echoes_the_draft_and_clears_staged_state() {
        let mut app = app_in_room();
        app.state.compose.insert(
            "room".into(),
            Compose::Reply {
                item: "d:1".into(),
                author: "sam".into(),
                body: "hi".into(),
                has_image: false,
                emoji: vec![],
                ping: true,
            },
        );
        app.state.staged.insert(
            "room".into(),
            vec![crate::chat::Staged {
                path: "file.png".into(),
                name: "file.png".into(),
                size: 1,
                image: true,
                spoiler: false,
            }],
        );
        let effects = run(&mut app, "/secert pass:hunter2");
        assert_eq!(backend_sends(&effects), 0);
        let notice = app.state.notice.as_deref().unwrap();
        assert!(notice.contains("/secret"), "{notice}");
        assert!(!notice.contains("hunter2"), "passphrase never echoed");
        assert!(app.state.xpire2.secret_passphrase.is_empty(), "not run");
        // The staged reply and file went with the command draft.
        assert!(!app.state.compose.contains_key("room"));
        assert!(!app.state.staged.contains_key("room"));
        // A real command clears them the same way.
        app.state.compose.insert(
            "room".into(),
            Compose::Reply {
                item: "d:1".into(),
                author: "sam".into(),
                body: "hi".into(),
                has_image: false,
                emoji: vec![],
                ping: true,
            },
        );
        app.state.staged.insert(
            "room".into(),
            vec![crate::chat::Staged {
                path: "file.png".into(),
                name: "file.png".into(),
                size: 1,
                image: true,
                spoiler: false,
            }],
        );
        run(&mut app, "/mimic");
        assert!(!app.state.compose.contains_key("room"));
        assert!(!app.state.staged.contains_key("room"));
    }

    #[test]
    fn switch_args_are_explicit() {
        assert_eq!(switch_arg(""), None);
        assert_eq!(switch_arg("status"), None);
        for (args, on) in [
            ("on", true),
            ("off", false),
            ("true", true),
            ("false", false),
            ("1", true),
            ("0", false),
            ("toggle:on", true),
            ("toggle off", false),
            ("toggle=1", true),
            ("set:false", false),
        ] {
            assert_eq!(switch_arg(args), Some(Ok(on)), "{args}");
        }
        assert!(matches!(switch_arg("toggle"), Some(Err(_))));
        assert!(matches!(switch_arg("maybe"), Some(Err(_))));
    }

    fn app_in_room() -> Application {
        let mut app = Application::default();
        app.state.selected = Some("room".into());
        app
    }

    fn run(app: &mut Application, draft: &str) -> Vec<Effect> {
        app.state.drafts.insert("room".into(), draft.into());
        app.xpire_command_in("room").expect("a command")
    }

    fn backend_sends(effects: &[Effect]) -> usize {
        effects
            .iter()
            .filter(|effect| matches!(effect, Effect::Backend(crate::chat::Command::Send { .. })))
            .count()
    }

    #[test]
    fn commands_never_send_and_bare_is_status() {
        let mut app = app_in_room();
        let effects = run(&mut app, "/mimic");
        assert_eq!(backend_sends(&effects), 0);
        assert!(!app.state.xpire2.risk_mimic, "bare never toggles");
        assert!(
            app.state
                .notice
                .as_deref()
                .unwrap()
                .contains("Mimic is off")
        );
        assert!(!app.state.drafts.contains_key("room"));
        // Unknown /x is an error notice, never posted.
        let effects = run(&mut app, "/x foo bar");
        assert_eq!(backend_sends(&effects), 0);
        assert!(app.state.notice.as_deref().unwrap().contains("no /x foo"));
        // Unknown bare is not intercepted at all.
        app.state.drafts.insert("room".into(), "/foo bar".into());
        assert!(app.xpire_command_in("room").is_none());
    }

    #[test]
    fn mimic_targets_add_remove_list_clear_and_write_back() {
        let mut app = app_in_room();
        app.state.messages = Arc::new(vec![Arc::new(ChatMessage {
            item: "d:1".into(),
            author: "sam".into(),
            sender: "discord:12345".into(),
            body: "hi".into(),
            ..Default::default()
        })]);
        let effects = run(&mut app, "/mimic add:@sam");
        assert_eq!(app.state.xpire2.mimic_users, ["12345"]);
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::XpireSettings(_))),
            "the window is told to write it back"
        );
        run(&mut app, "/mimic add:67890");
        run(&mut app, "/mimic add sam");
        assert_eq!(app.state.xpire2.mimic_users, ["12345", "67890"]);
        run(&mut app, "/mimic list");
        assert!(
            app.state
                .notice
                .as_deref()
                .unwrap()
                .contains("12345, 67890")
        );
        // Unknown and ambiguous names are errors, nothing added.
        run(&mut app, "/mimic add:@nobody");
        assert!(app.state.notice.as_deref().unwrap().contains("no one here"));
        assert_eq!(app.state.xpire2.mimic_users.len(), 2);
        run(&mut app, "/mimic remove:12345");
        assert_eq!(app.state.xpire2.mimic_users, ["67890"]);
        run(&mut app, "/x mimic clear");
        assert!(app.state.xpire2.mimic_users.is_empty());
        // Toggling sets only its own switch and reports inert.
        run(&mut app, "/mimic toggle:on");
        assert!(app.state.xpire2.risk_mimic);
        assert!(!app.state.xpire2.risk_master, "master untouched");
        assert!(app.state.notice.as_deref().unwrap().contains("inert"));
        run(&mut app, "/risk on");
        assert!(app.state.xpire2.risk_master);
        run(&mut app, "/mimic");
        assert!(!app.state.notice.as_deref().unwrap().contains("inert"));
    }

    #[test]
    fn ambiguous_names_are_refused() {
        let mut app = app_in_room();
        let row = |item: &str, sender: &str| {
            Arc::new(ChatMessage {
                item: item.into(),
                author: "sam".into(),
                sender: sender.into(),
                body: "hi".into(),
                ..Default::default()
            })
        };
        app.state.messages = Arc::new(vec![row("d:1", "discord:111"), row("d:2", "discord:222")]);
        run(&mut app, "/mimic add:@sam");
        assert!(
            app.state
                .notice
                .as_deref()
                .unwrap()
                .contains("names 2 people")
        );
        assert!(app.state.xpire2.mimic_users.is_empty());
    }

    #[test]
    fn secret_off_works_while_sends_are_blocked_and_pass_is_never_echoed() {
        let mut app = app_in_room();
        app.state.xpire2.secret_messages = true;
        // No passphrase: ordinary sends are refused, /secret off is not.
        let effects = run(&mut app, "/secret pass:hunter2");
        assert_eq!(backend_sends(&effects), 0);
        assert_eq!(app.state.xpire2.secret_passphrase, "hunter2");
        assert!(
            !app.state.notice.as_deref().unwrap().contains("hunter2"),
            "the passphrase is never echoed"
        );
        run(&mut app, "/secret pass clear");
        assert!(app.state.xpire2.secret_passphrase.is_empty());
        let effects = run(&mut app, "/secret off");
        assert_eq!(backend_sends(&effects), 0);
        assert!(!app.state.xpire2.secret_messages);
    }

    #[test]
    fn help_status_and_the_rest_of_the_set() {
        let mut app = app_in_room();
        run(&mut app, "/help");
        let help = app.state.notice.clone().unwrap();
        for name in [
            "/mimic",
            "/react",
            "/ghost",
            "/typing",
            "/follow",
            "/fake",
            "/faketype",
            "/keepdeleted",
            "/secret",
            "/schedule",
            "/remind",
            "/quests",
            "/badges",
            "/hidewords",
            "/bulkdelete",
            "/risk",
            "/tools",
            "/status",
        ] {
            assert!(help.contains(name), "{name} in help");
        }
        run(&mut app, "/keepdeleted on");
        assert!(app.state.xpire_keep_deleted);
        run(&mut app, "/fake on");
        assert!(app.state.xpire_fake_suite);
        let effects = run(&mut app, "/faketype send");
        assert!(effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(crate::chat::Command::Typing { force: true, .. })
        )));
        run(&mut app, "/hidewords add:spam eggs");
        assert_eq!(app.state.xpire2.hide_words, "spam eggs");
        run(&mut app, "/hidewords on");
        assert!(app.state.xpire2.hide_words_on);
        run(&mut app, "/hidewords remove:spam eggs");
        assert!(app.state.xpire2.hide_words.is_empty());
        run(&mut app, "/remind 5 stretch");
        assert!(app.state.xpire_reminder.is_some());
        assert_eq!(app.state.xpire_reminder_text, "stretch");
        run(&mut app, "/remind cancel");
        assert!(app.state.xpire_reminder.is_none());
        // An amount that would overflow is an error, not a wrap
        // into a small reminder.
        assert_eq!(parse_remind_minutes("18446744073709551615h"), None);
        run(&mut app, "/remind 18446744073709551615h stretch");
        assert!(app.state.xpire_reminder.is_none());
        assert!(
            app.state
                .notice
                .as_deref()
                .unwrap()
                .contains("Nothing was posted")
        );
        run(&mut app, "/schedule");
        assert!(
            app.state
                .notice
                .as_deref()
                .unwrap()
                .contains("Nothing scheduled")
        );
        run(&mut app, "/quests on");
        assert!(app.state.xpire2.risk_quest_auto);
        assert!(!app.state.xpire2.risk_master);
        run(&mut app, "/status");
        assert!(app.state.notice.as_deref().unwrap().contains("risk off"));
    }

    #[test]
    fn bulkdelete_needs_arm_then_confirm() {
        let mut app = app_in_room();
        app.state.messages = Arc::new(vec![Arc::new(ChatMessage {
            item: "d:1".into(),
            own: true,
            can_delete: true,
            body: "mine".into(),
            ..Default::default()
        })]);
        // Confirm alone deletes nothing.
        run(&mut app, "/bulkdelete confirm");
        assert!(app.state.xpire_bulk_queue.is_empty());
        // Arm alone deletes nothing, and only while both switches on.
        run(&mut app, "/bulkdelete arm");
        assert!(app.state.xpire_bulk_armed.is_none());
        run(&mut app, "/risk on");
        run(&mut app, "/bulkdelete on");
        run(&mut app, "/bulkdelete arm 1");
        assert!(app.state.xpire_bulk_queue.is_empty());
        run(&mut app, "/bulkdelete confirm");
        assert_eq!(app.state.xpire_bulk_queue.len(), 1);
        run(&mut app, "/bulkdelete cancel");
        assert!(app.state.xpire_bulk_queue.is_empty());
        // Confirm deletes the arm-time set, not a recount: a
        // message sent after the arm is not taken.
        let own = |item: &str| {
            Arc::new(ChatMessage {
                item: item.into(),
                own: true,
                can_delete: true,
                body: "mine".into(),
                ..Default::default()
            })
        };
        app.state.messages = Arc::new(vec![own("d:1"), own("d:2")]);
        run(&mut app, "/bulkdelete arm 1");
        app.state.messages = Arc::new(vec![own("d:1"), own("d:2"), own("d:3")]);
        run(&mut app, "/bulkdelete confirm");
        assert_eq!(app.state.xpire_bulk_queue.len(), 1);
        assert_eq!(app.state.xpire_bulk_queue[0].1, "d:2", "the armed one");
        run(&mut app, "/bulkdelete cancel");
        // An invalid arm or confirm leaves no earlier arm live.
        run(&mut app, "/bulkdelete arm 1");
        assert!(app.state.xpire_bulk_armed.is_some());
        run(&mut app, "/bulkdelete arm 0");
        assert!(app.state.xpire_bulk_armed.is_none());
        run(&mut app, "/bulkdelete arm 1");
        run(&mut app, "/bulkdelete confirm please");
        assert!(app.state.xpire_bulk_armed.is_none());
        assert!(app.state.xpire_bulk_queue.is_empty());
        run(&mut app, "/bulkdelete arm 1");
        run(&mut app, "/bulkdelete banana");
        assert!(app.state.xpire_bulk_armed.is_none());
        // Toggling a switch cancels the arm.
        run(&mut app, "/bulkdelete arm 1");
        assert!(app.state.xpire_bulk_armed.is_some());
        run(&mut app, "/bulkdelete off");
        assert!(app.state.xpire_bulk_armed.is_none());
        run(&mut app, "/bulkdelete on");
        run(&mut app, "/bulkdelete arm 1");
        run(&mut app, "/risk off");
        assert!(app.state.xpire_bulk_armed.is_none());
    }

    #[test]
    fn command_drafts_type_nothing_save_nothing_and_persist_nothing() {
        let mut app = app_in_room();
        let dir = std::env::temp_dir().join(format!("xpire-command-draft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        app.state.xpire2.drafts_persist = true;
        app.state.xpire_data_dir = Some(dir.clone());
        let effects = app.dispatch(Action::SetDraft("/secret pass:hunter2".into()));
        assert!(effects.is_empty(), "no typing, no SaveDraft");
        // Another room's ordinary draft persists; the command doesn't.
        app.state.drafts.insert("other".into(), "hello".into());
        app.xpire2_persist_drafts();
        let kept = std::fs::read_to_string(dir.join("xpire-drafts.json")).unwrap();
        assert!(kept.contains("hello"));
        assert!(!kept.contains("hunter2") && !kept.contains("secret"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn typing_a_command_name_never_types_or_saves_and_clears_what_came_before() {
        let mut app = app_in_room();
        let told = |effects: &[Effect]| -> Vec<String> {
            effects
                .iter()
                .filter_map(|effect| match effect {
                    Effect::Backend(crate::chat::Command::Typing { typing, .. }) => {
                        Some(format!("typing:{typing}"))
                    }
                    Effect::Backend(crate::chat::Command::SaveDraft { body, .. }) => {
                        Some(format!("draft:{body}"))
                    }
                    _ => None,
                })
                .collect()
        };
        // The name being typed is local from the first letter that
        // could still become a defined command.
        for draft in ["/s", "/se", "/secre"] {
            let effects = app.dispatch(Action::SetDraft(draft.into()));
            assert!(told(&effects).is_empty(), "{draft} told the backend");
        }
        let effects = app.dispatch(Action::SetDraft("/secret pass:hunter2".into()));
        assert!(told(&effects).is_empty(), "nothing was ever told");
        // Running it clears anyway, so no stale draft stays saved.
        let effects = app.dispatch(Action::Send);
        assert_eq!(told(&effects), ["typing:false", "draft:"]);
        // Ordinary text is told as usual, and becoming a command
        // clears that typing and saved draft at the transition.
        let effects = app.dispatch(Action::SetDraft("hello".into()));
        assert_eq!(told(&effects), ["typing:true", "draft:hello"]);
        let effects = app.dispatch(Action::SetDraft("/secre".into()));
        assert_eq!(told(&effects), ["typing:false", "draft:"]);
        let effects = app.dispatch(Action::SetDraft("/secret pass:hunter2".into()));
        assert!(told(&effects).is_empty(), "already cleared");
        // A near miss of the name stays local too; only a name
        // that is neither prefix nor near miss is ordinary text.
        let effects = app.dispatch(Action::SetDraft("/secretx".into()));
        assert!(told(&effects).is_empty(), "near miss told the backend");
        let effects = app.dispatch(Action::SetDraft("/secretxyz".into()));
        assert_eq!(told(&effects), ["typing:true", "draft:/secretxyz"]);
        // The namespaced forms are prefixes too.
        assert!(is_command_prefix("/x secre"));
        assert!(is_command_prefix("/xpire mim"));
        assert!(!is_command_prefix("/secret pass:hunter2"));
        assert!(!is_command_prefix("/foo"));
        assert!(!is_command_prefix("hello"));
    }

    #[test]
    fn send_runs_a_command_before_can_send_and_while_commands_load() {
        // No room this account can post in, secret sends blocked:
        // /secret off still runs, through the real Send action.
        let mut app = app_in_room();
        app.state.xpire2.secret_messages = true;
        app.dispatch(Action::SetDraft("/secret off".into()));
        let effects = app.dispatch(Action::Send);
        assert_eq!(backend_sends(&effects), 0);
        assert!(!app.state.xpire2.secret_messages);
        // App commands still loading, picker open: a defined name
        // is exempt from the swallow that holds ordinary text.
        let mut app = Application::default();
        app.state.selected = Some("discord:10:21".into());
        app.state.discord_online = true;
        app.dispatch(Action::SetDraft("/".into()));
        assert!(app.state.app_commands.loading("discord:10:21"));
        assert!(app.state.slash_query().is_some());
        app.state
            .drafts
            .insert("discord:10:21".into(), "/mimic on".into());
        let effects = app.dispatch(Action::Send);
        assert_eq!(backend_sends(&effects), 0);
        assert!(app.state.xpire2.risk_mimic);
    }
}
