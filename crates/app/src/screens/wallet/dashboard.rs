// Copyright (c) 2026 Adequate Systems HK Limited
// Licensed under the Mochimo Cryptocurrency Engine License Agreement 1.0; see LICENSE.md.

//! The wallet dashboard: the balance, the accounts, the keystore's notice
//! above them, and below them recent activity and the network card. A
//! phone's dashboard is shorter: the balance, the notice, the accounts, each
//! of which opens in place into a card, and three of the newest transactions.

use iced::widget::text::{Shaping, Text, Wrapping};
use iced::widget::{Container, Id, Row, column, container, row, space, text_input};
use iced::{Alignment, Element, Length, Padding};
use tawara_wallet_core::explorer::{BlockAt, BlockKind};
use tawara_wallet_core::personalization;
use tawara_wallet_core::preferences::AmountUnit;
use tawara_wallet_core::view::{AccountRow, AccountState, Total, WalletView};

use super::{
    NOTHING_RECEIVED, NOTHING_YET, action, balance_text, destination, frame, name, pair, pickable,
    report, status,
};
use crate::app::{Message, Model, ReportKey, To, WalletMsg, WalletPage, minutes};
use crate::copy_field::CopyField;
use crate::history;
use crate::icon::{self, Icon};
use crate::tap::tap;
use crate::theme::{self, color, radius, space as sp};
use crate::ui::{self, Size, t, ty};
use tawara_wallet_core::personalization::{EditAccount, EditAccounts};

pub fn view<'a>(model: &'a Model, page: &'a WalletPage) -> Element<'a, Message> {
    let subtitle = format!(
        "Keystore unlocked · auto-locks after {}",
        minutes(model.prefs.idle_lock)
    );
    let mut body = Vec::new();
    if let Some(wallet) = &model.wallet {
        let notice = if matches!(wallet.total(), Total::NothingReceived) {
            // A wallet whose accounts are all new:
            // nothing needs a look, so there is nothing to open.
            Some(ui::accent_callout(Icon::ShieldCheck, NOTHING_RECEIVED, ""))
        } else {
            report::notice(model, wallet)
                .map(|r| report::show_in(model.compact(), page, ReportKey::Notice, r))
        };
        // A phone's dashboard has the balance, the notice, the accounts and
        // Recent, and no one-time keys or network card. It follows phone(),
        // not the width, so a phone held
        // sideways shows the same sections.
        if model.phone() {
            body.push(balance(model, wallet));
            body.extend(notice);
            body.push(accounts(model, page, &wallet.accounts));
            body.push(recent(model));
        } else {
            body.extend(notice);
            body.push(balance(model, wallet));
            body.push(accounts(model, page, &wallet.accounts));
            body.push(pair(model, recent(model), network(model), 7, 4));
        }
    }
    frame(model, page, "Wallet", subtitle, header_actions(model), body)
}

/// The page's header buttons. A phone holds Receive and Send as tabs of its
/// bar, so its header keeps Refresh alone.
fn header_actions<'a>(model: &Model) -> Vec<Element<'a, Message>> {
    let mut actions = vec![action(
        model,
        "Refresh",
        theme::Button::Secondary,
        Size::Header,
        Some(Icon::Refresh),
        Message::Refresh,
    )];
    if !model.compact() {
        actions.push(action(
            model,
            "Receive",
            theme::Button::Secondary,
            Size::Header,
            Some(Icon::Receive),
            WalletMsg::Open(To::Receive(None)),
        ));
        actions.push(action(
            model,
            "Send",
            theme::Button::Primary,
            Size::Header,
            Some(Icon::Send),
            WalletMsg::Open(To::Send(None)),
        ));
    }
    actions
}

/// The total, as the hero card sets it, with the number of
/// accounts and of spends still settling. An account with no known balance
/// (diverged, or not reconciled) is never counted as zero: while some are
/// unknown the card shows the known balance and says what it leaves out,
/// and while all are, it shows no figure. The settling chip counts spends
/// and shows no amount, because the store keeps none for an open
/// reservation.
fn balance<'a>(model: &'a Model, wallet: &'a WalletView) -> Element<'a, Message> {
    let unit = model.prefs.unit;
    let count = wallet.accounts.len();
    let (label, figure, note) = match wallet.total() {
        Total::Whole(sum) => ("Total balance", Some(sum), None),
        Total::Partial { known, unknown } => (
            "Known balance",
            Some(known),
            Some(format!(
                "The sum of {} of the {count} accounts. {} no known balance (— below), so the \
                 keystore's total is not known.",
                count - unknown,
                if unknown == 1 {
                    "One has".to_owned()
                } else {
                    format!("{unknown} have")
                }
            )),
        ),
        Total::Unknown => (
            "Total balance",
            None,
            Some(
                "Not known: no account has been reconciled against the API, so no balance is known."
                    .to_owned(),
            ),
        ),
        Total::NothingReceived => ("Total balance", None, Some(NOTHING_YET.to_owned())),
    };
    let mut card = column![ui::section_label_large(label)].spacing(sp::S12);
    if let Some(nano) = figure {
        let shown = ui::amount(nano, unit);
        let (whole, frac) = match unit {
            AmountUnit::Mcm => shown
                .split_once('.')
                .map_or((shown.clone(), String::new()), |(w, f)| {
                    (w.to_owned(), format!(".{f}"))
                }),
            AmountUnit::NanoMcm => (shown.clone(), String::new()),
        };
        // On a phone the whole figure is set as large as its card lets it stay
        // on one line, because a figure wider than the card runs past the
        // window and is cut off. The desktop's figure is set at its fixed
        // size.
        let size = if model.compact() {
            figure_size(&whole, balance_room(model.width))
        } else {
            ty::BALANCE.size
        };
        card = card.push(
            row![
                figure_text(whole, size),
                t(frac, ty::BALANCE_DECIMALS, color::TEXT_SECONDARY),
                container(t(ui::unit_name(unit), ty::BALANCE_UNIT, color::ACCENT)).padding(
                    Padding {
                        left: sp::S12,
                        ..Padding::ZERO
                    }
                ),
            ]
            .align_y(Alignment::End)
            .wrap(),
        );
    } else {
        card = card.push(t("—", ty::BALANCE, color::TEXT_MUTED));
    }
    if let Some(note) = note {
        card = card.push(t(note, ty::BODY_SMALL, color::TEXT_SECONDARY));
    }
    // The two counts are the hero's own: every active account and every
    // archived one, whatever the archive section shows. A phone wraps them
    // under each other when the card is too narrow for both.
    let active = wallet.accounts.iter().filter(|a| !a.archived).count();
    let archived = wallet.accounts.iter().filter(|a| a.archived).count();
    card = card.push(
        row![
            count_tile("Accounts", active),
            count_tile("Archived", archived),
        ]
        .spacing(sp::S12)
        .wrap(),
    );
    // On a phone the hero is padded 20 rather than 28 by 32, so that its
    // figures keep the room a 360-pixel window leaves them.
    let padding = if model.compact() {
        Padding::from(sp::S20)
    } else {
        Padding::from([sp::S28, sp::S32])
    };
    container(card)
        .padding(padding)
        .width(Length::Fill)
        .style(theme::hero_card)
        .into()
}

/// One of the hero's stat tiles: its label above its figure, as the
/// prototype's `.tile` draws them.
fn count_tile<'a>(label: &'static str, count: usize) -> Element<'a, Message> {
    container(
        column![
            t(label, ty::NOTE, color::TEXT_MUTED),
            t(count.to_string(), ty::STAT_VALUE, color::TEXT_PRIMARY),
        ]
        .spacing(sp::S2),
    )
    .padding(Padding::from([sp::S12, sp::S16]))
    .width(Length::Fixed(150.0))
    .style(theme::stat_tile_on_card)
    .into()
}

/// The balance's figure, `whole`, at `size`. Its glyphs are placed by their
/// advances alone (basic shaping), which is what [`figure_size`] sums. iced
/// shapes ASCII text that way unless told otherwise, but the advanced shaping
/// the `advanced-shaping` feature would make the default applies the face's
/// kerning, and Montserrat Bold sets a 4 or an 8 further from the comma after
/// it (4,444,444,444 is nearly 1 per cent wider), which could carry a figure a
/// few pixels past its room.
fn figure_text<'a>(whole: String, size: f32) -> Text<'a> {
    t(
        whole,
        ui::Type {
            size,
            ..ty::BALANCE
        },
        color::TEXT_PRIMARY,
    )
    .shaping(Shaping::Basic)
}

/// The width a phone's balance figure has at a window `width` logical pixels
/// wide: the window less the page's margins of 16 and the hero card's padding
/// of 20 on each side.
fn balance_room(width: f32) -> f32 {
    width - 2.0 * (sp::S16 + sp::S20)
}

/// The size a phone's balance figure is set at: the largest whole size, no
/// larger than the balance's own, at which `figure` fits `room` on one line.
/// The width is the sum of the glyphs' advances, which is the width the figure
/// is drawn at because [`figure_text`] sets it with basic shaping, without
/// kerning; the drawn width is measured by
/// `the_longest_amount_in_each_unit_fits_a_phone_card_at_360_and_390`.
fn figure_size(figure: &str, room: f32) -> f32 {
    let em: f32 = figure.chars().map(glyph_em).sum();
    if em <= 0.0 {
        return ty::BALANCE.size;
    }
    (room / em).floor().clamp(1.0, ty::BALANCE.size)
}

/// A glyph's advance in ems in the balance's face, Montserrat Bold
/// (`fonts::DISPLAY_BOLD`), read from `crates/app/fonts/Montserrat-Bold.ttf`.
/// Its figures are proportional, so each digit has its own advance. Any other
/// glyph is taken at the widest digit's, so that a figure is never sized too
/// large for the face.
fn glyph_em(glyph: char) -> f32 {
    match glyph {
        '0' => 0.679,
        '1' => 0.392,
        '2' => 0.590,
        '3' => 0.592,
        '4' => 0.689,
        '5' => 0.595,
        '6' => 0.637,
        '7' => 0.620,
        '8' => 0.660,
        '9' => 0.637,
        ',' => 0.262,
        _ => 0.689,
    }
}

/// The accounts card's controls: "Add account", then the worded Edit button
/// that opens edit mode beside it. Both are unavailable while the page waits
/// on the worker. Edit mode hides both and draws Cancel and Done in their
/// place ([`edit_header`]).
fn account_controls<'a>(model: &'a Model, page: &'a WalletPage) -> Vec<Element<'a, Message>> {
    let open = model.busy.is_none() && page.edit.is_none();
    vec![
        container(ui::button_with(
            "Add account",
            theme::Button::Tonal,
            Size::Small,
            Some(Icon::Plus),
            open.then(|| WalletMsg::Open(To::AddAccount).into()),
        ))
        .id(add_id())
        .into(),
        container(ui::button_with(
            "Edit",
            theme::Button::Secondary,
            Size::Small,
            Some(Icon::Pencil),
            open.then(|| WalletMsg::EditOpen.into()),
        ))
        .id(edit_id())
        .into(),
    ]
}

/// The id of the accounts card's Edit button, for the tests to find it by.
fn edit_id() -> Id {
    Id::from("accounts-edit")
}

fn add_id() -> Id {
    Id::from("accounts-add")
}

/// The id of the edit list's name box for account `n`, for the tests to
/// find the box by.
fn name_box_id(n: usize) -> Id {
    Id::from(format!("account-name-{n}"))
}

/// The ids of edit row `n`'s up, down and archive controls, and of the fixed
/// slot the three stand in, for the tests to find them by.
fn up_id(n: usize) -> Id {
    Id::from(format!("account-up-{n}"))
}

fn down_id(n: usize) -> Id {
    Id::from(format!("account-down-{n}"))
}

fn archive_id(n: usize) -> Id {
    Id::from(format!("account-archive-{n}"))
}

fn controls_id(n: usize) -> Id {
    Id::from(format!("account-controls-{n}"))
}

/// The ids of the edit header's Cancel and Done, for the tests to find them
/// by.
fn cancel_id() -> Id {
    Id::from("accounts-cancel")
}

fn done_id() -> Id {
    Id::from("accounts-done")
}

/// The accounts table's columns, as shares of the card's width: the account,
/// its destination, its balance and its status. The archive section draws the
/// same four under its own control slot.
const ACCOUNT_COL: u16 = 4;
const DESTINATION_COL: u16 = 9;
const BALANCE_COL: u16 = 4;
const STATUS_COL: u16 = 4;

/// A table's head cell: the column's label in the header face, over the
/// column's share of the card's width, aligned as the column's figures are.
fn head_cell<'a>(label: &'a str, portion: u16, right: bool) -> Container<'a, Message> {
    container(t(label, ty::TABLE_HEADER, color::TEXT_MUTED))
        .width(Length::FillPortion(portion))
        .align_x(if right {
            Alignment::End
        } else {
            Alignment::Start
        })
}

/// The rows the main accounts table draws: every account the person has not
/// archived. An archived account stands in the archive section instead.
fn active_rows(rows: &[AccountRow]) -> Vec<&AccountRow> {
    rows.iter().filter(|a| !a.archived).collect()
}

/// The accounts card's desktop wrapper: `inside` in the padding and style
/// the accounts table and the edit list share, so edit mode changes the rows
/// and nothing else.
fn accounts_card<'a>(inside: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(inside)
        .padding(Padding {
            top: sp::S20,
            right: sp::S24,
            bottom: sp::S8,
            left: sp::S24,
        })
        .width(Length::Fill)
        .style(theme::card)
        .into()
}

/// The accounts table, with each account's action: an active one's
/// destination carries its copy box, and one that needs a look has "Review".
/// "Review" opens the account's page and never moves a key index.
///
/// Its columns share the card's width in proportion, so it fits from 1440 px
/// down to the smallest window, 1024 px; a destination or a balance too long
/// for its column breaks between characters rather than being cut off. A
/// phone's accounts are [`phone_accounts`], and a compact window that is not
/// a phone keeps [`stacked`]. In edit mode all three draw [`edit_list`].
fn accounts<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    rows: &'a [AccountRow],
) -> Element<'a, Message> {
    if let Some(edit) = &page.edit {
        return edit_list(model, page, edit, rows);
    }
    if model.phone() {
        return phone_accounts(model, page, rows);
    }
    if model.compact() {
        return stacked(model, page, rows);
    }
    const ACTION: f32 = 88.0;
    let unit = model.prefs.unit;
    // The main table holds the active accounts; the archived ones stand in
    // the section below it.
    let active = active_rows(rows);
    let mut table = column![
        row![
            head_cell("Account", ACCOUNT_COL, false),
            head_cell("Destination", DESTINATION_COL, false),
            head_cell(
                if matches!(unit, AmountUnit::Mcm) {
                    "Balance (MCM)"
                } else {
                    "Balance (nanoMCM)"
                },
                BALANCE_COL,
                true,
            ),
            head_cell("Status", STATUS_COL, false),
            space().width(Length::Fixed(ACTION)),
        ]
        .spacing(sp::S12)
        .padding(Padding::from([sp::S10, 0.0])),
        ui::divider(),
    ];
    for (n, account) in active.iter().enumerate() {
        let shown = destination(account.id);
        let (word, ink) = status(account);
        let balance = balance_text(model, account, "—", false);
        let open = WalletMsg::Open(To::Account(account.id));
        // An active account's destination carries its copy box, and the
        // action column holds Review for the states that need a look. The
        // two stand together: neither takes the other's place.
        let act: Element<'a, Message> = if offers_review(account) {
            review(model, ink, open.clone())
        } else {
            space().into()
        };
        let address = destination_field(page, shown, ty::MONO, color::TEXT_SECONDARY, copy_id(n));
        let line = row![
            iced::widget::button(t(
                name(model, account.id),
                ty::TABLE_NAME,
                color::TEXT_PRIMARY,
            ))
            .padding(0)
            .style(theme::button(theme::Button::Bare))
            .on_press_maybe(model.busy.is_none().then(|| open.into()))
            .width(Length::FillPortion(ACCOUNT_COL)),
            container(address).width(Length::FillPortion(DESTINATION_COL)),
            container(
                t(balance, ty::TABLE_AMOUNT, color::TEXT_PRIMARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .align_x(Alignment::End),
            )
            .width(Length::FillPortion(BALANCE_COL))
            .align_x(Alignment::End),
            status_word(word, ink).width(Length::FillPortion(STATUS_COL)),
            container(act)
                .width(Length::Fixed(ACTION))
                .align_x(Alignment::End),
        ]
        .spacing(sp::S12)
        .align_y(Alignment::Center)
        .padding(Padding::from([sp::S14, 0.0]));
        table = table.push(line);
        if n + 1 < active.len() {
            table = table.push(ui::divider());
        }
    }
    let mut inside = column![
        row![
            ui::section_label("Accounts"),
            space().width(Length::Fill),
            Row::with_children(account_controls(model, page))
                .spacing(sp::S8)
                .align_y(Alignment::Center),
        ]
        .align_y(Alignment::Center),
        table
    ]
    .spacing(sp::S8);
    if let Some(archive) = archive_block(model, page, rows, false) {
        inside = inside.push(archive);
    }
    accounts_card(inside)
}

/// The accounts on a phone: one line
/// each, the account's short name and its balance, with its state under them
/// when it is not reconciled, so that a paused or outstanding account is never
/// hidden. A tap opens the row in place into a card, which holds the rest of
/// the account (see [`account_card`]), and a tap on the open row closes it. The
/// page keeps one row open at a time (`WalletPage::expanded`). Rows act on
/// release, and each button in a card takes its own press.
fn phone_accounts<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    rows: &'a [AccountRow],
) -> Element<'a, Message> {
    let active = active_rows(rows);
    let mut list = column![].width(Length::Fill);
    for (n, account) in active.iter().enumerate() {
        let open = page.expanded == Some(account.id);
        let (word, ink) = status(account);
        let balance = balance_text(model, account, "—", true);
        let mut head = column![
            row![
                t(name(model, account.id), ty::TABLE_NAME, color::TEXT_PRIMARY,)
                    .width(Length::Fill),
                t(balance, ty::TABLE_AMOUNT, color::TEXT_PRIMARY).wrapping(Wrapping::WordOrGlyph),
            ]
            .spacing(sp::S12)
            .align_y(Alignment::Center),
        ]
        .spacing(sp::S6);
        // An open card states the account in its own line, so the head does
        // not repeat it.
        if !open && !matches!(account.state, AccountState::InSync { .. }) {
            head = head.push(status_word(word, ink));
        }
        // The head keeps its 12 of padding open or shut, so that its tap target
        // is the same size in both; an open card adds none above it.
        let toggle = tap(container(head)
            .padding(Padding::from([sp::S12, 0.0]))
            .width(Length::Fill)
            .id(row_id(n)))
        .on_tap(WalletMsg::Expand((!open).then_some(account.id)).into());
        let item: Element<'a, Message> = if open {
            container(column![toggle, account_card(model, page, account, n)])
                .padding(Padding {
                    top: 0.0,
                    ..Padding::from(sp::S16)
                })
                .width(Length::Fill)
                .style(theme::radio_card(true))
                .into()
        } else {
            toggle.into()
        };
        list = list.push(item);
        if n + 1 < active.len() {
            list = list.push(ui::divider());
        }
    }
    let mut inside = column![
        row![
            ui::section_label("Accounts"),
            space().width(Length::Fill),
            Row::with_children(account_controls(model, page))
                .spacing(sp::S8)
                .align_y(Alignment::Center),
        ]
        .align_y(Alignment::Center),
        list,
    ]
    .spacing(sp::S8);
    if let Some(archive) = archive_block(model, page, rows, true) {
        inside = inside.push(archive);
    }
    ui::card_for(true, inside).into()
}

/// What an open account's card holds beyond its head: the full destination
/// with its copy box, the state, and "Send from it" (only for an
/// account that can spend, as the account page offers it), "Receive" and
/// "Open account". Settle, Re-sign, Submit and account recovery stay on the
/// account page.
fn account_card<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    account: &'a AccountRow,
    n: usize,
) -> Element<'a, Message> {
    let shown = destination(account.id);
    let (word, ink) = status(account);
    let mut actions = row![].spacing(sp::S8);
    // An archived account is out of the pickers, so its card offers no send
    // from it either; Receive and Open stay, for funds may yet reach it.
    if pickable(account)
        && matches!(account.state, AccountState::InSync { .. })
        && account.spendable
    {
        actions = actions.push(
            container(action(
                model,
                "Send from it",
                theme::Button::Primary,
                Size::Small,
                None,
                WalletMsg::Open(To::Send(Some(account.id))),
            ))
            .id(card_id(n, "send")),
        );
    }
    actions = actions
        .push(
            container(action(
                model,
                "Receive",
                theme::Button::Secondary,
                Size::Small,
                None,
                WalletMsg::Open(To::Receive(Some(account.id))),
            ))
            .id(card_id(n, "receive")),
        )
        .push(
            container(action(
                model,
                "Open account",
                theme::Button::Secondary,
                Size::Small,
                None,
                WalletMsg::Open(To::Account(account.id)),
            ))
            .id(card_id(n, "open")),
        );
    let address = destination_field(page, shown, ty::MONO_WORD, color::TEXT_PRIMARY, copy_id(n));
    column![
        ui::section_label_large("Destination"),
        address,
        ui::divider(),
        row![
            t("State", ty::BODY_SMALL, color::TEXT_SECONDARY).width(Length::Fill),
            ui::dot(ink, 6.0),
            t(word, ty::TABLE_BODY, ink),
        ]
        .spacing(sp::S6)
        .align_y(Alignment::Center),
        actions.wrap().vertical_spacing(sp::S8),
    ]
    .spacing(sp::S12)
    .into()
}

/// The accounts on a compact window that is not a phone: one item per account,
/// separated by dividers. An item's name and state are on its first line, its
/// destination and its copy box under them, and its balance and Review on the
/// last. An item opens its account when the wallet is idle and it is tapped.
/// It acts on release, so a drag that starts on it scrolls the page, and the
/// item's own copy box or Review button takes its own click.
fn stacked<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    rows: &'a [AccountRow],
) -> Element<'a, Message> {
    let idle = model.busy.is_none();
    let active = active_rows(rows);
    let mut list = column![].width(Length::Fill);
    for (n, account) in active.iter().enumerate() {
        let shown = destination(account.id);
        let (word, ink) = status(account);
        let balance = balance_text(model, account, "—", false);
        // As on the desktop's table, the destination carries its copy box
        // and the last line holds Review for a state that needs one.
        let address = destination_field(
            page,
            shown,
            ty::MONO_SMALL,
            color::TEXT_SECONDARY,
            copy_id(n),
        );
        let act: Element<'a, Message> = if offers_review(account) {
            container(review(model, ink, WalletMsg::Open(To::Account(account.id))))
                .id(action_id(n))
                .into()
        } else {
            space().into()
        };
        let item = tap(container(
            column![
                row![
                    t(name(model, account.id), ty::TABLE_NAME, color::TEXT_PRIMARY,)
                        .width(Length::Fill),
                    status_word(word, ink),
                ]
                .spacing(sp::S12)
                .align_y(Alignment::Center)
                .width(Length::Fill),
                address,
                row![
                    t(balance, ty::TABLE_AMOUNT, color::TEXT_PRIMARY)
                        .wrapping(Wrapping::WordOrGlyph),
                    space().width(Length::Fill),
                    act,
                ]
                .spacing(sp::S12)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            ]
            .spacing(sp::S8)
            .width(Length::Fill),
        )
        .padding(Padding::from([sp::S12, 0.0]))
        .width(Length::Fill)
        .id(row_id(n)))
        .on_tap_maybe(idle.then(|| Message::from(WalletMsg::Open(To::Account(account.id)))));
        list = list.push(item);
        if n + 1 < active.len() {
            list = list.push(ui::divider());
        }
    }
    let mut inside = column![
        row![
            ui::section_label("Accounts"),
            space().width(Length::Fill),
            Row::with_children(account_controls(model, page))
                .spacing(sp::S8)
                .align_y(Alignment::Center),
        ]
        .align_y(Alignment::Center),
        list,
    ]
    .spacing(sp::S8);
    if let Some(archive) = archive_block(model, page, rows, true) {
        inside = inside.push(archive);
    }
    ui::card_for(true, inside).into()
}

/// One row of the archive section: the live row, and, inside edit mode, the
/// position in the staging that its Unarchive control addresses.
struct ArchiveItem<'a> {
    row: &'a AccountRow,
    draft: Option<usize>,
}

/// The archive section's rows: the accounts staged archived inside edit
/// mode, and outside it the archived accounts with a confirmed positive
/// balance ([`personalization::archive_rows`]). A balance check in flight
/// counts as hidden, as the prototype's "Checking..." does. An empty result
/// means the section is not drawn at all.
fn archive_items<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    rows: &'a [AccountRow],
) -> Vec<ArchiveItem<'a>> {
    let edit = page.edit.as_ref();
    personalization::archive_rows(rows, edit)
        .into_iter()
        .filter(|row| edit.is_some() || !model.balance_checking.contains(&row.id))
        .map(|row| ArchiveItem {
            row,
            draft: edit
                .and_then(|edit| edit.rows.iter().position(|staged| staged.account == row.id)),
        })
        .collect()
}

/// The archive section below the accounts, or `None` when it has nothing to
/// show, so that no empty state or hint line is drawn. `stacked` chooses the
/// phone and stacked arrangement rather than the desktop table.
fn archive_block<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    rows: &'a [AccountRow],
    stacked: bool,
) -> Option<Element<'a, Message>> {
    let items = archive_items(model, page, rows);
    if items.is_empty() {
        return None;
    }
    Some(if stacked {
        archive_stacked(model, &items)
    } else {
        archive_desktop(model, &items)
    })
}

/// The archive table on the desktop: Account, Destination, Balance, Status,
/// and the control column, which holds Unarchive in edit mode and nothing
/// outside it. Its rows are read-only, in derivation index order, and carry
/// no copy affordance.
fn archive_desktop<'a>(model: &'a Model, items: &[ArchiveItem<'a>]) -> Element<'a, Message> {
    const CONTROL: f32 = 120.0;
    let unit = model.prefs.unit;
    let head_row = row![
        head_cell("Account", ACCOUNT_COL, false),
        head_cell("Destination", DESTINATION_COL, false),
        head_cell(
            if matches!(unit, AmountUnit::Mcm) {
                "Balance (MCM)"
            } else {
                "Balance (nanoMCM)"
            },
            BALANCE_COL,
            true,
        ),
        head_cell("Status", STATUS_COL, false),
        space().width(Length::Fixed(CONTROL)),
    ]
    .spacing(sp::S12)
    .padding(Padding::from([sp::S10, 0.0]));
    let mut block = column![
        ui::divider(),
        ui::section_label("Archived"),
        head_row,
        ui::divider(),
    ]
    .spacing(sp::S8);
    for (n, item) in items.iter().enumerate() {
        let account = item.row;
        let shown = destination(account.id);
        let (word, ink) = status(account);
        let balance = balance_text(model, account, "—", false);
        // The name opens the account's page outside edit mode. Inside it,
        // the row is the staging's, and the name is plain.
        let name_cell: Element<'a, Message> = if item.draft.is_some() {
            t(name(model, account.id), ty::TABLE_NAME, color::TEXT_PRIMARY)
                .width(Length::FillPortion(ACCOUNT_COL))
                .into()
        } else {
            iced::widget::button(t(
                name(model, account.id),
                ty::TABLE_NAME,
                color::TEXT_PRIMARY,
            ))
            .padding(0)
            .style(theme::button(theme::Button::Bare))
            .on_press_maybe(
                model
                    .busy
                    .is_none()
                    .then(|| WalletMsg::Open(To::Account(account.id)).into()),
            )
            .width(Length::FillPortion(ACCOUNT_COL))
            .into()
        };
        let control: Element<'a, Message> = match item.draft {
            Some(n) => container(unarchive_button(n))
                .width(Length::Fixed(CONTROL))
                .align_x(Alignment::End)
                .into(),
            None => space().width(Length::Fixed(CONTROL)).into(),
        };
        let line = row![
            name_cell,
            container(t(shown, ty::MONO, color::TEXT_SECONDARY).wrapping(Wrapping::WordOrGlyph))
                .width(Length::FillPortion(DESTINATION_COL)),
            container(
                t(balance, ty::TABLE_AMOUNT, color::TEXT_PRIMARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .align_x(Alignment::End),
            )
            .width(Length::FillPortion(BALANCE_COL))
            .align_x(Alignment::End),
            status_word(word, ink).width(Length::FillPortion(STATUS_COL)),
            control,
        ]
        .spacing(sp::S12)
        .align_y(Alignment::Center)
        .padding(Padding::from([sp::S14, 0.0]));
        block = block.push(line);
        if n + 1 < items.len() {
            block = block.push(ui::divider());
        }
    }
    block.into()
}

/// The archive section as a phone and a stacked window draw it: each
/// account its own row. Outside edit mode the name opens the account's page;
/// inside it, Unarchive is the row's only control. The destination is plain
/// and no row offers a copy.
fn archive_stacked<'a>(model: &'a Model, items: &[ArchiveItem<'a>]) -> Element<'a, Message> {
    let idle = model.busy.is_none();
    let mut list = column![].width(Length::Fill);
    for (n, item) in items.iter().enumerate() {
        let account = item.row;
        let (word, ink) = status(account);
        let balance = balance_text(model, account, "—", false);
        let mut body = column![].spacing(sp::S6);
        if let Some(draft) = item.draft {
            body = body.push(t(
                name(model, account.id),
                ty::TABLE_NAME,
                color::TEXT_PRIMARY,
            ));
            body = body.push(
                t(destination(account.id), ty::MONO_SMALL, color::TEXT_MUTED)
                    .wrapping(Wrapping::WordOrGlyph),
            );
            body = body.push(
                row![
                    t(balance, ty::TABLE_AMOUNT, color::TEXT_PRIMARY)
                        .wrapping(Wrapping::WordOrGlyph),
                    space().width(Length::Fill),
                    unarchive_button(draft),
                ]
                .spacing(sp::S12)
                .align_y(Alignment::Center)
                .wrap(),
            );
        } else {
            body = body.push(
                row![
                    t(name(model, account.id), ty::TABLE_NAME, color::TEXT_PRIMARY)
                        .width(Length::Fill),
                    t(balance, ty::TABLE_AMOUNT, color::TEXT_PRIMARY)
                        .wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(sp::S12)
                .align_y(Alignment::Center),
            );
            body = body.push(
                row![ui::dot(ink, 6.0), t(word, ty::TABLE_BODY, ink)]
                    .spacing(sp::S6)
                    .align_y(Alignment::Center),
            );
        }
        let row_ = container(body)
            .padding(Padding::from([sp::S12, 0.0]))
            .width(Length::Fill);
        let row_: Element<'a, Message> = if item.draft.is_some() {
            row_.into()
        } else {
            tap(row_.id(archive_row_id(n)))
                .on_tap_maybe(idle.then(|| Message::from(WalletMsg::Open(To::Account(account.id)))))
                .into()
        };
        list = list.push(row_);
        if n + 1 < items.len() {
            list = list.push(ui::divider());
        }
    }
    column![ui::divider(), ui::section_label("Archived"), list,]
        .spacing(sp::S8)
        .into()
}

/// The archive section's Unarchive control for the staged row `n`.
fn unarchive_button<'a>(n: usize) -> Element<'a, Message> {
    container(ui::button_with(
        "Unarchive",
        theme::Button::Secondary,
        Size::Small,
        Some(Icon::ArchiveRestore),
        Some(WalletMsg::EditArchive(n).into()),
    ))
    .id(archive_id(n))
    .into()
}

/// The accounts in edit mode, from the Edit button: one list of the active
/// accounts in the order being staged, each row an outlined name box with
/// the full destination, the balance, and up, down and archive controls.
/// The accounts staged archived stand in the archive section below the list.
/// Done saves once; Cancel discards everything staged. The rows are the
/// store's, so balances keep moving under the staging.
///
/// The desktop draws the list as the prototype's four-column table, with
/// the Account box, the Destination, the Balance and the Actions. A phone,
/// and any window narrower than [`EDIT_TABLE_WIDTH`], keeps the stacked
/// arrangement instead.
fn edit_list<'a>(
    model: &'a Model,
    page: &'a WalletPage,
    edit: &'a EditAccounts,
    rows: &'a [AccountRow],
) -> Element<'a, Message> {
    let stacked = model.phone() || model.width < EDIT_TABLE_WIDTH;
    let list = if stacked {
        edit_stacked(model, edit)
    } else {
        edit_table(model, edit)
    };
    let mut inside = column![list].spacing(sp::S8);
    if let Some(archive) = archive_block(model, page, rows, stacked) {
        inside = inside.push(archive);
    }
    // Why the last save was refused, while the staging stands under it.
    let inside: Element<'a, Message> = if let Some(why) = edit.error() {
        column![inside, ui::refusal(why)].into()
    } else {
        inside.into()
    };
    // The same card the accounts table draws, so edit mode changes the rows
    // and nothing else.
    if model.phone() || model.compact() {
        ui::card_for(true, inside).into()
    } else {
        accounts_card(inside)
    }
}

/// The window width the edit list's one-line rows need: the desktop's own
/// narrowest window. Below it the list keeps the stacked arrangement.
const EDIT_TABLE_WIDTH: f32 = crate::WINDOW_MIN.0;

/// The one-line edit row's columns, as the prototype's `g-edit` grid: the
/// account's name box, its full destination, its balance, and the controls
/// in the slot the status would hold. The first three share the room as
/// portions; the controls are fixed, so a row's balance keeps its edge
/// whatever its control reads.
const EDIT_ACCOUNT: u16 = 4;
const EDIT_DESTINATION: u16 = 9;
const EDIT_BALANCE: u16 = 4;
/// The up and down glyphs, the worded archive control at its widest
/// ("Unarchive"), and the 8 pixels between them, as the prototype's fixed
/// Actions column.
const EDIT_CONTROLS_COL: f32 = 232.0;

/// The edit list on the desktop: a headed table of one-line rows. A row's
/// state is not drawn, and its column's place is the controls'.
fn edit_table<'a>(model: &'a Model, edit: &'a EditAccounts) -> Element<'a, Message> {
    let unit = model.prefs.unit;
    let head = |label: String| container(t(label, ty::TABLE_HEADER, color::TEXT_MUTED));
    let head_row = row![
        head("Account".to_owned()).width(Length::FillPortion(EDIT_ACCOUNT)),
        head("Destination".to_owned()).width(Length::FillPortion(EDIT_DESTINATION)),
        container(t(
            format!("Balance ({})", ui::unit_name(unit)),
            ty::TABLE_HEADER,
            color::TEXT_MUTED,
        ))
        .width(Length::FillPortion(EDIT_BALANCE))
        .align_x(Alignment::End),
        container(t("Actions", ty::TABLE_HEADER, color::TEXT_MUTED))
            .width(Length::Fixed(EDIT_CONTROLS_COL))
            .align_x(Alignment::End),
    ]
    .spacing(sp::S12)
    .align_y(Alignment::Center)
    .padding(Padding::from([sp::S10, 0.0]));
    let active = edit.active();
    let active_len = active.len();
    let mut list = column![head_row, ui::divider()].width(Length::Fill);
    for (display_pos, (n, staged)) in active.into_iter().enumerate() {
        let live = super::row_of(model, staged.account);
        let ink = color::TEXT_PRIMARY;
        // The destination is drawn whole and plain: edit mode offers no
        // copy affordance, and the full address is what the person is
        // matching against their own records.
        let address = t(
            destination(staged.account),
            ty::MONO_SMALL,
            color::TEXT_MUTED,
        )
        .wrapping(Wrapping::WordOrGlyph);
        let balance: Element<'a, Message> = if let Some(account) = live {
            container(
                t(
                    balance_text(model, account, "—", false),
                    ty::TABLE_AMOUNT,
                    ink,
                )
                .wrapping(Wrapping::WordOrGlyph)
                .align_x(Alignment::End),
            )
            .width(Length::FillPortion(EDIT_BALANCE))
            .align_x(Alignment::End)
            .into()
        } else {
            container(space())
                .width(Length::FillPortion(EDIT_BALANCE))
                .into()
        };
        let line = row![
            container(name_box(model, n, staged)).width(Length::FillPortion(EDIT_ACCOUNT)),
            container(address).width(Length::FillPortion(EDIT_DESTINATION)),
            balance,
            edit_controls(n, display_pos, active_len),
        ]
        .spacing(sp::S12)
        .align_y(Alignment::Center)
        .padding(Padding::from([sp::S14, 0.0]));
        list = list.push(line);
        if display_pos + 1 < active_len {
            list = list.push(ui::divider());
        }
    }
    column![edit_header(model), list]
        .spacing(sp::S8)
        .width(Length::Fill)
        .into()
}

/// A row's state word under its dot.
fn status_word<'a>(word: &'a str, ink: iced::Color) -> Row<'a, Message> {
    row![ui::dot(ink, 6.0), t(word, ty::TABLE_BODY, ink)]
        .spacing(sp::S6)
        .align_y(Alignment::Center)
}

/// The edit list as a phone and a narrow window draw it: each account's
/// outlined name box with its full destination and balance under it, and
/// the up, down and archive controls at its side. The destination is plain:
/// edit mode offers no copy affordance.
fn edit_stacked<'a>(model: &'a Model, edit: &'a EditAccounts) -> Element<'a, Message> {
    let active = edit.active();
    let active_len = active.len();
    let mut list = column![].width(Length::Fill);
    for (display_pos, (n, staged)) in active.into_iter().enumerate() {
        let mut body = column![name_box(model, n, staged)].spacing(sp::S6);
        let live = super::row_of(model, staged.account);
        if let Some(account) = live {
            body = body.push(
                row![
                    t(
                        destination(staged.account),
                        ty::MONO_SMALL,
                        color::TEXT_MUTED
                    )
                    .wrapping(Wrapping::WordOrGlyph),
                    space().width(Length::Fill),
                    t(
                        balance_text(model, account, "—", true),
                        ty::TABLE_AMOUNT,
                        color::TEXT_PRIMARY,
                    )
                    .wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(sp::S12)
                .align_y(Alignment::Center)
                .wrap(),
            );
        }
        // The archive control first, then up and down: its word changes its
        // width, and buttons to its left would drift out of line with the
        // rows around it.
        let controls = edit_control_row(n, display_pos, active_len).wrap();
        list = list.push(
            row![container(body).width(Length::Fill), controls]
                .spacing(sp::S12)
                .align_y(Alignment::Center),
        );
        if display_pos + 1 < active_len {
            list = list.push(ui::divider());
        }
    }
    column![edit_header(model), list]
        .spacing(sp::S8)
        .width(Length::Fill)
        .into()
}

/// The edit list's header: the section label at the left, and at the right
/// edge Cancel and Done in the place "Add account" and Edit hold outside
/// edit mode, Cancel first. Add account is hidden while edit mode is open.
/// Both stand down while the wallet is busy, as the card's other controls
/// do: a second Done cannot queue behind a save that runs.
fn edit_header<'a>(model: &Model) -> Element<'a, Message> {
    let idle = model.busy.is_none();
    let cancel = ui::button_with(
        "Cancel",
        theme::Button::Secondary,
        Size::Small,
        None,
        idle.then_some(WalletMsg::EditCancel.into()),
    );
    let done = ui::button_with(
        "Done",
        theme::Button::Primary,
        Size::Small,
        None,
        idle.then_some(WalletMsg::EditDone.into()),
    );
    row![
        ui::section_label("Accounts"),
        space().width(Length::Fill),
        container(cancel).id(cancel_id()),
        container(done).id(done_id()),
    ]
    .spacing(sp::S8)
    .align_y(Alignment::Center)
    .into()
}

/// The edit row's controls: the worded archive control, then up and down
/// at its right. The words ride with the glyphs because the archive and
/// restore glyphs are near-twins. The archive control stands first because
/// its word changes its width, and a button to its right would drift out
/// of line; the up and down glyphs never change. `n` is the row's position
/// in the staging, which the message addresses; `display_pos` is its place
/// among the active rows, which the ends follow. Any account can be
/// archived: there is no refusal.
fn edit_control_row<'a>(n: usize, display_pos: usize, active_len: usize) -> Row<'a, Message> {
    Row::with_children(vec![
        container(ui::button_with(
            "Archive",
            theme::Button::Secondary,
            Size::Small,
            Some(Icon::Archive),
            Some(WalletMsg::EditArchive(n).into()),
        ))
        .id(archive_id(n))
        .into(),
        container(move_button(
            Icon::ArrowUp,
            display_pos > 0,
            WalletMsg::EditUp(n),
        ))
        .id(up_id(n))
        .into(),
        container(move_button(
            Icon::ArrowDown,
            display_pos + 1 < active_len,
            WalletMsg::EditDown(n),
        ))
        .id(down_id(n))
        .into(),
    ])
    .spacing(sp::S8)
    .align_y(Alignment::Center)
}

/// The one-line row's controls, right-aligned in their fixed slot, so a
/// row's balance keeps its edge whatever its control reads.
fn edit_controls<'a>(n: usize, display_pos: usize, active_len: usize) -> Element<'a, Message> {
    container(edit_control_row(n, display_pos, active_len))
        .width(Length::Fixed(EDIT_CONTROLS_COL))
        .align_x(Alignment::End)
        .id(controls_id(n))
        .into()
}

/// The name box of the edit list's row `n`: outlined, holding what is
/// staged for the account. While the page waits on the worker, the box
/// stands as it is, as the page's fields do.
fn name_box<'a>(model: &Model, n: usize, staged: &'a EditAccount) -> Element<'a, Message> {
    // The placeholder is the account's default display name, "Account #2"
    // or an imported account's shortened destination.
    let placeholder = name(model, staged.account);
    let mut box_ = text_input(placeholder.as_str(), &staged.name)
        .font(ty::FIELD.font)
        .size(ty::FIELD.size)
        .padding(Padding::from([sp::S10, sp::S14]))
        .width(Length::Fill)
        .style(theme::field(radius::R12));
    if model.busy.is_none() {
        box_ = box_.on_input(move |text| WalletMsg::EditName(n, text).into());
    }
    container(box_).id(name_box_id(n)).into()
}

/// An edit row's up or down control: unavailable when the row already sits
/// at that end of the list.
fn move_button<'a>(glyph: Icon, enabled: bool, on_press: WalletMsg) -> Element<'a, Message> {
    ui::button_with(
        "",
        theme::Button::Secondary,
        Size::Small,
        Some(glyph),
        enabled.then(|| on_press.into()),
    )
    .into()
}

/// Whether an account's row offers Review: the states that need a look, as
/// the prototype draws it. A reconciled or awaiting account needs none, and
/// its destination's copy stands alone in the row.
fn offers_review(account: &AccountRow) -> bool {
    !matches!(
        account.state,
        AccountState::AwaitingBalance { .. } | AccountState::InSync { .. }
    )
}

/// A destination `shown` with its copy box at its top-right: the address in
/// `face`, and a small copy glyph that shows when the destination is hovered
/// or the box is keyboard-focused. The box copies `shown`, and turns to a
/// check once the page has copied it.
fn destination_field<'a>(
    page: &'a WalletPage,
    shown: String,
    face: ui::Type,
    ink: iced::Color,
    id: Id,
) -> Element<'a, Message> {
    let copied = page.copied.as_deref() == Some(shown.as_str());
    let (glyph, tint) = if copied {
        (Icon::Check, color::ACCENT)
    } else {
        (Icon::Copy, color::TEXT_SECONDARY)
    };
    CopyField::new(
        id,
        t(shown.clone(), face, ink).wrapping(Wrapping::WordOrGlyph),
        icon::icon(glyph, 13.0, 2.0, tint),
    )
    .on_copy(WalletMsg::Copy(shown).into())
    .into()
}

/// An account's Review, which opens its page: tonal amber when its state is
/// a warning's.
fn review<'a>(model: &Model, ink: iced::Color, open: WalletMsg) -> Element<'a, Message> {
    action(
        model,
        "Review",
        if ink == color::WARNING {
            theme::Button::WarningTonal
        } else {
            theme::Button::Secondary
        },
        Size::Small,
        None,
        open,
    )
}

/// The ids of account `n`'s row and of its action on a phone. They draw
/// nothing; the tests find a row and its action where they are drawn.
fn row_id(n: usize) -> Id {
    Id::from(format!("account-row-{n}"))
}

/// The id of archive-section row `n` on a phone or a stacked window. It
/// draws nothing; the tests find the row by it.
fn archive_row_id(n: usize) -> Id {
    Id::from(format!("archive-row-{n}"))
}

fn action_id(n: usize) -> Id {
    Id::from(format!("account-action-{n}"))
}

/// The id of account `n`'s copy box. It draws nothing; the tests find the box
/// by it, and it is the box's place in Tab's order.
fn copy_id(n: usize) -> Id {
    Id::from(format!("account-copy-{n}"))
}

/// The id of the `part` of account `n`'s card on a phone: `send`, `receive`
/// or `open`. It draws nothing either.
fn card_id(n: usize, part: &str) -> Id {
    Id::from(format!("account-{part}-{n}"))
}

/// What Recent activity says before anything has moved.
pub(crate) const NO_MOVEMENT: &str =
    "Coins moving into or out of your accounts while the wallet is open are listed here.";

/// How many of the newest transactions the dashboard lists.
const RECENT: usize = 4;

/// How many of the newest transactions a phone's dashboard lists, the spends
/// still settling counted among them.
const PHONE_RECENT: usize = 3;

/// Recent activity: what moved coins while the wallet has been open. The
/// spends the keystore has
/// reserved and not settled, from its own record, with no amount since it
/// keeps none; then each change in an account's balance the wallet has seen
/// since it was unlocked ([`Model::movements`]), newest first. Nothing here
/// asks the node's index: the Activity page holds the history. On a phone it
/// is cut to [`PHONE_RECENT`] rows, and its link reads "View activity".
fn recent(model: &Model) -> Element<'_, Message> {
    let unit = model.prefs.unit;
    let phone = model.phone();
    let most = if phone { PHONE_RECENT } else { RECENT };
    let mut list = column![].spacing(sp::S4);
    let mut shown = 0;
    if let Some(w) = &model.wallet {
        for account in history::pending(&w.accounts).take(if phone { most } else { usize::MAX }) {
            shown += 1;
            list = list.push(line(
                model.compact(),
                Icon::Clock,
                color::WARNING,
                "Spend settling".to_owned(),
                None,
                format!("{} · the keystore's own record", name(model, account.id)),
                t("settling", ty::TABLE_BODY, color::WARNING).into(),
                t("not kept", ty::TABLE_BODY, color::TEXT_MUTED).into(),
            ));
        }
    }
    for (n, m) in model
        .movements
        .iter()
        .enumerate()
        .take(most.saturating_sub(shown))
    {
        shown += 1;
        let up = m.change > 0;
        let (glyph, tint, title) = if up {
            (Icon::Receive, color::ACCENT, "Coins in")
        } else {
            (Icon::Send, color::TEXT_SECONDARY, "Coins out")
        };
        let size = u64::try_from(m.change.unsigned_abs()).unwrap_or(u64::MAX);
        let mut amount = t(
            format!("{}{}", if up { "+" } else { "-" }, ui::amount(size, unit)),
            ty::TABLE_AMOUNT,
            if up {
                color::ACCENT
            } else {
                color::TEXT_PRIMARY
            },
        );
        if model.compact() {
            // A long amount breaks between its glyphs rather than running
            // past the row.
            amount = amount.wrapping(Wrapping::WordOrGlyph);
        }
        list = list.push(line(
            model.compact(),
            glyph,
            tint,
            title.to_owned(),
            Some(WalletMsg::OpenMovement(n).into()),
            format!(
                "{} · {}",
                name(model, m.account),
                ui::age(model.clock_ms, m.seen_ms)
            ),
            t(
                format!("now {}", ui::amount(m.balance, unit)),
                ty::NOTE,
                color::TEXT_MUTED,
            )
            .into(),
            amount.into(),
        ));
    }
    if shown == 0 {
        list = list.push(ui::helper(NO_MOVEMENT));
    }
    ui::card_for(
        model.compact(),
        column![
            row![
                ui::section_label("Recent activity"),
                space().width(Length::Fill),
                ui::link(
                    if phone { "View activity" } else { "View all" },
                    ty::LINK_SMALL,
                    Message::from(WalletMsg::Open(To::Activity))
                ),
            ]
            .align_y(Alignment::Center),
            list,
        ]
        .spacing(sp::S12),
    )
    .into()
}

/// One line of recent activity: a glyph, what it was and when, its state,
/// and its amount.
#[allow(clippy::too_many_arguments)]
fn line<'a>(
    compact: bool,
    glyph: Icon,
    tint: iced::Color,
    title: String,
    open: Option<Message>,
    detail: String,
    state: Element<'a, Message>,
    amount: Element<'a, Message>,
) -> Element<'a, Message> {
    let icon = container(crate::icon::icon(glyph, 16.0, 2.0, tint))
        .center(Length::Fixed(36.0))
        .style(theme::icon_tile(color::BG_RAISED, tint));
    // A title that opens something is a link.
    let title: Element<'a, Message> = match open {
        Some(open) => iced::widget::button(ui::arrowed(title, ty::ROW_TITLE, color::ACCENT))
            .padding(0)
            .style(theme::button(theme::Button::Link))
            .on_press(open)
            .into(),
        None => ui::arrowed(title, ty::ROW_TITLE, color::TEXT_PRIMARY),
    };
    let text = column![
        title,
        t(detail, ty::NOTE, color::TEXT_MUTED).wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(sp::S2);
    if compact {
        // On a phone the amount stands over the state, at the right, and the
        // title and the detail take what is left.
        return row![
            icon,
            text.width(Length::Fill),
            column![amount, state]
                .spacing(sp::S2)
                .align_x(Alignment::End),
        ]
        .spacing(sp::S12)
        .align_y(Alignment::Center)
        .padding(Padding::from([sp::S8, 0.0]))
        .into();
    }
    row![
        icon,
        text.width(Length::FillPortion(5)),
        container(state).width(Length::FillPortion(2)),
        container(amount)
            .width(Length::FillPortion(3))
            .align_x(Alignment::End),
    ]
    .spacing(sp::S12)
    .align_y(Alignment::Center)
    .padding(Padding::from([sp::S8, 0.0]))
    .into()
}

/// The network card: the chain's height, how long ago its last block was
/// made, how many transactions wait in the node's queue, and the newest
/// blocks by kind.
fn network(model: &Model) -> Element<'_, Message> {
    let stat = |label: &'static str, value: String| {
        column![
            t(label, ty::NOTE, color::TEXT_MUTED),
            t(value, ty::STAT_VALUE, color::TEXT_PRIMARY),
        ]
        .spacing(sp::S4)
        .width(Length::Fill)
    };
    let mut card = column![ui::section_label("Network")].spacing(sp::S16);
    match &model.blocks.last {
        Some(Ok(view)) => {
            let newest = view.blocks.first();
            let last =
                newest.map_or_else(|| "—".to_owned(), |b| ui::age(model.clock_ms, b.time_ms));
            let waiting = match &model.mempool.last {
                Some(Ok(m)) => ui::group(&m.waiting.to_string()),
                _ => "—".to_owned(),
            };
            // No difficulty: under proof of stake it is a fixed stamp, not a
            // figure.
            card = card
                .push(row![
                    stat("Block height", ui::group(&view.tip.to_string())),
                    stat("Last block", last),
                ])
                .push(row![stat("Mempool", waiting), space().width(Length::Fill)]);
            let mut tiles = row![].spacing(sp::S6);
            for (n, b) in view.blocks.iter().rev().enumerate() {
                let tip = n + 1 == view.blocks.len();
                let digits = b.index.to_string();
                let tail = digits[digits.len().saturating_sub(3)..].to_owned();
                let (fill, ink) = match b.kind {
                    Some(BlockKind::Neogenesis) => (color::ACCENT, color::TEXT_ON_ACCENT),
                    Some(BlockKind::Pseudo) => (color::WARNING_SOFT, color::WARNING),
                    Some(BlockKind::Normal) => (color::BG_RAISED, color::TEXT_PRIMARY),
                    // The node sent none of its figures: no kind is shown.
                    None => (color::BG_SURFACE, color::TEXT_SECONDARY),
                };
                let edge = match (tip, b.kind) {
                    (true, _) => color::ACCENT,
                    (false, None) => color::BORDER_SUBTLE,
                    (false, Some(_)) => fill,
                };
                // A tile opens its block's page in the explorer.
                let open = WalletMsg::Open(To::Block(BlockAt::Number(b.index)));
                tiles = tiles.push(
                    iced::widget::button(
                        container(t(tail, ty::MONO_TINY, ink))
                            .center(Length::Fill)
                            .height(Length::Fixed(44.0))
                            .style(theme::block_tile(fill, edge)),
                    )
                    .padding(0)
                    .width(Length::Fill)
                    .style(theme::button(theme::Button::Bare))
                    .on_press_maybe(model.busy.is_none().then(|| open.into())),
                );
            }
            card = card.push(
                column![
                    t(
                        format!("Last {} blocks", view.blocks.len()),
                        ty::NOTE,
                        color::TEXT_MUTED,
                    ),
                    tiles,
                ]
                .spacing(sp::S8),
            );
            if view.blocks.iter().any(|b| b.kind.is_some()) {
                let key = |fill, label: &'static str| {
                    row![
                        container(space())
                            .width(Length::Fixed(8.0))
                            .height(Length::Fixed(8.0))
                            .style(theme::swatch(fill)),
                        t(label, ty::TINY, color::TEXT_MUTED),
                    ]
                    .spacing(sp::S6)
                    .align_y(Alignment::Center)
                };
                card = card.push(
                    row![
                        key(color::ACCENT, "Neogenesis"),
                        key(color::WARNING, "Pseudo"),
                        key(color::SWATCH_NORMAL, "Normal"),
                    ]
                    .spacing(sp::S14),
                );
            }
        }
        Some(Err(_)) => {
            card = card.push(t(
                "The API did not serve its newest blocks.",
                ty::BODY_SMALL,
                color::TEXT_SECONDARY,
            ));
        }
        None => {
            card = card.push(ui::helper(if model.blocks.reading {
                "Reading the newest blocks…"
            } else {
                "Not read: no API is chosen, or it has not answered yet."
            }));
        }
    }
    ui::card_for(model.compact(), card).into()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced::Rectangle;
    use iced::advanced::widget::Operation;
    use iced_runtime::user_interface::{Cache, UserInterface};
    use tawara_wallet_core::preferences::{AmountUnit, Preferences};
    use tawara_wallet_core::view::AccountId;
    use tawara_wallet_core::{Activity, Progress, RequestId, sample};

    use super::*;
    use crate::app::{Busy, Explored, Level, NARROWEST, Page, Screen};
    use crate::harness::{
        Driver, finger_lift, finger_move, finger_press, fits, mouse_move, mouse_press,
        mouse_release, texts,
    };

    /// A phone's window tall enough for an account's row, and an open row's
    /// card with its actions, to be drawn above the foot of the window.
    const TALL: (u32, u32) = (360, 1600);

    /// A phone's window, 360 by 844, as the text of its page is read in.
    const PHONE: (f32, f32) = (360.0, 844.0);

    /// The sample store on the wallet page of a phone 360 logical pixels wide,
    /// as the screenshot example puts it in its model for the dashboard. A
    /// phone is a model confined to its own folder, so its layout follows
    /// `phone()`, not the width.
    fn phone() -> Model {
        let mut model = window(NARROWEST);
        model.confine(PathBuf::from("/private"));
        model
    }

    /// The sample store on the wallet page in a window `width` logical pixels
    /// wide that is not a phone: the desktop's, or a narrow window's.
    fn window(width: f32) -> Model {
        let mut model = Model::new(Preferences::default(), None);
        model.width = width;
        model.screen = Screen::Wallet(WalletPage {
            page: Page::Dashboard,
            ..WalletPage::default()
        });
        let wallet = sample::wallet_view();
        model.movements = crate::app::Movement::samples(&wallet, model.clock_ms);
        model.wallet = Some(wallet);
        model.blocks = read(sample::blocks());
        model.mempool = read(sample::mempool());
        model
    }

    /// `model` with account `n` open in place, as a tap on its row leaves it.
    fn open_row(mut model: Model, n: usize) -> Model {
        let id = account_id(&model, n);
        if let Screen::Wallet(page) = &mut model.screen {
            page.expanded = Some(id);
        }
        model
    }

    /// The id of account `n` of the sample store.
    fn account_id(model: &Model, n: usize) -> AccountId {
        model.wallet.as_ref().expect("the sample store").accounts[n].id
    }

    /// The wallet page `model` shows.
    fn page_of(model: &Model) -> &WalletPage {
        match &model.screen {
            Screen::Wallet(page) => page,
            other => panic!("the wallet is not shown: {other:?}"),
        }
    }

    /// The text the page draws in a window of `size`, as it is drawn: a
    /// section's label in capitals. The page is drawn alone, without the bars
    /// and the tabs around it.
    fn drawn(model: &Model, size: (f32, f32)) -> Vec<String> {
        texts(view(model, page_of(model)), size)
            .into_iter()
            .map(|(text, _)| text)
            .collect()
    }

    /// Whether the page draws `text` in a window of `size`.
    fn shows(model: &Model, size: (f32, f32), text: &str) -> bool {
        drawn(model, size).iter().any(|line| line == text)
    }

    /// What the screen of `model` draws past the right edge of a window
    /// `width` by `height`: the check `fits` makes at 844 tall, at the height
    /// given.
    fn past_the_edge(model: &Model, width: f32, height: f32) -> Vec<crate::overflow::Past> {
        crate::overflow::past_the_edge(
            crate::screens::view(model),
            &crate::harness::renderer(),
            width,
            height,
        )
    }

    /// A read that has answered with `value`.
    fn read<T>(value: T) -> Explored<T> {
        Explored {
            last: Some(Ok(value)),
            ..Explored::default()
        }
    }

    /// The bounds in the window of the container that carries `id`, as
    /// `root` draws it in a window of `size`, or `None` when no such container
    /// is drawn. The layout is built by the interface itself, so the bounds are
    /// those a press would meet.
    fn bounds_of(root: Element<'_, Message>, size: (u32, u32), id: &Id) -> Option<Rectangle> {
        struct Find<'a> {
            id: &'a Id,
            found: Option<Rectangle>,
        }
        impl Operation for Find<'_> {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }

            fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
                if id == Some(self.id) {
                    self.found = Some(bounds);
                }
            }

            fn focusable(
                &mut self,
                id: Option<&Id>,
                bounds: Rectangle,
                _: &mut dyn iced::advanced::widget::operation::Focusable,
            ) {
                if id == Some(self.id) {
                    self.found = Some(bounds);
                }
            }
        }
        let mut renderer = crate::harness::renderer();
        let bounds = iced::Size::new(size.0 as f32, size.1 as f32);
        let mut ui = UserInterface::build(root, bounds, Cache::default(), &mut renderer);
        let mut find = Find { id, found: None };
        ui.operate(&renderer, &mut find);
        find.found
    }

    /// Where account row `n` is drawn on a phone in a window of `size`.
    fn row_in(model: &Model, size: (u32, u32), n: usize) -> Rectangle {
        bounds_of(crate::screens::view(model), size, &row_id(n))
            .expect("on a phone each account is a row that can be tapped")
    }

    /// Where account row `n` is drawn on a phone in `TALL`.
    fn row_at(model: &Model, n: usize) -> Rectangle {
        row_in(model, TALL, n)
    }

    /// The messages a press and release at the centre of `at` make, in the
    /// screen of `model` drawn at `size`.
    fn press_at(model: &Model, size: (u32, u32), at: Rectangle) -> Vec<Message> {
        let mut driver = Driver::new(crate::screens::view(model), size);
        let (messages, _, _) = driver.send(&[
            mouse_move(at.x + at.width / 2.0, at.y + at.height / 2.0),
            mouse_press(),
            mouse_release(),
        ]);
        messages
    }

    /// The messages a press and release on the element `id` make, in `TALL`.
    fn press_on(model: &Model, id: &Id) -> Vec<Message> {
        let at = bounds_of(crate::screens::view(model), TALL, id).expect("the element is drawn");
        press_at(model, TALL, at)
    }

    #[test]
    fn the_phone_wallet_fits_at_360_in_each_state() {
        let mut unreconciled = phone();
        unreconciled.wallet = Some(sample::unreconciled_view());
        unreconciled.node.tip = None;
        unreconciled.node.error = Some("the API did not answer".to_owned());
        let mut refreshing = phone();
        refreshing.busy = Some(Busy {
            id: RequestId::example(),
            activity: Some(Activity::AskingNode),
            progress: Some(Progress {
                account: 1,
                accounts: 3,
                position: 0,
                ceiling: 0,
            }),
        });
        let mut noticed = phone();
        if let Screen::Wallet(page) = &mut noticed.screen {
            page.open.insert(ReportKey::Notice, Level::Summary);
        }
        for (label, model) in [
            ("the sample store", phone()),
            ("unreconciled", unreconciled),
            ("refreshing", refreshing),
            ("notice open", noticed),
            ("an account open", open_row(phone(), 0)),
            ("an account that cannot spend open", open_row(phone(), 1)),
        ] {
            assert_eq!(
                fits(crate::screens::view(&model), NARROWEST),
                Ok(()),
                "{label}"
            );
        }
    }

    #[test]
    fn the_phone_wallet_fits_at_360_and_390_in_nanomcm() {
        // In nanoMCM the sample balance, 12,395,402,118,000, is wider at 56 than
        // the card a 360 window leaves it, so its words run past the window's
        // edge unless the figure is set smaller.
        for width in [NARROWEST, 390.0] {
            let mut model = phone();
            model.width = width;
            model.prefs.unit = AmountUnit::NanoMcm;
            assert_eq!(
                fits(crate::screens::view(&model), width),
                Ok(()),
                "nanoMCM at {width}"
            );
            // The window's edge is not the card's: a figure a little wider
            // than its card, still inside the window, passes the check above.
            // So the figure's box is held inside the card, the page's margin
            // of 16 and the card's padding of 20 in from each side, and is
            // as wide as its words, which it would not be if they were
            // squeezed into it.
            let total = match model.wallet.as_ref().map(WalletView::total) {
                Some(Total::Whole(sum) | Total::Partial { known: sum, .. }) => sum,
                other => panic!("the sample shows a figure: {other:?}"),
            };
            let figure = ui::amount(total, AmountUnit::NanoMcm);
            let (_, bounds) = crate::harness::texts(crate::screens::view(&model), (width, 844.0))
                .into_iter()
                .find(|(content, _)| *content == figure)
                .expect("the figure is drawn");
            let inset = sp::S16 + sp::S20;
            let needs = natural_width(&figure, figure_size(&figure, balance_room(width)));
            assert!(
                bounds.x >= inset - 0.5 && bounds.x + bounds.width <= width - inset + 0.5,
                "at {width}: the figure's box {bounds:?} passes its card"
            );
            assert!(
                bounds.width + 0.5 >= needs,
                "at {width}: the figure needs {needs}, more than its box {bounds:?}"
            );
        }
    }

    #[test]
    fn a_phone_keeps_refresh_as_its_only_header_action() {
        // Receive and Send are the phone's tabs, so the header keeps one
        // button; the desktop keeps all three.
        assert_eq!(header_actions(&phone()).len(), 1);
        assert_eq!(header_actions(&window(1440.0)).len(), 3);
    }

    #[test]
    fn a_phone_wallet_has_no_one_time_keys_and_no_network_card() {
        // The keys are each account's, in its card, and in Settings; the
        // network card is Explorer's and Settings'. A section's label is drawn
        // in capitals.
        let model = phone();
        for gone in [
            "ONE-TIME KEYS",
            "WOTS+",
            "NETWORK",
            "Block height",
            "Difficulty",
            "Mempool",
            "Last block",
        ] {
            assert!(!shows(&model, PHONE, gone), "{gone} is drawn on a phone");
        }
        for kept in ["ACCOUNTS", "RECENT ACTIVITY", "View activity"] {
            assert!(shows(&model, PHONE, kept), "{kept} is not drawn on a phone");
        }
        assert!(!shows(&model, PHONE, "View all"));
    }

    #[test]
    fn a_phone_held_sideways_draws_the_same_sections() {
        // The layout follows phone(), not the width: a phone 640 wide has the
        // sections of one 360 wide.
        let mut sideways = phone();
        sideways.width = 640.0;
        let size = (640.0, 844.0);
        assert!(!shows(&sideways, size, "ONE-TIME KEYS"));
        assert!(!shows(&sideways, size, "NETWORK"));
        assert!(shows(&sideways, size, "ACCOUNTS"));
        assert!(shows(&sideways, size, "RECENT ACTIVITY"));
        assert!(shows(&sideways, size, "View activity"));
    }

    #[test]
    fn a_new_wallet_says_it_has_received_nothing_and_reports_no_problem() {
        // A wallet whose one account the node does not find, at its first key
        // and with nothing reserved, is new.
        for mut model in [window(1440.0), phone()] {
            model.wallet = Some(sample::new_view());
            let size = if model.phone() {
                PHONE
            } else {
                (1440.0, 900.0)
            };
            for said in [
                super::super::NOTHING_RECEIVED,
                super::super::NOTHING_YET,
                "New Account",
            ] {
                assert!(shows(&model, size, said), "{said} at {}", model.width);
            }
            for gone in [
                "What this means",
                "No Coins Available",
                "The API does not find 1 account",
            ] {
                assert!(!shows(&model, size, gone), "{gone} at {}", model.width);
            }
        }
    }

    #[test]
    fn the_desktop_and_a_narrow_window_that_is_not_a_phone_keep_their_network() {
        // A window that is not a phone keeps the network card and Recent's own
        // link. No window draws the one-time keys card or the next key column.
        for (model, size) in [
            (window(1440.0), (1440.0, 900.0)),
            (window(NARROWEST), PHONE),
        ] {
            for kept in ["NETWORK", "View all"] {
                assert!(shows(&model, size, kept), "{kept} at {}", model.width);
            }
            for gone in ["ONE-TIME KEYS", "Next key", "View activity"] {
                assert!(!shows(&model, size, gone), "{gone} at {}", model.width);
            }
        }
    }

    #[test]
    fn on_a_phone_recent_is_three_rows_and_a_link_to_the_activity_page() {
        // The sample's spend still settling is one row, so a phone draws it and
        // the two newest movements after it, and a third is cut; a desktop
        // draws it.
        let model = phone();
        assert!(shows(&model, PHONE, "Spend settling"));
        assert!(shows(&model, PHONE, "+420"));
        assert!(shows(&model, PHONE, "-800.000001"));
        assert!(
            !shows(&model, PHONE, "-300.0000005"),
            "a third movement is drawn on a phone"
        );
        assert!(shows(&model, PHONE, "View activity"));
        assert!(shows(&window(1440.0), (1440.0, 900.0), "-300.0000005"));
    }

    #[test]
    fn a_block_tile_in_the_network_card_opens_its_block() {
        let model = window(1440.0);
        let found = texts(crate::screens::view(&model), (1440.0, 1600.0));
        let tile = found
            .iter()
            .find(|(text, _)| text == "172")
            .map(|(_, at)| *at)
            .expect("block 871,172's tile is drawn");
        let messages = press_at(&model, (1440, 1600), tile);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Open(To::Block(
                    BlockAt::Number(871_172)
                )))]
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn recent_activity_reads_nothing_from_the_index_and_says_so_until_a_balance_moves() {
        // No index rows, only what moved while the wallet is open.
        let mut model = window(1440.0);
        model.movements.clear();
        model.activity = read(sample::activity());
        let lines = drawn(&model, (1440.0, 900.0));
        assert!(
            !lines.iter().any(|l| l.starts_with("block ")),
            "an index row is drawn: {lines:?}"
        );
        // The sample's spend still settling is the keystore's own record, so
        // it stays; a keystore with nothing settling and nothing moved says so.
        assert!(lines.iter().any(|l| l == "Spend settling"), "{lines:?}");
        model.wallet = Some(sample::new_view());
        let lines = drawn(&model, (1440.0, 900.0));
        assert!(lines.iter().any(|l| l == NO_MOVEMENT), "{lines:?}");
    }

    #[test]
    fn on_a_phone_each_account_is_a_row_across_the_card_under_the_one_before() {
        // The card's inner width at 360: 16 pixels of page margin and 16 of
        // card padding on each side.
        let inner = NARROWEST - 4.0 * sp::S16;
        let model = phone();
        let rows: Vec<Rectangle> = (0..3).map(|n| row_at(&model, n)).collect();
        for row in &rows {
            assert!(
                (row.width - inner).abs() < 0.5,
                "{row:?} is not {inner} wide"
            );
        }
        for pair in rows.windows(2) {
            assert!(
                pair[1].y >= pair[0].y + pair[0].height,
                "{:?} is not below {:?}",
                pair[1],
                pair[0]
            );
        }
    }

    #[test]
    fn on_a_phone_an_account_is_one_line_and_shows_its_state_under_it_unless_reconciled() {
        // The reconciled account is one line, its name and its balance. The
        // others say their state under their names, so that a paused or an
        // outstanding account is never hidden.
        let model = phone();
        assert!(shows(&model, PHONE, &name(&model, account_id(&model, 0))));
        assert!(
            !shows(&model, PHONE, "Address confirmed"),
            "a reconciled account draws its state only once it is open"
        );
        assert!(shows(&model, PHONE, "Spend outstanding"));
        assert!(shows(&model, PHONE, "No Coins Available"));
    }

    #[test]
    fn a_tap_on_an_account_row_opens_it_in_place_and_a_tap_on_the_open_row_closes_it() {
        // Rows expand in place, one at a time, and close on a tap on the open
        // row.
        let model = phone();
        let id = account_id(&model, 0);
        let messages = press_at(&model, TALL, row_at(&model, 0));
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Expand(Some(opened)))] if *opened == id
            ),
            "{messages:?}"
        );
        let model = open_row(phone(), 0);
        let messages = press_at(&model, TALL, row_at(&model, 0));
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Expand(None))]
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn a_drag_that_starts_on_an_account_row_scrolls_and_opens_nothing() {
        let model = phone();
        let size = (360, 844);
        let at = row_in(&model, size, 0);
        let (x, y) = (at.x + 20.0, at.y + at.height / 2.0);
        let mut driver = Driver::new(crate::screens::view(&model), size);
        let (messages, statuses, _) = driver.send(&[
            finger_press(1, x, y),
            finger_move(1, x, y - 60.0),
            finger_lift(1, x, y - 60.0),
        ]);
        assert!(messages.is_empty(), "the drag opened it: {messages:?}");
        // The page took the move for a scroll: it is longer than the window,
        // so a scrollable that moves its content captures the move.
        assert_eq!(
            statuses[1],
            iced::event::Status::Captured,
            "the page did not scroll with the finger"
        );
    }

    #[test]
    fn an_open_card_holds_the_destination_the_state_and_its_actions() {
        // The card holds the full destination with its copy box, the state,
        // and the actions; the next key and the account's origin are on the
        // account page only.
        let model = open_row(phone(), 0);
        let id = account_id(&model, 0);
        let line = drawn(&model, PHONE);
        assert!(line.contains(&destination(id)), "the full destination");
        for gone in ["Next key", "Origin"] {
            assert!(!line.iter().any(|l| l == gone), "{gone} is drawn");
        }
        assert!(
            !line.iter().any(|l| l.starts_with("Recovery phrase")),
            "the origin's value is drawn"
        );
        for label in [
            "State",
            "Address confirmed",
            "Send from it",
            "Receive",
            "Open account",
        ] {
            assert!(line.iter().any(|l| l == label), "{label} is not drawn");
        }
        assert!(
            bounds_of(crate::screens::view(&model), TALL, &copy_id(0)).is_some(),
            "the card's destination carries its copy box"
        );
    }

    #[test]
    fn send_from_it_opens_send_with_that_account_as_from() {
        let model = open_row(phone(), 0);
        let id = account_id(&model, 0);
        let messages = press_on(&model, &card_id(0, "send"));
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Open(To::Send(Some(from))))] if *from == id
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn an_account_that_cannot_spend_has_no_send_from_it_and_keeps_receive_and_open() {
        // Only an account that can spend offers Send from it, as the account
        // page does.
        let model = open_row(phone(), 1);
        assert!(bounds_of(crate::screens::view(&model), TALL, &card_id(1, "send")).is_none());
        assert!(!shows(&model, PHONE, "Send from it"));
        assert!(shows(&model, PHONE, "Receive"));
        assert!(shows(&model, PHONE, "Open account"));
    }

    #[test]
    fn receive_and_open_account_open_their_pages_for_that_account() {
        let model = open_row(phone(), 0);
        let id = account_id(&model, 0);
        let messages = press_on(&model, &card_id(0, "receive"));
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Open(To::Receive(Some(opened))))] if *opened == id
            ),
            "{messages:?}"
        );
        let messages = press_on(&model, &card_id(0, "open"));
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Open(To::Account(opened)))] if *opened == id
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn the_copy_in_an_open_card_copies_the_destination_and_opens_nothing() {
        let model = open_row(phone(), 0);
        let id = account_id(&model, 0);
        let messages = press_on(&model, &copy_id(0));
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Copy(text))] if *text == destination(id)
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn the_phone_wallet_with_an_account_open_fits_at_360_by_640_and_390_by_844() {
        // An open card is the widest part of the page: its destination and its
        // buttons wrap rather than pass the edge. The page scrolls below the
        // window's foot, which is not what is checked here.
        for (width, height) in [(NARROWEST, 640.0), (390.0, 844.0)] {
            for n in 0..3 {
                let mut model = open_row(phone(), n);
                model.width = width;
                assert!(
                    past_the_edge(&model, width, height).is_empty(),
                    "account {n} open at {width} by {height}"
                );
            }
        }
        let mut model = open_row(phone(), 0);
        model.width = 390.0;
        assert_eq!(fits(crate::screens::view(&model), 390.0), Ok(()));
    }

    #[test]
    fn the_longest_account_balance_in_nanomcm_fits_a_phone_row() {
        // An account holds at most u64::MAX, which is 26 characters in
        // nanoMCM: its row wraps the balance rather than passing the edge, shut
        // or open.
        let longest = |open: bool| {
            let mut model = if open { open_row(phone(), 0) } else { phone() };
            model.prefs.unit = AmountUnit::NanoMcm;
            if let Some(wallet) = &mut model.wallet {
                wallet.accounts[0].state = AccountState::InSync { balance: u64::MAX };
            }
            model
        };
        for open in [false, true] {
            for (width, height) in [(NARROWEST, 640.0), (390.0, 844.0)] {
                let mut model = longest(open);
                model.width = width;
                assert!(
                    past_the_edge(&model, width, height).is_empty(),
                    "open {open} at {width} by {height}"
                );
            }
        }
    }

    #[test]
    fn on_a_narrow_window_that_is_not_a_phone_a_tap_opens_the_account() {
        // The stacked accounts of a window narrower than the desktop's, which is
        // not a phone, open their account on a tap.
        let model = window(NARROWEST);
        let id = account_id(&model, 0);
        let messages = press_at(&model, TALL, row_at(&model, 0));
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Open(To::Account(opened)))] if *opened == id
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn at_the_renderings_width_a_destination_with_copy_keeps_to_one_line() {
        // The destination column is wide enough at 1440 for the address and
        // its Copy side by side, so the address does not break.
        let model = window(1440.0);
        let shown = destination(account_id(&model, 0));
        let found = texts(crate::screens::view(&model), (1440.0, 1600.0));
        let line = |text: &str| {
            found
                .iter()
                .find(|(t, _)| t == text)
                .map(|(_, at)| *at)
                .unwrap_or_else(|| panic!("{text} is drawn"))
        };
        let address = line(&shown);
        let name = line(&name(&model, account_id(&model, 0)));
        assert!(
            address.height < 2.0 * name.height,
            "the destination breaks: {address:?} beside a name {name:?}"
        );
    }

    #[test]
    fn the_copy_box_hugs_the_destination_at_every_width() {
        // On the desktop's table at its widest and narrowest, on a narrow
        // window that is not a phone, and in a phone's open card, the first
        // account's copy box follows the destination within the row's gap of
        // 8, level with its first line, and inside the window. The dashboard
        // draws no account's origin under its name.
        for (model, size) in [
            (window(4000.0), (4000, 1600)),
            (window(1440.0), (1440, 1600)),
            (window(1024.0), (1024, 1600)),
            (window(NARROWEST), TALL),
            (open_row(phone(), 0), TALL),
        ] {
            let shown = destination(account_id(&model, 0));
            let found = texts(crate::screens::view(&model), (size.0 as f32, size.1 as f32));
            assert!(
                !found
                    .iter()
                    .any(|(text, _)| text.starts_with("Recovery phrase") || text == "Imported"),
                "an origin is drawn at {size:?}"
            );
            let text = found
                .iter()
                .find(|(text, _)| *text == shown)
                .map(|(_, at)| *at)
                .expect("the destination is drawn");
            let box_ = bounds_of(crate::screens::view(&model), size, &copy_id(0))
                .expect("the first account's copy box is drawn");
            let gap = box_.x - (text.x + text.width);
            assert!(
                (0.0..=sp::S8 + 16.0).contains(&gap),
                "the box is {gap} from the destination at {size:?}: {text:?}, {box_:?}"
            );
            assert!(
                box_.y < text.y + text.height && text.y < box_.y + box_.height,
                "the box is not level with the destination at {size:?}: {text:?}, {box_:?}"
            );
            assert!(
                box_.x + box_.width <= size.0 as f32,
                "the box passes the window at {size:?}: {box_:?}"
            );
        }
    }

    #[test]
    fn on_a_narrow_window_that_is_not_a_phone_the_copy_on_a_row_copies_and_opens_nothing() {
        // The copy box takes its own press; a tap on the row elsewhere still
        // opens the account.
        let model = window(NARROWEST);
        let id = account_id(&model, 0);
        let at = bounds_of(crate::screens::view(&model), TALL, &copy_id(0))
            .expect("on a narrow window the first account's copy box is drawn");
        let messages = press_at(&model, TALL, at);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Copy(text))] if *text == destination(id)
            ),
            "{messages:?}"
        );

        let row = row_at(&model, 0);
        let elsewhere = Rectangle {
            x: row.x + 4.0,
            y: row.y + 4.0,
            ..row
        };
        let messages = press_at(&model, TALL, elsewhere);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Open(To::Account(opened)))] if *opened == id
            ),
            "a tap on the row elsewhere opens it: {messages:?}"
        );
    }

    /// The width `text` takes in the figure's face at `size`, on one line.
    /// It is drawn in a window far wider than the figure, so nothing is
    /// squeezed and the box is the width the words need.
    fn natural_width(text: &str, size: f32) -> f32 {
        let figure: Element<'_, ()> = figure_text(text.to_owned(), size).into();
        crate::harness::texts(figure, (4000.0, 200.0))
            .into_iter()
            .find(|(content, _)| content == text)
            .map(|(_, bounds)| bounds.width)
            .expect("the figure is drawn")
    }

    #[test]
    fn the_longest_amount_in_each_unit_fits_a_phone_card_at_360_and_390() {
        // The card shows the store's total, a sum of u64 balances held as a
        // u128 (`Total`): the largest one account holds, u64::MAX, the sum of
        // two such accounts, and u128::MAX, the largest the total can be, in
        // each unit. In MCM the figure is the whole part before the point,
        // which is the widest.
        let totals = [u128::from(u64::MAX), 2 * u128::from(u64::MAX), u128::MAX];
        for width in [NARROWEST, 390.0] {
            let room = balance_room(width);
            for (unit, total) in [AmountUnit::NanoMcm, AmountUnit::Mcm]
                .into_iter()
                .flat_map(|unit| totals.map(|total| (unit, total)))
            {
                let shown = ui::amount(total, unit);
                let whole = match unit {
                    AmountUnit::Mcm => shown
                        .split_once('.')
                        .map_or(shown.as_str(), |(whole, _)| whole)
                        .to_owned(),
                    AmountUnit::NanoMcm => shown,
                };
                let size = figure_size(&whole, room);
                assert!(
                    (1.0..=ty::BALANCE.size).contains(&size),
                    "{unit:?} {total} at {width}: {size}"
                );
                let needs = natural_width(&whole, size);
                assert!(
                    needs <= room + 0.5,
                    "{unit:?} at {width}: {whole} needs {needs} in {room}"
                );
            }
        }
    }

    #[test]
    fn the_mcm_figure_keeps_the_balances_own_size_on_a_phone() {
        // 12,395 MCM fits its card at 56, so the MCM images are unchanged. So
        // does any whole part of up to six digits, of which 444,444 is the
        // widest; from seven digits a figure can be set smaller, as 4,444,444
        // is at 360.
        for width in [NARROWEST, 390.0] {
            for whole in ["12,395", "444,444", "999,999"] {
                assert_eq!(
                    figure_size(whole, balance_room(width)),
                    ty::BALANCE.size,
                    "{whole} at {width}"
                );
            }
        }
        assert_eq!(figure_size("4,444,444", balance_room(NARROWEST)), 53.0);
    }

    #[test]
    fn the_nanomcm_sample_is_set_smaller_so_that_it_stays_on_one_line() {
        // 12,395,402,118,000 is 520 pixels at 56, and the card has 288 at 360
        // and 318 at 390.
        let sample = "12,395,402,118,000";
        assert_eq!(figure_size(sample, balance_room(NARROWEST)), 30.0);
        assert_eq!(figure_size(sample, balance_room(390.0)), 34.0);
        assert!(natural_width(sample, 30.0) <= balance_room(NARROWEST));
        assert!(natural_width(sample, 34.0) <= balance_room(390.0));
    }

    /// The model with the account list in edit mode, staged from the sample
    /// store as the pencil leaves it: every account that carries a
    /// derivation index, no name typed yet.
    fn with_edit(mut model: Model) -> Model {
        let wallet = model.wallet.as_ref().expect("the sample store");
        let draft = tawara_wallet_core::personalization::EditAccounts::open(
            &model.personalization,
            &wallet.accounts,
        );
        if let Screen::Wallet(page) = &mut model.screen {
            page.edit = Some(draft);
        }
        model
    }

    #[test]
    fn a_named_account_is_drawn_by_its_name_and_unnamed_ones_by_their_numbers() {
        let mut model = window(1440.0);
        let (first, second, third) = (
            account_id(&model, 0),
            account_id(&model, 1),
            account_id(&model, 2),
        );
        model
            .personalization
            .set_name(0, Some("Savings".to_owned()));
        let drawn = drawn(&model, (1440.0, 1200.0));
        assert!(drawn.iter().any(|line| line == "Savings"), "{drawn:?}");
        // An account with no name reads by its index in the seed's chain, as
        // the command line names it. The named one does not read by its
        // number, and an imported account has no index: it keeps its
        // shortened destination.
        assert!(shows(&model, (1440.0, 1200.0), "Account #1"));
        assert!(!shows(&model, (1440.0, 1200.0), "Account #0"));
        assert!(
            shows(
                &model,
                (1440.0, 1200.0),
                &super::super::short(&destination(third))
            ),
            "{drawn:?}"
        );
        // A named account no longer reads as its shortened destination
        // anywhere, and a derived one never does.
        assert!(
            !shows(
                &model,
                (1440.0, 1200.0),
                &super::super::short(&destination(first))
            ),
            "{drawn:?}"
        );
        assert!(
            !shows(
                &model,
                (1440.0, 1200.0),
                &super::super::short(&destination(second))
            ),
            "{drawn:?}"
        );
        // The destination itself still stands in the Destination column.
        assert!(shows(&model, (1440.0, 1200.0), &destination(first)));

        // On a phone, the account's line reads the name too, and the
        // un-named derived ones read by their numbers.
        let mut model = phone();
        model
            .personalization
            .set_name(0, Some("Savings".to_owned()));
        assert!(shows(&model, PHONE, "Savings"));
        assert!(shows(&model, PHONE, "Account #1"));
        assert!(
            shows(&model, PHONE, &super::super::short(&destination(third))),
            "{drawn:?}"
        );
    }

    #[test]
    fn edit_mode_is_one_list_of_outlined_name_boxes_with_up_down_done_and_cancel() {
        let model = with_edit(window(1440.0));
        let drawn = drawn(&model, (1440.0, 1200.0));
        // Done and Cancel are worded buttons; an outlined box waits on
        // every staged account, wherever the list puts it. An imported
        // account carries no derivation index, so it is not staged and no
        // box waits on it.
        assert!(drawn.iter().any(|line| line == "Done"), "{drawn:?}");
        assert!(drawn.iter().any(|line| line == "Cancel"), "{drawn:?}");
        let staged_model = with_edit(window(1440.0));
        let staged = page_of(&staged_model)
            .edit
            .as_ref()
            .expect("edit mode is open")
            .rows
            .len();
        for n in 0..staged {
            assert!(
                bounds_of(crate::screens::view(&model), (1440, 1200), &name_box_id(n)).is_some(),
                "account {n}'s name box is drawn"
            );
        }
        // Each box carries its account's full destination at its side, so
        // the person knows which account they are naming, and the address
        // reads plain: edit mode offers no copy affordance.
        let accounts: Vec<AccountId> = page_of(&staged_model)
            .edit
            .as_ref()
            .expect("edit mode is open")
            .rows
            .iter()
            .map(|row| row.account)
            .collect();
        for (n, account) in accounts.iter().enumerate() {
            assert!(
                drawn.iter().any(|line| line == &destination(*account)),
                "{account:?} in {drawn:?}"
            );
            assert!(
                bounds_of(crate::screens::view(&model), (1440, 1200), &copy_id(n)).is_none(),
                "account {n}'s destination offers no copy in edit mode"
            );
        }
        // The list, its boxes and its controls fit the smallest window, as
        // the table they stand in for does.
        assert!(
            past_the_edge(&model, 1024.0, 768.0).is_empty(),
            "{:?}",
            past_the_edge(&model, 1024.0, 768.0)
        );
    }

    #[test]
    fn cancel_and_done_stand_down_while_the_wallet_is_busy() {
        // While a command the page waits on runs, the card's controls stand
        // down: a second Done cannot queue behind a save that runs.
        let mut model = with_edit(window(1440.0));
        model.busy = Some(Busy {
            id: RequestId::example(),
            activity: Some(Activity::AskingNode),
            progress: None,
        });
        let desktop = (1440u32, 1200u32);
        // Both are still drawn in their places, and a press on either is
        // let go.
        let cancel = bounds_of(crate::screens::view(&model), desktop, &cancel_id())
            .expect("Cancel is drawn");
        let done = bounds_of(crate::screens::view(&model), desktop, &done_id())
            .expect("Done is drawn");
        assert!(
            press_at(&model, desktop, cancel).is_empty(),
            "Cancel takes a press while the wallet is busy"
        );
        assert!(
            press_at(&model, desktop, done).is_empty(),
            "Done takes a press while the wallet is busy"
        );
    }

    #[test]
    fn the_edit_list_reads_the_live_rows_so_balances_keep_updating() {
        let mut model = with_edit(window(1440.0));
        // A read that answered while the names were being staged: the list
        // draws the balance the row holds now.
        if let Some(w) = &mut model.wallet {
            w.accounts[0].state = AccountState::InSync { balance: 777 };
        }
        let shown = balance_text(
            &model,
            &model.wallet.as_ref().expect("the store").accounts[0],
            "—",
            false,
        );
        assert!(shows(&model, (1440.0, 1200.0), &shown), "{shown}");
    }

    #[test]
    fn the_edit_button_opens_edit_mode_and_cancel_and_done_replace_it() {
        let model = window(1440.0);
        let desktop = (1440u32, 1200u32);
        // Outside edit mode the header holds "Add account" and the worded
        // Edit button beside it, at the top right.
        assert!(
            bounds_of(crate::screens::view(&model), desktop, &add_id()).is_some(),
            "Add account is drawn"
        );
        assert!(
            shows(&model, (1440.0, 1200.0), "Edit"),
            "{:?}",
            drawn(&model, (1440.0, 1200.0))
        );
        let at = bounds_of(crate::screens::view(&model), desktop, &edit_id())
            .expect("the Edit button is drawn");
        let messages = press_at(&model, desktop, at);
        assert!(
            matches!(messages.as_slice(), [Message::Wallet(WalletMsg::EditOpen)]),
            "{messages:?}"
        );

        // With edit mode open, Add account is hidden and the Edit button is
        // replaced by Cancel and Done in that spot, Cancel first.
        let editing = with_edit(model);
        for (what, id) in [("Add account", add_id()), ("the Edit button", edit_id())] {
            assert!(
                bounds_of(crate::screens::view(&editing), desktop, &id).is_none(),
                "{what} is still drawn while edit mode is open"
            );
        }
        assert!(!shows(&editing, (1440.0, 1200.0), "Add account"));
        assert!(!shows(&editing, (1440.0, 1200.0), "Edit"));
        let cancel = bounds_of(crate::screens::view(&editing), desktop, &cancel_id())
            .expect("Cancel is drawn");
        let done =
            bounds_of(crate::screens::view(&editing), desktop, &done_id()).expect("Done is drawn");
        assert!(cancel.x < done.x, "Cancel leads Done: {cancel:?}, {done:?}");
        let messages = press_at(&editing, desktop, cancel);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::EditCancel)]
            ),
            "{messages:?}"
        );
        let messages = press_at(&editing, desktop, done);
        assert!(
            matches!(messages.as_slice(), [Message::Wallet(WalletMsg::EditDone)]),
            "{messages:?}"
        );

        // A phone and a narrow window draw the same header: Add account and
        // Edit gone, Cancel and Done at the right edge.
        for (label, model) in [("phone", phone()), ("narrow", window(NARROWEST))] {
            let size = if model.phone() {
                TALL
            } else {
                (NARROWEST as u32, 1200u32)
            };
            let editing = with_edit(model);
            assert!(
                bounds_of(crate::screens::view(&editing), size, &add_id()).is_none(),
                "{label}: Add account is hidden"
            );
            assert!(
                bounds_of(crate::screens::view(&editing), size, &edit_id()).is_none(),
                "{label}: Edit is replaced"
            );
            let cancel = bounds_of(crate::screens::view(&editing), size, &cancel_id())
                .unwrap_or_else(|| panic!("{label}: Cancel is drawn"));
            let done = bounds_of(crate::screens::view(&editing), size, &done_id())
                .unwrap_or_else(|| panic!("{label}: Done is drawn"));
            assert!(
                cancel.x < done.x,
                "{label}: Cancel leads Done: {cancel:?}, {done:?}"
            );
        }
    }

    #[test]
    fn edit_mode_is_drawn_the_same_on_a_phone() {
        let model = with_edit(phone());
        let drawn = drawn(&model, PHONE);
        assert!(drawn.iter().any(|line| line == "Done"), "{drawn:?}");
        assert!(drawn.iter().any(|line| line == "Cancel"), "{drawn:?}");
        assert!(shows(&model, PHONE, &destination(account_id(&model, 0))));
        // The phone keeps its stacked rows: no "#" head and no index column
        // over them.
        assert!(!shows(&model, PHONE, "#"), "{drawn:?}");
        // Every staged row draws its full destination plain: edit mode
        // offers no copy affordance on a phone.
        let staged = page_of(&model).edit.as_ref().expect("edit mode").rows.len();
        for n in 0..staged {
            let account = page_of(&model).edit.as_ref().expect("edit mode").rows[n].account;
            assert!(
                shows(&model, PHONE, &destination(account)),
                "account {n}'s destination is not drawn whole: {drawn:?}"
            );
            assert!(
                bounds_of(crate::screens::view(&model), TALL, &copy_id(n)).is_none(),
                "account {n}'s destination offers a copy in edit mode"
            );
        }
        // The list, its boxes and its controls fit a phone, as the table
        // they stand in for does.
        assert!(
            past_the_edge(&model, PHONE.0, PHONE.1).is_empty(),
            "{:?}",
            past_the_edge(&model, PHONE.0, PHONE.1)
        );
        // A window narrower than the one-line rows need, that is not a
        // phone, keeps the same stacked rows.
        let narrow = with_edit(window(NARROWEST));
        assert!(
            past_the_edge(&narrow, NARROWEST, 844.0).is_empty(),
            "{:?}",
            past_the_edge(&narrow, NARROWEST, 844.0)
        );
        assert!(!shows(&narrow, PHONE, "#"), "{drawn:?}");
        for n in 0..staged {
            let account = page_of(&narrow).edit.as_ref().expect("edit mode").rows[n].account;
            assert!(
                shows(&narrow, PHONE, &destination(account)),
                "the stacked row does not draw account {n}'s full destination: {drawn:?}"
            );
            assert!(
                bounds_of(
                    crate::screens::view(&narrow),
                    (NARROWEST as u32, 1200u32),
                    &copy_id(n)
                )
                .is_none(),
                "the stacked row offers account {n} a copy in edit mode"
            );
        }
    }

    #[test]
    fn the_edit_button_stands_to_the_right_of_add_account_and_edit_mode_holds_the_right_edge() {
        // Normal mode: the Edit button stands beside "Add account", to its
        // right, level with it.
        let model = window(1440.0);
        let desktop = (1440u32, 1200u32);
        let add = bounds_of(crate::screens::view(&model), desktop, &add_id())
            .expect("Add account is drawn");
        let edit = bounds_of(crate::screens::view(&model), desktop, &edit_id())
            .expect("the Edit button is drawn");
        assert!(
            edit.x > add.x + add.width - 0.5,
            "the Edit button leads: {add:?}, {edit:?}"
        );
        assert!((edit.y - add.y).abs() < 1.0, "not level: {add:?}, {edit:?}");

        // In edit mode Add account and Edit are gone; Cancel and Done stand
        // at the right edge, Cancel first, from the widest window down to a
        // phone.
        for (width, mut model) in [
            (4000.0, window(4000.0)),
            (1440.0, window(1440.0)),
            (1024.0, window(1024.0)),
            (640.0, phone()),
            (360.0, phone()),
        ] {
            model.width = width;
            // Which arrangement the rows draw: the same dispatch
            // `edit_list` makes.
            let stacked = model.phone() || model.width < EDIT_TABLE_WIDTH;
            let editing = with_edit(model);
            let size = (width as u32, 1600u32);
            assert!(
                bounds_of(crate::screens::view(&editing), size, &add_id()).is_none(),
                "at {width}: Add account is hidden"
            );
            assert!(
                bounds_of(crate::screens::view(&editing), size, &edit_id()).is_none(),
                "at {width}: Edit is replaced"
            );
            let cancel = bounds_of(crate::screens::view(&editing), size, &cancel_id())
                .expect("Cancel is drawn");
            let done =
                bounds_of(crate::screens::view(&editing), size, &done_id()).expect("Done is drawn");
            let archive = bounds_of(crate::screens::view(&editing), size, &archive_id(0))
                .expect("the first row's archive control is drawn");
            let up_first = bounds_of(crate::screens::view(&editing), size, &up_id(0))
                .expect("the first row's up control is drawn");
            let down_first = bounds_of(crate::screens::view(&editing), size, &down_id(0))
                .expect("the first row's down control is drawn");
            // The right edge the rows hold: the controls' fixed slot on the
            // desktop - its last button, the down glyph, is flush with it -
            // and the stacked rows' down glyph, the row's last control, on a
            // phone.
            let (rows_right, rows_what) = if stacked {
                let down = bounds_of(crate::screens::view(&editing), size, &down_id(0))
                    .expect("the first row's down control is drawn");
                (down.x + down.width, "the down control")
            } else {
                let controls = bounds_of(crate::screens::view(&editing), size, &controls_id(0))
                    .expect("the first row's controls are drawn");
                (controls.x + controls.width, "the controls slot")
            };
            let holds_the_right_edge = |what: &str, at: &Rectangle| {
                assert!(
                    (at.x + at.width - rows_right).abs() <= 2.0,
                    "{what} does not hold the right edge at {width}: {at:?}, {rows_what}"
                );
            };
            // The section label alone stands at the left, before any of the
            // cluster.
            let label = texts(crate::screens::view(&editing), (width, 1600.0))
                .into_iter()
                .find(|(text, _)| text == "ACCOUNTS")
                .map(|(_, at)| at)
                .expect("the section label is drawn");
            assert!(
                label.x < cancel.x,
                "the label does not stand alone at the left at {width}: {label:?}"
            );
            holds_the_right_edge("Done", &done);
            // Cancel and Done hold the label's line, Cancel first.
            assert!(
                (cancel.y - label.y).abs() < 20.0
                    && (done.y - label.y).abs() < 20.0
                    && (cancel.y - done.y).abs() < 1.0,
                "at {width}: the header is not one line: {label:?}, {cancel:?}, {done:?}"
            );
            assert!(cancel.x < done.x, "at {width}: {cancel:?}, {done:?}");
            // The row's cluster reads archive, up, down - the word's width
            // changes, so it stands first, and the glyphs hold the right.
            assert!(
                archive.x < up_first.x && up_first.x < down_first.x,
                "at {width}: the cluster is out of order: {archive:?}, {up_first:?}, \
                 {down_first:?}"
            );
        }
    }

    #[test]
    fn the_edit_controls_disable_the_ends_and_stage_a_swap_between_rows() {
        let model = with_edit(window(1440.0));
        let size = (1440u32, 1200u32);
        let staged = page_of(&model).edit.as_ref().expect("edit mode").rows.len();
        // The first row cannot move up, and the last cannot move down.
        let first_up = bounds_of(crate::screens::view(&model), size, &up_id(0))
            .expect("the first row's up control is drawn");
        assert!(
            press_at(&model, size, first_up).is_empty(),
            "the first row moves up"
        );
        let last_down = bounds_of(crate::screens::view(&model), size, &down_id(staged - 1))
            .expect("the last row's down control is drawn");
        assert!(
            press_at(&model, size, last_down).is_empty(),
            "the last row moves down"
        );
        // Between them the controls stage the adjacent-row swaps.
        let second_up = bounds_of(crate::screens::view(&model), size, &up_id(1))
            .expect("the second row's up control is drawn");
        let messages = press_at(&model, size, second_up);
        assert!(
            matches!(messages.as_slice(), [Message::Wallet(WalletMsg::EditUp(1))]),
            "{messages:?}"
        );
        let first_down = bounds_of(crate::screens::view(&model), size, &down_id(0))
            .expect("the first row's down control is drawn");
        let messages = press_at(&model, size, first_down);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::EditDown(0))]
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn a_desktop_edit_row_keeps_the_name_balance_and_controls_on_one_line() {
        // The full destination wraps where its column cannot hold it, but
        // the name box, the balance and the controls stay on the row's
        // first line.
        for width in [1440.0, 1024.0] {
            let mut model = with_edit(window(width));
            model.prefs.unit = AmountUnit::NanoMcm;
            let size = (width as u32, 1200u32);
            let found = texts(crate::screens::view(&model), (width, 1200.0));
            let staged = match &model.screen {
                Screen::Wallet(page) => page.edit.as_ref().expect("edit mode").rows.len(),
                _ => unreachable!("the wallet is shown"),
            };
            for n in 0..staged {
                let box_ = bounds_of(crate::screens::view(&model), size, &name_box_id(n))
                    .expect("the name box is drawn");
                // The name column holds a useful share of the row: never a
                // sliver, and never the whole table.
                assert!(
                    (80.0..=400.0).contains(&box_.width),
                    "account {n}'s box is {box_:?} at {width}"
                );
                // The full destination stands to its right, plain.
                let account = page_of(&model).edit.as_ref().expect("edit mode").rows[n].account;
                let address = text_at(&model, (width, 1200.0), &destination(account));
                assert!(
                    address.x >= box_.x + box_.width,
                    "account {n}'s destination is not in its column at {width}: \
                     {address:?}, {box_:?}"
                );
                // The balance sits on the box's line, right-aligned against
                // the controls' slot.
                let shown = balance_text(
                    &model,
                    &model.wallet.as_ref().expect("the store").accounts[n],
                    "—",
                    false,
                );
                let balance = found
                    .iter()
                    .filter(|(text, _)| *text == shown)
                    .map(|(_, at)| *at)
                    .find(|at| at.y < box_.y + box_.height && at.y + at.height > box_.y)
                    .unwrap_or_else(|| panic!("account {n}'s balance is drawn"));
                let controls = bounds_of(crate::screens::view(&model), size, &controls_id(n))
                    .expect("the controls slot is drawn");
                assert!(
                    (controls.x - (balance.x + balance.width)).abs() <= sp::S12 + 4.0,
                    "the balance does not sit against the controls at {width}: \
                     {balance:?}, {controls:?}"
                );
                // The up, down and archive controls stand on the line too.
                for (what, id) in [
                    ("up", up_id(n)),
                    ("down", down_id(n)),
                    ("the archive control", archive_id(n)),
                ] {
                    let at = bounds_of(crate::screens::view(&model), size, &id)
                        .unwrap_or_else(|| panic!("account {n}'s {what} control is drawn"));
                    assert!(
                        at.y + at.height > box_.y && at.y < box_.y + box_.height,
                        "account {n}'s {what} control is not on the row's line: \
                         {at:?}, {box_:?}"
                    );
                }
            }
            assert!(
                past_the_edge(&model, width, 768.0).is_empty(),
                "{:?}",
                past_the_edge(&model, width, 768.0)
            );
        }
    }

    #[test]
    fn the_edit_table_heads_four_columns_and_actions_over_the_controls() {
        let model = with_edit(window(1440.0));
        let size = (1440u32, 1200u32);
        let found = texts(crate::screens::view(&model), (1440.0, 1200.0));
        // The prototype's edit grid: Account, Destination, Balance, Actions.
        for head in ["Account", "Destination", "Balance (MCM)", "Actions"] {
            assert!(
                found.iter().any(|(text, _)| text == head),
                "{head} is not drawn: {found:?}"
            );
        }
        // No index column: no "#" head and no index values in the table.
        assert!(
            !found.iter().any(|(text, _)| text == "#"),
            "the edit table draws an index column: {found:?}"
        );
        // The status column is the Actions column now, and Review is gone.
        assert!(
            !found
                .iter()
                .any(|(text, _)| text == "Status" || text == "Review"),
            "the edit table still draws the status column: {found:?}"
        );
        // The Actions head sits at the right edge of the controls' slot.
        let actions = text_at(&model, (1440.0, 1200.0), "Actions");
        let controls = bounds_of(crate::screens::view(&model), size, &controls_id(0))
            .expect("the first row's controls are drawn");
        assert!(
            (actions.x + actions.width - (controls.x + controls.width)).abs() <= 2.0,
            "the Actions head does not sit over the controls: {actions:?}, {controls:?}"
        );
        // Every staged account's full destination is drawn, plain, and no
        // shortened form stands in for it.
        let staged = page_of(&model)
            .edit
            .as_ref()
            .expect("edit mode")
            .rows
            .iter()
            .map(|row| row.account)
            .collect::<Vec<AccountId>>();
        for account in staged {
            let full = destination(account);
            assert!(
                found.iter().any(|(text, _)| *text == full),
                "{account:?}'s destination is not drawn whole: {found:?}"
            );
            assert!(
                !found
                    .iter()
                    .any(|(text, _)| *text == super::super::short(&full)),
                "{account:?}'s destination is shortened: {found:?}"
            );
        }
    }

    #[test]
    fn an_archived_account_leaves_the_main_table_for_the_archive_section() {
        let size = (1440u32, 1600u32);
        let mut model = window(1440.0);
        let id = account_id(&model, 0);
        let called = name(&model, id);
        if let Some(w) = &mut model.wallet {
            w.accounts[0].archived = true;
        }
        let found = texts(crate::screens::view(&model), (size.0 as f32, size.1 as f32));
        // The section is drawn, below the main table, with the account in it.
        let label = found
            .iter()
            .find(|(text, _)| text == "ARCHIVED")
            .map(|(_, at)| *at)
            .expect("the archive section is drawn");
        let at = found
            .iter()
            .find(|(text, _)| *text == called)
            .map(|(_, at)| *at)
            .expect("the archived account stands in the section");
        assert!(at.y > label.y, "the row is below the section's label");
        let next = name(&model, account_id(&model, 1));
        let next_at = found
            .iter()
            .find(|(text, _)| *text == next)
            .map(|(_, at)| *at)
            .expect("an active account's name is drawn");
        assert!(
            at.y > next_at.y,
            "the archived row stands below every active row"
        );
        // Its destination is drawn in the section.
        assert!(found.iter().any(|(text, _)| *text == destination(id)));
        // The hero's tiles keep counting it.
        assert_eq!(tile_figure(&model, (1440.0, 1600.0), "Archived"), "1");
        // The section fits the desktop's narrowest window.
        assert!(
            past_the_edge(&model, 1024.0, 768.0).is_empty(),
            "{:?}",
            past_the_edge(&model, 1024.0, 768.0)
        );
    }

    #[test]
    fn the_archive_section_appears_only_for_a_confirmed_positive_balance() {
        for mut model in [window(1440.0), phone()] {
            let id = account_id(&model, 0);
            let size = if model.phone() {
                PHONE
            } else {
                (1440.0, 1200.0)
            };
            // Every state but a known positive balance hides the section and
            // the account with it.
            for state in [
                AccountState::InSync { balance: 0 },
                AccountState::AwaitingBalance { position: Some(0) },
                AccountState::NotReconciled,
            ] {
                if let Some(w) = &mut model.wallet {
                    w.accounts[0].archived = true;
                    w.accounts[0].state = state.clone();
                }
                assert!(
                    !shows(&model, size, "ARCHIVED"),
                    "{state:?} draws the archive section"
                );
                if !model.phone() {
                    assert!(
                        !shows(&model, size, &destination(id)),
                        "{state:?} draws the archived destination"
                    );
                }
            }
            // A known positive balance draws it, whatever stands on the
            // spend: mid-spend as much as in sync.
            for state in [
                AccountState::InSync { balance: 5 },
                AccountState::SpendLanded {
                    balance: 5,
                    spent_index: 1,
                    settled_index: 2,
                },
            ] {
                if let Some(w) = &mut model.wallet {
                    w.accounts[0].state = state.clone();
                }
                assert!(shows(&model, size, "ARCHIVED"), "{state:?} hides it");
                if !model.phone() {
                    assert!(shows(&model, size, &destination(id)), "{state:?}");
                }
            }
            if let Some(w) = &mut model.wallet {
                w.accounts[0].state = AccountState::InSync { balance: 5 };
            }
            assert!(shows(&model, size, "ARCHIVED"), "{:?}", drawn(&model, size));
            if !model.phone() {
                assert!(shows(&model, size, &destination(id)));
            }
            // A balance check in flight counts as hidden, as "Checking..."
            // does in the prototype.
            model.balance_checking.insert(id);
            assert!(
                !shows(&model, size, "ARCHIVED"),
                "a checking balance draws the section"
            );
            model.balance_checking.clear();
            // The tiles count the keystore's facts, whatever the section
            // shows.
            assert_eq!(tile_figure(&model, size, "Accounts"), "2");
            assert_eq!(tile_figure(&model, size, "Archived"), "1");
        }
    }

    #[test]
    fn archiving_in_edit_mode_moves_the_row_to_the_archive_section() {
        let size = (1440u32, 1200u32);
        let mut model = with_edit(window(1440.0));
        let staged = page_of(&model).edit.as_ref().expect("edit mode").rows.len();
        // Nothing staged archived: no section, no hint line.
        assert!(!shows(&model, (1440.0, 1200.0), "ARCHIVED"));
        // Stage the first row archived.
        if let Screen::Wallet(page) = &mut model.screen {
            page.edit.as_mut().expect("edit mode").archive(0);
        }
        let found = texts(crate::screens::view(&model), (size.0 as f32, size.1 as f32));
        assert!(
            found.iter().any(|(text, _)| text == "ARCHIVED"),
            "the archive section is not drawn: {found:?}"
        );
        // The row leaves the edit list: no name box and no up or down.
        for id in [name_box_id(0), up_id(0), down_id(0)] {
            assert!(
                bounds_of(crate::screens::view(&model), size, &id).is_none(),
                "{id:?} is drawn for an archived row"
            );
        }
        // Unarchive is its only control, and it stages the put-back.
        assert_eq!(
            found.iter().filter(|(text, _)| text == "Unarchive").count(),
            1,
            "{found:?}"
        );
        assert_eq!(
            found.iter().filter(|(text, _)| text == "Archive").count(),
            staged - 1,
            "{found:?}"
        );
        let at = bounds_of(crate::screens::view(&model), size, &archive_id(0))
            .expect("the archive row's Unarchive control is drawn");
        let messages = press_at(&model, size, at);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::EditArchive(0))]
            ),
            "{messages:?}"
        );
        // The active rows keep their boxes and controls; no row offers a
        // copy in edit mode.
        for n in 1..staged {
            assert!(
                bounds_of(crate::screens::view(&model), size, &name_box_id(n)).is_some(),
                "row {n}'s name box is drawn"
            );
        }
        for n in 0..staged {
            assert!(
                bounds_of(crate::screens::view(&model), size, &copy_id(n)).is_none(),
                "row {n} offers a copy in edit mode"
            );
        }
        assert!(
            past_the_edge(&model, 1024.0, 768.0).is_empty(),
            "{:?}",
            past_the_edge(&model, 1024.0, 768.0)
        );

        // A phone stages the same: the archived row leaves the list, the
        // section draws its Unarchive, and the page still fits.
        let mut on_phone = with_edit(phone());
        if let Screen::Wallet(page) = &mut on_phone.screen {
            page.edit.as_mut().expect("edit mode").archive(1);
        }
        assert!(shows(&on_phone, PHONE, "ARCHIVED"));
        assert!(
            bounds_of(crate::screens::view(&on_phone), TALL, &name_box_id(1)).is_none(),
            "the archived row keeps its name box"
        );
        assert_eq!(
            drawn(&on_phone, PHONE)
                .iter()
                .filter(|line| line.as_str() == "Unarchive")
                .count(),
            1
        );
        assert!(
            past_the_edge(&on_phone, PHONE.0, PHONE.1).is_empty(),
            "{:?}",
            past_the_edge(&on_phone, PHONE.0, PHONE.1)
        );
    }

    /// Where the text `said` is drawn on the dashboard of `model` in `size`.
    fn text_at(model: &Model, size: (f32, f32), said: &str) -> Rectangle {
        texts(crate::screens::view(model), size)
            .into_iter()
            .find(|(text, _)| text == said)
            .map(|(_, at)| at)
            .unwrap_or_else(|| panic!("{said} is not drawn"))
    }

    /// The figure of the hero's stat tile whose label is `label`: the text
    /// drawn under the label at its left edge.
    fn tile_figure(model: &Model, size: (f32, f32), label: &str) -> String {
        let found = texts(crate::screens::view(model), size);
        let at = found
            .iter()
            .find(|(text, _)| text == label)
            .map(|(_, at)| *at)
            .unwrap_or_else(|| panic!("the {label} tile is not drawn"));
        found
            .iter()
            .filter(|(_, bounds)| {
                bounds.y >= at.y + at.height - 0.5
                    && bounds.x >= at.x - 0.5
                    && bounds.x < at.x + 8.0
            })
            .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
            .map(|(text, _)| text.clone())
            .unwrap_or_else(|| panic!("the {label} tile draws no figure"))
    }

    #[test]
    fn the_hero_counts_active_and_archived_accounts_in_tiles() {
        // The counts are the keystore's facts, in the hero's stat tiles: every
        // active account and every archived one. The old chip line, the
        // settling chip included, is gone.
        let model = window(1440.0);
        let size = (1440.0, 1200.0);
        assert_eq!(tile_figure(&model, size, "Accounts"), "3");
        assert_eq!(tile_figure(&model, size, "Archived"), "0");
        for gone in [
            "3 accounts",
            "1 account",
            "spends settling",
            "1 spend settling",
        ] {
            assert!(!shows(&model, size, gone), "{gone} is drawn");
        }

        let mut set_aside = window(1440.0);
        if let Some(w) = &mut set_aside.wallet {
            w.accounts[0].archived = true;
        }
        assert_eq!(tile_figure(&set_aside, size, "Accounts"), "2");
        assert_eq!(tile_figure(&set_aside, size, "Archived"), "1");

        // A phone's hero carries the same two tiles.
        let on_phone = phone();
        assert_eq!(tile_figure(&on_phone, PHONE, "Accounts"), "3");
        assert_eq!(tile_figure(&on_phone, PHONE, "Archived"), "0");
    }

    #[test]
    fn the_accounts_header_is_the_standard_size_and_the_hero_header_the_large_one() {
        // The prototype's `.seclab.std` and `.seclab`: 12 and 18 in
        // Montserrat's 1.219 line. No section header carries a number.
        // The sample's diverged account leaves the total partial; with every
        // balance known the hero reads "Total balance".
        let mut model = window(1440.0);
        if let Some(w) = &mut model.wallet {
            w.accounts[2].state = AccountState::InSync { balance: 0 };
        }
        let size = (1440.0, 1200.0);
        let accounts = text_at(&model, size, "ACCOUNTS").height;
        let hero = text_at(&model, size, "TOTAL BALANCE").height;
        assert!(
            (accounts - 12.0 * 1.219).abs() < 0.5,
            "the accounts header is {accounts} high"
        );
        assert!(
            (hero - 18.0 * 1.219).abs() < 0.5,
            "the hero header is {hero} high"
        );
        assert!(!shows(&model, size, "ACCOUNTS 3"));
    }

    #[test]
    fn the_phone_cards_headers_keep_the_large_size() {
        let model = open_row(phone(), 0);
        let destination = text_at(&model, PHONE, "DESTINATION").height;
        assert!(
            (destination - 18.0 * 1.219).abs() < 0.5,
            "the card's Destination header is {destination} high"
        );
    }

    /// A key press as the keyboard sends it, with no modifiers.
    fn key_press(named: iced::keyboard::key::Named) -> iced::Event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(named),
            modified_key: iced::keyboard::Key::Named(named),
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    }

    /// The RGBA pixel at `(x, y)` of the window `driver` draws.
    fn drawn_pixel(driver: &mut Driver<'_, Message>, size: (u32, u32), x: f32, y: f32) -> [u8; 3] {
        let shot = driver.draw();
        let stride = size.0 as usize * 4;
        let (x, y) = (
            (x.max(0.0) as usize).min(size.0 as usize - 1),
            (y.max(0.0) as usize).min(size.1 as usize - 1),
        );
        let at = y * stride + x * 4;
        [shot[at], shot[at + 1], shot[at + 2]]
    }

    #[test]
    fn a_destinations_copy_box_is_invisible_until_the_destination_is_hovered() {
        let model = window(1440.0);
        let size = (1440u32, 1200u32);
        let box_ = bounds_of(crate::screens::view(&model), size, &copy_id(0))
            .expect("the first account's copy box is laid out");
        let (x, y) = (box_.x + box_.width / 2.0, box_.y + box_.height / 2.0);

        let mut driver = Driver::new(crate::screens::view(&model), size);
        let hidden = drawn_pixel(&mut driver, size, x, y);
        assert_eq!(
            hidden,
            [0x17, 0x21, 0x24],
            "the box is the card's surface until it is shown"
        );

        let address = text_at(
            &model,
            (size.0 as f32, size.1 as f32),
            &destination(account_id(&model, 0)),
        );
        let mut driver = Driver::new(crate::screens::view(&model), size);
        let (_, _, _) = driver.send(&[mouse_move(
            address.x + 4.0,
            address.y + address.height / 2.0,
        )]);
        let shown = drawn_pixel(&mut driver, size, x, y);
        assert_ne!(
            shown, hidden,
            "hovering the destination leaves the copy box hidden"
        );
    }

    #[test]
    fn every_active_account_offers_a_copy_and_no_archived_one_does() {
        let model = window(1440.0);
        let size = (1440u32, 1200u32);
        let mut driver = Driver::new(crate::screens::view(&model), size);
        assert_eq!(driver.focusable(), (3, None), "one box per active account");

        // The sample's first account is in sync with a balance, so archiving
        // it moves it out of the main table into the archive section: the
        // active rows keep their boxes and the archive row offers none.
        let mut set_aside = window(1440.0);
        if let Some(w) = &mut set_aside.wallet {
            w.accounts[0].archived = true;
        }
        let mut driver = Driver::new(crate::screens::view(&set_aside), size);
        assert_eq!(
            driver.focusable(),
            (2, None),
            "one box per active account, none for the archive"
        );
        assert!(shows(
            &set_aside,
            (1440.0, 1200.0),
            &destination(account_id(&set_aside, 0))
        ));
        // The first box is the first active account's, #1, and the archived
        // #0 has none of its own.
        assert!(bounds_of(crate::screens::view(&set_aside), size, &copy_id(0)).is_some());
        assert!(bounds_of(crate::screens::view(&set_aside), size, &copy_id(2)).is_none());

        // A phone's open card offers it too. An archived account is not in
        // the main list to open; its archive row offers no copy.
        let open = open_row(phone(), 0);
        let mut driver = Driver::new(crate::screens::view(&open), TALL);
        assert_eq!(driver.focusable().0, 1);
        let mut archived = phone();
        if let Some(w) = &mut archived.wallet {
            w.accounts[0].archived = true;
        }
        assert!(shows(&archived, PHONE, "ARCHIVED"));
        let mut driver = Driver::new(crate::screens::view(&archived), TALL);
        assert_eq!(driver.focusable().0, 0, "the archive row offers no copy");

        // The stacked layout of a narrow window that is not a phone: the
        // active accounts keep their boxes, the archive row none.
        let mut narrow = window(NARROWEST);
        if let Some(w) = &mut narrow.wallet {
            w.accounts[0].archived = true;
        }
        let mut driver = Driver::new(crate::screens::view(&narrow), TALL);
        assert_eq!(driver.focusable().0, 2);
    }

    #[test]
    fn the_copy_is_reached_and_operated_from_the_keyboard() {
        let model = window(1440.0);
        let size = (1440u32, 1200u32);
        let mut driver = Driver::new(crate::screens::view(&model), size);
        driver.focus_next();
        assert_eq!(
            driver.focusable(),
            (3, Some(0)),
            "Tab reaches the first account's destination"
        );
        let (messages, _, _) = driver.send(&[key_press(iced::keyboard::key::Named::Enter)]);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Copy(text))]
                    if *text == destination(account_id(&model, 0))
            ),
            "{messages:?}"
        );
        let (messages, _, _) = driver.send(&[key_press(iced::keyboard::key::Named::Space)]);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Wallet(WalletMsg::Copy(text))]
                    if *text == destination(account_id(&model, 0))
            ),
            "Space copies too: {messages:?}"
        );
        driver.focus_next();
        assert_eq!(driver.focusable().1, Some(1), "Tab reaches the next box");
    }

    #[test]
    fn the_copy_coexists_with_review() {
        // The sample's outstanding account needs Review, and its destination
        // still carries the copy box: the action column no longer displaces
        // it.
        let model = window(1440.0);
        let size = (1440u32, 1200u32);
        let review = text_at(&model, (size.0 as f32, size.1 as f32), "Review");
        let box_ = bounds_of(crate::screens::view(&model), size, &copy_id(1))
            .expect("the outstanding account's copy box is drawn");
        assert!(
            box_.y < review.y + review.height && review.y < box_.y + box_.height,
            "the box and Review are not on the same row: {box_:?}, {review:?}"
        );
    }
}
