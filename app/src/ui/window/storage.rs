//! The band above the message list for an account whose server is
//! nearly full. It shows in All Inboxes and in that account's own
//! mailboxes, nowhere else. Review Storage opens Preferences on the Accounts
//! page, where each account shows its space on the server, and takes the
//! band down until the account's level changes: one dismissed while
//! nearly full comes back once the account is full, and the other way
//! round. That dismissal is kept in the settings, so a restart does not
//! bring it back. The close button hides it until the next launch.

use std::collections::HashSet;
use std::rc::Rc;

use adw::prelude::*;
use mailrs_domain::AccountId;
use mailrs_domain::translate::gettext;

use super::MainWindow;
use mailrs_client::settings::Change;
use mailrs_client::storage::bands::{Level, rebuild, shows_in};

/// The band's words with a break allowed before the address's "@", for a
/// list too narrow for the whole address. Only for show: the label is not
/// selectable, so the hidden character never reaches a clipboard.
fn breakable(line: &str) -> String {
    line.replacen('@', "\u{200b}@", 1)
}

/// One account's band: a tint of the accent, its words, Review Storage
/// and a close button, as the Follow Up banner has.
pub(super) struct StorageBand {
    revealer: gtk::Revealer,
    title: gtk::Label,
    /// The account's level, and whether the band was closed at it.
    level: Level,
}

impl StorageBand {
    fn new(line: &str) -> (StorageBand, gtk::Button, gtk::Button) {
        // The title holds the address, which may carry an "&", so it is
        // plain text.
        let title = gtk::Label::builder()
            .label(breakable(line))
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build();
        let review = gtk::Button::builder()
            .label(gettext("Review Storage"))
            .valign(gtk::Align::Center)
            .build();
        let close = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text(gettext("Hide Until Next Launch"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular"])
            .build();
        // The Follow Up banner's close has the tooltip's words for its
        // name, so this one says what it hides.
        crate::ui::name(&close, &gettext("Hide Storage Warning Until Next Launch"));
        let content = gtk::Box::builder()
            .spacing(10)
            .css_classes(["follow-up-banner", "storage-band"])
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        // The words and Review Storage share a line where the list is wide
        // enough, and Review Storage moves under the words where it is not,
        // so the address never breaks mid-word.
        let words = adw::WrapBox::builder()
            .child_spacing(10)
            .line_spacing(6)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        words.append(&title);
        words.append(&review);
        content.append(&gtk::Image::from_icon_name("drive-harddisk-symbolic"));
        content.append(&words);
        content.append(&close);
        let revealer = gtk::Revealer::builder()
            .child(&content)
            .reveal_child(false)
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .build();
        let band = StorageBand {
            revealer,
            title,
            level: Level::default(),
        };
        (band, review, close)
    }
}

impl MainWindow {
    /// Puts up a band for each account past its warning that the person
    /// has not taken down, beside the Grant Access banners, and takes down
    /// the rest. A band already up keeps its widget and changes its words.
    pub(super) fn rebuild_storage_banners(self: &Rc<Self>) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let rebuilt = rebuild(
            &app.accounts(),
            &app.storage(),
            &app.settings().storage_dismissed,
        );
        let wanted: Vec<(AccountId, String, bool, String)> = rebuilt
            .bands
            .into_iter()
            .map(|band| (band.account, band.email, band.full, band.line))
            .collect();
        for account in rebuilt.lapsed {
            app.change_settings(Change::StorageDismissed {
                account,
                full: None,
            });
        }
        let ids: HashSet<AccountId> = wanted.iter().map(|(id, _, _, _)| *id).collect();
        {
            let mut widgets = self.storage_banner_widgets.borrow_mut();
            widgets.retain(|id, band| {
                let keep = ids.contains(id);
                if !keep {
                    self.grant_banners.remove(&band.revealer);
                }
                keep
            });
            for (id, email, full, line) in wanted {
                if let Some(band) = widgets.get(&id) {
                    band.title.set_label(&breakable(&line));
                    band.level.set_full(full);
                    continue;
                }
                let (band, review, close) = StorageBand::new(&line);
                band.level.set_full(full);
                let weak = Rc::downgrade(self);
                // Runs after this rebuild returned and dropped its borrows, so
                // the borrows below meet no other (gtk-rs-refcell-reentrancy).
                review.connect_clicked(move |_| {
                    let Some(window) = weak.upgrade() else {
                        return;
                    };
                    let full = window
                        .storage_banner_widgets
                        .borrow()
                        .get(&id)
                        .is_some_and(|band| band.level.full());
                    if let Some(app) = window.app.upgrade() {
                        app.change_settings(Change::StorageDismissed {
                            account: email.clone(),
                            full: Some(full),
                        });
                    }
                    window.rebuild_storage_banners();
                    window.show_preferences_focus(Some(crate::ui::preferences::Focus::Storage(
                        &email,
                    )));
                });
                let weak = Rc::downgrade(self);
                close.connect_clicked(move |_| {
                    let Some(window) = weak.upgrade() else {
                        return;
                    };
                    if let Some(band) = window.storage_banner_widgets.borrow().get(&id) {
                        band.level.close();
                    }
                    window.place_storage_banners();
                });
                self.grant_banners.append(&band.revealer);
                widgets.insert(id, band);
            }
        }
        self.place_storage_banners();
    }

    /// Shows each band over the mailboxes it belongs to, and hides it
    /// everywhere else.
    pub(super) fn place_storage_banners(&self) {
        let mailbox = self.shown();
        for (id, band) in self.storage_banner_widgets.borrow().iter() {
            band.revealer
                .set_reveal_child(!band.level.closed() && shows_in(&mailbox, *id));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_band_may_break_before_the_at_and_nowhere_inside_the_address() {
        assert_eq!(
            super::breakable("dana@home.example is full and may refuse new mail"),
            "dana\u{200b}@home.example is full and may refuse new mail"
        );
    }
}
