//! xpire: the fork's own features, ported from doiksub and lustx-patches.
//! Phase 1 local-only except fake typing. Phase 2 adds the medium
//! systems; anything that logs or changes what others see is off
//! until asked here.

use iced::Element;
use iced::widget::{column, text};
use yapfast_core::application::{FakeAct, Xpire2Act};
use yapfast_core::i18n::tr;

use super::{Pref, pref};
use crate::layout::Xpire2Field;
use crate::settings::{Card, Key, Page};
use crate::{app::Message, controls, form};

impl<'a> Page<'a> {
    pub(in crate::settings) fn xpire_page(self) -> Element<'a, Message> {
        let look = self.cx.look;
        let theme = look.theme;
        let prefs = &self.cx.layout.prefs;
        let state = self.cx.state;
        let silent = !prefs.share_typing.unwrap_or(true);
        let cap = prefs.xpire_retention_cap.unwrap_or(500);
        let caps = form::buttons([0usize, 100, 500, 2000].into_iter().map(|choice| {
            let label = if choice == 0 {
                tr("None").to_owned()
            } else {
                choice.to_string()
            };
            let kind = if choice == cap {
                controls::Kind::Primary
            } else {
                controls::Kind::Ghost
            };
            controls::action(
                theme,
                label,
                kind,
                Some(pref(Pref::XpireRetentionCap(choice))),
            )
            .small()
            .into()
        }));
        let fake_button = |label: &'static str, hint: &'static str, act: FakeAct| {
            form::setting(tr(label))
                .hint(tr(hint))
                .end(
                    controls::action(
                        theme,
                        tr("Do it"),
                        controls::Kind::Ghost,
                        prefs.xpire_fake_suite.then(|| pref(Pref::XpireFake(act))),
                    )
                    .small(),
                )
                .view(look)
        };
        let act_button = |label: &'static str, hint: &'static str, act: Xpire2Act, on: bool| {
            form::setting(tr(label))
                .hint(tr(hint))
                .end(
                    controls::action(
                        theme,
                        tr("Do it"),
                        controls::Kind::Ghost,
                        on.then(|| pref(Pref::Xpire2Act(act))),
                    )
                    .small(),
                )
                .view(look)
        };
        // One phase 2 switch row.
        macro_rules! flip2 {
            ($key:expr, $field:expr) => {{
                let on = prefs.xpire2.get($field);
                self.switch($key, on, Some(pref(Pref::Xpire2($field, !on))))
                    .view(look)
            }};
        }
        let idle_buttons = form::buttons([0u64, 1, 5, 10, 30].into_iter().map(|choice| {
            let label = if choice == 0 {
                tr("Never").to_owned()
            } else {
                format!("{choice}m")
            };
            let kind = if choice == prefs.xpire2.custom_idle_minutes {
                controls::Kind::Primary
            } else {
                controls::Kind::Ghost
            };
            controls::action(
                theme,
                label,
                kind,
                Some(pref(Pref::Xpire2IdleMinutes(choice))),
            )
            .small()
            .into()
        }));
        let obs_caps = form::buttons([0usize, 500, 2000, 10000].into_iter().map(|choice| {
            let label = if choice == 0 {
                tr("None").to_owned()
            } else {
                choice.to_string()
            };
            let kind = if choice == prefs.xpire2.observation_cap {
                controls::Kind::Primary
            } else {
                controls::Kind::Ghost
            };
            controls::action(
                theme,
                label,
                kind,
                Some(pref(Pref::Xpire2ObservationCap(choice))),
            )
            .small()
            .into()
        }));
        let activity_field = form::field(
            theme,
            "settings-xpire-activity",
            tr("Playing something"),
            &prefs.xpire2.custom_activity_text,
        )
        .on_input(|text| pref(Pref::Xpire2ActivityText(text)));
        let mut log_lines = column![].spacing(4);
        for line in state.xpire_log_recent.iter().rev().take(15) {
            log_lines = log_lines.push(
                text(format!("[{}] {}", line.kind, line.text))
                    .size(13)
                    .color(theme.secondary),
            );
        }
        if state.xpire_log_recent.is_empty() {
            log_lines = log_lines.push(
                text(tr("Nothing logged yet. Turn a log on above."))
                    .size(13)
                    .color(theme.secondary),
            );
        }
        let scheduled_rows: Vec<Element<'a, Message>> = state
            .xpire_scheduled
            .as_ref()
            .map(|store| {
                store
                    .rows
                    .iter()
                    .map(|row| {
                        let label = if row.slowmode {
                            tr("Slowmode-held message")
                        } else {
                            tr("Scheduled message")
                        };
                        form::setting(label)
                            .hint(row.text.clone())
                            .end(
                                controls::action(
                                    theme,
                                    tr("Cancel"),
                                    controls::Kind::Ghost,
                                    Some(pref(Pref::Xpire2Act(Xpire2Act::CancelScheduled(row.id)))),
                                )
                                .small(),
                            )
                            .view(look)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let voice_stats = format!(
            "{} {}",
            state.xpire_voice_minutes,
            tr("voice minutes this session")
        );
        let mut card = self
            .card(Card::Xpire)
            .push(
                self.row(Key::XpireSilentTyping)
                    .switch(theme, silent, Some(pref(Pref::ShareTyping(silent))))
                    .view(look),
            )
            .push(self.flip(
                Key::XpireKeepDeleted,
                prefs.xpire_keep_deleted,
                Pref::XpireKeepDeleted,
            ))
            .push(
                self.row(Key::XpireRetention)
                    .hint(tr("The oldest kept rows go past this many."))
                    .below(caps)
                    .view(look),
            )
            .push(self.flip(
                Key::XpireCleanLinks,
                prefs.strip_tracking.unwrap_or(true),
                Pref::StripTracking,
            ))
            .push(self.flip(
                Key::XpireFakeSuite,
                prefs.xpire_fake_suite,
                Pref::XpireFakeSuite,
            ))
            .push(fake_button(
                "Fake typing here",
                "Others see you typing, even with silent typing on.",
                FakeAct::Typing,
            ))
            .push(fake_button(
                "Fake DM in the list",
                "Only on this device.",
                FakeAct::Dm,
            ))
            .push(fake_button(
                "Clear every fake",
                "Only on this device.",
                FakeAct::Clear,
            ))
            // Observation store.
            .push(flip2!(Key::XpireArchive, Xpire2Field::ArchiveMessages))
            .push(flip2!(
                Key::XpireProfileHistory,
                Xpire2Field::ProfileHistory
            ))
            .push(flip2!(Key::XpireFriendLog, Xpire2Field::FriendLog))
            .push(flip2!(Key::XpireVoiceLog, Xpire2Field::VoiceLog))
            .push(flip2!(Key::XpireAuditWatch, Xpire2Field::AuditWatch))
            .push(flip2!(Key::XpireAlertRemoved, Xpire2Field::AlertRemoved))
            .push(
                self.row(Key::XpireObservationCap)
                    .below(obs_caps)
                    .view(look),
            )
            .push(
                form::setting(tr("Local log"))
                    .hint(tr(
                        "Newest first. Only on this device, never sent anywhere.",
                    ))
                    .below(log_lines)
                    .view(look),
            )
            .push(act_button(
                "Export log and archive",
                "Writes a text file in xpire's data folder.",
                Xpire2Act::ExportObserved,
                true,
            ))
            .push(act_button(
                "Clear log and archive",
                "Forgets everything the observation store kept.",
                Xpire2Act::ClearObserved,
                true,
            ))
            // Presence.
            .push(flip2!(
                Key::XpireCustomActivity,
                Xpire2Field::CustomActivity
            ))
            .push(
                form::setting(tr("Activity name"))
                    .hint(tr("What others see after Playing."))
                    .below(activity_field)
                    .view(look),
            )
            .push(flip2!(Key::XpireCustomIdle, Xpire2Field::CustomIdle))
            .push(
                form::setting(tr("Idle after"))
                    .below(idle_buttons)
                    .view(look),
            )
            .push(flip2!(
                Key::XpireDeviceIndicators,
                Xpire2Field::DeviceIndicators
            ))
            .push(flip2!(Key::XpireFakeDeafen, Xpire2Field::FakeDeafen))
            // Composer state.
            .push(flip2!(Key::XpireDraftsPersist, Xpire2Field::DraftsPersist))
            .push(flip2!(Key::XpireScheduled, Xpire2Field::Scheduled))
            .push(act_button(
                "Schedule draft in 5 minutes",
                "The open room's draft, sent then if xpire is running.",
                Xpire2Act::ScheduleDraft(5),
                prefs.xpire2.scheduled,
            ))
            .push(act_button(
                "Schedule draft in 1 hour",
                "The open room's draft, sent then if xpire is running.",
                Xpire2Act::ScheduleDraft(60),
                prefs.xpire2.scheduled,
            ))
            .push(flip2!(Key::XpireUndoSend, Xpire2Field::UndoSend))
            .push(act_button(
                "Undo held send",
                "Take back a send undo-send is holding.",
                Xpire2Act::UndoHeld,
                state.xpire_undo.is_some(),
            ))
            .push(flip2!(Key::XpireSlowmodeQueue, Xpire2Field::SlowmodeQueue))
            // Server and media.
            .push(flip2!(
                Key::XpireHiddenThings,
                Xpire2Field::ShowHiddenThings
            ))
            .push(
                form::setting(tr("Your permissions here"))
                    .hint(if prefs.xpire2.show_hidden_things {
                        let names = self.cx.app.xpire2_permissions();
                        if names.is_empty() {
                            tr("Open a server channel to see them.").to_owned()
                        } else {
                            names.join(", ")
                        }
                    } else {
                        tr("Turn on show hidden things to see them.").to_owned()
                    })
                    .view(look),
            )
            .push(act_button(
                "Export server emoji",
                "Names and picture links, to a text file in the data folder.",
                Xpire2Act::ExportEmojis,
                true,
            ))
            .push(act_button(
                "Export loaded messages",
                "The open conversation's loaded messages, to a text file.",
                Xpire2Act::ExportLoaded,
                true,
            ))
            .push(flip2!(Key::XpireEmbedFixes, Xpire2Field::EmbedFixes))
            .push(flip2!(Key::XpireDecor, Xpire2Field::Decor))
            .push(flip2!(Key::XpireUsrbg, Xpire2Field::Usrbg))
            .push(flip2!(
                Key::XpireGifCollections,
                Xpire2Field::GifCollections
            ))
            .push(
                form::setting(tr("GIF collections"))
                    .hint(if prefs.xpire2.gif_collections_map.is_empty() {
                        tr("None yet. Snapshot your favourites below.").to_owned()
                    } else {
                        prefs
                            .xpire2
                            .gif_collections_map
                            .iter()
                            .map(|(name, urls)| format!("{name} ({})", urls.len()))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .end(
                        controls::action(
                            theme,
                            tr("Snapshot favourites"),
                            controls::Kind::Ghost,
                            prefs.xpire2.gif_collections.then(|| {
                                pref(Pref::XpireGifSnapshot(
                                    "favourites".to_owned(),
                                    state
                                        .favorite_gifs
                                        .iter()
                                        .flatten()
                                        .map(|gif| gif.url.clone())
                                        .collect(),
                                ))
                            }),
                        )
                        .small(),
                    )
                    .view(look),
            )
            // Voice.
            .push(flip2!(Key::XpireStickyVoice, Xpire2Field::StickyVoice))
            .push(act_button(
                "Rejoin last voice channel",
                "The last voice room joined this session.",
                Xpire2Act::RejoinVoice,
                state.xpire_last_voice.is_some(),
            ))
            .push(flip2!(Key::XpireJoinMuted, Xpire2Field::JoinMuted))
            .push(flip2!(Key::XpireVoiceStats, Xpire2Field::VoiceStats))
            .push(form::setting(tr("Voice time")).hint(voice_stats).view(look))
            // Easy filler.
            .push(flip2!(Key::XpireCharCounter, Xpire2Field::CharCounter))
            .push(flip2!(Key::XpireCopySuite, Xpire2Field::CopySuite))
            .push(flip2!(Key::XpireAnonFiles, Xpire2Field::AnonFilenames))
            .push(flip2!(
                Key::XpireSilentMessages,
                Xpire2Field::SilentMessages
            ));
        for row in scheduled_rows {
            card = card.push(row);
        }
        form::sections(card.view(look))
    }
}
