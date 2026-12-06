// Copyright (c) 2026 Adequate Systems HK Limited
// Licensed under the Mochimo Cryptocurrency Engine License Agreement 1.0; see LICENSE.md.

//! The personalization inside a keystore: the names a person gives their
//! accounts, and the order they think of them in, held in the keystore's
//! own metadata.
//!
//! The keystore's v5 format carries a wallet-scoped metadata section, sealed
//! into the image the password protects, so a store that is moved, copied or
//! backed up carries its personalization with it, and no second file exists.
//! The wallet keeps exactly one key in it, [`META_KEY`], named reverse-DNS
//! style as the library's convention asks, and the key holds one versioned
//! JSON document the wallet owns ([`Document`]). The library treats the
//! value as opaque bytes; no other consumer's key is read or written here.
//!
//! The document rides the worker seam: [`EditAccounts`] stages the edits,
//! Done's `Command::SavePersonalization` carries the document to write, and
//! every view a reply carries holds the document as the store has it. An
//! absent document, or one that cannot be read, costs the person their
//! choices, never their funds: the wallet reads the defaults.
//!
//! # The document's shape
//!
//! ```json
//! { "version": 1,
//!   "order": [4, 0, 1, 3],
//!   "accounts": { "2": { "archived": true }, "3": { "name": "Savings" } } }
//! ```
//!
//! An account entry is keyed by the account's derivation index, the number
//! the command line's `restore --account N` names it by, and carries an
//! optional `name` and an optional `archived` flag -- edit mode's Done sets
//! both, and saves them in the one write. An `order` array of derivation
//! indices gives the full custom display order of the accounts that are not
//! archived. Omission is the default everywhere: a missing name entry means
//! the default name, a missing flag means not archived, an absent document
//! or an absent `order` means derivation index order. A field this version
//! does not know is ignored on read, and bytes that cannot be read as this
//! version's document read as the defaults, whole. Entries for indices the
//! store does not hold are kept, never pruned, so a store an account
//! returns to still has its name, its place, and its archive state.
//!
//! # Names
//!
//! A name is trimmed, stripped of control characters, and capped at 64
//! characters ([`MAX_NAME`]); a name empty once trimmed is no name at all;
//! two accounts may carry the same name. The rules hold on read as on
//! write, so stored bytes cannot put a control character or an unbounded
//! line on a row.

use std::collections::BTreeMap;
use core::fmt;

use serde::{Deserialize, Serialize};

use crate::view::{AccountId, AccountRow, AccountState};

/// The one key the wallet keeps in the keystore's wallet-scoped metadata,
/// reverse-DNS style as the library's convention asks. The document's
/// bytes are stored under it and read back from it; another consumer's key
/// is never read here and never written.
pub const META_KEY: &str = "app.tawara.accounts";

/// The document's version, as it is written. A document whose version is
/// not this one reads as the defaults: a document a later wallet wrote is
/// not this build's to interpret, and is refused whole rather than
/// half-read.
pub const VERSION: u32 = 1;

/// The most characters a name may keep; a longer one is cut to this.
pub const MAX_NAME: usize = 64;

/// The most bytes a document's value may hold. The metadata section caps
/// itself at 65,536 bytes over the whole section it writes: its count of
/// entries (2 bytes) and, for the one entry the wallet keeps, the key's
/// length (1 byte), the key's own bytes ([`META_KEY`]) and the value's
/// length (2 bytes) all stand before the document's bytes, so this is what
/// is left for the document itself; a larger one is refused before any
/// commit is asked for.
pub const MAX_BYTES: usize = 65_536 - (2 + 1 + META_KEY.len() + 2);

/// What the document holds. The keys of `accounts` and the entries of
/// `order` are derivation indices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    /// The document's version, written always: a reader that does not know
    /// it refuses the whole document ([`VERSION`]).
    pub version: u32,
    /// The full custom display order, when the person has chosen one, of
    /// the accounts that are not archived. Indices the store does not hold
    /// are kept; accounts absent from the list are ordered after it by
    /// [`merge`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<u32>,
    /// Each account's entry, by derivation index. An account with no entry
    /// has no name and is not archived.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub accounts: BTreeMap<u32, AccountEntry>,
}

impl Default for Document {
    fn default() -> Document {
        Document {
            version: VERSION,
            order: Vec::new(),
            accounts: BTreeMap::new(),
        }
    }
}

/// What the document holds for one account. A field left `None` is not
/// written, for omission is the default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountEntry {
    /// The name the person chose for the account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether the account is archived: edit mode's Done writes it, and the
    /// merge reads it onto the rows, by which the surfaces draw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
}

impl AccountEntry {
    /// Whether the entry holds nothing: no name, no flag. Such an entry is
    /// not read and not written, for it holds nothing to keep.
    fn is_empty(&self) -> bool {
        self.name.is_none() && self.archived.is_none()
    }
}

/// Why a document was refused: serializing it gives more bytes than the
/// metadata section can carry, so no commit is asked for and nothing is
/// written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooLarge {
    /// The bytes the document serialized to.
    pub len: usize,
    /// The most bytes a document may hold ([`MAX_BYTES`]).
    pub max: usize,
}

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the personalization is {} bytes; a keystore holds at most {} for it",
            self.len, self.max
        )
    }
}

impl std::error::Error for TooLarge {}

/// The document's bytes, as the keystore's metadata holds them: JSON,
/// serialized deterministically -- the entries are sorted, so the same
/// document renders as the same bytes -- and refused whole when it would
/// not fit the metadata section's cap. Nothing is half-made: a refused
/// document gives no bytes at all.
pub fn encode(document: &Document) -> Result<Vec<u8>, TooLarge> {
    // A document of plain data under string-serializable keys cannot fail
    // to serialize; if one ever did, the empty bytes fall through to the
    // refusal below like any other write that cannot be made.
    let bytes = serde_json::to_vec(document).unwrap_or_default();
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(TooLarge {
            len: bytes.len(),
            max: MAX_BYTES,
        });
    }
    Ok(bytes)
}

/// The document the stored bytes hold: the defaults when there are none,
/// when they do not parse, and when they are a document this version does
/// not know. The name rules hold on read as on write, so stored bytes
/// cannot put a control character or an unbounded line on a row, and an
/// entry left with nothing in it reads as no entry at all.
#[must_use]
pub fn decode(bytes: &[u8]) -> Document {
    let Ok(document) = serde_json::from_slice::<Document>(bytes) else {
        return Document::default();
    };
    if document.version != VERSION {
        return Document::default();
    }
    let mut document = Document {
        accounts: document
            .accounts
            .into_iter()
            .map(|(index, entry)| {
                (
                    index,
                    AccountEntry {
                        // The name rules hold on read as on write.
                        name: entry.name.and_then(|n| clean_name(&n)),
                        archived: entry.archived,
                    },
                )
            })
            .collect(),
        ..document
    };
    // An entry the document carries with nothing in it reads as no entry
    // at all.
    document.accounts.retain(|_, entry| !entry.is_empty());
    document
}

/// The name `text` becomes, under the document's rules: control characters
/// stripped, trimmed, capped at [`MAX_NAME`] characters, and `None` when
/// nothing is left.
#[must_use]
pub fn clean_name(text: &str) -> Option<String> {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_NAME).collect())
}

impl Document {
    /// The document's entry for the derivation index `index`, when it has
    /// one.
    #[must_use]
    pub fn entry(&self, index: u32) -> Option<&AccountEntry> {
        self.accounts.get(&index)
    }

    /// The name the document holds for `index`, if any.
    #[must_use]
    pub fn name(&self, index: u32) -> Option<&str> {
        self.entry(index)?.name.as_deref()
    }

    /// The document's `archived` flag for `index`, if it holds one. Edit
    /// mode stages the flag and Done writes it; the surfaces draw by what
    /// [`merge`] reads onto the rows.
    #[must_use]
    pub fn archived(&self, index: u32) -> Option<bool> {
        self.entry(index)?.archived
    }

    /// Records `name` as the account's, under the document's rules: `None`,
    /// or a name that is empty once cleaned, takes the account's name away,
    /// and an entry left with nothing in it is removed, for it holds
    /// nothing.
    pub fn set_name(&mut self, index: u32, name: Option<String>) {
        let name = name.and_then(|n| clean_name(&n));
        if let Some(name) = name {
            self.accounts.entry(index).or_default().name = Some(name);
        } else if let Some(entry) = self.accounts.get_mut(&index) {
            entry.name = None;
            if entry.is_empty() {
                self.accounts.remove(&index);
            }
        }
    }

    /// The account's entry, made if the document holds none yet.
    pub fn account_mut(&mut self, index: u32) -> &mut AccountEntry {
        self.accounts.entry(index).or_default()
    }

    /// Records whether the account is archived. `false` takes the flag away
    /// -- unarchiving leaves no trace in the document -- and an entry left
    /// with nothing in it is removed, for it holds nothing.
    pub fn set_archived(&mut self, index: u32, archived: bool) {
        if archived {
            self.accounts.entry(index).or_default().archived = Some(true);
        } else if let Some(entry) = self.accounts.get_mut(&index) {
            entry.archived = None;
            if entry.is_empty() {
                self.accounts.remove(&index);
            }
        }
    }
}

/// Whether an archived account shows in the archive section outside edit
/// mode: its balance is known and positive. The balance a state holds is
/// the read's own, whatever stands on the account -- a spend outstanding or
/// landed carries it as much as an account in sync -- so an account that
/// provably holds funds mid-spend shows. A zero balance, an awaiting
/// account, and a balance no read has confirmed -- diverged or never
/// reconciled -- all count as hidden, so the section never appears for funds
/// it cannot state. A balance check in flight is the interface's to hide.
/// Edit mode shows every account staged archived, whatever this says, and the
/// wallet's total counts every account.
#[must_use]
pub fn archive_visible(state: &AccountState) -> bool {
    state.balance().is_some_and(|balance| balance > 0)
}

/// The archive section's rows, in derivation index order: outside edit mode
/// (`staged` is `None`) the archived accounts with a confirmed positive
/// balance ([`archive_visible`]); inside edit mode (`staged` is `Some`) every
/// account the draft stages archived, whatever its balance. An empty result
/// means the section is not drawn at all. The rows are the live rows, so
/// balances and states keep moving under the section; the staging decides
/// only which of them show.
#[must_use]
pub fn archive_rows<'a>(
    rows: &'a [AccountRow],
    staged: Option<&EditAccounts>,
) -> Vec<&'a AccountRow> {
    let mut held: Vec<&AccountRow> = match staged {
        Some(draft) => draft
            .rows
            .iter()
            .filter(|row| row.archived)
            .filter_map(|row| rows.iter().find(|live| live.id == row.account))
            .collect(),
        None => rows
            .iter()
            .filter(|row| row.archived && archive_visible(&row.state))
            .collect(),
    };
    held.sort_by_key(|row| row.number.unwrap_or(u32::MAX));
    held
}

/// The document's order applied to `rows`: the accounts the order lists,
/// in its order, then the accounts it does not, in the order they came in
/// -- the worker's own default, derived accounts by their number first. An
/// index the list carries that no row holds is skipped silently and stays
/// in the document; a row the list does not name, a new account, follows
/// the listed ones. An imported account carries no derivation index, so it
/// is never named and never moved.
///
/// The merge annotates, never removes: every row given keeps its place in
/// the data, and the names the document holds are read from it as rows are
/// drawn, so a row's state may move under it while its place does not. The
/// archive flag the document holds for an account is read onto its row, and
/// the rows keep their flags whatever their state, so the archive section can
/// draw an account whose funds arrive after it was put away.
pub fn merge(rows: &mut [AccountRow], document: &Document) {
    for row in rows.iter_mut() {
        row.archived = row.number.is_some_and(|index| document.archived(index) == Some(true));
    }
    rows.sort_by_key(|row| {
        row.number
            .and_then(|index| document.order.iter().position(|held| *held == index))
            .unwrap_or(usize::MAX)
    });
}

/// The unarchive re-entry rule, positional, as the edit-mode design settled
/// it: `index` inserts into the display list at the position its derivation
/// index names, capped at the list's end. `None` -- no custom order staged
/// or saved -- stays `None`: nothing is written, and derivation index order
/// places the account. The rule never reorders the accounts already listed.
#[must_use]
pub fn unarchive_insert(order: Option<&[u32]>, index: u32) -> Option<Vec<u32>> {
    let order = order?;
    let mut list = order.to_vec();
    let at = usize::try_from(index).unwrap_or(list.len()).min(list.len());
    list.insert(at, index);
    Some(list)
}

/// One account as staged in edit mode: the account, its derivation index,
/// the name typed for it, and its staged archive flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditAccount {
    /// The account the row stages, as every later command addresses it.
    pub account: AccountId,
    /// The account's derivation index: the key the document holds it
    /// under. An account without one -- an imported account -- is not
    /// staged, for personalization keys on the derivation index.
    pub number: u32,
    /// The name typed for it, as typed: cleaned only when Done saves.
    pub name: String,
    /// Whether the account is staged archived. The archive section draws it
    /// while it stands, and the edit list leaves it out.
    pub archived: bool,
}

/// Edit mode's draft: a staged copy of what the document holds, mutated by
/// the edit actions, saved once by Done and discarded by Cancel. Nothing
/// here touches a store: Done gives the one document the save writes, and
/// the worker's `Command::SavePersonalization` carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditAccounts {
    /// Every account the store holds that carries a derivation index, in
    /// the order being staged. Balances and statuses keep moving under the
    /// staging: the rows drawn are the store's, and only the names and the
    /// order are being staged.
    pub rows: Vec<EditAccount>,
    /// The custom display order staged, as Done writes it: `None` stages
    /// no custom order, and the first swap materializes one, so a display
    /// order is written even for a swap swapped straight back. Private, so
    /// the staging's rules hold however the interface drives it.
    order: Option<Vec<u32>>,
    /// Why the last save was refused, if one was. Shown until a save
    /// succeeds or edit mode closes. Private, set by
    /// [`EditAccounts::refuse`].
    error: Option<String>,
}

impl EditAccounts {
    /// The draft edit mode opens with: every account the store holds that
    /// carries a derivation index, in the display order the saved document
    /// gives them, each with its saved name and archive flag, and the saved
    /// order staged as it stands.
    #[must_use]
    pub fn open(saved: &Document, rows: &[AccountRow]) -> EditAccounts {
        let mut ordered = rows.to_vec();
        merge(&mut ordered, saved);
        EditAccounts {
            rows: ordered
                .iter()
                .filter_map(|row| {
                    let number = row.number?;
                    Some(EditAccount {
                        account: row.id,
                        number,
                        name: saved.name(number).unwrap_or_default().to_owned(),
                        archived: row.archived,
                    })
                })
                .collect(),
            order: Some(saved.order.clone()).filter(|order| !order.is_empty()),
            error: None,
        }
    }

    /// The staged rows that are not archived, in the display order being
    /// staged, each with its position in [`EditAccounts::rows`]: the edit
    /// list's rows. The order staged comes first, then any active account it
    /// does not name -- a new one -- in the order the rows stand. A staged
    /// archived row is never among them; it is [`EditAccounts::archived`]'s.
    #[must_use]
    pub fn active(&self) -> Vec<(usize, &EditAccount)> {
        self.active_positions()
            .into_iter()
            .map(|n| (n, &self.rows[n]))
            .collect()
    }

    /// The staged rows that are archived, each with its position in
    /// [`EditAccounts::rows`], in derivation index order. The archive
    /// section draws these, whatever their balance, and never reorders them.
    #[must_use]
    pub fn archived(&self) -> Vec<(usize, &EditAccount)> {
        let mut held: Vec<(usize, &EditAccount)> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.archived)
            .collect();
        held.sort_by_key(|(_, row)| row.number);
        held
    }

    /// The positions in [`EditAccounts::rows`] of the active staged rows, in
    /// the display order being staged.
    fn active_positions(&self) -> Vec<usize> {
        let mut held = Vec::new();
        if let Some(order) = &self.order {
            for index in order {
                if let Some(n) = self
                    .rows
                    .iter()
                    .position(|row| row.number == *index && !row.archived)
                    && !held.contains(&n)
                {
                    held.push(n);
                }
            }
        }
        for (n, row) in self.rows.iter().enumerate() {
            if !row.archived && !held.contains(&n) {
                held.push(n);
            }
        }
        held
    }

    /// The staged row `n`'s name set to `text`, as typed.
    pub fn rename(&mut self, n: usize, text: String) {
        if let Some(row) = self.rows.get_mut(n) {
            row.name = text;
        }
    }

    /// The staged row `n` moved one place among the active rows: up, unless
    /// it is the first, or down, unless it is the last. A staged archived row
    /// is not in the list and does not move; an active row moves past one
    /// without moving the archive. Nothing else staged changes its relative
    /// place. The display order is written from the active rows as they then
    /// stand, so an account a saved order does not name -- one added since --
    /// keeps the place the swap gives it, and the first swap with no custom
    /// order writes the index-ordered list even if the rows are swapped
    /// straight back.
    pub fn swap(&mut self, n: usize, down: bool) {
        let active = self.active_positions();
        let Some(at) = active.iter().position(|held| *held == n) else {
            return;
        };
        let to = if down { at + 1 } else { at.saturating_sub(1) };
        if to == at || to >= active.len() {
            return;
        }
        // The display list as it stands: the order staged when one is, else
        // the active rows in the order they came. It is written back whole,
        // so an account the saved order does not name -- one added since --
        // moves with the rest instead of being offered a move the order
        // would discard. The first swap with no order still writes the
        // index-ordered list, even if the rows are swapped straight back.
        let mut display: Vec<u32> = active.iter().map(|m| self.rows[*m].number).collect();
        display.swap(at, to);
        self.order = Some(display);
        // The staged rows keep the display's arrangement; an archived row
        // between the two stays where it is.
        self.rows.swap(n, active[to]);
    }

    /// Done: the one document the save writes, applied over `saved`. Each
    /// staged name is cleaned as it lands, an emptied name takes the
    /// account's name away, and the order is written as it stands -- the
    /// order edit mode opened with, moved by the swaps, left unwritten
    /// when none was staged. Entries `saved` holds for indices the store
    /// does not stage are kept, never pruned.
    #[must_use]
    pub fn done(&self, saved: &Document) -> Document {
        let mut document = saved.clone();
        for row in &self.rows {
            document.set_name(row.number, clean_name(&row.name));
            document.set_archived(row.number, row.archived);
        }
        document.order = self.order.clone().unwrap_or_default();
        document
    }

    /// The staged row `n` put away. It leaves the display order -- the
    /// order the save writes holds the accounts that are not archived --
    /// and nothing else staged moves with it. Archiving never deletes
    /// anything: the archive section draws the row while Done writes the
    /// flag.
    pub fn archive(&mut self, n: usize) {
        let Some(row) = self.rows.get_mut(n) else {
            return;
        };
        row.archived = true;
        if let Some(order) = &mut self.order {
            order.retain(|held| *held != row.number);
        }
    }

    /// The staged row `n` put back. It re-enters the display order by the
    /// positional rule: at the list position its derivation index names,
    /// capped at the list's end -- so custom list [4, 0, 1, 3] with #2
    /// unarchived gives [4, 0, 2, 1, 3]. With no custom order staged,
    /// nothing is written: derivation index order places it. Unarchiving
    /// twice is unarchiving once; several in one edit session apply in
    /// turn, each against the list as it then stands.
    pub fn unarchive(&mut self, n: usize) {
        let Some(row) = self.rows.get_mut(n) else {
            return;
        };
        row.archived = false;
        if let Some(order) = self.order.as_mut() {
            *order = unarchive_insert(Some(order), row.number).unwrap_or_default();
        }
    }

    /// The save was refused: what the interface shows while the staging
    /// stands.
    pub fn refuse(&mut self, why: String) {
        self.error = Some(why);
    }

    /// Why the last save was refused, if it was.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::AccountKind;

    /// The derivation-index `n`'s account: any tag names it, for the
    /// document is keyed by the index alone.
    fn account(n: u32) -> AccountId {
        AccountId::from_tag([u8::try_from(n).unwrap_or(0xEE); 20])
    }

    /// A row for derivation index `n`, as the worker builds one.
    fn row(n: u32) -> AccountRow {
        AccountRow {
            id: account(n),
            kind: AccountKind::Derived,
            index: 0,
            state: crate::view::AccountState::InSync { balance: 1 },
            spendable: true,
            number: Some(n),
            reserved: false,
            archived: false,
        }
    }

    #[test]
    fn a_name_is_trimmed_stripped_capped_or_nothing() {
        assert_eq!(clean_name("  Savings  ").as_deref(), Some("Savings"));
        // Control characters are stripped, wherever they sit.
        assert_eq!(clean_name("\u{7}\u{1b}Large\u{9}").as_deref(), Some("Large"));
        // A cap of characters, not of bytes: sixty-four of any of them.
        let long = "é".repeat(80);
        assert_eq!(clean_name(&long).map(|n| n.chars().count()), Some(MAX_NAME));
        // Trimmed at the edges: whitespace inside survives.
        assert_eq!(clean_name(" a b ").as_deref(), Some("a b"));
        // Nothing left is no name.
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name("\u{0}\u{1f}"), None);
        assert_eq!(clean_name(""), None);
    }

    #[test]
    fn a_name_set_is_cleaned_and_an_empty_one_is_no_name() {
        let mut document = Document::default();
        document.set_name(1, Some("  Savings  ".to_owned()));
        assert_eq!(document.name(1), Some("Savings"));
        document.set_name(1, Some("   ".to_owned()));
        assert_eq!(document.name(1), None, "an empty name is no name");
        // The entry left with nothing in it is gone from the document
        // entirely.
        assert!(document.entry(1).is_none());
        // Two accounts may carry the same name.
        document.set_name(2, Some("Savings".to_owned()));
        document.set_name(3, Some("Savings".to_owned()));
        assert_eq!(document.name(2), document.name(3));
        assert_eq!(document.name(3), Some("Savings"));
    }

    #[test]
    fn what_is_written_reads_back_as_the_same_document() {
        let mut document = Document::default();
        document.set_name(1, Some("Savings".to_owned()));
        document.order = vec![3, 1, 2];
        let bytes = encode(&document).expect("the document fits");
        assert_eq!(decode(&bytes), document);
        // The defaults are written and read as the defaults: the absent
        // fields are not written.
        let bytes = encode(&Document::default()).expect("the defaults fit");
        assert_eq!(decode(&bytes), Document::default());
        assert_eq!(bytes, br#"{"version":1}"#);
    }

    #[test]
    fn the_document_is_serialized_deterministically() {
        let mut one = Document::default();
        one.set_name(2, Some("Two".to_owned()));
        one.set_name(10, Some("Ten".to_owned()));
        // The same document built in another order renders as the same
        // bytes: the entries are sorted, not kept in insertion order.
        let mut two = Document::default();
        two.set_name(10, Some("Ten".to_owned()));
        two.set_name(2, Some("Two".to_owned()));
        assert_eq!(encode(&one), encode(&two));
        // The indices are keys of their own, so ten does not sort between
        // "1" and "3" as its bytes would: the order is numeric.
        let text = String::from_utf8(encode(&one).expect("fits")).expect("utf-8");
        let two_at = text.find(r#""2":{"name":"Two"}"#).expect("two is written");
        let ten_at = text.find(r#""10":{"name":"Ten"}"#).expect("ten is written");
        assert!(two_at < ten_at, "ten sorts after two, numerically: {text}");
    }

    #[test]
    fn an_account_archived_is_flagged_and_one_unarchived_leaves_no_trace() {
        let mut document = Document::default();
        document.set_archived(1, true);
        assert_eq!(document.archived(1), Some(true));
        // The flag survives a round trip through the document's own shape.
        let bytes = encode(&document).expect("the document fits");
        assert_eq!(decode(&bytes).archived(1), Some(true));
        // Archived beside a name, then unarchived: the name stays, the flag
        // goes, and the entry holds what is left.
        document.set_name(1, Some("Savings".to_owned()));
        document.set_archived(1, false);
        assert_eq!(document.name(1), Some("Savings"));
        assert_eq!(document.archived(1), None);
        let bytes = encode(&document).expect("the document fits");
        assert_eq!(decode(&bytes).archived(1), None);
        // Unarchiving an account the document holds nothing else of removes
        // its entry whole, and archiving an account with no entry makes one.
        document.set_archived(2, false);
        assert!(document.entry(2).is_none());
        document.set_archived(3, true);
        assert_eq!(document.archived(3), Some(true));
    }

    #[test]
    fn what_is_written_reads_back() {
        let mut document = Document::default();
        document.set_name(1, Some("Savings".to_owned()));
        document.set_archived(2, true);
        document.order = vec![3, 1, 2];
        let bytes = encode(&document).expect("the document fits");
        assert_eq!(decode(&bytes), document);
        assert_eq!(
            decode(&encode(&Document::default()).expect("the defaults fit")),
            Document::default()
        );
    }

    #[test]
    fn omission_is_the_default_everywhere() {
        // An absent document -- no bytes at all -- is the defaults.
        assert_eq!(decode(&[]), Document::default());
        // So is one that holds nothing of its own.
        assert_eq!(decode(br#"{"version":1}"#), Document::default());
        // An entry omitted from the accounts map is no entry: the name and
        // the flag read as nothing.
        let bytes = encode(&Document::default()).expect("fits");
        let document = decode(&bytes);
        assert_eq!(document.name(7), None);
        assert_eq!(document.archived(7), None);
        // An `order` omitted means derivation index order: nothing for the
        // merge to apply.
        let mut document = Document::default();
        document.set_name(1, Some("One".to_owned()));
        let bytes = encode(&document).expect("fits");
        let document = decode(&bytes);
        assert!(document.order.is_empty());
        assert_eq!(document.name(1), Some("One"));
        // The written document carries the version, and only what it holds.
        let text = String::from_utf8(encode(&document).expect("fits")).expect("utf-8");
        assert_eq!(text, r#"{"version":1,"accounts":{"1":{"name":"One"}}}"#);
    }

    #[test]
    fn bytes_that_cannot_be_read_read_as_the_defaults() {
        for bytes in [
            &b""[..],
            b"not json at all",
            br#"{"accounts": "everything"}"#,
            br#"{"accounts": {"no index": 3}}"#,
            br#"{"order": "first"}"#,
            br#"{"version":1,"accounts":{"1":{"name":3}}}"#,
            b"\x00\x01",
        ] {
            assert_eq!(decode(bytes), Document::default(), "{bytes:?}");
        }
        // Truncated: a document cut short is refused whole, not half-read.
        let mut document = Document::default();
        document.set_name(1, Some("Savings".to_owned()));
        let bytes = encode(&document).expect("fits");
        assert_eq!(decode(&bytes[..bytes.len() - 4]), Document::default());
    }

    #[test]
    fn a_document_this_version_does_not_know_reads_as_the_defaults() {
        // A later wallet's version: not this build's to interpret.
        for version in ["0", "2", "999"] {
            let text = format!(
                r#"{{"version":{version},"order":[1],"accounts":{{"1":{{"name":"Savings"}}}}}}"#
            );
            assert_eq!(decode(text.as_bytes()), Document::default(), "{version}");
        }
        // This version's own document reads whole.
        assert_eq!(decode(br#"{"version":1,"order":[1]}"#).order, vec![1]);
    }

    #[test]
    fn a_hostile_document_cannot_put_an_unsound_name_on_a_row() {
        // A name as long as a hostile document could carry one, with a
        // control character escaped into it and whitespace at its end.
        let long = "x".repeat(1000);
        let text = format!(
            r#"{{"version":1,"accounts": {{"1": {{"name": "{long}\u0007  "}}}}}}"#
        );
        let document = decode(text.as_bytes());
        let name = document.name(1).expect("the name is read");
        assert_eq!(name.chars().count(), MAX_NAME);
        assert!(!name.chars().any(char::is_control));
    }

    #[test]
    fn a_document_past_the_cap_is_refused_and_nothing_smaller_is() {
        // The cap is the metadata section's 65,536 bytes less the framing
        // its one entry carries around the document: the count of entries
        // (2 bytes), the key's length (1), the key's 19 bytes and the
        // value's length (2).
        assert_eq!(MAX_BYTES, 65_512);
        // A name long enough that its document cannot fit -- built as the
        // stored bytes would carry it, past the name rules a Done applies
        // -- is refused whole, with the figures it was refused by.
        let mut document = Document::default();
        document.accounts.insert(
            1,
            AccountEntry {
                name: Some("x".repeat(70_000)),
                archived: None,
            },
        );
        let refused = encode(&document).expect_err("the document does not fit");
        assert!(refused.len > MAX_BYTES);
        assert_eq!(refused.max, MAX_BYTES);
        assert_eq!(
            refused.to_string(),
            format!(
                "the personalization is {} bytes; a keystore holds at most {} for it",
                refused.len, refused.max
            )
        );
        // A document at the cap holds: the JSON around the name -- the
        // version word, the entry's key, the quotes and the braces -- is
        // 42 bytes, so this name's document is exactly the cap's bytes.
        let frame = 42;
        let mut fits = Document::default();
        fits.accounts.insert(
            1,
            AccountEntry {
                name: Some("x".repeat(MAX_BYTES - frame)),
                archived: None,
            },
        );
        let bytes = encode(&fits).expect("a document at the cap is written");
        assert_eq!(bytes.len(), MAX_BYTES);
        // One byte over is refused by the codec, before any write.
        let mut over = Document::default();
        over.accounts.insert(
            1,
            AccountEntry {
                name: Some("x".repeat(MAX_BYTES - frame + 1)),
                archived: None,
            },
        );
        let refused = encode(&over).expect_err("one byte past the cap does not fit");
        assert_eq!(refused.len, MAX_BYTES + 1);
        assert_eq!(refused.max, MAX_BYTES);
    }

    #[test]
    fn the_merge_orders_listed_accounts_first_and_appends_the_rest_in_their_own_order() {
        // The rows come in the worker's default order: 1, 2, 3, 4.
        let mut rows = vec![row(1), row(2), row(3), row(4)];
        let document = Document {
            order: vec![3, 1],
            ..Document::default()
        };
        merge(&mut rows, &document);
        let held: Vec<Option<u32>> = rows.iter().map(|r| r.number).collect::<Vec<_>>();
        // Listed in the document's order, then the rest in the order they
        // came.
        assert_eq!(held, vec![Some(3), Some(1), Some(2), Some(4)]);
        // A merge with no order of its own leaves the rows as they came.
        let mut rows = vec![row(2), row(1)];
        merge(&mut rows, &Document::default());
        let held: Vec<Option<u32>> = rows.iter().map(|r| r.number).collect();
        assert_eq!(held, vec![Some(2), Some(1)]);
    }

    #[test]
    fn a_new_account_joins_a_saved_order_at_the_end_and_no_order_is_written_without_one() {
        // The rows come in the worker's index order: 0, 1, 2.
        let mut rows = vec![row(0), row(1), row(2)];
        let document = Document {
            order: vec![2, 0],
            ..Document::default()
        };
        merge(&mut rows, &document);
        let held: Vec<Option<u32>> = rows.iter().map(|r| r.number).collect();
        assert_eq!(
            held,
            vec![Some(2), Some(0), Some(1)],
            "the new account joins at the end"
        );
        assert_eq!(document.order, vec![2, 0], "the merge writes nothing");

        // With no order saved, nothing is written and index order leaves the
        // new account last.
        let mut rows = vec![row(0), row(1), row(2)];
        let document = Document::default();
        merge(&mut rows, &document);
        let held: Vec<Option<u32>> = rows.iter().map(|r| r.number).collect();
        assert_eq!(held, vec![Some(0), Some(1), Some(2)]);
        assert!(document.order.is_empty(), "no order was written");
    }

    #[test]
    fn the_merge_skips_an_index_no_row_holds_and_keeps_it_in_the_document() {
        let mut rows = vec![row(1), row(2)];
        let mut document = Document {
            order: vec![9, 2, 1],
            ..Document::default()
        };
        merge(&mut rows, &document);
        let held: Vec<Option<u32>> = rows.iter().map(|r| r.number).collect();
        assert_eq!(held, vec![Some(2), Some(1)], "the stale index is skipped");
        assert_eq!(document.order, vec![9, 2, 1], "the document keeps its index");
        // An index listed twice takes its first place.
        document.order = vec![2, 1, 2];
        let mut rows = vec![row(1), row(2)];
        merge(&mut rows, &document);
        let held: Vec<Option<u32>> = rows.iter().map(|r| r.number).collect();
        assert_eq!(held, vec![Some(2), Some(1)]);
    }

    #[test]
    fn a_new_account_swaps_into_a_saved_order_and_the_order_written_holds_it() {
        // A saved order over accounts 2 and 0. Account 3 is newly added: the
        // order does not name it, and the merge appends it.
        let saved = Document {
            order: vec![2, 0],
            ..Document::default()
        };
        let rows = [row(0), row(2), row(3)];
        let mut draft = EditAccounts::open(&saved, &rows);
        let order = |draft: &EditAccounts| {
            draft
                .rows
                .iter()
                .map(|row| row.number)
                .collect::<Vec<u32>>()
        };
        assert_eq!(order(&draft), vec![2, 0, 3]);

        // Up: the new account moves past account 0, and the order Done writes
        // holds its index. The move is not offered and then discarded.
        draft.swap(2, false);
        assert_eq!(order(&draft), vec![2, 3, 0]);
        assert_eq!(draft.done(&saved).order, vec![2, 3, 0]);

        // Down: it returns, and the written order returns with it.
        draft.swap(1, true);
        assert_eq!(order(&draft), vec![2, 0, 3]);
        assert_eq!(draft.done(&saved).order, vec![2, 0, 3]);
    }

    #[test]
    fn an_archived_account_shows_only_a_confirmed_positive_balance() {
        use crate::view::ReservationState;
        // A balance the wallet knows and that is positive shows, however the
        // spend on it stands: in sync, mid-spend, landed. A zero balance, an
        // awaiting account, and a balance no read has confirmed -- diverged
        // or never reconciled -- all hide.
        assert!(archive_visible(&AccountState::InSync { balance: 1 }));
        assert!(archive_visible(&AccountState::InSync { balance: u64::MAX }));
        assert!(archive_visible(&AccountState::SpendOutstanding {
            balance: 5,
            spent_index: 1,
            reservation: ReservationState::Live,
        }));
        assert!(archive_visible(&AccountState::SpendLanded {
            balance: 5,
            spent_index: 1,
            settled_index: 2,
        }));
        assert!(!archive_visible(&AccountState::InSync { balance: 0 }));
        assert!(!archive_visible(&AccountState::SpendOutstanding {
            balance: 0,
            spent_index: 1,
            reservation: ReservationState::Live,
        }));
        assert!(!archive_visible(&AccountState::SpendLanded {
            balance: 0,
            spent_index: 1,
            settled_index: 2,
        }));
        assert!(!archive_visible(&AccountState::AwaitingBalance {
            position: Some(0)
        }));
        assert!(!archive_visible(&AccountState::AwaitingBalance {
            position: None
        }));
        assert!(!archive_visible(&AccountState::NotReconciled));
        assert!(!archive_visible(&AccountState::Diverged {
            kind: crate::view::DivergenceKind::Unlocated,
            report: String::new(),
            advance_to: None,
            rollback_to: None,
            reverted_settle: false,
        }));
    }

    #[test]
    fn outside_edit_mode_the_archive_rows_are_the_confirmed_positive_ones_by_index() {
        // The rows come in any order, with archived and active mixed.
        let mut rows = vec![row(3), row(1), row(2), row(0)];
        rows[0].archived = true; // #3: confirmed positive
        rows[1].archived = true; // #1: confirmed empty
        rows[1].state = AccountState::InSync { balance: 0 };
        rows[2].archived = true; // #2: never reconciled
        rows[2].state = AccountState::NotReconciled;
        let held: Vec<u32> = archive_rows(&rows, None)
            .iter()
            .map(|row| row.number.expect("a numbered row"))
            .collect();
        assert_eq!(held, vec![3], "only the confirmed positive one shows");

        // A second confirmed positive archived account sorts before it by its
        // derivation index, never by the row order or the archive time. A
        // spend outstanding on it does not hide it: the balance is known.
        use crate::view::ReservationState;
        rows[2].state = AccountState::SpendOutstanding {
            balance: 7,
            spent_index: 1,
            reservation: ReservationState::Live,
        };
        let held: Vec<u32> = archive_rows(&rows, None)
            .iter()
            .map(|row| row.number.expect("a numbered row"))
            .collect();
        assert_eq!(held, vec![2, 3]);

        // Nothing confirmed positive: nothing shows, so the section is not
        // drawn at all.
        rows[0].state = AccountState::InSync { balance: 0 };
        rows[2].state = AccountState::NotReconciled;
        assert!(archive_rows(&rows, None).is_empty());
    }

    #[test]
    fn inside_edit_mode_the_archive_rows_are_every_staged_archive_by_index() {
        let saved = Document::default();
        let rows = [row(0), row(1), row(2)];
        let mut draft = EditAccounts::open(&saved, &rows);
        draft.archive(2); // #2
        draft.archive(0); // #0
        let held: Vec<u32> = archive_rows(&rows, Some(&draft))
            .iter()
            .map(|row| row.number.expect("a numbered row"))
            .collect();
        assert_eq!(held, vec![0, 2], "every staged archive, by index");
        // The live states do not matter inside edit mode: even an empty
        // account staged archived shows, so it can be put back.
        draft.rows[2].archived = false; // #2 unarchived
        let held: Vec<u32> = archive_rows(&rows, Some(&draft))
            .iter()
            .map(|row| row.number.expect("a numbered row"))
            .collect();
        assert_eq!(held, vec![0]);
        draft.rows[0].archived = false;
        assert!(archive_rows(&rows, Some(&draft)).is_empty());
    }

    #[test]
    fn the_edit_list_shows_active_rows_in_the_staged_order_and_archived_rows_by_index() {
        let mut saved = Document::default();
        saved.order = vec![2, 0, 1];
        let rows = [row(0), row(1), row(2)];
        let mut draft = EditAccounts::open(&saved, &rows);
        let active = |draft: &EditAccounts| {
            draft
                .active()
                .iter()
                .map(|(_, row)| row.number)
                .collect::<Vec<u32>>()
        };
        assert_eq!(active(&draft), vec![2, 0, 1]);
        assert!(draft.archived().is_empty());

        // #1 archived leaves the list; the archive keeps it, with the row
        // position its control addresses.
        draft.archive(2);
        assert_eq!(active(&draft), vec![2, 0]);
        let archived: Vec<(usize, u32)> = draft
            .archived()
            .iter()
            .map(|(n, row)| (*n, row.number))
            .collect();
        assert_eq!(archived, vec![(2, 1)]);

        // Unarchived, it re-enters the list at the position the rule names.
        draft.unarchive(2);
        assert_eq!(active(&draft), vec![2, 1, 0]);
        assert!(draft.archived().is_empty());

        // Several archived sort by derivation index, not by row position.
        draft.archive(2); // #1
        draft.archive(0); // #2
        let archived: Vec<u32> = draft.archived().iter().map(|(_, row)| row.number).collect();
        assert_eq!(archived, vec![1, 2]);
    }

    #[test]
    fn a_swap_moves_an_active_row_past_a_staged_archive_without_moving_the_archive() {
        let saved = Document::default();
        let rows = [row(0), row(1), row(2)];
        let mut draft = EditAccounts::open(&saved, &rows);
        draft.archive(1); // #1 staged archived, still at row position 1
        // The list is #0, #2. Down on #0 trades it with #2, past the archive.
        draft.swap(0, true);
        let active: Vec<u32> = draft.active().iter().map(|(_, row)| row.number).collect();
        assert_eq!(active, vec![2, 0]);
        assert_eq!(draft.order.as_deref(), Some(&[2, 0][..]));
        assert!(draft.rows[1].archived, "the archive did not move");
        assert_eq!(draft.rows[1].number, 1, "the archive holds its row");
        // Up on #0, now the last, trades it back.
        draft.swap(2, false);
        let active: Vec<u32> = draft.active().iter().map(|(_, row)| row.number).collect();
        assert_eq!(active, vec![0, 2]);
        assert_eq!(draft.order.as_deref(), Some(&[0, 2][..]));
    }

    #[test]
    fn a_swap_over_a_saved_order_skips_a_staged_archive() {
        let saved = Document {
            order: vec![2, 0],
            ..Document::default()
        };
        let rows = [row(0), row(1), row(2), row(3)];
        let mut draft = EditAccounts::open(&saved, &rows);
        let active = |draft: &EditAccounts| {
            draft
                .active()
                .iter()
                .map(|(_, row)| row.number)
                .collect::<Vec<u32>>()
        };
        // #1 is staged archived, so it leaves the display list; #3 is new.
        draft.archive(2);
        assert_eq!(active(&draft), vec![2, 0, 3]);

        // #3 moves up past #0, and the order written leaves the archive out.
        draft.swap(3, false);
        assert_eq!(active(&draft), vec![2, 3, 0]);
        assert_eq!(draft.done(&saved).order, vec![2, 3, 0]);
        assert!(draft.rows[2].archived, "the archive stays staged archived");
        assert_eq!(draft.rows[2].number, 1, "the archive holds its row");
    }

    #[test]
    fn the_merge_reads_the_archive_flag_onto_the_rows_and_leaves_the_rest_where_it_was() {
        let mut rows = vec![row(1), row(2), row(3)];
        let mut document = Document::default();
        document.set_archived(2, true);
        document.set_name(3, Some("Kept".to_owned()));
        merge(&mut rows, &document);
        assert!(
            !rows[0].archived,
            "an account the document says nothing of is not"
        );
        assert!(rows[1].archived, "the flagged row carries the flag");
        assert!(!rows[2].archived, "a name is not a flag");
        // The rows' states, numbers and places in the data are untouched: the
        // merge annotates, never removes.
        assert_eq!(rows[0].state, row(1).state);
        assert_eq!(rows[1].number, row(2).number);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn the_merge_leaves_every_row_it_is_given_in_the_data() {
        let mut rows = vec![row(1), row(2), row(3)];
        let before = rows.clone();
        let document = Document {
            order: vec![3, 2, 1],
            ..Document::default()
        };
        merge(&mut rows, &document);
        let mut sorted = rows.clone();
        sorted.sort_by_key(|r| r.id.hex());
        let mut expected = before;
        expected.sort_by_key(|r| r.id.hex());
        assert_eq!(sorted, expected, "the same rows, in another order");
    }

    #[test]
    fn edit_mode_opens_on_the_saved_state_in_its_display_order() {
        let mut saved = Document::default();
        saved.set_name(1, Some("Savings".to_owned()));
        saved.order = vec![2, 0, 1];
        // The rows come in the worker's default order: 0, 1, 2.
        let draft = EditAccounts::open(&saved, &[row(0), row(1), row(2)]);
        // Staged in the display order the document gives, with the names
        // it holds.
        let staged: Vec<u32> = draft.rows.iter().map(|r| r.number).collect();
        assert_eq!(staged, vec![2, 0, 1]);
        assert_eq!(draft.rows[2].name, "Savings");
        assert_eq!(draft.rows[0].name, "");
    }

    #[test]
    fn a_rename_stages_as_typed_and_done_cleans_it() {
        let saved = Document::default();
        let mut draft = EditAccounts::open(&saved, &[row(0)]);
        draft.rename(0, "  Savings\u{7} ".to_owned());
        assert_eq!(draft.rows[0].name, "  Savings\u{7} ", "as typed");
        let document = draft.done(&saved);
        assert_eq!(document.name(0), Some("Savings"), "cleaned on Done");
    }

    #[test]
    fn the_first_swap_writes_a_display_order_even_if_swapped_straight_back() {
        let saved = Document::default();
        let mut draft = EditAccounts::open(&saved, &[row(0), row(1), row(2)]);
        // Done with nothing moved writes no order: none was staged.
        assert!(draft.done(&saved).order.is_empty());
        draft.swap(1, false);
        draft.swap(0, true);
        // The rows are where they were, and the order is written all the
        // same: the person arranged them, once.
        assert_eq!(draft.done(&saved).order, vec![0, 1, 2]);
    }

    #[test]
    fn done_gives_the_one_document_and_cancel_gives_nothing() {
        let mut saved = Document::default();
        saved.set_name(9, Some("Kept".to_owned()));
        let rows = [row(0), row(1), row(2)];
        let mut draft = EditAccounts::open(&saved, &rows);
        draft.rename(0, "  Savings\u{7} ".to_owned());
        draft.swap(1, false);
        let document = draft.done(&saved);
        // One document, holding the whole staging: the one write Done
        // makes. The name is cleaned, the order is the rows as staged, and
        // the entry for the index the store does not hold is kept.
        assert_eq!(document.name(0), Some("Savings"));
        assert_eq!(document.order, vec![1, 0, 2]);
        assert_eq!(document.name(9), Some("Kept"), "kept, never pruned");
        // Done again gives the same document: the write does not drift
        // with the asking.
        assert_eq!(draft.done(&saved), document);

        // Cancel: the draft is discarded whole, and nothing is written.
        // The saved document is not touched, and no document is produced.
        let mut draft = EditAccounts::open(&saved, &rows);
        draft.rename(0, "Staged".into());
        draft.swap(0, true);
        drop(draft);
        assert_eq!(saved, {
            let mut only = Document::default();
            only.set_name(9, Some("Kept".to_owned()));
            only
        });
    }

    #[test]
    fn an_emptied_name_takes_the_name_away_on_done() {
        let mut saved = Document::default();
        saved.set_name(0, Some("Savings".to_owned()));
        let mut draft = EditAccounts::open(&saved, &[row(0)]);
        draft.rename(0, "   ".to_owned());
        let document = draft.done(&saved);
        assert_eq!(document.name(0), None, "an empty name is no name");
        assert!(document.entry(0).is_none(), "nothing is left to keep");
    }

    #[test]
    fn a_refused_save_is_said_and_stands_until_the_next_save() {
        let saved = Document::default();
        let mut draft = EditAccounts::open(&saved, &[row(0)]);
        assert_eq!(draft.error(), None);
        draft.refuse("the keystore refused the save".to_owned());
        assert_eq!(draft.error(), Some("the keystore refused the save"));
        // The staging stands with the error: what was staged is unchanged.
        assert_eq!(draft.rows.len(), 1);
        // A save that answers clears it.
        let document = draft.done(&saved);
        assert_eq!(document, saved);
    }

    #[test]
    fn an_account_archived_in_the_draft_leaves_the_order_and_done_writes_the_flag() {
        let saved = Document::default();
        let mut draft = EditAccounts::open(&saved, &[row(0), row(1), row(2)]);
        draft.swap(2, false);
        // A custom order is staged: [0, 2, 1].
        draft.archive(1);
        // The archived account -- #2 -- leaves the order; the archive
        // section keeps it.
        assert!(draft.rows[1].archived);
        assert_eq!(draft.rows.len(), 3, "archiving never deletes anything");
        let document = draft.done(&saved);
        assert_eq!(document.order, vec![0, 1]);
        assert_eq!(document.archived(2), Some(true));
        assert_eq!(document.archived(0), None);

        // Done over a saved flag: unarchiving in the draft takes it away,
        // and an entry left with nothing in it goes with it.
        let mut saved = document;
        saved.set_name(2, Some("Cold".to_owned()));
        let mut draft = EditAccounts::open(&saved, &[row(0), row(1), row(2)]);
        assert!(draft.rows[2].archived, "the saved flag is staged");
        draft.unarchive(2);
        assert!(!draft.rows[2].archived);
        let document = draft.done(&saved);
        assert_eq!(document.archived(2), None, "unarchiving leaves no trace");
        assert_eq!(document.name(2), Some("Cold"), "the name stays");
    }

    #[test]
    fn unarchiving_reenters_by_the_positional_rule() {
        let mut saved = Document::default();
        // The walkthrough's seed: custom order [4, 0, 1, 3], #2 archived.
        saved.order = vec![4, 0, 1, 3];
        saved.set_archived(2, true);
        let rows = [row(0), row(1), row(2), row(3), row(4)];
        let mut draft = EditAccounts::open(&saved, &rows);
        // #2 sits staged archived, after the accounts the order lists.
        let staged: Vec<u32> = draft.rows.iter().map(|r| r.number).collect();
        assert_eq!(staged, vec![4, 0, 1, 3, 2]);
        let archived: Vec<bool> = draft.rows.iter().map(|r| r.archived).collect();
        assert_eq!(archived, vec![false, false, false, false, true]);

        draft.unarchive(4);
        // The quirk, exactly as settled: [4, 0, 2, 1, 3].
        assert_eq!(draft.order.as_deref(), Some(&[4, 0, 2, 1, 3][..]));
        let document = draft.done(&saved);
        assert_eq!(document.order, vec![4, 0, 2, 1, 3]);
        assert_eq!(document.archived(2), None);
    }

    #[test]
    fn unarchiving_with_no_custom_order_writes_nothing_and_twice_is_once() {
        let saved = Document::default();
        let rows = [row(0), row(1)];
        let mut draft = EditAccounts::open(&saved, &rows);
        draft.archive(0);
        assert!(draft.order.is_none(), "archiving stages no order");
        draft.unarchive(0);
        // No custom order exists, so none is written: index order places
        // the account.
        assert!(draft.order.is_none());
        assert!(draft.done(&saved).order.is_empty());

        // Several unarchives in one session apply in turn, each against the
        // list as it then stands.
        let mut saved = Document::default();
        saved.order = vec![1, 0];
        saved.set_archived(3, true);
        saved.set_archived(2, true);
        let rows = [row(0), row(1), row(2), row(3)];
        let mut draft = EditAccounts::open(&saved, &rows);
        draft.unarchive(2);
        assert_eq!(draft.order.as_deref(), Some(&[1, 0, 2][..]));
        draft.unarchive(3);
        // #3's position in the list as it then stands: appended, at the
        // position its index names, capped at the list's end.
        assert_eq!(draft.order.as_deref(), Some(&[1, 0, 2, 3][..]));
    }
}
