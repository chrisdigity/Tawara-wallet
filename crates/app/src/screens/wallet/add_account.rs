// Copyright (c) 2026 Adequate Systems HK Limited
// Licensed under the Mochimo Cryptocurrency Engine License Agreement 1.0; see LICENSE.md.

//! Add an account: one click stores the next account in this wallet's index
//! chain before it is funded (the library's own add, which needs no node
//! and no balance), and account discovery, recovery-only: a sweep of the
//! derived accounts this store's seed makes, and adding the ones the chain
//! holds that the store does not.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, text_input};
use iced::{Alignment, Element, Length, Padding};
use tawara_wallet_core::Discovered;

use super::{action, figure, frame, report, short};
use crate::app::{AddAccountPage, AutoAdd, Message, Model, ReportKey, WalletMsg, WalletPage};
use crate::icon::Icon;
use crate::theme::{self, color, radius, space as sp};
use crate::ui::{self, Size, t, ty};

pub fn view<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    a: &'a AddAccountPage,
) -> Element<'a, Message> {
    let idle = model.busy.is_none();
    let compact = model.compact();
    let mut body = vec![preview(model, idle, compact)];
    if let Some(summary) = a.auto.as_ref().and_then(auto_summary) {
        body.insert(0, summary);
    }
    body.push(discovery(a, idle, compact));
    if let Some((ok, text)) = &a.added {
        body.push(report::show_in(
            compact,
            page,
            ReportKey::Added,
            report::added(*ok, text),
        ));
    }
    if let Some((text, rows)) = &a.found {
        let list = if compact {
            found_stacked(model, rows)
        } else {
            found_table(model, rows)
        };
        body.push(
            ui::card_for(
                compact,
                column![ui::section_label_large("What the chain holds"), list].spacing(sp::S8),
            )
            .into(),
        );
        body.push(report::show_in(
            compact,
            page,
            ReportKey::Found,
            report::found(text, rows),
        ));
    }
    frame(
        model,
        page,
        "Add an account",
        "Add the next account, or find the accounts this keystore's seed derives and add the \
         ones the chain holds.",
        Vec::new(),
        body,
    )
}

/// The add preview: the next account's derivation index and destination,
/// the permanence warning, and the one button that stores it. Nothing here
/// chooses the index; the view carries the library's choice.
fn preview<'a>(model: &'a Model, idle: bool, compact: bool) -> Element<'a, Message> {
    let next = model.wallet.as_ref().and_then(|w| w.next_account.as_ref());
    let index = next.map(|n| n.index);
    let intro = index.map_or_else(
        || {
            "The next account cannot be derived: this keystore holds no recovery phrase, or its \
             highest account index has no successor."
                .to_owned()
        },
        |n| {
            format!(
                "This creates account #{n} from this keystore's seed at the destination below. \
                 It is permanent: an account cannot be removed once it exists. You can only \
                 archive it, and it keeps its derivation index forever."
            )
        },
    );
    let mut card = column![
        ui::section_label_large("Add the next account"),
        t(intro, ty::BODY_SMALL, color::TEXT_SECONDARY),
    ]
    .spacing(sp::S16);
    if let Some(next) = next {
        let shown = next
            .destination
            .clone()
            .unwrap_or_else(|| "not available".to_owned());
        card = card
            .push(figure("Next derivation index", format!("#{}", next.index)))
            .push(
                column![
                    t(
                        format!("Destination for account #{}", next.index),
                        ty::FORM_LABEL,
                        color::TEXT_SECONDARY,
                    ),
                    t(shown, ty::MONO_WORD, color::TEXT_PRIMARY).wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(sp::S6)
                .width(Length::Fill),
            );
    }
    let warning = index.map_or_else(
        || {
            "An account cannot be removed once it exists; it can only be archived, and it keeps \
             its derivation index forever."
                .to_owned()
        },
        |_| {
            "Pay this destination only when you want the account to exist. To recover an account \
             the chain already holds, use the recovery tooling below instead."
                .to_owned()
        },
    );
    card = card.push(ui::warning_callout("Accounts cannot be removed.", warning));
    // One add at a time: the page waits on the add it sent, so the button
    // stands down until it answers.
    let label = index.map_or_else(|| "Add account".to_owned(), |n| format!("Add account #{n}"));
    card = card.push(ui::button_with(
        label,
        theme::Button::Primary,
        Size::Medium,
        Some(Icon::Plus),
        idle.then(|| Message::from(WalletMsg::AddNextAccount)),
    ));
    ui::card_for(compact, card).into()
}

/// Discovery, recovery-only: a sweep of the derived accounts this store's
/// seed makes, and adding the ones the chain holds that the store does not.
/// Storing a new account before it is funded is Add account above.
fn discovery<'a>(a: &'a AddAccountPage, idle: bool, compact: bool) -> Element<'a, Message> {
    let mut to = text_input("", &a.to)
        .font(ty::MONO.font)
        .size(ty::MONO.size)
        .padding(Padding::from([sp::S12, sp::S14]))
        // On a phone the index field takes the card's width.
        .width(if compact {
            Length::Fill
        } else {
            Length::Fixed(120.0)
        })
        .style(theme::field(radius::R12));
    if idle {
        to = to
            .on_input(|s| WalletMsg::DiscoverTo(s).into())
            .on_submit(WalletMsg::Discover.into());
    }
    // The button `action` draws, which takes the card's width on a phone.
    let discover = ui::button_with(
        "Discover accounts",
        theme::Button::Primary,
        Size::Medium,
        Some(Icon::Search),
        idle.then(|| Message::from(WalletMsg::Discover)),
    );
    let search: Element<'a, Message> = if compact {
        column![
            t(
                "Derived accounts 0 to",
                ty::FORM_LABEL,
                color::TEXT_SECONDARY
            ),
            to,
            discover.width(Length::Fill),
        ]
        .spacing(sp::S8)
        .width(Length::Fill)
        .into()
    } else {
        row![
            t(
                "Derived accounts 0 to",
                ty::FORM_LABEL,
                color::TEXT_SECONDARY
            ),
            to,
            discover,
        ]
        .spacing(sp::S12)
        .align_y(Alignment::Center)
        .into()
    };
    ui::card_for(
        compact,
        column![
            ui::section_label_large("Recovery tooling"),
            t(
                "Account discovery restores accounts from this keystore's recovery phrase: every \
                 account the phrase derives has a place on the chain once it is paid. Discover \
                 asks the API about the first ones, one request each, and writes nothing; an \
                 account the chain holds that this keystore does not can then be added — after a \
                 restore from the recovery phrase, for one.",
                ty::BODY_SMALL,
                color::TEXT_SECONDARY,
            ),
            search,
            ui::helper(format!(
                "Up to {}: a request to the API each.",
                tawara_wallet_core::DISCOVER_MAX_TO
            )),
        ]
        .spacing(sp::S16),
    )
    .into()
}

/// "account 1", "accounts 1 and 3", "accounts 1, 3 and 4".
fn accounts(indices: &[u32]) -> String {
    let named: Vec<String> = indices.iter().map(u32::to_string).collect();
    match named.as_slice() {
        [] => String::new(),
        [one] => format!("account {one}"),
        [rest @ .., last] => format!("accounts {} and {last}", rest.join(", ")),
    }
}

/// What the additions after a restore did, once they have ended.
fn auto_summary<'a>(auto: &AutoAdd) -> Option<Element<'a, Message>> {
    if auto.running {
        return None;
    }
    let to = tawara_wallet_core::DISCOVER_DEFAULT_TO;
    let summary = if !auto.not_added.is_empty() {
        ui::warning_callout(
            "Not every account was added",
            format!(
                "Tawara did not add {}. The reports below say why; use Add account to try \
                 again.",
                accounts(&auto.not_added)
            ),
        )
    } else if auto.added.is_empty() {
        ui::accent_callout(
            Icon::Search,
            "No other accounts found",
            format!(
                "Accounts 0 to {to} of this recovery phrase hold no other balance the chain \
                 could add."
            ),
        )
    } else {
        ui::accent_callout(
            Icon::Check,
            "Accounts added",
            format!(
                "Tawara looked through accounts 0 to {to} of this recovery phrase and added {}, \
                 which hold a balance.",
                accounts(&auto.added)
            ),
        )
    };
    Some(summary)
}

/// The found accounts as the desktop's table: a header row, then one row each
/// with its index, its destination, what the chain holds and what can be done.
fn found_table<'a>(model: &'a Model, rows: &'a [Discovered]) -> Element<'a, Message> {
    let mut table = column![
        row![
            head("#", 1),
            head("Destination", 7),
            head("On the chain", 4),
            head("", 4),
        ]
        .spacing(sp::S12)
        .padding(Padding::from([sp::S10, 0.0])),
        ui::divider(),
    ];
    for (n, found) in rows.iter().enumerate() {
        let shown = found.id.destination().unwrap_or_else(|| found.id.hex());
        table = table.push(
            row![
                t(
                    found.account_index.to_string(),
                    ty::MONO,
                    color::TEXT_PRIMARY
                )
                .width(Length::FillPortion(1)),
                column![
                    t(short(&shown), ty::TABLE_NAME, color::TEXT_PRIMARY),
                    t(shown.clone(), ty::MONO_TINY, color::TEXT_MUTED)
                        .wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(sp::S2)
                .width(Length::FillPortion(7)),
                t(ledger(model, found), ty::TABLE_AMOUNT, color::TEXT_PRIMARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::FillPortion(4)),
                container(found_action(model, found)).width(Length::FillPortion(4)),
            ]
            .spacing(sp::S12)
            .align_y(Alignment::Center)
            .padding(Padding::from([sp::S12, 0.0])),
        );
        if n + 1 < rows.len() {
            table = table.push(ui::divider());
        }
    }
    table.into()
}

/// The found accounts on a phone: each is
/// a stacked item, its index, short name and balance on one line, its full
/// destination under them, and its action at the end.
fn found_stacked<'a>(model: &'a Model, rows: &'a [Discovered]) -> Element<'a, Message> {
    let mut list = column![].width(Length::Fill);
    for (n, found) in rows.iter().enumerate() {
        let shown = found.id.destination().unwrap_or_else(|| found.id.hex());
        list = list.push(
            column![
                row![
                    t(
                        format!("#{}", found.account_index),
                        ty::MONO,
                        color::TEXT_PRIMARY
                    ),
                    t(short(&shown), ty::TABLE_NAME, color::TEXT_PRIMARY).width(Length::Fill),
                    t(ledger(model, found), ty::TABLE_AMOUNT, color::TEXT_PRIMARY)
                        .wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(sp::S12)
                .align_y(Alignment::Center)
                .width(Length::Fill),
                t(shown.clone(), ty::MONO_TINY, color::TEXT_MUTED)
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                container(found_action(model, found))
                    .width(Length::Fill)
                    .align_x(Alignment::End),
            ]
            .spacing(sp::S8)
            .padding(Padding::from([sp::S12, 0.0]))
            .width(Length::Fill),
        );
        if n + 1 < rows.len() {
            list = list.push(ui::divider());
        }
    }
    list.into()
}

/// What a found account offers: that it is in this store, that it can be
/// added, or nothing. An account the chain does not hold is not paid into
/// existence here; Add account above stores one before it is funded.
fn found_action<'a>(model: &'a Model, found: &Discovered) -> Element<'a, Message> {
    if found.held {
        t("In this keystore", ty::TABLE_BODY, color::ACCENT).into()
    } else if found.ledger_balance.is_some() {
        action(
            model,
            "Add account",
            theme::Button::Primary,
            Size::Small,
            Some(Icon::Plus),
            WalletMsg::Add(found.account_index),
        )
    } else {
        t("—", ty::TABLE_BODY, color::TEXT_MUTED).into()
    }
}

/// What the chain holds at a found account's destination, in the store's unit,
/// or that it is not found.
fn ledger(model: &Model, found: &Discovered) -> String {
    found.ledger_balance.map_or_else(
        || "not found".to_owned(),
        |b| {
            format!(
                "{} {}",
                ui::amount(b, model.prefs.unit),
                ui::unit_name(model.prefs.unit)
            )
        },
    )
}

fn head<'a>(label: &'static str, portion: u16) -> Element<'a, Message> {
    t(label, ty::TABLE_HEADER, color::TEXT_MUTED)
        .width(Length::FillPortion(portion))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{NARROWEST, Page, Screen};
    use crate::harness::fits;
    use tawara_wallet_core::preferences::Preferences;
    use tawara_wallet_core::sample;

    /// The sample store on Add an account, in a phone 360 logical pixels
    /// wide, with `a` as the page.
    fn phone(a: AddAccountPage) -> Model {
        let mut model = Model::new(Preferences::default(), None);
        model.width = NARROWEST;
        model.screen = Screen::Wallet(WalletPage {
            page: Page::AddAccount(a),
            ..WalletPage::default()
        });
        model.wallet = Some(sample::wallet_view());
        model
    }

    #[test]
    fn the_card_headers_keep_the_large_size() {
        // The prototype's `.seclab`, 18 in Montserrat's 1.219 line, as the
        // hero's header keeps it; the accounts table alone is smaller.
        let model = phone(AddAccountPage::default());
        let found = crate::harness::texts(crate::screens::view(&model), (NARROWEST, 2400.0));
        for said in ["ADD THE NEXT ACCOUNT", "RECOVERY TOOLING"] {
            let at = found
                .iter()
                .find(|(text, _)| text == said)
                .map(|(_, at)| *at)
                .unwrap_or_else(|| panic!("{said} is not drawn"));
            assert!(
                (at.height - 18.0 * 1.219).abs() < 0.5,
                "{said} is {} high",
                at.height
            );
        }
    }

    #[test]
    fn the_phone_discovery_fits_at_360() {
        let model = phone(AddAccountPage::default());
        assert_eq!(fits(crate::screens::view(&model), NARROWEST), Ok(()));
    }

    #[test]
    fn the_preview_shows_the_next_index_and_address_above_recovery_tooling() {
        // The preview stands above the recovery tooling, and names the index
        // and the destination before anything is added. There is one button
        // and no checkbox to tick.
        let model = phone(AddAccountPage::default());
        let drawn = crate::harness::texts(crate::screens::view(&model), (NARROWEST, 1200.0));
        let text = |said: &str| {
            drawn
                .iter()
                .find(|(text, _)| text.to_lowercase().contains(said))
                .unwrap_or_else(|| {
                    let all: Vec<&str> = drawn.iter().map(|(text, _)| text.as_str()).collect();
                    panic!("{said} is not on the page: {all:?}")
                })
        };
        let (_, preview) = text("next derivation index");
        let (_, recovery) = text("recovery tooling");
        assert!(
            preview.y < recovery.y,
            "the preview stands above recovery tooling: {preview:?} {recovery:?}"
        );
        for said in [
            "add the next account",
            "#2",
            "destination for account #2",
            "accounts cannot be removed",
            "add account #2",
            "account discovery",
        ] {
            let _ = text(said);
        }
        // The destination shown is the one the next add would fund.
        let destination = tawara_wallet_core::sample::wallet_view()
            .next_account
            .and_then(|next| next.destination)
            .expect("the sample previews a destination");
        assert!(
            drawn.iter().any(|(text, _)| text == &destination),
            "the preview's address is drawn whole: {destination}"
        );
    }

    #[test]
    fn the_page_fits_in_the_stacked_phone_and_desktop_layouts() {
        // The stacked rows at a compact width that is not a phone, the
        // desktop's narrowest window, and its widest: nothing passes the
        // edge in any of them.
        for width in [500.0, 1024.0, 1440.0] {
            let mut model = phone(AddAccountPage {
                found: Some(sample::discovered()),
                ..AddAccountPage::default()
            });
            model.width = width;
            assert_eq!(
                fits(crate::screens::view(&model), width),
                Ok(()),
                "the add page at {width}"
            );
        }
    }

    #[test]
    fn the_phone_found_accounts_fit_at_360() {
        let model = phone(AddAccountPage {
            found: Some(sample::discovered()),
            added: Some((true, "The account was added.".to_owned())),
            ..AddAccountPage::default()
        });
        assert_eq!(fits(crate::screens::view(&model), NARROWEST), Ok(()));
    }

    #[test]
    fn the_accounts_a_restore_added_are_named_in_a_list() {
        assert_eq!(accounts(&[]), "");
        assert_eq!(accounts(&[1]), "account 1");
        assert_eq!(accounts(&[1, 3]), "accounts 1 and 3");
        assert_eq!(accounts(&[1, 3, 4]), "accounts 1, 3 and 4");
    }

    #[test]
    fn each_summary_of_a_restores_additions_fits_at_360() {
        let ended = |added: Vec<u32>, not_added: Vec<u32>| AutoAdd {
            swept: true,
            added,
            not_added,
            ..AutoAdd::default()
        };
        for auto in [
            ended(vec![2], vec![]),
            ended(vec![], vec![]),
            ended(vec![1], vec![2, 3]),
        ] {
            assert!(auto_summary(&auto).is_some());
            let model = phone(AddAccountPage {
                found: Some(sample::discovered()),
                auto: Some(auto),
                ..AddAccountPage::default()
            });
            assert_eq!(fits(crate::screens::view(&model), NARROWEST), Ok(()));
        }
        let running = AutoAdd {
            running: true,
            ..AutoAdd::default()
        };
        assert!(
            auto_summary(&running).is_none(),
            "nothing is said while it runs"
        );
    }
}
