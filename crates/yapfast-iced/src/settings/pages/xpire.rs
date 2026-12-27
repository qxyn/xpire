//! xpire: the fork's own features, ported from doiksub and lustx-patches.
//! Local-only, except fake typing, which sends a typing notice.

use iced::Element;
use yapfast_core::application::FakeAct;
use yapfast_core::i18n::tr;

use super::{Pref, pref};
use crate::settings::{Card, Key, Page};
use crate::{app::Message, controls, form};

impl<'a> Page<'a> {
    pub(in crate::settings) fn xpire_page(self) -> Element<'a, Message> {
        let look = self.cx.look;
        let theme = look.theme;
        let prefs = &self.cx.layout.prefs;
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
        let card = self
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
            ));
        form::sections(card.view(look))
    }
}
