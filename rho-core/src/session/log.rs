//! The append-only session log.
//!
//! [`SessionLog`] holds everything a session shares across branches: the
//! header, the entry tree, append order, the parent→children index, the
//! truncated-output store, usage ledger, and persistence state. Entries are
//! immutable once inserted; resolution, leaf, budget and model belong to
//! individual cursors. Usage is cumulative across the entire session.
//!
//! # Invariants
//!
//! - `entries` and `order` are kept in sync: every id in `entries` appears
//!   exactly once in `order`, and `order` is the append (JSONL file) order.
//! - `children` mirrors `parent_id` for every entry, so `children()` is an
//!   index lookup rather than a scan over all entries.
//!
//! [`SessionLog`] is `pub` so embedders can inspect or build one directly, but
//! it is constructed through [`Session`](super::Session)'s API.

use crate::newtypes::{CursorId, EntryId};
use crate::session::entry::Entry;
use crate::session::header::SessionHeader;
use crate::session::persist::PersistState;
use crate::tool::ToolResultDetails;
use std::collections::HashMap;

/// How the dollar amount was established at request time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostSource {
    /// Supplied by the inference provider.
    Provider,
    /// Estimated using a user-defined price.
    User,
    /// Estimated using the built-in catalog.
    Catalog,
    /// No price was available.
    Unknown,
}

/// Immutable accounting event, independent of conversation entries.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UsageRecord {
    /// Stable across repeated flushes of the same completed request.
    pub request_id: uuid::Uuid,
    /// Branch on which the request completed.
    pub cursor_id: String,
    /// UTC completion time, not the time of the flush.
    pub timestamp: jiff::Timestamp,
    /// Configured provider, if known to the host.
    pub provider: Option<String>,
    /// Model selected at request time.
    pub model: String,
    /// Original provider counts and charge or estimate.
    pub input_tokens: u64,
    /// Generated tokens.
    pub output_tokens: u64,
    /// Cached subset of the input.
    pub cached_tokens: u64,
    /// None means unavailable, not free.
    pub cost_usd: Option<f64>,
    /// Origin of the recorded amount.
    pub cost_source: CostSource,
}

/// All branches append under the shared log lock. Reads only copy the totals.
#[derive(Debug, Default)]
pub(super) struct UsageLedger {
    /// Request usage in arrival order, including unpriced responses.
    records: Vec<UsageRecord>,
    /// Running sum derived exclusively from the records.
    totals: super::context_stats::ApiUsage,
    /// Length of the prefix already on disk.
    flushed: usize,
}

impl UsageLedger {
    /// Record a response and update the cached balance together.
    pub(super) fn append(&mut self, row: UsageRecord) {
        self.totals.accumulate(&rho_ai::StreamUsage {
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            cached_tokens: row.cached_tokens,
            cost: row.cost_usd,
        });
        self.records.push(row);
    }

    /// Replay once per request, without repricing from the current catalog.
    pub(super) fn replay(rows: Vec<UsageRecord>, incomplete: bool) -> crate::error::Result<Self> {
        let mut ledger = Self::default();
        ledger.totals.history_incomplete = incomplete;
        let mut seen = HashMap::new();
        for row in rows {
            if row.cost_usd.is_none() != (row.cost_source == CostSource::Unknown) {
                return Err(super::error::SessionError::Persistence(format!(
                    "inconsistent cost for request {}",
                    row.request_id
                ))
                .into());
            }
            if let Some(&index) = seen.get(&row.request_id) {
                if ledger.records[index] != row {
                    return Err(super::error::SessionError::Persistence(format!(
                        "conflicting usage for request {}",
                        row.request_id
                    ))
                    .into());
                }
                continue;
            }
            seen.insert(row.request_id, ledger.records.len());
            ledger.append(row);
        }
        ledger.flushed = ledger.records.len();
        Ok(ledger)
    }

    /// Snapshot just the pending suffix, releasing the lock before disk I/O.
    pub(super) fn pending(&self) -> (usize, Vec<UsageRecord>) {
        (self.records.len(), self.records[self.flushed..].to_vec())
    }

    /// A later append must not be marked flushed by an earlier snapshot.
    pub(super) fn mark_flushed(&mut self, through: usize) {
        self.flushed = self.flushed.max(through);
    }

    /// Copy only the balance, not the request history.
    pub(super) fn totals(&self) -> super::context_stats::ApiUsage {
        self.totals.clone()
    }
}

/// Latest overrides by branch, including branches without a live cursor.
pub(super) type ResolutionOverlays = HashMap<CursorId, HashMap<EntryId, super::EntryResolution>>;

/// The append-only, branch-shared portion of a session.
///
/// See the [module documentation](self) for the invariants and rationale.
#[derive(Debug)]
pub struct SessionLog {
    /// Session identity and origin metadata.
    pub(crate) header: SessionHeader,
    /// All entries in the session tree, indexed by ID.
    pub(crate) entries: HashMap<EntryId, Entry>,
    /// Append-ordered entry IDs, in the order they were added to the session.
    ///
    /// This is also the JSONL file order — the authoritative append order.
    pub(crate) order: Vec<EntryId>,
    /// Every cursor known to this session, and where each was last
    /// positioned.
    ///
    /// Shared, because cursors are a property of the log: two cursors over
    /// one log must both be discoverable, and a fork registered by one cursor
    /// has to be visible to the other.
    pub(crate) cursors: Vec<super::persist::CursorState>,
    /// Parent → direct children index, mirroring `parent_id` for every entry.
    ///
    /// Each entry's id appears under its parent's key, in append order. An
    /// entry with no parent (the root) is not a child of anything and so is
    /// not in this map.
    pub(crate) children: HashMap<EntryId, Vec<EntryId>>,
    /// Full content of truncated tool results, indexed by entry ID.
    ///
    /// When a tool result exceeds the budget fraction and is truncated, the
    /// full (redacted) content is stored here so it can be retrieved later via
    /// `Cursor::get_full_result`.
    pub(crate) details: HashMap<EntryId, ToolResultDetails>,
    /// Branch snapshots used when restoring a cursor.
    pub(super) overlays: ResolutionOverlays,
    /// Shared expenditure is independent of the active branch.
    pub(super) usage: UsageLedger,
    /// Persistence state (save path, flushed count, pending resolution queue).
    pub(crate) persist: PersistState,
}

impl SessionLog {
    /// Create an empty in-memory log for the given header.
    pub(crate) fn new(header: SessionHeader) -> Self {
        Self {
            header,
            entries: HashMap::new(),
            order: Vec::new(),
            cursors: Vec::new(),
            children: HashMap::new(),
            details: HashMap::new(),
            overlays: HashMap::new(),
            usage: UsageLedger::default(),
            persist: PersistState::in_memory(),
        }
    }

    /// Insert an entry, updating the append order and the children index.
    ///
    /// A duplicate id is **not** re-inserted and does not gain a second
    /// position in the order — the first insertion wins, so replaying a
    /// duplicated line cannot reorder the log.
    ///
    /// Returns the id under which the entry is stored (the existing id for a
    /// duplicate).
    pub(crate) fn insert(&mut self, entry: Entry) -> EntryId {
        let id = entry.id.clone();
        if self.entries.insert(id.clone(), entry).is_some() {
            return id;
        }
        if let Some(parent) = self.entries[&id].parent_id.clone() {
            self.children.entry(parent).or_default().push(id.clone());
        }
        self.order.push(id.clone());
        id
    }

    /// Register a starting position without replacing a replayed branch name.
    /// Empty sessions acquire their first real position on append.
    pub(super) fn register_cursor(&mut self, cursor: &CursorId, leaf: Option<&EntryId>) {
        let Some(leaf) = leaf else { return };
        let id = cursor.to_string();
        if !self.cursors.iter().any(|c| c.id == id) {
            self.cursors.push(super::persist::CursorState {
                id,
                leaf: leaf.clone(),
                name: None,
            });
        }
    }

    /// Record a cursor in the shared roster, replacing any earlier entry for
    /// the same id.
    pub(crate) fn cursors_push(&mut self, state: super::persist::CursorState) {
        if let Some(slot) = self.cursors.iter_mut().find(|c| c.id == state.id) {
            *slot = state;
        } else {
            self.cursors.push(state);
        }
    }

    /// The direct children of `id`, in append (== timestamp) order.
    ///
    /// Replaces the previous O(n) scan over every entry.
    pub(crate) fn children_of(&self, id: &EntryId) -> &[EntryId] {
        self.children.get(id).map_or(&[], Vec::as_slice)
    }
}
