//! xpire: the fork's own features.
//! Local-only except fake typing; anything that logs or changes what
//! others see is off until asked here.
//!
//! Each feature is one row on its page: its name, what it does, its switch
//! where it has one, and a gear where it has more to set. The gear (or the
//! row) opens its dialog, where its choices, text fields, buttons and
//! status lines live. A feature that is only a switch has no gear, and a
//! press anywhere on its row flips it.

use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};
use yapfast_core::application::{FakeAct, Xpire2Act};
use yapfast_core::chat::RpcField;
use yapfast_core::i18n::{later, tr};

use super::{Pref, pref};
use crate::layout::Xpire2Field;
use crate::pictures::Icon;
use crate::settings::{Card, Event, Key, Page, Section};
use crate::{app::Message, controls, form};

/// An xpire feature's settings dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    FakeSuite,
    SecretMessages,
    CustomActivity,
    CustomIdle,
    Scheduled,
    UndoSend,
    SlowmodeQueue,
    Polish,
    Watermark,
    BigUpload,
    HiddenThings,
    GifCollections,
    HideWords,
    ZipPreview,
    Translate,
    Reviewdb,
    Dearrow,
    StickyVoice,
    VoiceStats,
    CallRecorder,
    KeepDeleted,
    Observation,
    HistoryExport,
    Notes,
    Reminders,
    ForwardPings,
    Mimic,
    BulkDelete,
    FollowVoice,
    AutoQuests,
    CompleteBadges,
}

impl Modal {
    /// The page its feature's row is on.
    pub(crate) const fn section(self) -> Section {
        match self {
            Modal::FakeSuite | Modal::SecretMessages => Section::XpireGhost,
            Modal::CustomActivity | Modal::CustomIdle => Section::XpireRpc,
            Modal::Scheduled
            | Modal::UndoSend
            | Modal::SlowmodeQueue
            | Modal::Polish
            | Modal::Watermark
            | Modal::BigUpload => Section::XpireComposer,
            Modal::HiddenThings
            | Modal::GifCollections
            | Modal::HideWords
            | Modal::ZipPreview
            | Modal::Translate
            | Modal::Reviewdb
            | Modal::Dearrow => Section::XpireServerMedia,
            Modal::StickyVoice | Modal::VoiceStats | Modal::CallRecorder => Section::XpireVoice,
            Modal::KeepDeleted | Modal::Observation | Modal::HistoryExport => Section::XpireLogs,
            Modal::Notes
            | Modal::Reminders
            | Modal::ForwardPings
            | Modal::Mimic
            | Modal::BulkDelete
            | Modal::FollowVoice
            | Modal::AutoQuests
            | Modal::CompleteBadges => Section::XpireQol,
        }
    }

    /// Its feature's catalog row, where it has one: the dialog takes its
    /// title and line from there.
    fn key(self) -> Option<Key> {
        Some(match self {
            Modal::FakeSuite => Key::XpireFakeSuite,
            Modal::SecretMessages => Key::XpireSecretMessages,
            Modal::CustomActivity => Key::XpireCustomActivity,
            Modal::CustomIdle => Key::XpireCustomIdle,
            Modal::Scheduled => Key::XpireScheduled,
            Modal::UndoSend => Key::XpireUndoSend,
            Modal::SlowmodeQueue => Key::XpireSlowmodeQueue,
            Modal::Polish => Key::XpirePolish,
            Modal::Watermark => Key::XpireWatermarkUploads,
            Modal::BigUpload => Key::XpireBigUpload,
            Modal::HiddenThings => Key::XpireHiddenThings,
            Modal::GifCollections => Key::XpireGifCollections,
            Modal::HideWords => Key::XpireHideWords,
            Modal::ZipPreview => Key::XpireZipPreview,
            Modal::Translate => Key::XpireTranslateMessages,
            Modal::Reviewdb => Key::XpireReviewdb,
            Modal::Dearrow => Key::XpireDearrow,
            Modal::StickyVoice => Key::XpireStickyVoice,
            Modal::VoiceStats => Key::XpireVoiceStats,
            Modal::CallRecorder => Key::XpireCallRecorder,
            Modal::KeepDeleted => Key::XpireKeepDeleted,
            Modal::HistoryExport => Key::XpireHistoryExport,
            Modal::ForwardPings => Key::XpirePingForward,
            Modal::Mimic => Key::XpireRiskMimic,
            Modal::BulkDelete => Key::XpireRiskBulkDelete,
            Modal::FollowVoice => Key::XpireRiskFollowVoice,
            Modal::AutoQuests => Key::XpireRiskQuestAuto,
            Modal::CompleteBadges => Key::XpireRiskBadgeAuto,
            Modal::Observation | Modal::Notes | Modal::Reminders => return None,
        })
    }

    fn title(self) -> &'static str {
        match self.key() {
            Some(key) => key.entry().label,
            None => match self {
                Modal::Observation => later("Observation log"),
                Modal::Notes => later("Notes"),
                _ => later("Reminders"),
            },
        }
    }

    fn hint(self) -> &'static str {
        match self.key() {
            Some(key) => key.entry().hint,
            None => match self {
                Modal::Observation => {
                    later("Archive, profile, friend, voice and audit logs, on this device.")
                }
                Modal::Notes => later("One global note, kept on this device."),
                _ => later("A notice here when the time passes. Local only."),
            },
        }
    }
}

/// The dialog a catalog setting lives in, for a search that led to it:
/// the observation log's switches and cap, keep-deleted's cap, and polish
/// wording's picks. A feature's own row is on its page, so it has none.
pub(crate) fn modal_for_key(key: Key) -> Option<Modal> {
    Some(match key {
        Key::XpireRetention => Modal::KeepDeleted,
        Key::XpireArchive
        | Key::XpireProfileHistory
        | Key::XpireFriendLog
        | Key::XpireVoiceLog
        | Key::XpireAuditWatch
        | Key::XpireAlertRemoved
        | Key::XpireObservationCap => Modal::Observation,
        Key::XpirePolishCapitalizeFirst
        | Key::XpirePolishFullStop
        | Key::XpirePolishCapitalizeSentences => Modal::Polish,
        _ => return None,
    })
}

fn open(modal: Modal) -> Message {
    crate::app::settings(Event::XpireModal(Some(modal)))
}

impl<'a> Page<'a> {
    /// A feature row's gear, opening its dialog.
    fn gear(self, modal: Modal) -> Element<'a, Message> {
        self.cx
            .look
            .icon_button(Icon::Settings, tr("Settings"), open(modal))
            .into()
    }

    /// One feature's row: its catalog name and line, its gear where it has
    /// a dialog, and its switch where it has one. With a dialog the row
    /// itself opens it; without one a press anywhere on the row flips
    /// the switch, as a plain switch row does. Either way the switch,
    /// the gear and the info button keep their own clicks: a nested
    /// button takes the press, so the row's own never fires with it and
    /// a switch never flips twice.
    fn feature(
        self,
        key: Key,
        modal: Option<Modal>,
        toggle: Option<(bool, Message)>,
    ) -> Element<'a, Message> {
        let theme = self.cx.look.theme;
        let mut end = row![].spacing(8).align_y(Alignment::Center);
        if let Some(modal) = modal {
            end = end.push(self.gear(modal));
        }
        if let Some((on, message)) = &toggle {
            end = end.push(form::toggle(theme, *on, Some(message.clone())));
        }
        let row = self.row(key).end(end);
        let row = match (modal, toggle) {
            (Some(modal), _) => row.press(open(modal)),
            (None, Some((_, message))) => row.press(message),
            (None, None) => row,
        };
        row.view(self.cx.look)
    }

    /// A feature row whose switch is an xpire switch.
    fn flip2(self, key: Key, field: Xpire2Field, modal: Option<Modal>) -> Element<'a, Message> {
        let on = self.cx.layout.prefs.xpire2.get(field);
        self.feature(key, modal, Some((on, pref(Pref::Xpire2(field, !on)))))
    }

    /// A feature row with no catalog entry and no switch: a tool, whose
    /// gear opens its dialog.
    fn tool(self, label: &'static str, hint: &'static str, modal: Modal) -> Element<'a, Message> {
        form::setting(tr(label))
            .hint(tr(hint))
            .end(self.gear(modal))
            .press(open(modal))
            .view(self.cx.look)
    }

    /// A button row in a dialog, or a tool's row on its page.
    fn act_row(
        self,
        label: &'static str,
        hint: &'static str,
        act: Xpire2Act,
        on: bool,
    ) -> Element<'a, Message> {
        let theme = self.cx.look.theme;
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
            .view(self.cx.look)
    }

    fn fake_row(
        self,
        label: &'static str,
        hint: &'static str,
        act: FakeAct,
    ) -> Element<'a, Message> {
        let theme = self.cx.look.theme;
        form::setting(tr(label))
            .hint(tr(hint))
            .end(
                controls::action(
                    theme,
                    tr("Do it"),
                    controls::Kind::Ghost,
                    self.cx
                        .layout
                        .prefs
                        .xpire_fake_suite
                        .then(|| pref(Pref::XpireFake(act))),
                )
                .small(),
            )
            .view(self.cx.look)
    }

    /// A text field in a dialog, written as it's typed, as on the page.
    fn text_row(
        self,
        label: &'static str,
        hint: &'static str,
        id: &'static str,
        placeholder: &'static str,
        value: &'a str,
        which: &'static str,
    ) -> Element<'a, Message> {
        let theme = self.cx.look.theme;
        form::setting(tr(label))
            .hint(tr(hint))
            .below(
                form::field(theme, id, tr(placeholder), value)
                    .on_input(move |text| pref(Pref::XpireText(which, text))),
            )
            .view(self.cx.look)
    }

    fn rpc_row(
        self,
        label: &'static str,
        hint: &'static str,
        id: &'static str,
        placeholder: &'static str,
        field: RpcField,
    ) -> Element<'a, Message> {
        let theme = self.cx.look.theme;
        form::setting(tr(label))
            .hint(tr(hint))
            .below(
                form::field(
                    theme,
                    id,
                    tr(placeholder),
                    self.cx.layout.prefs.xpire2.rpc.get(field),
                )
                .on_input(move |text| pref(Pref::XpireRpcText(field, text))),
            )
            .view(self.cx.look)
    }

    fn status_row(self, label: &'static str, hint: String) -> Element<'a, Message> {
        form::setting(tr(label)).hint(hint).view(self.cx.look)
    }

    /// The queued messages, scheduled and slowmode-held alike, each with
    /// its Cancel: the one list both dialogs show.
    fn queued_rows(self) -> Vec<Element<'a, Message>> {
        let theme = self.cx.look.theme;
        self.cx
            .state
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
                            .view(self.cx.look)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(in crate::settings) fn xpire_page(self, section: Section) -> Element<'a, Message> {
        let look = self.cx.look;
        let prefs = &self.cx.layout.prefs;
        let state = self.cx.state;
        let silent = !prefs.share_typing.unwrap_or(true);
        let cards: Vec<Option<Element<'a, Message>>> = match section {
            Section::XpireGhost => vec![
                self.card(Card::XpireGhost)
                    .push(self.feature(
                        Key::XpireSilentTyping,
                        None,
                        Some((silent, pref(Pref::ShareTyping(silent)))),
                    ))
                    .push(self.feature(
                        Key::XpireFakeSuite,
                        Some(Modal::FakeSuite),
                        Some((
                            prefs.xpire_fake_suite,
                            pref(Pref::XpireFakeSuite(!prefs.xpire_fake_suite)),
                        )),
                    ))
                    .push(self.flip2(Key::XpireFakeDeafen, Xpire2Field::FakeDeafen, None))
                    .push(self.flip2(
                        Key::XpireSilentMessages,
                        Xpire2Field::SilentMessages,
                        None,
                    ))
                    .push(self.flip2(Key::XpireAnonFiles, Xpire2Field::AnonFilenames, None))
                    .push(self.flip2(
                        Key::XpirePrivateNotifications,
                        Xpire2Field::PrivateNotifications,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpireHideRichPresence,
                        Xpire2Field::HideRichPresence,
                        None,
                    ))
                    .push(self.flip2(Key::XpireStripExif, Xpire2Field::StripExif, None))
                    .push(self.flip2(
                        Key::XpireSecretMessages,
                        Xpire2Field::SecretMessages,
                        Some(Modal::SecretMessages),
                    ))
                    .view(look),
            ],
            Section::XpireRpc => vec![
                self.card(Card::XpireRpc)
                    .push(self.flip2(
                        Key::XpireCustomActivity,
                        Xpire2Field::CustomActivity,
                        Some(Modal::CustomActivity),
                    ))
                    .push(self.flip2(
                        Key::XpireCustomIdle,
                        Xpire2Field::CustomIdle,
                        Some(Modal::CustomIdle),
                    ))
                    .push(self.flip2(
                        Key::XpireDeviceIndicators,
                        Xpire2Field::DeviceIndicators,
                        None,
                    ))
                    .view(look),
            ],
            Section::XpireComposer => vec![
                self.card(Card::XpireComposer)
                    .push(self.flip2(Key::XpireDraftsPersist, Xpire2Field::DraftsPersist, None))
                    .push(self.flip2(
                        Key::XpireScheduled,
                        Xpire2Field::Scheduled,
                        Some(Modal::Scheduled),
                    ))
                    .push(self.flip2(
                        Key::XpireUndoSend,
                        Xpire2Field::UndoSend,
                        Some(Modal::UndoSend),
                    ))
                    .push(self.flip2(
                        Key::XpireSlowmodeQueue,
                        Xpire2Field::SlowmodeQueue,
                        Some(Modal::SlowmodeQueue),
                    ))
                    .push(self.flip2(Key::XpireCharCounter, Xpire2Field::CharCounter, None))
                    .push(self.flip2(Key::XpireAutoSpoiler, Xpire2Field::AutoSpoiler, None))
                    .push(self.flip2(
                        Key::XpireRemoveHidden,
                        Xpire2Field::RemoveHiddenChars,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpirePolish,
                        Xpire2Field::PolishWording,
                        Some(Modal::Polish),
                    ))
                    .push(self.flip2(Key::XpireComposerTools, Xpire2Field::ComposerTools, None))
                    .push(self.flip2(Key::XpireTextShortcuts, Xpire2Field::TextShortcuts, None))
                    .push(self.flip2(
                        Key::XpireWarnPersonal,
                        Xpire2Field::WarnPersonalInfo,
                        None,
                    ))
                    .push(self.flip2(Key::XpireReplyNoPing, Xpire2Field::ReplyNoPing, None))
                    .push(self.flip2(
                        Key::XpireCompressUploads,
                        Xpire2Field::CompressUploads,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpireWatermarkUploads,
                        Xpire2Field::WatermarkUploads,
                        Some(Modal::Watermark),
                    ))
                    .push(self.flip2(Key::XpireMakeGif, Xpire2Field::MakeGif, None))
                    .push(self.flip2(
                        Key::XpireBigUpload,
                        Xpire2Field::BigUpload,
                        Some(Modal::BigUpload),
                    ))
                    .view(look),
            ],
            Section::XpireServerMedia => vec![
                self.card(Card::XpireServerMedia)
                    .push(self.flip2(
                        Key::XpireHiddenThings,
                        Xpire2Field::ShowHiddenThings,
                        Some(Modal::HiddenThings),
                    ))
                    .push(self.act_row(
                        later("Export server emoji"),
                        later("Names and picture links, to a text file in the data folder."),
                        Xpire2Act::ExportEmojis,
                        true,
                    ))
                    .push(self.act_row(
                        later("Export loaded messages"),
                        later("The open conversation's loaded messages, to a text file."),
                        Xpire2Act::ExportLoaded,
                        true,
                    ))
                    .push(self.flip2(Key::XpireEmbedFixes, Xpire2Field::EmbedFixes, None))
                    .push(self.flip2(
                        Key::XpireGifCollections,
                        Xpire2Field::GifCollections,
                        Some(Modal::GifCollections),
                    ))
                    .push(self.flip2(
                        Key::XpireCleanChannelNames,
                        Xpire2Field::CleanChannelNames,
                        None,
                    ))
                    .push(self.flip2(Key::XpireHideMedia, Xpire2Field::HideMedia, None))
                    .push(self.flip2(
                        Key::XpireRevealSpoilers,
                        Xpire2Field::RevealSpoilers,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpireHideWords,
                        Xpire2Field::HideWordsOn,
                        Some(Modal::HideWords),
                    ))
                    .push(self.flip2(Key::XpirePastelNames, Xpire2Field::PastelNames, None))
                    .push(self.flip2(Key::XpireClipLong, Xpire2Field::ClipLongMessages, None))
                    .push(self.flip2(
                        Key::XpireZipPreview,
                        Xpire2Field::ZipPreview,
                        Some(Modal::ZipPreview),
                    ))
                    .push(self.flip2(
                        Key::XpireTranslateMessages,
                        Xpire2Field::TranslateMessages,
                        Some(Modal::Translate),
                    ))
                    .push(self.flip2(
                        Key::XpireReviewdb,
                        Xpire2Field::Reviewdb,
                        Some(Modal::Reviewdb),
                    ))
                    .push(self.flip2(
                        Key::XpireDearrow,
                        Xpire2Field::Dearrow,
                        Some(Modal::Dearrow),
                    ))
                    .view(look),
            ],
            Section::XpireVoice => vec![
                self.card(Card::XpireVoice)
                    .push(self.flip2(
                        Key::XpireStickyVoice,
                        Xpire2Field::StickyVoice,
                        Some(Modal::StickyVoice),
                    ))
                    .push(self.flip2(Key::XpireJoinMuted, Xpire2Field::JoinMuted, None))
                    .push(self.flip2(
                        Key::XpireVoiceStats,
                        Xpire2Field::VoiceStats,
                        Some(Modal::VoiceStats),
                    ))
                    .push(self.flip2(
                        Key::XpireCallRecorder,
                        Xpire2Field::CallRecorder,
                        Some(Modal::CallRecorder),
                    ))
                    .view(look),
            ],
            Section::XpireLogs => vec![
                self.card(Card::XpireLogs)
                    .push(self.feature(
                        Key::XpireKeepDeleted,
                        Some(Modal::KeepDeleted),
                        Some((
                            prefs.xpire_keep_deleted,
                            pref(Pref::XpireKeepDeleted(!prefs.xpire_keep_deleted)),
                        )),
                    ))
                    .push(self.tool(
                        later("Observation log"),
                        later("Archive, profile, friend, voice and audit logs, on this device."),
                        Modal::Observation,
                    ))
                    .push(self.flip2(
                        Key::XpireHistoryExport,
                        Xpire2Field::HistoryExport,
                        Some(Modal::HistoryExport),
                    ))
                    .view(look),
            ],
            Section::XpireQol => vec![
                self.card(Card::XpireQol)
                    .push(self.feature(
                        Key::XpireCleanLinks,
                        None,
                        Some((
                            prefs.strip_tracking.unwrap_or(true),
                            pref(Pref::StripTracking(!prefs.strip_tracking.unwrap_or(true))),
                        )),
                    ))
                    .push(self.flip2(Key::XpireCopySuite, Xpire2Field::CopySuite, None))
                    .push(self.flip2(Key::XpireTrustLinks, Xpire2Field::TrustLinks, None))
                    .push(self.flip2(
                        Key::XpireSkipDeleteConfirm,
                        Xpire2Field::SkipDeleteConfirm,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpirePingForward,
                        Xpire2Field::PingForward,
                        Some(Modal::ForwardPings),
                    ))
                    .push(self.tool(
                        later("Notes"),
                        later("One global note, kept on this device."),
                        Modal::Notes,
                    ))
                    .push(self.act_row(
                        later("Export friends"),
                        later("Names and ids, to a text file in the data folder."),
                        Xpire2Act::ExportFriends,
                        true,
                    ))
                    .push(self.tool(
                        later("Reminders"),
                        later("A notice here when the time passes. Local only."),
                        Modal::Reminders,
                    ))
                    .push(self.status_row(
                        later("Diagnostics"),
                        format!(
                            "xpire {} · {} log lines · {} scheduled",
                            env!("CARGO_PKG_VERSION"),
                            state.xpire_log_recent.len(),
                            state
                                .xpire_scheduled
                                .as_ref()
                                .map(|store| store.rows.len())
                                .unwrap_or_default()
                        ),
                    ))
                    .view(look),
                self.card(Card::XpireRisk)
                    .push(
                        self.row(Key::XpireRiskMaster)
                            .hint(tr("The switches under this one automate account actions. Discord can flag or ban the account for them. Every one is off, and this master switch must be on too."))
                            .switch(
                                look.theme,
                                prefs.xpire2.risk_master,
                                Some(pref(Pref::Xpire2(
                                    Xpire2Field::RiskMaster,
                                    !prefs.xpire2.risk_master,
                                ))),
                            )
                            .view(look),
                    )
                    .push(self.flip2(
                        Key::XpireRiskMimic,
                        Xpire2Field::RiskMimic,
                        Some(Modal::Mimic),
                    ))
                    .push(self.flip2(Key::XpireRiskAutoReact, Xpire2Field::RiskAutoReact, None))
                    .push(self.flip2(
                        Key::XpireRiskPlatformSpoof,
                        Xpire2Field::RiskPlatformSpoof,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpireRiskBulkDelete,
                        Xpire2Field::RiskBulkDelete,
                        Some(Modal::BulkDelete),
                    ))
                    .push(self.flip2(
                        Key::XpireRiskFastDelete,
                        Xpire2Field::RiskFastDelete,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpireRiskFollowVoice,
                        Xpire2Field::RiskFollowVoice,
                        Some(Modal::FollowVoice),
                    ))
                    .push(self.flip2(
                        Key::XpireRiskGhostMessages,
                        Xpire2Field::RiskGhostMessages,
                        None,
                    ))
                    .push(self.flip2(
                        Key::XpireRiskTypingSpoofer,
                        Xpire2Field::RiskTypingSpoofer,
                        None,
                    ))
                    .push(self.flip2(Key::XpireRiskNoPtt, Xpire2Field::RiskNoPtt, None))
                    .push(self.flip2(
                        Key::XpireRiskQuestAuto,
                        Xpire2Field::RiskQuestAuto,
                        Some(Modal::AutoQuests),
                    ))
                    .push(self.flip2(
                        Key::XpireRiskBadgeAuto,
                        Xpire2Field::RiskBadgeAuto,
                        Some(Modal::CompleteBadges),
                    ))
                    .view(look),
            ],
            _ => unreachable!("xpire pages only"),
        };
        form::sections(cards.into_iter().flatten())
    }

    /// The open feature dialog, over Settings: its head, what the feature
    /// does, and its rows in a card that scrolls when the window is short,
    /// as the plugin dialogs do.
    pub(in crate::settings) fn xpire_modal(self) -> Option<Element<'a, Message>> {
        let modal = self.s.xpire_open?;
        let look = self.cx.look;
        let theme = look.theme;
        let close = crate::app::settings(Event::XpireModal(None));
        let rows = self.modal_rows(modal);
        let mut list = column![];
        for (index, row) in rows.into_iter().enumerate() {
            if index > 0 {
                list = list.push(controls::bar(theme.raised_line, Length::Fill, 1));
            }
            list = list.push(row);
        }
        let (ground, line, radius) = (theme.raised, theme.line, theme.radius(12.0));
        let card = container(list)
            .width(Length::Fill)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(ground.into()),
                border: iced::Border {
                    color: line,
                    width: 1.0,
                    radius: radius.into(),
                },
                ..Default::default()
            });
        let window = look.window;
        let room = (window.height - 220.0).max(160.0);
        // Let the scrollbar sit in the right margin, as the plugin
        // dialogs leave it.
        let gutter = iced::Padding::ZERO.right(12);
        let scroll = container(
            crate::widgets::scroll_view(container(card).padding(gutter))
                .style(crate::style::scrollbar(theme))
                .height(Length::Shrink),
        )
        .max_height(room);
        let body = column![
            container(look.dialog_head(tr(modal.title()), close.clone())).padding(gutter),
            container(form::note(theme, tr(modal.hint()))).padding(gutter),
            scroll,
        ]
        .spacing(14)
        .padding(iced::Padding::new(20.0).right(8));
        Some(crate::theme_art::dialog(
            self.cx,
            body,
            (window.width - 32.0).min(560.0),
            close,
        ))
    }

    /// What a feature's dialog holds: its sub-options, in the order they
    /// had on its page.
    fn modal_rows(self, modal: Modal) -> Vec<Element<'a, Message>> {
        let look = self.cx.look;
        let theme = look.theme;
        let prefs = &self.cx.layout.prefs;
        let state = self.cx.state;
        let xp = &prefs.xpire2;
        // A row of choice buttons, the chosen one lit.
        let choices = |options: Vec<(String, bool, Message)>| {
            form::buttons(options.into_iter().map(|(label, chosen, message)| {
                let kind = if chosen {
                    controls::Kind::Primary
                } else {
                    controls::Kind::Ghost
                };
                controls::action(theme, label, kind, Some(message))
                    .small()
                    .into()
            }))
        };
        match modal {
            Modal::FakeSuite => vec![
                self.feature(
                    Key::XpireFakeSuite,
                    None,
                    Some((
                        prefs.xpire_fake_suite,
                        pref(Pref::XpireFakeSuite(!prefs.xpire_fake_suite)),
                    )),
                ),
                self.fake_row(
                    later("Fake typing here"),
                    later("Others see you typing, even with silent typing on."),
                    FakeAct::Typing,
                ),
                self.fake_row(later("Clear every fake"), later("Only on this device."), FakeAct::Clear),
            ],
            Modal::SecretMessages => vec![self.text_row(
                later("Secret passphrase"),
                later("Used to encrypt and decrypt secret messages. Stored on this device in plain text; anyone with the data folder can read it."),
                "settings-xpire-secret-passphrase",
                later("Secret passphrase"),
                &xp.secret_passphrase,
                "secret_passphrase",
            )],
            Modal::CustomActivity => {
                let rpc = &xp.rpc;
                let kind_buttons = choices(
                    [
                        (0u8, later("Playing")),
                        (1, later("Streaming")),
                        (2, later("Listening")),
                        (3, later("Watching")),
                        (4, later("Custom")),
                        (5, later("Competing")),
                    ]
                    .into_iter()
                    .map(|(choice, label)| {
                        (
                            tr(label).to_owned(),
                            choice == rpc.kind,
                            pref(Pref::XpireRpcKind(choice)),
                        )
                    })
                    .collect(),
                );
                let timestamp_buttons = choices(
                    [
                        (0u8, later("No timestamps")),
                        (1, later("Elapsed")),
                        (2, later("Remaining")),
                        (3, later("Custom times")),
                    ]
                    .into_iter()
                    .map(|(choice, label)| {
                        (
                            tr(label).to_owned(),
                            choice == rpc.timestamp_mode,
                            pref(Pref::XpireRpcTimestamps(choice)),
                        )
                    })
                    .collect(),
                );
                let presets = form::buttons(
                    ["busy", "away", "focus", "offline-ish"]
                        .into_iter()
                        .map(|preset| {
                            controls::action(
                                theme,
                                preset,
                                controls::Kind::Ghost,
                                Some(pref(Pref::XpireRpcText(
                                    RpcField::State,
                                    preset.to_owned(),
                                ))),
                            )
                            .small()
                            .into()
                        }),
                );
                vec![
                    form::setting(tr("Activity type"))
                        .below(kind_buttons)
                        .view(look),
                    self.rpc_row(
                        later("Name"),
                        later("The activity's name, like a game's title."),
                        "settings-xpire-rpc-name",
                        later("Playing something"),
                        RpcField::Name,
                    ),
                    self.rpc_row(
                        later("Details"),
                        later("The first line under the name."),
                        "settings-xpire-rpc-details",
                        later("Details"),
                        RpcField::Details,
                    ),
                    self.rpc_row(
                        later("State"),
                        later("The second line under the name. A custom status's text goes here."),
                        "settings-xpire-rpc-state",
                        later("State"),
                        RpcField::State,
                    ),
                    form::setting(tr("Show build in state"))
                        .hint(yapfast_core::i18n::fill(
                            tr("Appends this build to the state line: {}"),
                            &[&yapfast_core::chat::rpc_state_with_build(
                                &rpc.state,
                                true,
                            )],
                        ))
                        .switch(
                            theme,
                            rpc.show_build,
                            Some(pref(Pref::XpireRpcShowBuild(!rpc.show_build))),
                        )
                        .view(look),
                    form::setting(tr("Status presets"))
                        .hint(tr("Fill the state line above."))
                        .below(presets)
                        .view(look),
                    self.rpc_row(
                        later("Application id"),
                        later("Numbers only. Needed for pictures, and names the app others see."),
                        "settings-xpire-rpc-app",
                        later("Application id"),
                        RpcField::ApplicationId,
                    ),
                    self.rpc_row(
                        later("Stream link"),
                        later("Twitch or YouTube, for streaming."),
                        "settings-xpire-rpc-stream",
                        "https://twitch.tv/you",
                        RpcField::StreamUrl,
                    ),
                    self.rpc_row(
                        later("Large image"),
                        later("An image link, asset name, or asset id from the application."),
                        "settings-xpire-rpc-large",
                        later("Large image"),
                        RpcField::LargeImage,
                    ),
                    self.rpc_row(
                        later("Large image text"),
                        later("Shown when someone hovers the large image."),
                        "settings-xpire-rpc-large-text",
                        later("Large image text"),
                        RpcField::LargeText,
                    ),
                    self.rpc_row(
                        later("Small image"),
                        later("An image link, asset name, or asset id from the application."),
                        "settings-xpire-rpc-small",
                        later("Small image"),
                        RpcField::SmallImage,
                    ),
                    self.rpc_row(
                        later("Small image text"),
                        later("Shown when someone hovers the small image."),
                        "settings-xpire-rpc-small-text",
                        later("Small image text"),
                        RpcField::SmallText,
                    ),
                    self.rpc_row(
                        later("Button 1 label"),
                        later("Up to 32 characters."),
                        "settings-xpire-rpc-b1",
                        later("Button label"),
                        RpcField::Button1Label,
                    ),
                    self.rpc_row(
                        later("Button 1 link"),
                        later("Where the first button goes."),
                        "settings-xpire-rpc-b1-url",
                        "https://example.com",
                        RpcField::Button1Url,
                    ),
                    self.rpc_row(
                        later("Button 2 label"),
                        later("Up to 32 characters."),
                        "settings-xpire-rpc-b2",
                        later("Button label"),
                        RpcField::Button2Label,
                    ),
                    self.rpc_row(
                        later("Button 2 link"),
                        later("Where the second button goes."),
                        "settings-xpire-rpc-b2-url",
                        "https://example.com",
                        RpcField::Button2Url,
                    ),
                    self.rpc_row(
                        later("Party id"),
                        later("Any text identifying the party."),
                        "settings-xpire-rpc-party",
                        later("Party id"),
                        RpcField::PartyId,
                    ),
                    self.rpc_row(
                        later("Party size now"),
                        later("How many are in the party."),
                        "settings-xpire-rpc-party-now",
                        "1",
                        RpcField::PartyCurrent,
                    ),
                    self.rpc_row(
                        later("Party size most"),
                        later("How many the party holds."),
                        "settings-xpire-rpc-party-most",
                        "4",
                        RpcField::PartyMax,
                    ),
                    form::setting(tr("Timestamps"))
                        .below(timestamp_buttons)
                        .view(look),
                    self.rpc_row(
                        later("Started minutes ago"),
                        later("For elapsed or remaining time. 0 starts when applied."),
                        "settings-xpire-rpc-ago",
                        "0",
                        RpcField::StartMinutesAgo,
                    ),
                    self.rpc_row(
                        later("Remaining minutes"),
                        later("For remaining time, from when it is applied."),
                        "settings-xpire-rpc-duration",
                        "60",
                        RpcField::DurationMinutes,
                    ),
                    self.rpc_row(
                        later("Start time"),
                        later("Custom start, in Unix seconds."),
                        "settings-xpire-rpc-start",
                        later("Unix seconds"),
                        RpcField::StartUnix,
                    ),
                    self.rpc_row(
                        later("End time"),
                        later("Custom end, in Unix seconds."),
                        "settings-xpire-rpc-end",
                        later("Unix seconds"),
                        RpcField::EndUnix,
                    ),
                    self.status_row(
                        later("Rich presence check"),
                        match rpc.validation_error() {
                            Some(error) => tr(error).to_owned(),
                            None => {
                                tr("Ready. Turn it on from the RPC page to show it.").to_owned()
                            }
                        },
                    ),
                ]
            }
            Modal::CustomIdle => vec![
                form::setting(tr("Idle after"))
                    .below(choices(
                        [0u64, 1, 5, 10, 30]
                            .into_iter()
                            .map(|choice| {
                                let label = if choice == 0 {
                                    tr("Never").to_owned()
                                } else {
                                    format!("{choice}m")
                                };
                                (
                                    label,
                                    choice == xp.custom_idle_minutes,
                                    pref(Pref::Xpire2IdleMinutes(choice)),
                                )
                            })
                            .collect(),
                    ))
                    .view(look),
            ],
            Modal::Scheduled => {
                let mut rows = vec![
                    self.flip2(Key::XpireScheduled, Xpire2Field::Scheduled, None),
                    self.act_row(
                        later("Schedule draft in 5 minutes"),
                        later("The open room's draft, sent then if xpire is running."),
                        Xpire2Act::ScheduleDraft(5),
                        xp.scheduled,
                    ),
                    self.act_row(
                        later("Schedule draft in 1 hour"),
                        later("The open room's draft, sent then if xpire is running."),
                        Xpire2Act::ScheduleDraft(60),
                        xp.scheduled,
                    ),
                ];
                let queued = self.queued_rows();
                if queued.is_empty() {
                    rows.push(self.status_row(
                        later("Queued messages"),
                        tr("Nothing queued. Scheduled and slowmode-held messages show here.")
                            .to_owned(),
                    ));
                } else {
                    rows.extend(queued);
                }
                rows
            }
            Modal::UndoSend => vec![self.act_row(
                later("Undo held send"),
                later("Take back a send undo-send is holding."),
                Xpire2Act::UndoHeld,
                state.xpire_undo.is_some(),
            )],
            Modal::SlowmodeQueue => {
                let mut rows = vec![self.status_row(
                    later("Queued messages"),
                    tr("Slowmode-held messages wait in the same list as scheduled ones, and show here with them.")
                        .to_owned(),
                )];
                rows.extend(self.queued_rows());
                rows
            }
            Modal::Polish => vec![
                self.flip2(
                    Key::XpirePolishCapitalizeFirst,
                    Xpire2Field::PolishCapitalizeFirst,
                    None,
                ),
                self.flip2(Key::XpirePolishFullStop, Xpire2Field::PolishFullStop, None),
                self.flip2(
                    Key::XpirePolishCapitalizeSentences,
                    Xpire2Field::PolishCapitalizeSentences,
                    None,
                ),
            ],
            Modal::Watermark => vec![self.text_row(
                later("Watermark text"),
                later("Stamped on pictures you send when watermarking is on."),
                "settings-xpire-watermark-text",
                later("Watermark text"),
                &xp.watermark_text,
                "watermark_text",
            )],
            Modal::BigUpload => vec![
                self.flip2(Key::XpireBigUpload, Xpire2Field::BigUpload, None),
                self.text_row(
                    later("Upload address"),
                    later("Your big-file upload endpoint, https."),
                    "settings-xpire-upload-url",
                    later("Upload address"),
                    &xp.upload_url,
                    "upload_url",
                ),
                self.act_row(
                    later("Upload staged file to host"),
                    later("The open room's first staged file goes to your upload address; the returned link joins your draft."),
                    Xpire2Act::UploadStaged,
                    xp.big_upload && !xp.upload_url.trim().is_empty(),
                ),
            ],
            Modal::HiddenThings => vec![
                self.flip2(
                    Key::XpireHiddenThings,
                    Xpire2Field::ShowHiddenThings,
                    None,
                ),
                self.status_row(
                    later("Your permissions here"),
                    if xp.show_hidden_things {
                        let names = self.cx.app.xpire2_permissions();
                        if names.is_empty() {
                            tr("Open a server channel to see them.").to_owned()
                        } else {
                            names.join(", ")
                        }
                    } else {
                        tr("Turn on show hidden things to see them.").to_owned()
                    },
                ),
            ],
            Modal::GifCollections => vec![
                self.flip2(
                    Key::XpireGifCollections,
                    Xpire2Field::GifCollections,
                    None,
                ),
                form::setting(tr("Favourite GIFs snapshot"))
                    .hint(if xp.gif_collections_map.is_empty() {
                        tr("None yet. Snapshot your favourites here.").to_owned()
                    } else {
                        xp.gif_collections_map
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
                            xp.gif_collections.then(|| {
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
                form::setting(tr("Copy collection links"))
                    .hint(tr("Every GIF collection link, one per line, to the clipboard."))
                    .end(
                        controls::action(
                            theme,
                            tr("Do it"),
                            controls::Kind::Ghost,
                            (!xp.gif_collections_map.is_empty())
                                .then(|| pref(Pref::XpireGifCopy)),
                        )
                        .small(),
                    )
                    .view(look),
                form::setting(tr("Clear collection"))
                    .hint(tr("Forget every GIF collection on this device."))
                    .end(
                        controls::action(
                            theme,
                            tr("Do it"),
                            controls::Kind::Ghost,
                            (!xp.gif_collections_map.is_empty())
                                .then(|| pref(Pref::XpireGifClear)),
                        )
                        .small(),
                    )
                    .view(look),
            ],
            Modal::HideWords => vec![self.text_row(
                later("Hidden words"),
                later("Comma separated. Matching messages are hidden."),
                "settings-xpire-hide-words",
                later("word, another word"),
                &xp.hide_words,
                "hide_words",
            )],
            Modal::ZipPreview => vec![
                self.flip2(Key::XpireZipPreview, Xpire2Field::ZipPreview, None),
                self.act_row(
                    later("Preview staged zip"),
                    later("Lists a staged zip file's contents without unpacking."),
                    Xpire2Act::ZipPreview,
                    xp.zip_preview,
                ),
            ],
            Modal::Translate => vec![
                self.flip2(
                    Key::XpireTranslateMessages,
                    Xpire2Field::TranslateMessages,
                    None,
                ),
                self.text_row(
                    later("Translation service address"),
                    later("A LibreTranslate-compatible endpoint, https."),
                    "settings-xpire-translate-url",
                    later("Translation service address"),
                    &xp.translate_url,
                    "translate_url",
                ),
                self.act_row(
                    later("Translate draft"),
                    later("Sends the draft to your translation service."),
                    Xpire2Act::External("translate"),
                    xp.translate_messages,
                ),
            ],
            Modal::Reviewdb => vec![
                self.flip2(Key::XpireReviewdb, Xpire2Field::Reviewdb, None),
                self.act_row(
                    later("Read reviews for last sender"),
                    later("ReviewDB reviews for whoever sent the newest loaded message."),
                    Xpire2Act::External("reviews"),
                    xp.reviewdb,
                ),
            ],
            Modal::Dearrow => vec![
                self.flip2(Key::XpireDearrow, Xpire2Field::Dearrow, None),
                self.act_row(
                    later("DeArrow title for draft link"),
                    later("Put a YouTube link in the draft, then ask."),
                    Xpire2Act::External("dearrow"),
                    xp.dearrow,
                ),
            ],
            Modal::StickyVoice => vec![
                self.flip2(Key::XpireStickyVoice, Xpire2Field::StickyVoice, None),
                self.act_row(
                    later("Rejoin last voice channel"),
                    later("The last voice room joined this session."),
                    Xpire2Act::RejoinVoice,
                    xp.sticky_voice && state.xpire_last_voice.is_some(),
                ),
            ],
            Modal::VoiceStats => vec![self.status_row(
                later("Voice time"),
                format!(
                    "{} {}",
                    state.xpire_voice_minutes,
                    tr("voice minutes this session")
                ),
            )],
            Modal::CallRecorder => {
                let mut rows = vec![
                    self.flip2(
                        Key::XpireCallRecorder,
                        Xpire2Field::CallRecorder,
                        None,
                    ),
                    self.act_row(
                        later("Start or stop recording"),
                        later("Records what you hear in a Discord call, not your microphone. A bar at the top of the window shows the whole time and stops it; leaving the call stops it too. Tell the call first."),
                        Xpire2Act::ToggleRecording,
                        xp.call_recorder,
                    ),
                ];
                if state.xpire_recording_since.is_some() {
                    rows.push(self.status_row(
                        later("Recording now"),
                        match &state.xpire_recording_path {
                            Some(path) => {
                                format!("{} {}", tr("Recording what you hear to"), path.display())
                            }
                            None => tr("The call recorder is on. Stop it above.").to_owned(),
                        },
                    ));
                }
                rows
            }
            Modal::KeepDeleted => {
                let cap = prefs.xpire_retention_cap.unwrap_or(500);
                vec![
                    self.row(Key::XpireRetention)
                        .below(choices(
                            [0usize, 100, 500, 2000]
                                .into_iter()
                                .map(|choice| {
                                    let label = if choice == 0 {
                                        tr("None").to_owned()
                                    } else {
                                        choice.to_string()
                                    };
                                    (
                                        label,
                                        choice == cap,
                                        pref(Pref::XpireRetentionCap(choice)),
                                    )
                                })
                                .collect(),
                        ))
                        .view(look),
                ]
            }
            Modal::Observation => {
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
                vec![
                    self.flip2(Key::XpireArchive, Xpire2Field::ArchiveMessages, None),
                    self.flip2(Key::XpireProfileHistory, Xpire2Field::ProfileHistory, None),
                    self.flip2(Key::XpireFriendLog, Xpire2Field::FriendLog, None),
                    self.flip2(Key::XpireVoiceLog, Xpire2Field::VoiceLog, None),
                    self.flip2(Key::XpireAuditWatch, Xpire2Field::AuditWatch, None),
                    self.flip2(Key::XpireAlertRemoved, Xpire2Field::AlertRemoved, None),
                    self.row(Key::XpireObservationCap)
                        .below(choices(
                            [0usize, 500, 2000, 10000]
                                .into_iter()
                                .map(|choice| {
                                    let label = if choice == 0 {
                                        tr("None").to_owned()
                                    } else {
                                        choice.to_string()
                                    };
                                    (
                                        label,
                                        choice == xp.observation_cap,
                                        pref(Pref::Xpire2ObservationCap(choice)),
                                    )
                                })
                                .collect(),
                        ))
                        .view(look),
                    form::setting(tr("Local log"))
                        .hint(tr("Newest first. Only on this device, never sent anywhere."))
                        .below(log_lines)
                        .view(look),
                    self.act_row(
                        later("Export log and archive"),
                        later("Writes a text file in xpire's data folder."),
                        Xpire2Act::ExportObserved,
                        true,
                    ),
                    self.act_row(
                        later("Clear log and archive"),
                        later("Forgets everything the observation store kept."),
                        Xpire2Act::ClearObserved,
                        true,
                    ),
                ]
            }
            Modal::HistoryExport => vec![
                self.flip2(
                    Key::XpireHistoryExport,
                    Xpire2Field::HistoryExport,
                    None,
                ),
                self.act_row(
                    later("Export channel history"),
                    later("Loaded plus archived messages, capped, to a local file."),
                    Xpire2Act::ExportHistory,
                    xp.history_export,
                ),
            ],
            Modal::Notes => vec![self.text_row(
                later("Notes"),
                later("One global note, kept on this device."),
                "settings-xpire-server-notes",
                later("Notes"),
                &xp.server_notes,
                "server_notes",
            )],
            Modal::Reminders => vec![
                self.act_row(
                    later("Remind me in 5 minutes"),
                    later("A notice here when the time passes. Local only."),
                    Xpire2Act::RemindMe(5),
                    true,
                ),
                self.act_row(
                    later("Remind me in 30 minutes"),
                    later("A notice here when the time passes. Local only."),
                    Xpire2Act::RemindMe(30),
                    true,
                ),
            ],
            Modal::ForwardPings => vec![
                self.flip2(Key::XpirePingForward, Xpire2Field::PingForward, None),
                self.text_row(
                    later("Ping forward address"),
                    later("Your ntfy topic or webhook address, https."),
                    "settings-xpire-ping-url",
                    later("Ping forward address"),
                    &xp.ping_url,
                    "ping_url",
                ),
                self.act_row(
                    later("Test ping forwarding"),
                    later("Posts a test ping to your address."),
                    Xpire2Act::External("ping"),
                    xp.ping_forward,
                ),
            ],
            Modal::Mimic => vec![self.text_row(
                later("Mimic users"),
                later("User ids or exact author names, comma separated. A name with spaces stays one target between commas. Their new messages in the open room are sent as yours. Account risk."),
                "settings-xpire-mimic-user",
                later("Mimic users"),
                &xp.mimic_user,
                "mimic_user",
            )],
            Modal::BulkDelete => {
                let mut rows = vec![self.flip2(
                    Key::XpireRiskBulkDelete,
                    Xpire2Field::RiskBulkDelete,
                    None,
                )];
                if !xp.risk_master {
                    rows.push(self.status_row(
                        later("Account-risk features"),
                        tr("The master switch on the QoL page is off, so this stays greyed.")
                            .to_owned(),
                    ));
                }
                rows.push(self.act_row(
                    later("Bulk delete my loaded messages"),
                    later("Slow, one at a time, cancellable below. Account risk."),
                    Xpire2Act::BulkDeleteOwn,
                    xp.risk_master && xp.risk_bulk_delete,
                ));
                rows.push(self.act_row(
                    later("Cancel bulk delete"),
                    later("Stops the queue where it is."),
                    Xpire2Act::CancelBulkDelete,
                    true,
                ));
                rows
            }
            Modal::FollowVoice => vec![self.text_row(
                later("Follow voice user id"),
                later("xpire joins the voice channel this user is in. Account risk."),
                "settings-xpire-follow-user",
                later("Follow voice user id"),
                &xp.follow_user,
                "follow_user",
            )],
            Modal::AutoQuests => vec![self.status_row(
                later("Quest automation"),
                if state.xpire_auto.quest_status.is_empty() {
                    tr("Nothing to report yet.").to_owned()
                } else {
                    state.xpire_auto.quest_status.clone()
                },
            )],
            Modal::CompleteBadges => vec![self.status_row(
                later("Badge automation"),
                if state.xpire_auto.badge_status.is_empty() {
                    tr("Nothing to report yet.").to_owned()
                } else {
                    state.xpire_auto.badge_status.clone()
                },
            )],
        }
    }
}
