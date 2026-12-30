//! The composer: drafts, replies and edits, mentions, files and sending.

use super::*;

impl Application {
    pub(super) fn edit_last(&mut self) -> Vec<Effect> {
        // Up in an empty option of a command being written, or in the `/`
        // picker, is the command's.
        if self.state.command_draft().is_some() || self.state.slash_query().is_some() {
            return vec![];
        }
        let last = self
            .state
            .messages
            .iter()
            .rev()
            .find(|message| message.own && message.can_edit && !message.deleted)
            .map(|message| message.item.clone());
        match last {
            Some(item) => self.dispatch(Action::Edit(item)),
            None => vec![],
        }
    }

    /// Whether a voice message can be recorded in the open conversation, as
    /// Discord's client shows its button: a Discord DM, or a channel that
    /// isn't a forum where this account may write and send voice messages.
    pub fn can_record_voice_messages(&self) -> bool {
        !self.state.preview
            && self.state.conversation_that(|_| true).is_some_and(|room| {
                room.network == crate::network::Network::Discord
                    && self.state.discord_online
                    && self.state.forum().is_none()
                    && self.state.can_write_in(&room.id)
                    && (room.direct
                        || self.may(&room.id, crate::chat::Permission::SendVoiceMessages))
            })
    }

    /// Starts recording a Discord voice message in the open room.
    pub(super) fn start_voice_recording(&mut self) -> Vec<Effect> {
        // A voice message can't be encrypted, and with secret
        // messages on and no passphrase nothing goes out plain:
        // refuse before recording, not after.
        if self.secret_unset() {
            self.state.notice = Some(secret_notice());
            return vec![];
        }
        if self.state.voice_recording.is_some() || !self.can_record_voice_messages() {
            return vec![];
        }
        let Some(room_id) = self.state.selected.clone() else {
            return vec![];
        };
        self.state.voice_recording = Some(VoiceRecording {
            room: room_id.clone(),
            ..VoiceRecording::default()
        });
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::StartVoiceRecording {
                room: room_id,
                device: self.state.voice.microphone.clone(),
            },
        ))]
    }

    /// Cancels and discards the active voice message recording.
    pub(super) fn cancel_voice_recording(&mut self) -> Vec<Effect> {
        let Some(recording) = self.state.voice_recording.take() else {
            return vec![];
        };
        if recording.sending {
            self.state.voice_recording = Some(recording);
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::CancelVoiceRecording,
        ))]
    }

    /// Throws away a voice message being recorded, as leaving its room or
    /// account does, and lets go of the microphone; one already sending
    /// goes on.
    pub(super) fn drop_voice_recording(&mut self) -> Option<Effect> {
        self.state
            .voice_recording
            .take_if(|recording| !recording.sending)
            .map(|_| Effect::Backend(Command::Discord(DiscordCommand::CancelVoiceRecording)))
    }

    /// Stops recording and uploads/sends the recorded voice message.
    pub(super) fn send_voice_recording(&mut self) -> Vec<Effect> {
        // Secret messages may have gone on while recording: the
        // recording stays, unsent, until it is cancelled or the
        // passphrase is set.
        if self.secret_unset() {
            self.state.notice = Some(secret_notice());
            return vec![];
        }
        let Some(recording) = self
            .state
            .voice_recording
            .as_mut()
            .filter(|recording| !recording.sending)
        else {
            return vec![];
        };
        let room = recording.room.clone();
        recording.sending = true;
        recording.error = None;
        let (reply_to, reply_ping) = match self.state.compose.remove(&room) {
            Some(Compose::Reply { item, ping, .. }) => (Some(item), ping),
            _ => (None, true),
        };
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SendVoiceRecording {
                room,
                reply_to,
                reply_ping,
            },
        ))]
    }

    pub(super) fn mention_query(&mut self, query: Option<(char, String)>) -> Vec<Effect> {
        self.state.mention_query.clone_from(&query);
        // Discord servers list only some members; ask for the rest by name.
        let (Some(room), Some(('@', query))) = (self.state.selected.clone(), query) else {
            return vec![];
        };
        let in_server =
            discord::parse_room(&room).is_some_and(|(guild, _)| guild != discord::DM_GUILD);
        if self.state.preview
            || !in_server
            || query.is_empty()
            || mention::enough_member_prefixes(
                &self.state.mention_candidates(),
                &query,
                MENTION_SUGGESTIONS,
            )
            || !self.searched.insert(query.to_lowercase())
        {
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SearchMembers { room, query },
        ))]
    }

    pub(super) fn set_draft(&mut self, body: String) -> Vec<Effect> {
        let Some(id) = self.state.selected.clone() else {
            return vec![];
        };
        // An xpire command is the composer's own: no app picker over
        // it, whatever apps offer a name like it.
        if self.state.command_draft().is_none() && super::xpire_commands::is_command_draft(&body) {
            self.state.close_slash_picker();
            return self.set_draft_in(id, body);
        }
        // `/` opens the app command picker; with a command being written,
        // the text is its focused option's. See application/slash.rs.
        match self.slash_draft(&id, &body) {
            Some(mut effects) if self.state.command_draft().is_none() => {
                effects.extend(self.set_draft_in(id, body));
                effects
            }
            Some(effects) => effects,
            None => self.set_draft_in(id, body),
        }
    }

    /// Changes the draft of a room on screen: the selected one, or the
    /// thread beside it.
    pub(super) fn set_draft_in(&mut self, id: String, body: String) -> Vec<Effect> {
        if self
            .state
            .drafts
            .get(&id)
            .map_or(body.is_empty(), |draft| draft == &body)
        {
            return vec![];
        }
        // What the backend was last told of this room's draft: an
        // ordinary text went out as typing and a saved draft, a
        // command or its prefix never did.
        let told = self.state.drafts.get(&id).is_some_and(|draft| {
            !draft.trim().is_empty()
                && !super::xpire_commands::is_command_draft(draft)
                && !super::xpire_commands::is_command_prefix(draft)
        });
        self.state.drafts.insert(id.clone(), body.clone());
        // A command draft is local only: no typing, no SaveDraft, no
        // draft file, no plugin sees it. It may hold a passphrase.
        // The same goes for a name still being typed (`/secre` on
        // its way to `/secret`). Becoming either clears whatever
        // typing and saved draft the text before it left behind.
        if super::xpire_commands::is_command_draft(&body)
            || super::xpire_commands::is_command_prefix(&body)
        {
            if told {
                self.xpire2_persist_drafts();
            }
            if told && !self.state.preview {
                return vec![
                    Effect::Backend(Command::Typing {
                        room: id.clone(),
                        typing: false,
                        force: false,
                    }),
                    Effect::Backend(Command::SaveDraft {
                        room: id,
                        body: String::new(),
                    }),
                ];
            }
            return vec![];
        }
        self.xpire2_persist_drafts();
        #[cfg(feature = "plugins")]
        self.plugins_composer(&id, &body);
        if self.state.preview {
            vec![]
        } else {
            let typing = !body.trim().is_empty();
            let mut effects = Vec::new();
            // `typing.pre_send` sees the indicator before it goes: a plugin may
            // withhold it, and then sends it itself when its chain answers, so
            // the composer never waits on one.
            #[cfg(feature = "plugins")]
            let held = typing && self.plugins_typing(&id);
            #[cfg(not(feature = "plugins"))]
            let held = false;
            if !held {
                effects.push(Effect::Backend(Command::Typing {
                    room: id.clone(),
                    typing,
                    force: false,
                }));
            }
            effects.push(Effect::Backend(Command::SaveDraft { room: id, body }));
            effects
        }
    }

    pub(super) fn reply(&mut self, item: String) -> Vec<Effect> {
        let (Some(id), Some(message)) = (
            self.state.room_of(&item).cloned(),
            self.state.message(&item),
        ) else {
            return vec![];
        };
        if !message.can_reply || !self.state.can_write_in(&id) {
            return vec![];
        }
        let (body, emoji) = chat::reply_snippet(&message.body, message.emoji.clone());
        let reply = Compose::Reply {
            item,
            author: message.author.clone(),
            body,
            has_image: message.attachments.iter().any(|file| {
                file.image && file.placement == chat::Placement::Message && !file.from_embed
            }),
            emoji,
            ping: self.state.reply_ping && !self.state.xpire2.reply_no_ping,
        };
        #[cfg(feature = "plugins")]
        let started = (id.clone(), reply.clone());
        self.state.compose.insert(id, reply);
        // The plugins listening hear of it, and may set its @.
        #[cfg(feature = "plugins")]
        self.plugins_reply_start(&started.0, &started.1);
        vec![]
    }

    /// Opens a message of this account's for editing in place, in a field of
    /// its own: the room's draft and any reply stay as they are.
    pub(super) fn begin_edit(&mut self, item: String) -> Vec<Effect> {
        let (Some(room), Some(message)) = (
            self.state.room_of(&item).cloned(),
            self.state.message(&item),
        ) else {
            return vec![];
        };
        if !message.can_edit || !self.state.can_write_in(&room) {
            return vec![];
        }
        let text = mention::as_typed(&message.body, &message.mentions);
        #[cfg(feature = "plugins")]
        self.cancel_held_edit();
        self.state.edit = Some(Editing {
            room,
            item,
            original: text.clone(),
            text,
        });
        vec![]
    }

    pub(super) fn set_edit_text(&mut self, text: String) -> Vec<Effect> {
        #[cfg(feature = "plugins")]
        if self
            .state
            .edit
            .as_ref()
            .is_some_and(|edit| edit.text != text)
        {
            self.cancel_held_edit();
        }
        if let Some(edit) = &mut self.state.edit {
            edit.text = text;
        }
        vec![]
    }

    /// Closes the edit, and the question about deleting its message if that
    /// was asked.
    pub(super) fn cancel_edit(&mut self) -> Vec<Effect> {
        #[cfg(feature = "plugins")]
        self.cancel_held_edit();
        if let Some(edit) = self.state.edit.take()
            && self.state.confirm_delete.as_ref() == Some(&edit.item)
        {
            self.state.confirm_delete = None;
        }
        vec![]
    }

    /// Saves the edit, first asking the plugins that intercept sends about its
    /// text, as [`Self::send_in`] asks them about a message's. Text that didn't
    /// change closes it without asking Discord; no text at all asks whether to
    /// delete the message, unless files stay on it, which an empty text may be
    /// left with.
    pub(super) fn save_edit(&mut self) -> Vec<Effect> {
        if self.state.sending.is_some() {
            return vec![];
        }
        // An edit to a command, or a near miss of one, is refused
        // before anything sees it: commands run from the composer
        // only, and their text is never posted, passphrase and all.
        if self.state.edit.as_ref().is_some_and(|edit| {
            edit.text.trim() != edit.original.trim()
                && super::xpire_commands::is_command_draft(&edit.text)
        }) {
            self.state.notice = Some(
                "That looks like an xpire command, so the edit was not saved. Commands run from the composer, never from an edit."
                    .into(),
            );
            return vec![];
        }
        // A chain that holds the edit answers later; a chain that changes the
        // text has already put its answer in the edit's field.
        #[cfg(feature = "plugins")]
        if let Some(effects) = self.plugins_edit() {
            return effects;
        }
        self.save_edit_now()
    }

    /// Saves the edit once its interceptors are done with it, which is what a
    /// held chain's answer calls.
    pub(super) fn save_edit_now(&mut self) -> Vec<Effect> {
        let Some(edit) = self.state.edit.clone() else {
            return vec![];
        };
        if self.state.sending.is_some() || !self.state.can_write_in(&edit.room) {
            return vec![];
        }
        if edit.text.trim() == edit.original.trim() {
            self.state.edit = None;
            return vec![];
        }
        // The same refusal as `save_edit`, for a held chain that
        // answered with command text.
        if super::xpire_commands::is_command_draft(&edit.text) {
            self.state.notice = Some(
                "That looks like an xpire command, so the edit was not saved. Commands run from the composer, never from an edit."
                    .into(),
            );
            return vec![];
        }
        if edit.text.trim().is_empty()
            && !self
                .state
                .message(&edit.item)
                .is_some_and(|message| !message.attachments.is_empty())
        {
            return self.request_delete(edit.item);
        }
        if self.secret_blocked(&edit.text) {
            self.state.notice = Some(secret_notice());
            return vec![];
        }
        // People the message mentioned stay mentioned, even if they're no
        // longer among those to suggest (they left, or were never listed);
        // otherwise their `@Name` would go back as plain text.
        let kept: Vec<Candidate> = self
            .state
            .message(&edit.item)
            .filter(|_| Network::of(&edit.room) == Network::Discord)
            .map(|message| unambiguous(message.mentions.iter().filter_map(kept_mention).collect()))
            .unwrap_or_default();
        let body = self.outgoing_body(&edit.room, &edit.text, kept);
        if body.len() > chat::MAX_MESSAGE_BYTES {
            self.state.notice = Some("Keep messages under 16 KB.".into());
            return vec![];
        }
        if self.state.preview {
            self.update_sample(&edit.room, &edit.item, |message| {
                message.body.clone_from(&body);
                message.formatted = has_markdown(&body);
                message.edited = true;
            });
            self.state.edit = None;
            return vec![];
        }
        self.state.sending = Some(edit.room.clone());
        self.state.notice = None;
        self.state.mention_query = None;
        vec![Effect::Backend(Command::Edit {
            room: edit.room,
            item: edit.item,
            body,
        })]
    }

    /// Secret messages are on but no passphrase is set: nothing
    /// may go out, since it would go plain. Every send path —
    /// text, files, GIF, poll, sticker, voice — refuses on this.
    pub(super) fn secret_unset(&self) -> bool {
        self.state.xpire2.secret_messages && self.state.xpire2.secret_passphrase.is_empty()
    }

    /// Whether sending `text` would go out plain while secret
    /// messages are on. Such a send is refused, never sent
    /// unencrypted.
    pub(super) fn secret_blocked(&self, text: &str) -> bool {
        self.secret_unset() && !text.trim().is_empty()
    }

    /// What a message carries on the wire for text as typed in a room: links
    /// without tracking, mentions and custom emoji written as Discord has them.
    /// `kept` are mentioned too, after the room's own candidates, so a name
    /// both know goes to the room's.
    pub(super) fn outgoing_body(&self, room: &str, text: &str, kept: Vec<Candidate>) -> String {
        self.outgoing_body_wiring(room, text, kept, true)
    }

    /// `outgoing_body`, with mention wiring switchable. Without
    /// it, `@Bob`, `@Role` and `#general` stay the display text
    /// they are — plain text pings nobody on Discord or Matrix —
    /// and raw ping syntax is defused after every transform, so
    /// a composer tool's answer can't reintroduce one either.
    /// Mimic sends this way: a copy must never re-ping the room.
    pub(super) fn outgoing_body_wiring(
        &self,
        room: &str,
        text: &str,
        kept: Vec<Candidate>,
        wire_mentions: bool,
    ) -> String {
        let text = if self.state.strip_tracking {
            crate::links::without_tracking(text)
        } else {
            std::borrow::Cow::Borrowed(text)
        };
        let text = if self.state.xpire2.embed_fixes {
            std::borrow::Cow::Owned(super::xpire2::fix_embed_links(&text))
        } else {
            text
        };
        let xp = &self.state.xpire2;
        let mut owned: Option<String> = None;
        if xp.composer_tools {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default();
            owned = super::xpire2::composer_tool(&text, now, self.state.xpire_fake_next ^ 0x5eed);
        }
        if owned.is_none() {
            let mut body = text.into_owned();
            if xp.remove_hidden_chars {
                body = super::xpire2::remove_hidden_chars(&body);
            }
            if xp.text_shortcuts {
                body = super::xpire2::text_shortcuts(&body);
            }
            if xp.polish_wording {
                body = super::xpire2::polish_wording(&body, xp.polish_options());
            }
            if xp.auto_spoiler {
                body = super::xpire2::auto_spoiler(&body);
            }
            owned = Some(body);
        }
        // Encryption comes last, so a composer tool's answer is
        // encrypted too, not sent as it came out.
        if xp.secret_messages
            && !xp.secret_passphrase.is_empty()
            && owned.as_deref().is_some_and(|body| !body.trim().is_empty())
        {
            let seed = crate::clock::now_ms() ^ self.state.xpire_fake_next.wrapping_mul(0x9e37);
            owned =
                owned.map(|body| super::xpire3::secret_encrypt(&body, &xp.secret_passphrase, seed));
        }
        let text: std::borrow::Cow<'_, str> = std::borrow::Cow::Owned(owned.unwrap_or_default());
        if !wire_mentions {
            // Defused last, after the transforms above: what
            // leaves here carries no ping syntax at all. An
            // encrypted body has none to defuse and is untouched.
            let body = super::xpire2::neutralize_mentions(&text);
            if self.state.preview || Network::of(room) != Network::Discord || !body.contains(':') {
                return body;
            }
            return self.wire_emoji_in(room, &body);
        }
        if self.state.preview {
            return text.into_owned();
        }
        let mut candidates = if text.contains(['@', '#']) {
            self.state.mention_candidates_in(room)
        } else {
            Vec::new()
        };
        candidates.extend(kept);
        let wired = mention::wire(&text, &candidates);
        if Network::of(room) == Network::Discord && wired.contains(':') {
            self.wire_emoji_in(room, &wired)
        } else {
            wired
        }
    }

    /// Custom emoji in `text` written as Discord has them.
    fn wire_emoji_in(&self, room: &str, text: &str) -> String {
        let unlock = self.unlocks_emoji();
        let mut usable: Vec<chat::CustomEmoji> = self
            .emoji_sets_as(Some(room), unlock)
            .into_iter()
            .flat_map(|set| set.emoji)
            .filter(|emoji| unlock || emoji.usable)
            .collect();
        // The first match wins. Keep the picker's order within each group.
        if unlock {
            usable.sort_by_key(|emoji| !emoji.usable);
        }
        chat::wire_emoji(text, &usable)
    }

    pub(super) fn unstage(&mut self, index: usize) -> Vec<Effect> {
        match self.state.selected.clone() {
            Some(id) => self.unstage_in(id, index),
            None => vec![],
        }
    }

    /// Takes the file at `index` out of a room's next message.
    pub(super) fn unstage_in(&mut self, room: String, index: usize) -> Vec<Effect> {
        if let Some(staged) = self.state.staged.get_mut(&room)
            && index < staged.len()
        {
            staged.remove(index);
        }
        vec![]
    }

    pub(super) fn toggle_spoiler(&mut self, index: usize) -> Vec<Effect> {
        match self.state.selected.clone() {
            Some(id) => self.toggle_spoiler_in(id, index),
            None => vec![],
        }
    }

    /// Marks the file at `index` of a room's next message as a spoiler, or
    /// not, where the room has them.
    pub(super) fn toggle_spoiler_in(&mut self, room: String, index: usize) -> Vec<Effect> {
        let spoilers = self
            .state
            .rooms
            .iter()
            .find(|listed| listed.id == room)
            .is_some_and(|listed| listed.capabilities.spoilers);
        if spoilers
            && let Some(file) = self
                .state
                .staged
                .get_mut(&room)
                .and_then(|staged| staged.get_mut(index))
        {
            file.spoiler = !file.spoiler;
        }
        vec![]
    }

    /// Whether `room`'s slowmode still holds this account's next message,
    /// as Discord's client checks before sending: the message isn't sent,
    /// the draft stays, and the strip's countdown flashes.
    pub(super) fn slowmode_holds(&mut self, room: &str) -> bool {
        let held = self.state.slowmode_wait(room, crate::clock::now_ms()) > 0;
        if held {
            self.state.slowmode_held += 1;
        }
        held
    }

    /// A message of this account's went in `room`: where it waits out a
    /// slowmode, the wait starts, as Discord's client starts it.
    pub(super) fn slowmode_starts(&mut self, room: &str) {
        let delay = self.slowmode_ms(room);
        if delay > 0 {
            self.state
                .slowmode_until
                .insert(room.to_owned(), crate::clock::now_ms() + delay);
        }
    }

    fn slowmode_ms(&self, room: &str) -> u64 {
        let slowmode = self
            .state
            .rooms
            .iter()
            .find(|listed| listed.id == room && listed.slowed)
            .map_or(0, |listed| listed.slowmode);
        if slowmode == 0 {
            0
        } else {
            u64::from(slowmode) * 1000 + super::SLOWMODE_MARGIN_MS
        }
    }

    pub(super) fn send(&mut self) -> Vec<Effect> {
        match self.state.selected.clone() {
            // An xpire command runs at once, even while the room's
            // app commands are still loading.
            Some(id)
                if self.state.command_draft().is_none()
                    && super::xpire_commands::is_command_draft(self.state.draft_in(&id)) =>
            {
                self.send_in(id)
            }
            Some(id) if self.state.command_draft().is_some() => self.run_written_command(&id),
            // Until the room's commands come, `/` and what follows may be one
            // of them: it isn't sent as a message.
            Some(id)
                if self.state.slash_query().is_some() && self.state.app_commands.loading(&id) =>
            {
                vec![]
            }
            Some(id) => self.send_in(id),
            None => vec![],
        }
    }

    /// Sends `text` in a room as its composer would, leaving what the
    /// composer holds as it was.
    pub(super) fn send_text_in(&mut self, room: String, text: String) -> Vec<Effect> {
        let draft = self.state.drafts.insert(room.clone(), text);
        let compose = self.state.compose.remove(&room);
        let staged = self.state.staged.remove(&room);
        let effects = self.send_in(room.clone());
        match draft {
            Some(draft) => self.state.drafts.insert(room.clone(), draft),
            None => self.state.drafts.remove(&room),
        };
        if let Some(compose) = compose {
            self.state.compose.insert(room.clone(), compose);
        }
        if let Some(staged) = staged {
            self.state.staged.insert(room, staged);
        }
        effects
    }

    /// Sends what the composer of a room on screen holds: the selected
    /// room's, or the thread's beside it.
    pub(super) fn send_in(&mut self, id: String) -> Vec<Effect> {
        // xpire's commands first, before can_send_in: they work in a
        // room this account can't post in, and they are never sent.
        // An app command being written in this room keeps its text.
        let writing_app_command = self.state.selected.as_deref() == Some(id.as_str())
            && self.state.command_draft().is_some();
        if !writing_app_command && let Some(effects) = self.xpire_command_in(&id) {
            return effects;
        }
        if !self.state.can_send_in(&id) {
            return vec![];
        }
        // Refused here, before any queue takes the draft, so the
        // text stays in the composer. A written command is not a
        // message body and is not held by this. Files alone are
        // held too: an attachment-only send has no text to
        // encrypt and would go out plain.
        if self.state.command_draft().is_none()
            && self.secret_unset()
            && (self
                .state
                .drafts
                .get(&id)
                .is_some_and(|draft| !draft.trim().is_empty())
                || self
                    .state
                    .staged
                    .get(&id)
                    .is_some_and(|files| !files.is_empty()))
        {
            self.state.notice = Some(secret_notice());
            return vec![];
        }
        if self.slowmode_holds(&id) {
            // xpire's slowmode queue: the draft waits its turn instead
            // of staying in the composer.
            if self.state.xpire2.slowmode_queue {
                let text = self.state.drafts.remove(&id).unwrap_or_default();
                if !text.trim().is_empty() {
                    let at = self
                        .state
                        .slowmode_until
                        .get(&id)
                        .copied()
                        .unwrap_or_else(|| crate::clock::now_ms() + 1000);
                    self.xpire2_queue(id, text, at, true);
                    self.state.notice = Some("Queued. It sends when slowmode lets it.".into());
                }
            }
            return vec![];
        }
        // xpire's undo send: hold the composed message five seconds.
        // Slash and plugin commands are not held; they are not drafts.
        if self.state.xpire2.undo_send
            && self.state.command_draft().is_none()
            && self.state.xpire_undo.is_none()
        {
            // Files first: a refused file leaves the draft where it is.
            let files = match self.outgoing_files(&id) {
                Ok(files) => files,
                Err(notice) => {
                    self.state.notice = Some(notice);
                    return vec![];
                }
            };
            let draft = self.state.drafts.remove(&id).unwrap_or_default();
            let compose = self.state.compose.remove(&id);
            self.state.staged.remove(&id);
            if !draft.trim().is_empty() || !files.is_empty() {
                let due = crate::clock::now_ms() + 5000;
                self.state.xpire_undo = Some((id, draft, compose, files, due));
                self.state.notice = Some("Sending in 5 seconds. Undo in Settings, xpire.".into());
                self.xpire2_persist_drafts();
                return vec![];
            }
        }
        #[cfg(feature = "plugins")]
        {
            // A `/name option…` the plugin system declares is that command, not
            // a message; anything else typed with a slash goes as text.
            if let Some(effects) = self.plugins_typed_command(&id) {
                return effects;
            }
            // Plugins that intercept outgoing messages see the draft before
            // any of the message is composed from it, and may hold or stop it.
            if let Some(effects) = self.plugins_send(&id) {
                return effects;
            }
        }
        self.send_composed_in(id)
    }

    /// Sends what a room on screen holds, once [`Self::send_in`] has said it
    /// may: from the text to the command the network receives.
    pub(super) fn send_composed_in(&mut self, id: String) -> Vec<Effect> {
        let draft = self.state.drafts.get(&id).cloned().unwrap_or_default();
        let compose = self.state.compose.get(&id).cloned();
        let files = match self.outgoing_files(&id) {
            Ok(files) => files,
            Err(notice) => {
                self.state.notice = Some(notice);
                return vec![];
            }
        };
        self.send_composed(id, draft, compose, files)
    }

    /// The staged files as they go out. `Err` is the notice for a
    /// file that must not go as it is, such as one whose metadata
    /// could not be stripped while that switch is on.
    pub(super) fn outgoing_files(&self, id: &str) -> Result<Vec<chat::OutgoingFile>, String> {
        let mut files = Vec::new();
        for file in self.state.staged.get(id).into_iter().flatten() {
            let mut out = chat::OutgoingFile::from(file);
            if self.state.xpire2.anon_filenames {
                out.name = super::xpire2::anonymous_name(&out.name);
            }
            self.xpire3_transform_file(&mut out)?;
            files.push(out);
        }
        Ok(files)
    }

    pub(super) fn send_composed(
        &mut self,
        id: String,
        draft: String,
        compose: Option<Compose>,
        files: Vec<chat::OutgoingFile>,
    ) -> Vec<Effect> {
        self.send_composed_wiring(id, draft, compose, files, true)
    }

    /// `send_composed` with mention wiring switchable, for mimic:
    /// a copied body keeps its `@Bob` as plain text and pings
    /// nobody. Everything else — secret messages, ghost, the
    /// personal-info guard — behaves as an ordinary send.
    pub(super) fn send_composed_wiring(
        &mut self,
        id: String,
        draft: String,
        compose: Option<Compose>,
        files: Vec<chat::OutgoingFile>,
        wire_mentions: bool,
    ) -> Vec<Effect> {
        // Discord's `@silent` at the start sends a message that notifies
        // nobody; Matrix has no such thing. An edit can't change it.
        let silent_text = draft
            .strip_prefix("@silent")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            .filter(|_| Network::of(&id) == Network::Discord);
        let silent = silent_text.is_some()
            || (self.state.xpire2.silent_messages && Network::of(&id) == Network::Discord);
        let text = silent_text.map_or(draft.as_str(), str::trim_start);
        if self.state.xpire2.warn_personal_info
            && super::xpire2::looks_personal(text)
            && self.state.xpire_warned.as_deref() != Some(text)
        {
            self.state.xpire_warned = Some(text.to_owned());
            self.state.notice =
                Some("That looks like personal info. Send again to send it anyway.".into());
            return vec![];
        }
        self.state.xpire_warned = None;
        // The last gate, for sends queued before the switch or
        // passphrase changed; files alone are held too. The text
        // goes back to the composer where it is empty, so it is
        // not lost with the refusal.
        if self.secret_unset() && (!text.trim().is_empty() || !files.is_empty()) {
            if self
                .state
                .drafts
                .get(&id)
                .is_none_or(|held| held.trim().is_empty())
            {
                self.state.drafts.insert(id.clone(), draft.clone());
                if let Some(compose) = &compose
                    && !self.state.compose.contains_key(&id)
                {
                    self.state.compose.insert(id.clone(), compose.clone());
                }
            }
            self.state.notice = Some(secret_notice());
            return vec![];
        }
        let body = self.outgoing_body_wiring(&id, text, Vec::new(), wire_mentions);
        if body.len() > chat::MAX_MESSAGE_BYTES {
            self.state.notice = Some("Keep messages under 16 KB.".into());
            return vec![];
        }
        if self.state.preview {
            let item = uuid::Uuid::new_v4().to_string();
            let messages = self.samples.entry(id.clone()).or_default();
            messages.push(Arc::new(ChatMessage {
                id: item.clone(),
                item,
                author: "You".into(),
                sender: "You".into(),
                formatted: has_markdown(&body),
                body,
                time: "Local preview".into(),
                own: true,
                reply: match compose {
                    Some(Compose::Reply {
                        item,
                        author,
                        body,
                        has_image,
                        emoji,
                        ..
                    }) => Some(Reply {
                        author,
                        avatar: self
                            .state
                            .message(&item)
                            .and_then(|original| original.avatar.clone()),
                        color: self
                            .state
                            .message(&item)
                            .and_then(|original| original.color),
                        tag: self
                            .state
                            .message(&item)
                            .and_then(|original| original.tag.clone()),
                        body,
                        has_image,
                        emoji,
                        item: Some(item),
                    }),
                    _ => None,
                },
                ..sample_actions()
            }));
            self.state.messages = Arc::new(messages.clone());
            self.state.drafts.remove(&id);
            self.state.compose.remove(&id);
            return vec![];
        }
        if !files.is_empty()
            && !self
                .state
                .rooms
                .iter()
                .any(|room| room.id == id && room.can_attach)
        {
            self.state.notice = Some("You don't have permission to attach files here.".into());
            return vec![];
        }
        self.state.sending = Some(id.clone());
        self.state.notice = None;
        self.state.mention_query = None;
        self.sent_draft = Some(SentDraft::Visible(draft));
        self.sent_reply = compose
            .as_ref()
            .map(|Compose::Reply { item, .. }| item.clone());
        self.sent_files = files.iter().map(|file| file.path.clone()).collect();
        // A message goes after the newest, which show again for it.
        let mut effects = if self.state.selected.as_ref() == Some(&id) {
            self.jump_to_present()
        } else {
            vec![]
        };
        let split_delay = (self.state.split_long_messages && Network::of(&id) == Network::Discord)
            .then(|| std::time::Duration::from_millis(self.slowmode_ms(&id)));
        // Ghost remembers what will actually appear: each split
        // chunk as its own message, or the file of an
        // attachment-only send, which has no body to match.
        if split_delay.is_some() && body.chars().count() > self.discord_message_limit() {
            for part in
                crate::discord_text::split_message::parts(&body, self.discord_message_limit())
            {
                self.xpire_ghost_sent(&id, &part);
            }
        } else if body.trim().is_empty() {
            if let Some(file) = files.first() {
                let size = std::fs::metadata(&file.path).map_or(0, |meta| meta.len());
                self.xpire_ghost_sent_file(&id, &file.name, size);
            }
        } else {
            self.xpire_ghost_sent(&id, &body);
        }
        effects.push(Effect::Backend(Command::Send {
            room: id,
            body,
            options: chat::SendOptions {
                quiet_reply: matches!(compose, Some(Compose::Reply { ping: false, .. })),
                silent,
                split_delay,
            },
            reply: match compose {
                Some(Compose::Reply { item, .. }) => Some(item),
                _ => None,
            },
            files,
        }));
        effects
    }

    /// Adds files to the selected room's next message, saying why any can't go.
    pub(super) fn stage(&mut self, paths: Vec<PathBuf>) {
        // Checked here rather than with can_attach, which a full message also
        // turns off, so a paste that can't be added says why.
        if !self.state.can_write()
            || !self
                .state
                .selected_room()
                .is_some_and(|room| room.can_attach)
            || self.state.preview
            || paths.is_empty()
        {
            return;
        }
        // A forum's files go with a post, whose form they open, as Discord's
        // client opens it for files dropped on a forum.
        if self.state.forum().is_some() {
            if self.state.new_post().is_some_and(|post| post.posting) {
                return;
            }
            self.open_new_post();
            if self.state.new_post().is_none() {
                return;
            }
        }
        if let Some(id) = self.state.selected.clone() {
            self.stage_in(id, paths);
        }
    }

    /// Adds files to the thread beside's next message, saying why any can't go.
    pub(super) fn stage_aside(&mut self, paths: Vec<PathBuf>) {
        let Some(id) = self.state.aside.as_ref().map(|aside| aside.room.clone()) else {
            return;
        };
        if !self.state.can_write_in(&id)
            || !self.state.aside_room().is_some_and(|room| room.can_attach)
            || self.state.preview
            || paths.is_empty()
        {
            return;
        }
        self.stage_in(id, paths);
    }

    /// Adds files to a room's next message, up to as many and as large as
    /// it takes, saying why any can't go.
    fn stage_in(&mut self, id: String, paths: Vec<PathBuf>) {
        let Some(limit) = self
            .state
            .rooms
            .iter()
            .find(|room| room.id == id)
            .map(|room| room.upload_limit)
        else {
            return;
        };
        // [`stage_files`] can't ask about a file, its answer living on the
        // application, so this room's files go in the same way here, a plugin
        // seeing each one first.
        let mut files = Vec::new();
        let mut problem = None;
        let mut taken = self.state.staged.get(&id).map_or(0, Vec::len);
        for path in paths {
            if taken >= chat::MAX_FILES {
                problem = problem.or(Some(too_many_files()));
                break;
            }
            match chat::Staged::read(path, limit) {
                Ok(file) => {
                    taken += 1;
                    // `attachment.pre_upload` sees the file before the composer
                    // takes it: a plugin may rename it or withhold it, and the
                    // answer stages it, so nothing here waits on a plugin.
                    #[cfg(feature = "plugins")]
                    if self.plugins_upload(&id, &file) {
                        continue;
                    }
                    files.push(file);
                }
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        let staged = self.state.staged.entry(id).or_default();
        staged.extend(files);
        self.state.notice = problem;
    }

    /// Leave reply mode.
    pub(super) fn finish_compose(&mut self, room: &str) {
        self.state.compose.remove(room);
    }
}

/// Why a secret message with no passphrase was refused.
pub(super) fn secret_notice() -> String {
    "Secret messages are on but no passphrase is set, so nothing was sent. Set one in Settings, xpire, or turn secret messages off.".into()
}

/// Preview messages render as Markdown when they contain its punctuation.
pub(super) fn has_markdown(body: &str) -> bool {
    body.contains(['*', '_', '`', '~', '['])
}

/// Why a message can't take another file.
pub(super) fn too_many_files() -> String {
    format!("A message carries up to {} files.", chat::MAX_FILES)
}

/// Adds files to a message's, up to as many and as large as it takes:
/// why any couldn't go, if any couldn't.
pub(super) fn stage_files(
    staged: &mut Vec<chat::Staged>,
    paths: Vec<PathBuf>,
    limit: u64,
) -> Option<String> {
    let mut problem = None;
    for path in paths {
        if staged.len() >= chat::MAX_FILES {
            problem = Some(too_many_files());
            break;
        }
        match chat::Staged::read(path, limit) {
            Ok(file) => staged.push(file),
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    problem
}

/// A person an edited Discord message mentioned, as a candidate the edit's
/// text can name again: `@Name` goes back as `<@id>`.
fn kept_mention(mentioned: &mention::Mentioned) -> Option<Candidate> {
    let mention::Target::User(id) = &mentioned.target else {
        return None;
    };
    let name = mentioned.text.strip_prefix('@')?;
    if name.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(Candidate {
        name: name.to_owned(),
        username: None,
        mention: format!("<@{id}>"),
        avatar: None,
        color: None,
        group: false,
        channel: false,
        voice: false,
    })
}

/// `kept` without the names two different people share (ignoring case),
/// such as two unknown people both shown as `@Discord user`: which of them
/// the text means can't be told, so such a name stays plain text rather than
/// mentioning the wrong one.
fn unambiguous(kept: Vec<Candidate>) -> Vec<Candidate> {
    let shared = |candidate: &Candidate| {
        kept.iter().any(|other| {
            other.mention != candidate.mention && other.name.eq_ignore_ascii_case(&candidate.name)
        })
    };
    let keep: Vec<bool> = kept.iter().map(|candidate| !shared(candidate)).collect();
    kept.into_iter()
        .zip(keep)
        .filter_map(|(candidate, keep)| keep.then_some(candidate))
        .collect()
}

impl Application {
    /// Local file tools on an outgoing file, bounded: metadata strip,
    /// watermark, GIF re-encode, compression. The transformed copy
    /// lives in xpire's data folder; the original is untouched.
    /// With metadata stripping on, a file that cannot be stripped
    /// is refused with the notice in `Err`: the original never goes
    /// out in its place. Watermarking fails closed the same way for
    /// anything that is a picture, by name or by its first bytes:
    /// an unmarked picture never goes out while the switch is on.
    /// GIF re-encode and compression keep their old fallback.
    pub(super) fn xpire3_transform_file(&self, out: &mut chat::OutgoingFile) -> Result<(), String> {
        let xp = &self.state.xpire2;
        if !xp.strip_exif && !xp.watermark_uploads && !xp.make_gif && !xp.compress_uploads {
            return Ok(());
        }
        let refused = |why: &str| {
            format!(
                "Strip photo metadata is on and {} {why}, so nothing was sent. Convert it to JPEG or PNG, or turn the switch off.",
                out.name
            )
        };
        let unmarked = |why: &str| {
            format!(
                "Watermark sent pictures is on and {} {why}, so nothing was sent. Convert it to JPEG or PNG, or turn the switch off.",
                out.name
            )
        };
        let named_image = image_name(&out.name);
        // A file too large to process here is only read when a
        // privacy transform must refuse it; best-effort tools
        // leave it alone without loading it whole.
        if std::fs::metadata(&out.path).is_ok_and(|meta| meta.len() > 64_000_000)
            && !xp.strip_exif
            && !(xp.watermark_uploads && named_image)
        {
            return Ok(());
        }
        let Ok(bytes) = std::fs::read(&out.path) else {
            return if xp.strip_exif {
                Err(refused("could not be read to strip it"))
            } else if xp.watermark_uploads && named_image {
                Err(unmarked("could not be read to mark it"))
            } else {
                Ok(())
            };
        };
        let is_image = named_image || image_bytes(&bytes);
        // The two privacy transforms refuse rather than fall back.
        let must_transform = xp.strip_exif || (xp.watermark_uploads && is_image);
        let refuse = |why: &str| {
            if xp.strip_exif {
                refused(why)
            } else {
                unmarked(why)
            }
        };
        if bytes.len() > 64_000_000 {
            return if must_transform {
                Err(refuse("is too large to process here"))
            } else {
                Ok(())
            };
        }
        let Some(root) = self.state.xpire_data_dir.clone() else {
            return if must_transform {
                Err(refuse("could not be processed without a data folder"))
            } else {
                Ok(())
            };
        };
        let mut current = bytes;
        let mut name = out.name.clone();
        let mut changed = false;
        if xp.strip_exif {
            match super::xpire3::strip_metadata(&current) {
                Some(stripped) => {
                    current = stripped;
                    changed = true;
                }
                None => return Err(refused("is not a JPEG or PNG that can be stripped")),
            }
        }
        if xp.watermark_uploads && is_image {
            if xp.watermark_text.trim().is_empty() {
                return Err(
                    "Watermark sent pictures is on but no watermark text is set, so nothing was sent."
                        .into(),
                );
            }
            match super::xpire3::watermark_image(&current, &xp.watermark_text) {
                Some(marked) => {
                    current = marked;
                    changed = true;
                    name = format!(
                        "{}.jpg",
                        name.rsplit_once('.')
                            .map_or(name.as_str(), |(stem, _)| stem)
                    );
                }
                None => return Err(unmarked("could not be marked")),
            }
        }
        if xp.make_gif
            && let Some(gif) = super::xpire3::make_gif(&current)
        {
            current = gif;
            changed = true;
            name = format!(
                "{}.gif",
                name.rsplit_once('.')
                    .map_or(name.as_str(), |(stem, _)| stem)
            );
        } else if xp.compress_uploads
            && current.len() > 2_000_000
            && let Some(smaller) = super::xpire3::compress_image(&current, 1920)
        {
            current = smaller;
            changed = true;
            name = format!(
                "{}.jpg",
                name.rsplit_once('.')
                    .map_or(name.as_str(), |(stem, _)| stem)
            );
        }
        if !changed {
            // Nothing changed: a plain file under watermark-only, or
            // a best-effort tool that could not help. The original
            // path is fine and no scratch copy is needed.
            return Ok(());
        }
        let dir = root.join("xpire-outgoing");
        // A fresh scratch name each time, so two sends whose files
        // share a name (anonymous names all do) never overwrite a
        // copy an earlier upload has not read yet.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let stamp = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = dir.join(format!("{stamp}-{name}"));
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&path, &current).is_ok() {
            out.path = path;
            out.name = name;
            Ok(())
        } else if must_transform {
            Err(refuse("could not be written out processed"))
        } else {
            Ok(())
        }
    }
}

/// Whether a file name says picture, whatever its bytes hold.
fn image_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "jpg"
                | "jpeg"
                | "jfif"
                | "png"
                | "gif"
                | "webp"
                | "bmp"
                | "tif"
                | "tiff"
                | "heic"
                | "heif"
                | "avif"
                | "svg"
        )
    })
}

/// Whether the first bytes say picture, whatever the name says.
fn image_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"GIF8")
        || (bytes.len() > 26 && bytes.starts_with(b"BM") && bytes[6..10] == [0, 0, 0, 0])
        || (bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

#[cfg(test)]
mod watermark_tests {
    use super::super::Application;
    use crate::chat::OutgoingFile;

    fn app_with(dir: Option<std::path::PathBuf>) -> Application {
        let mut app = Application::default();
        app.state.xpire2.watermark_uploads = true;
        app.state.xpire2.watermark_text = "mine".into();
        app.state.xpire_data_dir = dir;
        app
    }

    fn staged(name: &str, bytes: &[u8]) -> (std::path::PathBuf, OutgoingFile) {
        let dir = std::env::temp_dir().join(format!(
            "xpire-watermark-test-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        (
            dir,
            OutgoingFile {
                path,
                name: name.into(),
                spoiler: false,
            },
        )
    }

    #[test]
    fn watermark_fails_closed() {
        // No data folder: a picture is refused, a plain file is not.
        let app = app_with(None);
        let (dir, mut pic) = staged("photo.bmp", b"BM not really a bmp");
        assert!(app.xpire3_transform_file(&mut pic).is_err());
        let (_, mut renamed) = staged("notes.txt", b"\xff\xd8\xff jpeg in disguise");
        assert!(app.xpire3_transform_file(&mut renamed).is_err());
        let (_, mut plain) = staged("notes2.txt", b"just words");
        assert!(app.xpire3_transform_file(&mut plain).is_ok());
        // Unreadable picture is refused too.
        let mut missing = OutgoingFile {
            path: dir.join("gone.png"),
            name: "gone.png".into(),
            spoiler: false,
        };
        assert!(app.xpire3_transform_file(&mut missing).is_err());
        // With a data folder, an unmarkable picture format refuses
        // instead of going out unmarked.
        let app = app_with(Some(dir.clone()));
        let (_, mut heic) = staged("photo.heic", b"not an image the marker reads");
        assert!(app.xpire3_transform_file(&mut heic).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod command_and_secret_tests {
    use super::super::{Application, Editing};
    use crate::application::Effect;
    use crate::chat::OutgoingFile;

    fn backend(effects: &[Effect]) -> usize {
        effects
            .iter()
            .filter(|effect| matches!(effect, Effect::Backend(_)))
            .count()
    }

    #[test]
    fn editing_to_a_command_is_refused_locally() {
        let mut app = Application::default();
        app.state.selected = Some("room".into());
        for text in ["/secret pass:hunter2", "/secert pass:hunter2", " /mimic on"] {
            app.state.edit = Some(Editing {
                room: "room".into(),
                item: "d:1".into(),
                text: text.into(),
                original: "hello".into(),
            });
            let effects = app.save_edit();
            assert_eq!(backend(&effects), 0, "{text:?} reached the backend");
            assert!(app.state.edit.is_some(), "the edit stays open to fix");
            assert!(
                app.state.notice.as_deref().unwrap().contains("not saved"),
                "{text:?}"
            );
        }
    }

    #[test]
    fn secret_without_passphrase_refuses_files_and_voice() {
        let mut app = Application::default();
        app.state.selected = Some("room".into());
        app.state.xpire2.secret_messages = true;
        // Attachment-only: no text, one file, refused at the
        // last gate and the file does not go out.
        let file = OutgoingFile {
            path: "file.png".into(),
            name: "file.png".into(),
            spoiler: false,
        };
        let effects = app.send_composed("room".into(), String::new(), None, vec![file]);
        assert_eq!(backend(&effects), 0);
        assert!(
            app.state
                .notice
                .as_deref()
                .unwrap()
                .contains("no passphrase")
        );
        // Voice recording refuses to start, and a recording made
        // before the switch went on refuses to send.
        let effects = app.start_voice_recording();
        assert_eq!(backend(&effects), 0);
        assert!(app.state.voice_recording.is_none());
        app.state.voice_recording = Some(super::super::VoiceRecording {
            room: "room".into(),
            ..Default::default()
        });
        let effects = app.send_voice_recording();
        assert_eq!(backend(&effects), 0);
        assert!(
            app.state
                .voice_recording
                .as_ref()
                .is_some_and(|recording| !recording.sending),
            "the recording stays, unsent"
        );
        // With a passphrase set the gate lifts for the file send
        // path's secret check (the send itself needs a room).
        app.state.xpire2.secret_passphrase = "hunter2".into();
        assert!(!app.secret_unset());
    }
}
