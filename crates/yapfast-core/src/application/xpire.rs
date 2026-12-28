//! xpire's own features as native toggles: keep deleted messages,
//! and the fake suite.
//!
//! Everything here is local-only except fake typing, which sends a
//! typing notice past silent typing. Fake rows live in memory in
//! [`AppState`](super::AppState), are marked `local`, and are merged into
//! the shown timeline after the backend's list arrives; they never enter
//! the backend, the encrypted message cache, or search, and they go when
//! the app closes. Kept deleted rows reuse [`crate::retention`], the same
//! store a `messages.retain` plugin uses, under xpire's own folder.

use std::sync::Arc;

use super::{Application, Effect};
use crate::chat::{ChatMessage, Command};
use crate::retention;

/// One fake-suite action, from a message menu or xpire's settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeAct {
    /// A copy of the message, as a local row under it.
    Message,
    /// A local system-style row under the message.
    System,
    /// The message's body replaced on this device only.
    Edit,
    /// A typing notice for the open room that others see, sent even
    /// when silent typing withholds the real one. One notice per press;
    /// Discord shows it for about ten seconds.
    Typing,
    /// A fake tag after the author's name, on this device only.
    Tag,
    /// Every fake row and edit goes.
    Clear,
}

impl Application {
    /// The arriving timeline for the selected room with xpire's local
    /// work applied: edit history recorded, deleted rows kept when asked,
    /// fake edits and rows merged in.
    pub(super) fn xpire_timeline(
        &mut self,
        room: &str,
        messages: Vec<Arc<ChatMessage>>,
        deleted: &[String],
    ) -> Vec<Arc<ChatMessage>> {
        self.xpire_risk_timeline(room, &messages);
        self.xpire2_archive(room, &messages);
        let current: Vec<Arc<ChatMessage>> = self.current_timeline();
        if self.state.xpire_keep_deleted {
            self.record_edits(&current, &messages);
        }
        let messages = self.keep_deleted(room, messages, &current, deleted);
        let messages = self.xpire3_decrypt(messages);
        let messages = self.apply_edit_history(messages);
        if self.state.xpire_fake_suite {
            self.apply_fakes(room, messages)
        } else {
            messages
        }
    }

    /// The timeline as it stood before this arrival, before plugins
    /// dressed it, so a kept row is the row as made.
    fn current_timeline(&self) -> Vec<Arc<ChatMessage>> {
        #[cfg(feature = "plugins")]
        {
            self.messages_made().as_ref().clone()
        }
        #[cfg(not(feature = "plugins"))]
        {
            self.state.messages.as_ref().clone()
        }
    }

    /// A body that changed under the same item was edited: the old body
    /// is kept, oldest first, at most ten.
    fn record_edits(&mut self, current: &[Arc<ChatMessage>], arriving: &[Arc<ChatMessage>]) {
        for old in current {
            if old.local || old.deleted || old.body.is_empty() {
                continue;
            }
            let Some(new) = arriving.iter().find(|message| message.item == old.item) else {
                continue;
            };
            if new.body == old.body || new.local {
                continue;
            }
            let history = self
                .state
                .xpire_edit_history
                .entry(old.item.clone())
                .or_default();
            if history.last() != Some(&old.body) {
                history.push(old.body.clone());
                let over = history.len().saturating_sub(10);
                history.drain(..over);
            }
        }
    }

    fn apply_edit_history(&self, messages: Vec<Arc<ChatMessage>>) -> Vec<Arc<ChatMessage>> {
        if self.state.xpire_edit_history.is_empty() {
            return messages;
        }
        messages
            .into_iter()
            .map(
                |message| match self.state.xpire_edit_history.get(&message.item) {
                    Some(history) if &message.previous != history => {
                        let mut row = (*message).clone();
                        row.previous = history.clone();
                        Arc::new(row)
                    }
                    _ => message,
                },
            )
            .collect()
    }

    /// Deleted rows stay, flagged, when xpire's setting or a retaining
    /// plugin asks. xpire's rows persist under its own folder and cap;
    /// a plugin's under the plugin store, as before.
    fn keep_deleted(
        &mut self,
        room: &str,
        messages: Vec<Arc<ChatMessage>>,
        current: &[Arc<ChatMessage>],
        deleted: &[String],
    ) -> Vec<Arc<ChatMessage>> {
        #[cfg(feature = "plugins")]
        let plugin_keeps = self
            .state
            .plugins
            .as_ref()
            .is_some_and(|plugins| plugins.retains());
        #[cfg(not(feature = "plugins"))]
        let plugin_keeps = false;
        if !self.state.xpire_keep_deleted && !plugin_keeps {
            return messages;
        }
        let kept = retention::keep(messages, current, deleted);
        let mut at = std::mem::take(&mut self.state.retained_at);
        let kept = if self.state.xpire_keep_deleted {
            match self.state.xpire_kept.as_mut() {
                Some(store) => store.restore(room, kept, &mut at),
                None => kept,
            }
        } else {
            kept
        };
        #[cfg(feature = "plugins")]
        let kept = if plugin_keeps {
            match self.state.plugins.as_mut() {
                Some(plugins) => plugins.retained.restore(room, kept, &mut at),
                None => kept,
            }
        } else {
            kept
        };
        let now = crate::clock::now_ms();
        for message in kept.iter().filter(|message| message.deleted) {
            at.entry(message.item.clone()).or_insert(now);
        }
        if self.state.xpire_keep_deleted {
            let cap = self.state.xpire_retention_cap;
            if let Some(store) = self.state.xpire_kept.as_mut() {
                store.remember_capped(room, &kept, &at, cap);
            }
        }
        #[cfg(feature = "plugins")]
        if plugin_keeps {
            if let Some(plugins) = self.state.plugins.as_mut() {
                plugins.retained.remember(room, &kept, &at);
            }
        }
        self.state.retained_at = at;
        kept
    }

    /// Fake edits overlaid on real rows, fake rows put after the row
    /// they were made under.
    fn apply_fakes(&self, room: &str, messages: Vec<Arc<ChatMessage>>) -> Vec<Arc<ChatMessage>> {
        let edits = &self.state.xpire_fake_edits;
        let rows = self.state.xpire_fakes.get(room);
        if edits.is_empty()
            && rows.is_none_or(|rows| rows.is_empty())
            && self.state.xpire_fake_tags.is_empty()
        {
            return messages;
        }
        let mut out: Vec<Arc<ChatMessage>> = Vec::with_capacity(messages.len());
        for message in messages {
            let anchor = message.item.clone();
            let mut row = message;
            if self.state.xpire_fake_tags.contains(&row.sender) && !row.author.ends_with("[fake]") {
                let mut tagged = (*row).clone();
                tagged.author = format!("{} [fake]", tagged.author);
                tagged.local = true;
                row = Arc::new(tagged);
            }
            if let Some(body) = edits.get(&anchor) {
                let mut edited = (*row).clone();
                edited.body = body.clone();
                edited.edited = true;
                edited.local = true;
                row = Arc::new(edited);
            }
            out.push(row);
            if let Some(rows) = rows {
                out.extend(
                    rows.iter()
                        .filter(|(under, _)| under == &anchor)
                        .map(|(_, fake)| Arc::clone(fake)),
                );
            }
        }
        if let Some(rows) = rows {
            let present: std::collections::HashSet<&str> =
                out.iter().map(|message| message.item.as_str()).collect();
            let loose: Vec<Arc<ChatMessage>> = rows
                .iter()
                .filter(|(under, fake)| {
                    !present.contains(under.as_str()) && !present.contains(fake.item.as_str())
                })
                .map(|(_, fake)| Arc::clone(fake))
                .collect();
            out.extend(loose);
        }
        out
    }

    /// A fake-suite action. `item` is the message it was asked on, where
    /// it needs one. Only fake typing reaches a backend.
    pub(super) fn xpire_fake(&mut self, act: FakeAct, item: Option<String>) -> Vec<Effect> {
        if !self.state.xpire_fake_suite && act != FakeAct::Clear {
            return vec![];
        }
        match act {
            FakeAct::Clear => {
                self.state.xpire_fakes.clear();
                self.state.xpire_fake_edits.clear();
                self.state.xpire_fake_tags.clear();
                self.refresh_timeline()
            }
            FakeAct::Typing => {
                let Some(room) = self.state.selected.clone() else {
                    return vec![];
                };
                vec![Effect::Backend(Command::Typing {
                    room,
                    typing: true,
                    force: true,
                })]
            }
            FakeAct::Message | FakeAct::System => {
                let (Some(room), Some(item)) = (self.state.selected.clone(), item) else {
                    return vec![];
                };
                let Some(source) = self
                    .state
                    .messages
                    .iter()
                    .find(|message| message.item == item)
                    .cloned()
                else {
                    return vec![];
                };
                self.state.xpire_fake_next += 1;
                let next = self.state.xpire_fake_next;
                let mut fake = (*source).clone();
                fake.id = format!("xpire-fake-{next}");
                fake.item = format!("f:{next}");
                fake.local = true;
                fake.deleted = false;
                fake.reactions.clear();
                fake.can_reply = false;
                fake.can_edit = false;
                fake.can_delete = false;
                fake.can_react = false;
                fake.can_forward = false;
                if act == FakeAct::System {
                    fake.body = format!("{} pinned a message. (fake)", source.author);
                    fake.formatted = false;
                    fake.notice = Some(crate::chat::Notice {
                        kind: crate::chat::NoticeKind::Pinned(None),
                        text: "pinned a message. (fake)".to_owned(),
                    });
                }
                self.state
                    .xpire_fakes
                    .entry(room)
                    .or_default()
                    .push((item, Arc::new(fake)));
                self.refresh_timeline()
            }
            FakeAct::Tag => {
                let Some(item) = item else { return vec![] };
                let Some(source) = self
                    .state
                    .messages
                    .iter()
                    .find(|message| message.item == item)
                    .cloned()
                else {
                    return vec![];
                };
                if !self.state.xpire_fake_tags.remove(&source.sender) {
                    self.state.xpire_fake_tags.insert(source.sender.clone());
                }
                self.refresh_timeline()
            }
            FakeAct::Edit => {
                let Some(item) = item else { return vec![] };
                let Some(source) = self
                    .state
                    .messages
                    .iter()
                    .find(|message| message.item == item)
                    .cloned()
                else {
                    return vec![];
                };
                match self.state.xpire_fake_edits.get(&item) {
                    Some(_) => {
                        self.state.xpire_fake_edits.remove(&item);
                    }
                    None => {
                        self.state
                            .xpire_fake_edits
                            .insert(item, format!("{}\u{200b}", source.body));
                    }
                }
                self.refresh_timeline()
            }
        }
    }

    /// The shown timeline again with fakes applied or taken away, from
    /// the rows already here. Fake rows are stripped first, so applying
    /// twice never doubles them.
    fn refresh_timeline(&mut self) -> Vec<Effect> {
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        let real: Vec<Arc<ChatMessage>> = self
            .state
            .messages
            .iter()
            .filter(|message| !message.local)
            .cloned()
            .collect();
        let shown = if self.state.xpire_fake_suite {
            self.apply_fakes(&room, real)
        } else {
            real
        };
        self.state.messages = Arc::new(shown);
        vec![]
    }

    /// Secret messages decrypt for display when the passphrase is
    /// set; the stored row stays encrypted.
    pub(super) fn xpire3_decrypt(&self, messages: Vec<Arc<ChatMessage>>) -> Vec<Arc<ChatMessage>> {
        let xp = &self.state.xpire2;
        if !xp.secret_messages || xp.secret_passphrase.is_empty() {
            return messages;
        }
        messages
            .into_iter()
            .map(|message| {
                if super::xpire3::is_secret(&message.body)
                    && let Some(plain) =
                        super::xpire3::secret_decrypt_cached(&message.body, &xp.secret_passphrase)
                {
                    let mut row = (*message).clone();
                    row.body = plain;
                    row.local = true;
                    Arc::new(row)
                } else {
                    message
                }
            })
            .collect()
    }

    /// One kept deleted row goes for good: off screen, out of xpire's
    /// store, and out of the edit history.
    pub(super) fn xpire_hide_deleted(&mut self, item: &str) -> Vec<Effect> {
        if let (Some(room), Some(store)) =
            (self.state.selected.clone(), self.state.xpire_kept.as_mut())
        {
            store.forget(&room, item);
        }
        self.state.retained_at.remove(item);
        self.state.xpire_edit_history.remove(item);
        let shown: Vec<Arc<ChatMessage>> = self
            .state
            .messages
            .iter()
            .filter(|message| !(message.deleted && message.item == item))
            .cloned()
            .collect();
        self.state.messages = Arc::new(shown);
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::Action;

    fn row(item: &str, body: &str) -> Arc<ChatMessage> {
        Arc::new(ChatMessage {
            id: item.to_owned(),
            item: item.to_owned(),
            author: "sam".to_owned(),
            body: body.to_owned(),
            timestamp: 10,
            ..ChatMessage::default()
        })
    }

    fn app() -> Application {
        let mut app = Application::default();
        app.state.selected = Some("room".to_owned());
        app.state.messages = Arc::new(vec![row("d:1", "hello")]);
        app
    }

    #[test]
    fn fake_rows_are_local_and_clear_removes_them() {
        let mut app = app();
        app.dispatch(Action::XpireFakeSuite(true));
        app.dispatch(Action::XpireFake(FakeAct::Message, Some("d:1".into())));
        let shown = &app.state.messages;
        assert_eq!(shown.len(), 2);
        assert!(shown[1].local);
        // A fresh timeline from the backend keeps the fake, once.
        let again = app.xpire_timeline("room", vec![row("d:1", "hello")], &[]);
        assert_eq!(again.len(), 2);
        app.dispatch(Action::XpireFake(FakeAct::Clear, None));
        assert_eq!(app.state.messages.len(), 1);
        assert!(!app.state.messages[0].local);
    }

    #[test]
    fn fake_typing_forces_a_typing_notice() {
        let mut app = app();
        app.dispatch(Action::XpireFakeSuite(true));
        let effects = app.dispatch(Action::XpireFake(FakeAct::Typing, None));
        assert!(matches!(
            effects.as_slice(),
            [Effect::Backend(Command::Typing {
                typing: true,
                force: true,
                ..
            })]
        ));
    }

    #[test]
    fn keep_deleted_tombstones_and_records_edits() {
        let mut app = app();
        app.dispatch(Action::XpireKeepDeleted(true));
        app.dispatch(Action::XpireRetentionCap(500));
        // An edit arrives: the old body is history on the new row.
        let edited = app.xpire_timeline("room", vec![row("d:1", "hello again")], &[]);
        assert_eq!(edited[0].previous, vec!["hello".to_owned()]);
        app.state.messages = Arc::new(edited);
        // Then the backend says it was deleted: the row stays, flagged,
        // history and all.
        let gone = app.xpire_timeline("room", vec![], &["d:1".to_owned()]);
        assert_eq!(gone.len(), 1);
        assert!(gone[0].deleted);
        assert_eq!(gone[0].body, "hello again");
        assert_eq!(gone[0].previous, vec!["hello".to_owned()]);
        // Hiding it forgets it.
        app.state.messages = Arc::new(gone);
        app.dispatch(Action::XpireHideDeleted("d:1".into()));
        assert!(app.state.messages.is_empty());
    }

    #[test]
    fn sequential_deletions_both_stay_through_a_refresh() {
        let mut app = app();
        app.dispatch(Action::XpireKeepDeleted(true));
        app.state.messages = Arc::new(vec![
            row("d:1", "one"),
            row("d:2", "two"),
            row("d:3", "three"),
        ]);
        // d:2 is deleted, then d:3 is deleted in a later arrival, then an
        // unrelated refresh brings a new row. Neither tombstone may clear
        // itself or be evicted by the other deletion.
        let first = app.xpire_timeline(
            "room",
            vec![row("d:1", "one"), row("d:3", "three")],
            &["d:2".to_owned()],
        );
        app.state.messages = Arc::new(first);
        let second = app.xpire_timeline("room", vec![row("d:1", "one")], &["d:3".to_owned()]);
        app.state.messages = Arc::new(second);
        let refreshed =
            app.xpire_timeline("room", vec![row("d:1", "one"), row("d:4", "four")], &[]);
        let items: Vec<(&str, bool)> = refreshed
            .iter()
            .map(|message| (message.item.as_str(), message.deleted))
            .collect();
        assert_eq!(
            items,
            vec![("d:1", false), ("d:2", true), ("d:3", true), ("d:4", false)]
        );
    }

    #[test]
    fn without_keep_deleted_a_deletion_just_goes() {
        let mut app = app();
        let gone = app.xpire_timeline("room", vec![], &["d:1".to_owned()]);
        assert!(gone.is_empty());
    }

    #[test]
    fn a_live_row_a_later_window_omits_is_not_marked_deleted() {
        let mut app = app();
        app.dispatch(Action::XpireKeepDeleted(true));
        app.state.messages = Arc::new(vec![row("d:1", "one"), row("n:99", "yo")]);
        // The window moved on and the pending row's echo landed as d:2.
        // Neither absence is a deletion.
        let shown = app.xpire_timeline("room", vec![row("d:2", "yo")], &[]);
        let items: Vec<(&str, bool)> = shown
            .iter()
            .map(|message| (message.item.as_str(), message.deleted))
            .collect();
        assert_eq!(items, vec![("d:2", false)]);
    }
}
