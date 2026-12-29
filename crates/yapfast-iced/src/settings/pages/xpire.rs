//! xpire: the fork's own features.
//! Local-only except fake typing; anything that logs or changes what
//! others see is off until asked here.

use iced::Element;
use iced::widget::{column, text};
use yapfast_core::application::{FakeAct, Xpire2Act};
use yapfast_core::i18n::tr;

use super::{Pref, pref};
use crate::layout::Xpire2Field;
use crate::settings::{Card, Key, Page, Section};
use crate::{app::Message, controls, form};

impl<'a> Page<'a> {
    pub(in crate::settings) fn xpire_page(self, section: Section) -> Element<'a, Message> {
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
        // One xpire switch row.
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
        let rpc = &prefs.xpire2.rpc;
        let rpc_field = |label: &'static str,
                         hint: &'static str,
                         id: &'static str,
                         placeholder: &'static str,
                         field: yapfast_core::chat::RpcField| {
            form::setting(tr(label))
                .hint(tr(hint))
                .below(
                    form::field(theme, id, tr(placeholder), rpc.get(field))
                        .on_input(move |text| pref(Pref::XpireRpcText(field, text))),
                )
                .view(look)
        };
        let kind_buttons = form::buttons(
            [
                (0u8, "Playing"),
                (1, "Streaming"),
                (2, "Listening"),
                (3, "Watching"),
                (4, "Custom"),
                (5, "Competing"),
            ]
            .into_iter()
            .map(|(choice, label)| {
                let kind = if choice == rpc.kind {
                    controls::Kind::Primary
                } else {
                    controls::Kind::Ghost
                };
                controls::action(
                    theme,
                    tr(label),
                    kind,
                    Some(pref(Pref::XpireRpcKind(choice))),
                )
                .small()
                .into()
            }),
        );
        let timestamp_buttons = form::buttons(
            [
                (0u8, "No timestamps"),
                (1, "Elapsed"),
                (2, "Remaining"),
                (3, "Custom times"),
            ]
            .into_iter()
            .map(|(choice, label)| {
                let kind = if choice == rpc.timestamp_mode {
                    controls::Kind::Primary
                } else {
                    controls::Kind::Ghost
                };
                controls::action(
                    theme,
                    tr(label),
                    kind,
                    Some(pref(Pref::XpireRpcTimestamps(choice))),
                )
                .small()
                .into()
            }),
        );
        let rpc_error = rpc.validation_error().map(|error| tr(error).to_owned());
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
        let mut card = match section {
            Section::XpireGhost => self
                .card(Card::XpireGhost)
                .push(
                    self.row(Key::XpireSilentTyping)
                        .switch(theme, silent, Some(pref(Pref::ShareTyping(silent))))
                        .view(look),
                )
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
                    "Clear every fake",
                    "Only on this device.",
                    FakeAct::Clear,
                ))
                .push(flip2!(Key::XpireFakeDeafen, Xpire2Field::FakeDeafen))
                .push(flip2!(
                    Key::XpireSilentMessages,
                    Xpire2Field::SilentMessages
                ))
                .push(flip2!(Key::XpireAnonFiles, Xpire2Field::AnonFilenames))
                .push(flip2!(
                    Key::XpirePrivateNotifications,
                    Xpire2Field::PrivateNotifications
                ))
                .push(flip2!(
                    Key::XpireHideRichPresence,
                    Xpire2Field::HideRichPresence
                )),
            Section::XpireRpc => self
                .card(Card::XpireRpc)
                .push(flip2!(
                    Key::XpireCustomActivity,
                    Xpire2Field::CustomActivity
                ))
                .push(
                    form::setting(tr("Activity type"))
                        .below(kind_buttons)
                        .view(look),
                )
                .push(rpc_field(
                    "Name",
                    "The activity's name, like a game's title.",
                    "settings-xpire-rpc-name",
                    "Playing something",
                    yapfast_core::chat::RpcField::Name,
                ))
                .push(rpc_field(
                    "Details",
                    "The first line under the name.",
                    "settings-xpire-rpc-details",
                    "Details",
                    yapfast_core::chat::RpcField::Details,
                ))
                .push(rpc_field(
                    "State",
                    "The second line under the name. A custom status's text goes here.",
                    "settings-xpire-rpc-state",
                    "State",
                    yapfast_core::chat::RpcField::State,
                ))
                .push(rpc_field(
                    "Application id",
                    "Numbers only. Needed for pictures, and names the app others see.",
                    "settings-xpire-rpc-app",
                    "Application id",
                    yapfast_core::chat::RpcField::ApplicationId,
                ))
                .push(rpc_field(
                    "Stream link",
                    "Twitch or YouTube, for streaming.",
                    "settings-xpire-rpc-stream",
                    "https://twitch.tv/you",
                    yapfast_core::chat::RpcField::StreamUrl,
                ))
                .push(rpc_field(
                    "Large image",
                    "An image link, asset name, or asset id from the application.",
                    "settings-xpire-rpc-large",
                    "Large image",
                    yapfast_core::chat::RpcField::LargeImage,
                ))
                .push(rpc_field(
                    "Large image text",
                    "Shown when someone hovers the large image.",
                    "settings-xpire-rpc-large-text",
                    "Large image text",
                    yapfast_core::chat::RpcField::LargeText,
                ))
                .push(rpc_field(
                    "Small image",
                    "An image link, asset name, or asset id from the application.",
                    "settings-xpire-rpc-small",
                    "Small image",
                    yapfast_core::chat::RpcField::SmallImage,
                ))
                .push(rpc_field(
                    "Small image text",
                    "Shown when someone hovers the small image.",
                    "settings-xpire-rpc-small-text",
                    "Small image text",
                    yapfast_core::chat::RpcField::SmallText,
                ))
                .push(rpc_field(
                    "Button 1 label",
                    "Up to 32 characters.",
                    "settings-xpire-rpc-b1",
                    "Button label",
                    yapfast_core::chat::RpcField::Button1Label,
                ))
                .push(rpc_field(
                    "Button 1 link",
                    "Where the first button goes.",
                    "settings-xpire-rpc-b1-url",
                    "https://example.com",
                    yapfast_core::chat::RpcField::Button1Url,
                ))
                .push(rpc_field(
                    "Button 2 label",
                    "Up to 32 characters.",
                    "settings-xpire-rpc-b2",
                    "Button label",
                    yapfast_core::chat::RpcField::Button2Label,
                ))
                .push(rpc_field(
                    "Button 2 link",
                    "Where the second button goes.",
                    "settings-xpire-rpc-b2-url",
                    "https://example.com",
                    yapfast_core::chat::RpcField::Button2Url,
                ))
                .push(rpc_field(
                    "Party id",
                    "Any text identifying the party.",
                    "settings-xpire-rpc-party",
                    "Party id",
                    yapfast_core::chat::RpcField::PartyId,
                ))
                .push(rpc_field(
                    "Party size now",
                    "How many are in the party.",
                    "settings-xpire-rpc-party-now",
                    "1",
                    yapfast_core::chat::RpcField::PartyCurrent,
                ))
                .push(rpc_field(
                    "Party size most",
                    "How many the party holds.",
                    "settings-xpire-rpc-party-most",
                    "4",
                    yapfast_core::chat::RpcField::PartyMax,
                ))
                .push(
                    form::setting(tr("Timestamps"))
                        .below(timestamp_buttons)
                        .view(look),
                )
                .push(rpc_field(
                    "Started minutes ago",
                    "For elapsed or remaining time. 0 starts when applied.",
                    "settings-xpire-rpc-ago",
                    "0",
                    yapfast_core::chat::RpcField::StartMinutesAgo,
                ))
                .push(rpc_field(
                    "Remaining minutes",
                    "For remaining time, from when it is applied.",
                    "settings-xpire-rpc-duration",
                    "60",
                    yapfast_core::chat::RpcField::DurationMinutes,
                ))
                .push(rpc_field(
                    "Start time",
                    "Custom start, in Unix seconds.",
                    "settings-xpire-rpc-start",
                    "Unix seconds",
                    yapfast_core::chat::RpcField::StartUnix,
                ))
                .push(rpc_field(
                    "End time",
                    "Custom end, in Unix seconds.",
                    "settings-xpire-rpc-end",
                    "Unix seconds",
                    yapfast_core::chat::RpcField::EndUnix,
                ))
                .push(
                    form::setting(tr("Rich presence check"))
                        .hint(match &rpc_error {
                            Some(error) => error.clone(),
                            None => tr("Ready. Turn it on above to show it.").to_owned(),
                        })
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
                )),
            Section::XpireComposer => self
                .card(Card::XpireComposer)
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
                .push(flip2!(Key::XpireCharCounter, Xpire2Field::CharCounter))
                .push(flip2!(Key::XpireAutoSpoiler, Xpire2Field::AutoSpoiler))
                .push(flip2!(
                    Key::XpireRemoveHidden,
                    Xpire2Field::RemoveHiddenChars
                ))
                .push(flip2!(Key::XpirePolish, Xpire2Field::PolishWording))
                .push(flip2!(Key::XpireComposerTools, Xpire2Field::ComposerTools))
                .push(flip2!(Key::XpireTextShortcuts, Xpire2Field::TextShortcuts))
                .push(flip2!(
                    Key::XpireWarnPersonal,
                    Xpire2Field::WarnPersonalInfo
                ))
                .push(flip2!(Key::XpireReplyNoPing, Xpire2Field::ReplyNoPing)),
            Section::XpireServerMedia => self
                .card(Card::XpireServerMedia)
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
                .push(flip2!(
                    Key::XpireGifCollections,
                    Xpire2Field::GifCollections
                ))
                .push(flip2!(
                    Key::XpireCleanChannelNames,
                    Xpire2Field::CleanChannelNames
                ))
                .push(flip2!(Key::XpireHideMedia, Xpire2Field::HideMedia))
                .push(flip2!(
                    Key::XpireRevealSpoilers,
                    Xpire2Field::RevealSpoilers
                ))
                .push(flip2!(Key::XpireHideWords, Xpire2Field::HideWordsOn))
                .push(
                    form::setting(tr("Hidden words"))
                        .hint(tr("Comma separated. Matching messages are hidden."))
                        .below(
                            form::field(
                                theme,
                                "settings-xpire-hide-words",
                                tr("word, another word"),
                                &prefs.xpire2.hide_words,
                            )
                            .on_input(|text| pref(Pref::XpireText("hide_words", text))),
                        )
                        .view(look),
                )
                .push(flip2!(Key::XpirePastelNames, Xpire2Field::PastelNames))
                .push(flip2!(Key::XpireClipLong, Xpire2Field::ClipLongMessages))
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
                ),
            Section::XpireVoice => self
                .card(Card::XpireVoice)
                .push(flip2!(Key::XpireStickyVoice, Xpire2Field::StickyVoice))
                .push(act_button(
                    "Rejoin last voice channel",
                    "The last voice room joined this session.",
                    Xpire2Act::RejoinVoice,
                    prefs.xpire2.sticky_voice && state.xpire_last_voice.is_some(),
                ))
                .push(flip2!(Key::XpireJoinMuted, Xpire2Field::JoinMuted))
                .push(flip2!(Key::XpireVoiceStats, Xpire2Field::VoiceStats))
                .push(if prefs.xpire2.voice_stats {
                    form::setting(tr("Voice time")).hint(voice_stats).view(look)
                } else {
                    iced::widget::Space::new().height(0).into()
                }),
            Section::XpireLogs => self
                .card(Card::XpireLogs)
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
                )),
            Section::XpireQol => self
                .card(Card::XpireQol)
                .push(self.flip(
                    Key::XpireCleanLinks,
                    prefs.strip_tracking.unwrap_or(true),
                    Pref::StripTracking,
                ))
                .push(flip2!(Key::XpireCopySuite, Xpire2Field::CopySuite))
                .push(flip2!(Key::XpireTrustLinks, Xpire2Field::TrustLinks))
                .push(flip2!(
                    Key::XpireSkipDeleteConfirm,
                    Xpire2Field::SkipDeleteConfirm
                ))
                .push(
                    form::setting(tr("Notes"))
                        .hint(tr("One global note, kept on this device."))
                        .below(
                            form::field(
                                theme,
                                "settings-xpire-server-notes",
                                tr("Notes"),
                                &prefs.xpire2.server_notes,
                            )
                            .on_input(|text| pref(Pref::XpireText("server_notes", text))),
                        )
                        .view(look),
                )
                .push(act_button(
                    "Export friends",
                    "Names and ids, to a text file in the data folder.",
                    Xpire2Act::ExportFriends,
                    true,
                ))
                .push(act_button(
                    "Remind me in 5 minutes",
                    "A notice here when the time passes. Local only.",
                    Xpire2Act::RemindMe(5),
                    true,
                ))
                .push(act_button(
                    "Remind me in 30 minutes",
                    "A notice here when the time passes. Local only.",
                    Xpire2Act::RemindMe(30),
                    true,
                ))
                .push(
                    form::setting(tr("Status presets"))
                        .hint(tr(
                            "Fill the rich presence state line. Turn it on under RPC.",
                        ))
                        .below(form::buttons(
                            ["busy", "away", "focus", "offline-ish"]
                                .into_iter()
                                .map(|preset| {
                                    controls::action(
                                        theme,
                                        preset,
                                        controls::Kind::Ghost,
                                        Some(pref(Pref::XpireRpcText(
                                            yapfast_core::chat::RpcField::State,
                                            preset.to_owned(),
                                        ))),
                                    )
                                    .small()
                                    .into()
                                }),
                        ))
                        .view(look),
                )
                .push(
                    form::setting(tr("Diagnostics"))
                        .hint(format!(
                            "xpire {} · {} log lines · {} scheduled",
                            env!("CARGO_PKG_VERSION"),
                            state.xpire_log_recent.len(),
                            state
                                .xpire_scheduled
                                .as_ref()
                                .map(|store| store.rows.len())
                                .unwrap_or_default()
                        ))
                        .view(look),
                ),
            _ => unreachable!("xpire pages only"),
        };
        if section == Section::XpireComposer {
            for row in scheduled_rows {
                card = card.push(row);
            }
        }
        if section == Section::XpireComposer {
            card = card.push(flip2!(
                Key::XpireCompressUploads,
                Xpire2Field::CompressUploads
            ));
        }
        if section == Section::XpireComposer {
            card = card.push(flip2!(
                Key::XpireWatermarkUploads,
                Xpire2Field::WatermarkUploads
            ));
        }
        if section == Section::XpireComposer {
            card = card.push(flip2!(Key::XpireMakeGif, Xpire2Field::MakeGif));
        }
        if section == Section::XpireGhost {
            card = card.push(flip2!(Key::XpireStripExif, Xpire2Field::StripExif));
        }
        if section == Section::XpireServerMedia {
            card = card.push(flip2!(Key::XpireZipPreview, Xpire2Field::ZipPreview));
        }
        if section == Section::XpireServerMedia {
            card = card.push(flip2!(
                Key::XpireTranslateMessages,
                Xpire2Field::TranslateMessages
            ));
        }
        if section == Section::XpireServerMedia {
            card = card.push(flip2!(Key::XpireReviewdb, Xpire2Field::Reviewdb));
        }
        if section == Section::XpireServerMedia {
            card = card.push(flip2!(Key::XpireDearrow, Xpire2Field::Dearrow));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(Key::XpirePingForward, Xpire2Field::PingForward));
        }
        if section == Section::XpireComposer {
            card = card.push(flip2!(Key::XpireBigUpload, Xpire2Field::BigUpload));
        }
        if section == Section::XpireVoice {
            card = card.push(flip2!(Key::XpireCallRecorder, Xpire2Field::CallRecorder));
        }
        if section == Section::XpireLogs {
            card = card.push(flip2!(Key::XpireHistoryExport, Xpire2Field::HistoryExport));
        }
        if section == Section::XpireGhost {
            card = card.push(flip2!(
                Key::XpireSecretMessages,
                Xpire2Field::SecretMessages
            ));
        }
        if section == Section::XpireQol {
            card = card.push(
                form::setting(tr("Account-risk warning"))
                    .hint(tr("The switches below automate account actions. Discord can flag or ban the account for them. Every one is off, and the master switch must be on too."))
                    .view(look),
            );
            card = card.push(flip2!(Key::XpireRiskMaster, Xpire2Field::RiskMaster));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(Key::XpireRiskMimic, Xpire2Field::RiskMimic));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(Key::XpireRiskAutoReact, Xpire2Field::RiskAutoReact));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(
                Key::XpireRiskPlatformSpoof,
                Xpire2Field::RiskPlatformSpoof
            ));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(
                Key::XpireRiskBulkDelete,
                Xpire2Field::RiskBulkDelete
            ));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(
                Key::XpireRiskFastDelete,
                Xpire2Field::RiskFastDelete
            ));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(
                Key::XpireRiskFollowVoice,
                Xpire2Field::RiskFollowVoice
            ));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(
                Key::XpireRiskGhostMessages,
                Xpire2Field::RiskGhostMessages
            ));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(
                Key::XpireRiskTypingSpoofer,
                Xpire2Field::RiskTypingSpoofer
            ));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(Key::XpireRiskNoPtt, Xpire2Field::RiskNoPtt));
        }
        if section == Section::XpireQol {
            card = card.push(flip2!(Key::XpireRiskQuestAuto, Xpire2Field::RiskQuestAuto));
            if !state.xpire_auto.quest_status.is_empty() {
                card = card.push(
                    form::setting(tr("Quest automation"))
                        .hint(state.xpire_auto.quest_status.clone())
                        .view(look),
                );
            }
            card = card.push(flip2!(Key::XpireRiskBadgeAuto, Xpire2Field::RiskBadgeAuto));
            if !state.xpire_auto.badge_status.is_empty() {
                card = card.push(
                    form::setting(tr("Badge automation"))
                        .hint(state.xpire_auto.badge_status.clone())
                        .view(look),
                );
            }
        }
        if section == Section::XpireGhost {
            card = card.push(
                form::setting(tr("Secret passphrase"))
                    .hint(tr(
                        "Used to encrypt and decrypt secret messages. Stored on this device in plain text; anyone with the data folder can read it.",
                    ))
                    .below(
                        form::field(
                            theme,
                            "settings-xpire-secret-passphrase",
                            tr("Secret passphrase"),
                            &prefs.xpire2.secret_passphrase,
                        )
                        .on_input(|text| pref(Pref::XpireText("secret_passphrase", text))),
                    )
                    .view(look),
            );
        }
        if section == Section::XpireComposer {
            card = card.push(
                form::setting(tr("Watermark text"))
                    .hint(tr("Stamped on pictures you send when watermarking is on."))
                    .below(
                        form::field(
                            theme,
                            "settings-xpire-watermark-text",
                            tr("Watermark text"),
                            &prefs.xpire2.watermark_text,
                        )
                        .on_input(|text| pref(Pref::XpireText("watermark_text", text))),
                    )
                    .view(look),
            );
        }
        if section == Section::XpireQol {
            card = card.push(
                form::setting(tr("Ping forward address"))
                    .hint(tr("Your ntfy topic or webhook address, https."))
                    .below(
                        form::field(
                            theme,
                            "settings-xpire-ping-url",
                            tr("Ping forward address"),
                            &prefs.xpire2.ping_url,
                        )
                        .on_input(|text| pref(Pref::XpireText("ping_url", text))),
                    )
                    .view(look),
            );
        }
        if section == Section::XpireQol {
            card = card.push(
                form::setting(tr("Mimic user"))
                    .hint(tr("A user id or exact author name. Their new messages in the open room are sent as yours. Account risk."))
                    .below(
                        form::field(
                            theme,
                            "settings-xpire-mimic-user",
                            tr("Mimic user"),
                            &prefs.xpire2.mimic_user,
                        )
                        .on_input(|text| pref(Pref::XpireText("mimic_user", text))),
                    )
                    .view(look),
            );
            card = card.push(
                form::setting(tr("Follow voice user id"))
                    .hint(tr(
                        "xpire joins the voice channel this user is in. Account risk.",
                    ))
                    .below(
                        form::field(
                            theme,
                            "settings-xpire-follow-user",
                            tr("Follow voice user id"),
                            &prefs.xpire2.follow_user,
                        )
                        .on_input(|text| pref(Pref::XpireText("follow_user", text))),
                    )
                    .view(look),
            );
        }
        if section == Section::XpireComposer {
            card = card.push(
                form::setting(tr("Upload address"))
                    .hint(tr("Your big-file upload endpoint, https."))
                    .below(
                        form::field(
                            theme,
                            "settings-xpire-upload-url",
                            tr("Upload address"),
                            &prefs.xpire2.upload_url,
                        )
                        .on_input(|text| pref(Pref::XpireText("upload_url", text))),
                    )
                    .view(look),
            );
        }
        if section == Section::XpireComposer {
            card = card.push(act_button(
                "Upload staged file to host",
                "The open room's first staged file goes to your upload address; the returned link joins your draft.",
                Xpire2Act::UploadStaged,
                prefs.xpire2.big_upload && !prefs.xpire2.upload_url.trim().is_empty(),
            ));
        }
        if section == Section::XpireServerMedia {
            card = card.push(
                form::setting(tr("Translation service address"))
                    .hint(tr("A LibreTranslate-compatible endpoint, https."))
                    .below(
                        form::field(
                            theme,
                            "settings-xpire-translate-url",
                            tr("Translation service address"),
                            &prefs.xpire2.translate_url,
                        )
                        .on_input(|text| pref(Pref::XpireText("translate_url", text))),
                    )
                    .view(look),
            );
        }
        if section == Section::XpireLogs {
            card = card.push(act_button(
                "Export channel history",
                "Loaded plus archived messages, capped, to a local file.",
                Xpire2Act::ExportHistory,
                prefs.xpire2.history_export,
            ));
        }
        if section == Section::XpireVoice {
            card = card.push(act_button(
                "Start or stop recording",
                "Records what you hear in a Discord call, not your microphone. A bar at the top of the window shows the whole time and stops it; leaving the call stops it too. Tell the call first.",
                Xpire2Act::ToggleRecording,
                prefs.xpire2.call_recorder,
            ));
            if state.xpire_recording_since.is_some() {
                card = card.push(
                    form::setting(tr("Recording now"))
                        .hint(match &state.xpire_recording_path {
                            Some(path) => {
                                format!("{} {}", tr("Recording what you hear to"), path.display())
                            }
                            None => tr("The call recorder is on. Stop it above.").to_owned(),
                        })
                        .view(look),
                );
            }
        }
        if section == Section::XpireQol {
            card = card.push(act_button(
                "Bulk delete my loaded messages",
                "Slow, one at a time, cancellable below. Account risk.",
                Xpire2Act::BulkDeleteOwn,
                prefs.xpire2.risk_master && prefs.xpire2.risk_bulk_delete,
            ));
            card = card.push(act_button(
                "Cancel bulk delete",
                "Stops the queue where it is.",
                Xpire2Act::CancelBulkDelete,
                true,
            ));
            card = card.push(act_button(
                "Test ping forwarding",
                "Posts a test ping to your address.",
                Xpire2Act::External("ping"),
                prefs.xpire2.ping_forward,
            ));
        }
        if section == Section::XpireServerMedia {
            card = card.push(act_button(
                "Read reviews for last sender",
                "ReviewDB reviews for whoever sent the newest loaded message.",
                Xpire2Act::External("reviews"),
                prefs.xpire2.reviewdb,
            ));
            card = card.push(act_button(
                "DeArrow title for draft link",
                "Put a YouTube link in the draft, then ask.",
                Xpire2Act::External("dearrow"),
                prefs.xpire2.dearrow,
            ));
            card = card.push(act_button(
                "Translate draft",
                "Sends the draft to your translation service.",
                Xpire2Act::External("translate"),
                prefs.xpire2.translate_messages,
            ));
            card = card.push(
                form::setting(tr("Copy collection links"))
                    .hint(tr(
                        "Every GIF collection link, one per line, to the clipboard.",
                    ))
                    .end(
                        controls::action(
                            theme,
                            tr("Do it"),
                            controls::Kind::Ghost,
                            (!prefs.xpire2.gif_collections_map.is_empty())
                                .then(|| pref(Pref::XpireGifCopy)),
                        )
                        .small(),
                    )
                    .view(look),
            );
            card = card.push(
                form::setting(tr("Clear collection"))
                    .hint(tr("Forget every GIF collection on this device."))
                    .end(
                        controls::action(
                            theme,
                            tr("Do it"),
                            controls::Kind::Ghost,
                            (!prefs.xpire2.gif_collections_map.is_empty())
                                .then(|| pref(Pref::XpireGifClear)),
                        )
                        .small(),
                    )
                    .view(look),
            );
            card = card.push(act_button(
                "Preview staged zip",
                "Lists a staged zip file's contents without unpacking.",
                Xpire2Act::ZipPreview,
                prefs.xpire2.zip_preview,
            ));
        }
        form::sections(card.view(look))
    }
}
