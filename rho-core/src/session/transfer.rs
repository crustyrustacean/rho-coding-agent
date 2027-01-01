//! Import a session archive as a new local copy.
//!
//! Importing is **not** resuming. [`super::open_session`] is the
//! crash-recovery reader: it discards a torn final line, ignores a duplicate
//! header, and skips a `Resolution` line naming an entry the file does not
//! carry (the entry may live in a parent file the session was forked from).
//! None of that is acceptable for an archive from elsewhere, so this module
//! reads the same records through the same [`JsonlLine`] decoder and then
//! checks what the recovery reader tolerates:
//!
//! - exactly one header, first, at a version this build reads;
//! - every `parent_id`, `Cursor.leaf` and `Resolution` target resolves inside
//!   the file, and no entry is its own ancestor;
//! - every `Usage` row agrees with every other of the same `request_id`.
//!
//! The copy gets a **fresh** [`SessionId`] and a filename derived from it, so
//! importing one archive twice yields two independent sessions, and neither
//! can collide with a live one. The header's `cwd` becomes the destination
//! project and `parent_session` is dropped: an archived path is metadata,
//! never something to follow.
//!
//! Publication is atomic: the records go to a sibling temporary file that is
//! renamed into place only after every line was written and flushed. A
//! failure at any point removes the temporary file and leaves the session
//! directory as it was.

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use super::persist::{JsonlLine, MAX_SUPPORTED_SESSION_VERSION, project_hash};
use crate::newtypes::{EntryId, SessionId};
use crate::session::entry::{Entry, EntryPayload, EntryResolution};
use thiserror::Error;

/// Largest archive [`import_session`] accepts, in bytes, before any parsing.
///
/// 16 MiB covers a long session and leaves room under the stdio transport's
/// own limit once the archive is JSON-escaped into a request. Bigger
/// archives are rejected whole, never truncated.
pub const MAX_IMPORT_BYTES: usize = 16 * 1024 * 1024;

/// Most records one archive may carry, after the header: a bound on the
/// validation's work, not on content.
pub const MAX_IMPORT_RECORDS: usize = 500_000;

/// What an import returned: where the copy is, and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    /// The copy's fresh session id.
    pub session_id: String,
    /// Path of the published file, inside the session store.
    pub path: String,
    /// `Entry` records in the copy — what `listSessions` reports as `entryCount`.
    pub entry_count: u64,
}

/// Why an import was refused. The variants carry the facts a frontend needs
/// to say what to do; none of them carry archive content.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ImportError {
    /// The archive is larger than [`MAX_IMPORT_BYTES`].
    #[error("session archive is {actual} bytes; the limit is {limit}")]
    TooLarge {
        /// Size of the rejected archive, in bytes.
        actual: usize,
        /// The limit that rejected it, in bytes.
        limit: usize,
    },
    /// The header names a format version this build does not read.
    #[error(
        "session archive is format version {0}; this build reads versions 1 to {MAX_SUPPORTED_SESSION_VERSION}"
    )]
    UnsupportedVersion(u32),
    /// The archive is not a well-formed session. The message names the
    /// record (line) where possible.
    #[error("not a valid session archive: {0}")]
    Invalid(String),
    /// The archive is valid but the copy could not be written. The store is
    /// unchanged.
    #[error("could not save the imported session: {0}")]
    Store(String),
}

/// Validate `jsonl` and publish it as a new session for `cwd` under `store`.
///
/// `store` is the sessions root (the directory `list_sessions_in` reaches as
/// `<home>/.rho/sessions`); the copy lands in its `<project-hash(cwd)>`
/// directory with the filename a new session would get, so `list_sessions`
/// for `cwd` finds it.
///
/// # Errors
///
/// [`ImportError::TooLarge`] before parsing; [`ImportError::UnsupportedVersion`]
/// or [`ImportError::Invalid`] for an archive the recovery reader would have
/// tolerated; [`ImportError::Store`] when the validated copy cannot be
/// published — in which case nothing is left behind.
pub fn import_session(jsonl: &str, cwd: &Path, store: &Path) -> Result<Imported, ImportError> {
    let bytes = jsonl.len();
    if bytes > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge {
            actual: bytes,
            limit: MAX_IMPORT_BYTES,
        });
    }
    let archive = validate(jsonl, cwd, store)?;
    publish(&archive)?;
    Ok(archive.imported)
}

/// Everything [`validate`] produced, ready to publish.
struct Archive {
    /// The output lines: the rewritten header, then every record verbatim.
    lines: Vec<String>,
    /// The directory the copy is published under.
    dir: PathBuf,
    /// The filename, derived from the fresh session id.
    file: String,
    /// What the import reports once the file is in place.
    imported: Imported,
}

/// The error for an archive that is not a well-formed session.
fn invalid(what: impl std::fmt::Display) -> ImportError {
    ImportError::Invalid(what.to_string())
}

/// What the record loop collected, checked once the loop is done.
#[derive(Default)]
struct Records {
    /// Output lines after the header: every record exactly as it arrived.
    lines: Vec<String>,
    /// Every `Entry` record, in file order.
    entries: Vec<Entry>,
    /// Entry ids, for the duplicate and reference checks.
    entry_ids: HashSet<String>,
    /// Cursor ids the archive defines, for the `ActiveCursor` and
    /// `Resolution.cursor` checks.
    cursors: HashSet<String>,
    /// `(what names it, id)` for every reference into the entry set.
    refs: Vec<(&'static str, String)>,
    /// `(what names it, id)` for every reference into the cursor set.
    cursor_refs: Vec<(&'static str, String)>,
    /// `Entry` records seen — what `listSessions` reports.
    entry_count: usize,
}

/// Parse and check the whole archive, and rewrite its header for `cwd`.
///
/// Every non-header record is kept as the exact line it arrived as, so
/// payloads, tool ids, errors, timestamps and accounting survive without a
/// re-serialisation round trip.
fn validate(jsonl: &str, cwd: &Path, store: &Path) -> Result<Archive, ImportError> {
    let mut lines = jsonl.lines();
    let Some(header_line) = lines.next() else {
        return Err(invalid("the archive is empty"));
    };
    let (created_at_secs, version) = check_header(header_line)?;
    let session_id = SessionId::new();
    let header = JsonlLine::Header {
        id: session_id.to_string(),
        version,
        created_at_secs,
        cwd: cwd.to_string_lossy().into_owned(),
        parent_session: None,
    };
    let header = serde_json::to_string(&header)
        .map_err(|e| invalid(format!("could not write the new header: {e}")))?;
    let mut records = Records::default();
    for (i, raw) in lines.enumerate() {
        if i >= MAX_IMPORT_RECORDS {
            return Err(invalid(format!(
                "the archive carries more than {MAX_IMPORT_RECORDS} records"
            )));
        }
        let record_number = i + 2;
        let parsed: JsonlLine = serde_json::from_str(raw).map_err(|e| {
            invalid(format!(
                "record {record_number} is not a session record: {e}"
            ))
        })?;
        match &parsed {
            JsonlLine::Header { .. } => {
                return Err(invalid(format!(
                    "record {record_number} is a second header"
                )));
            }
            JsonlLine::Entry(entry) => {
                if !records.entry_ids.insert(entry.id.to_string()) {
                    return Err(invalid(format!(
                        "record {record_number} repeats entry id {}",
                        entry.id
                    )));
                }
                if let Some(parent) = &entry.parent_id {
                    records.refs.push(("entry parent", parent.to_string()));
                }
                match &entry.payload {
                    EntryPayload::LeafMoved { to, .. } => {
                        records.refs.push(("leaf move target", to.to_string()));
                    }
                    EntryPayload::Compaction { first_kept, .. } => {
                        records
                            .refs
                            .push(("compaction first-kept entry", first_kept.to_string()));
                    }
                    _ => {}
                }
                records.entries.push(entry.clone());
                records.entry_count += 1;
            }
            JsonlLine::Cursor { id, leaf, .. } => {
                records.cursors.insert(id.clone());
                records.refs.push(("cursor leaf", leaf.to_string()));
            }
            JsonlLine::ActiveCursor { id } => {
                records.cursor_refs.push(("active cursor", id.clone()));
            }
            JsonlLine::Resolution {
                entry,
                resolution,
                cursor,
            } => {
                records.refs.push(("resolution target", entry.to_string()));
                if let EntryResolution::Compacted { into } = resolution {
                    records.refs.push(("compaction target", into.to_string()));
                }
                if let Some(cursor) = cursor {
                    records
                        .cursor_refs
                        .push(("resolution cursor", cursor.clone()));
                }
            }
            JsonlLine::Usage(_) => {}
        }
        records.lines.push(raw.to_owned());
    }
    check_refs(&records)?;
    check_parents_precede_children(&records.entries)?;
    check_usage(&records.lines)?;

    let dir = store.join(project_hash(cwd));
    let file = format!("{created_at_secs}_{session_id}.jsonl");
    let imported = Imported {
        session_id: session_id.to_string(),
        path: dir.join(&file).to_string_lossy().into_owned(),
        entry_count: records.entry_count as u64,
    };
    Ok(Archive {
        lines: [vec![header], records.lines].concat(),
        dir,
        file,
        imported,
    })
}

/// Every reference the records make resolves inside the archive.
fn check_refs(records: &Records) -> Result<(), ImportError> {
    for (what, id) in &records.refs {
        if !records.entry_ids.contains(id) {
            return Err(invalid(format!(
                "a {what} names entry {id}, which the archive does not carry"
            )));
        }
    }
    for (what, id) in &records.cursor_refs {
        if !records.cursors.contains(id) {
            return Err(invalid(format!(
                "the {what} names cursor {id}, which the archive does not define"
            )));
        }
    }
    Ok(())
}

/// The first record must be a header at a version this build reads.
///
/// Returns the creation time to keep and the version to write: a copy is
/// written at this build's format version, since its header is new.
fn check_header(line: &str) -> Result<(u64, u32), ImportError> {
    let invalid = |what: &str| ImportError::Invalid(format!("the first record {what}"));
    let parsed: JsonlLine =
        serde_json::from_str(line).map_err(|_| invalid("is not a session record"))?;
    let JsonlLine::Header {
        id,
        version,
        created_at_secs,
        ..
    } = parsed
    else {
        return Err(invalid("is not a header"));
    };
    if version > MAX_SUPPORTED_SESSION_VERSION {
        return Err(ImportError::UnsupportedVersion(version));
    }
    if version == 0 || id.is_empty() {
        return Err(invalid("has an empty session id or version 0"));
    }
    Ok((created_at_secs, super::persist::SESSION_FORMAT_VERSION))
}

/// A parent is always written before its child (the log is append-only), so
/// a parent that appears later than its entry is not a tree the file can
/// represent. Requiring the parent to come first also rules out every cycle.
fn check_parents_precede_children(entries: &[Entry]) -> Result<(), ImportError> {
    let mut position: HashMap<EntryId, usize> = HashMap::with_capacity(entries.len());
    for (i, entry) in entries.iter().enumerate() {
        position.insert(entry.id.clone(), i);
    }
    for (i, entry) in entries.iter().enumerate() {
        if let Some(parent) = &entry.parent_id
            && position.get(parent).is_some_and(|&p| p >= i)
        {
            return Err(invalid(format!(
                "entry {} follows its parent {}",
                entry.id, parent
            )));
        }
    }
    Ok(())
}

/// Replay the usage rows the way [`UsageLedger::replay`] does, so a
/// contradiction is refused here rather than at the first resume.
fn check_usage(lines: &[String]) -> Result<(), ImportError> {
    let rows: Vec<super::log::UsageRecord> = lines
        .iter()
        .filter_map(|line| serde_json::from_str::<JsonlLine>(line).ok())
        .filter_map(|line| match line {
            JsonlLine::Usage(row) => Some(row),
            _ => None,
        })
        .collect();
    super::log::UsageLedger::replay(rows, false)
        .map(|_| ())
        .map_err(|e| invalid(format!("a usage record contradicts another: {e}")))
}

/// Write the lines to a sibling temporary file and rename it into place.
///
/// The rename is the publication: until it succeeds the store has no new
/// session, and the fresh session id in the filename is what keeps the
/// rename from ever landing on a live file.
fn publish(archive: &Archive) -> Result<(), ImportError> {
    let store = |what: String| ImportError::Store(what);
    let path = archive.dir.join(&archive.file);
    std::fs::create_dir_all(&archive.dir)
        .map_err(|e| store(format!("cannot create the session directory: {e}")))?;
    let temp = archive
        .dir
        .join(format!(".{}.{}.tmp", archive.file, std::process::id()));
    let written = (|| -> std::io::Result<()> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let mut file = BufWriter::new(file);
        for line in &archive.lines {
            writeln!(file, "{line}")?;
        }
        file.flush()?;
        let file = file.into_inner().map_err(std::io::Error::other)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(store(format!("cannot write the session file: {e}")));
    }
    Ok(())
}

// ── export ───────────────────────────────────────────────────────────────────

/// Largest session [`export_session`] will read, in bytes. The same figure
/// as [`MAX_IMPORT_BYTES`], so a session this build exported is one this
/// build can import; an older client's frame limit is its own concern.
pub const MAX_EXPORT_BYTES: usize = MAX_IMPORT_BYTES;

/// Why an export was refused. No variant carries session content.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExportError {
    /// The session has no file: it was created in memory (`--ephemeral`).
    #[error("this session is ephemeral: it has no file to export")]
    Ephemeral,
    /// The file is larger than [`MAX_EXPORT_BYTES`]. Nothing was read whole.
    #[error("the session file is {actual} bytes; the limit is {limit}")]
    TooLarge {
        /// Size of the file on disk, in bytes.
        actual: u64,
        /// The limit that refused it, in bytes.
        limit: usize,
    },
    /// A record does not parse: the file was cut mid-write. The record
    /// number is 1-based over the file's lines, the header being 1.
    #[error("the session file is torn: record {record} is not a complete record")]
    Torn {
        /// The 1-based line that does not parse.
        record: u64,
    },
    /// The file could not be read. The session is unchanged.
    #[error("could not read the session file: {0}")]
    Read(String),
}

/// Flush `session` and return its file as the native JSONL archive: every
/// record, in the order written, every branch.
///
/// This is the whole file, not the active context: trunk and detours,
/// resolutions, cursors and usage travel as recorded, so an import of the
/// result reproduces the tree. Nothing is regenerated from model context.
/// The session's file is not modified beyond the flush it needed anyway.
///
/// # Errors
///
/// [`ExportError::Ephemeral`] for a session with no file; `TooLarge`
/// before the file is read whole; `Torn` naming the record when one does
/// not parse, so a crash mid-write is never exported as if it were whole.
pub fn export_session(session: &mut super::Cursor) -> Result<String, ExportError> {
    let Some(path) = session.save_path() else {
        return Err(ExportError::Ephemeral);
    };
    // Nothing is buffered anywhere but the log: after this the file IS
    // the session. A turn in flight cannot be mid-write here, because the
    // RPC worker runs turns and commands one at a time.
    session
        .flush()
        .map_err(|e| ExportError::Read(e.to_string()))?;
    let size = std::fs::metadata(&path)
        .map_err(|e| ExportError::Read(e.to_string()))?
        .len();
    if size > MAX_EXPORT_BYTES as u64 {
        return Err(ExportError::TooLarge {
            actual: size,
            limit: MAX_EXPORT_BYTES,
        });
    }
    let text = std::fs::read_to_string(&path).map_err(|e| ExportError::Read(e.to_string()))?;
    // The archive must be whole: a half-written last line is a torn file,
    // not a session. The parser is the strict one (tagged `type`), so an
    // unknown record kind fails here too - it would fail on import anyway.
    for (i, line) in text.lines().enumerate() {
        serde_json::from_str::<JsonlLine>(line).map_err(|_| ExportError::Torn {
            record: i as u64 + 1,
        })?;
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::super::Cursor;
    use super::*;
    use crate::message::{ChatMessage, ModelToolCall};
    use crate::newtypes::ToolCallId;
    use crate::session::persist::project_hash;
    use crate::session::persist::{SESSION_FORMAT_VERSION, open_session};

    const LF: char = 10_u8 as char;

    fn join_lines(head: &[String], tail: &[String]) -> String {
        let mut out = String::new();
        for line in head.iter().chain(tail) {
            out.push_str(line);
            out.push(LF);
        }
        out
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Kept(bool);

    impl crate::session::ExtensionEntry for Kept {
        const KIND: &'static str = "rho.test.v1";
    }

    /// A v3 archive with two named branches, a tool pair, a resolution
    /// change, a custom entry and usage — everything the format carries.
    fn archive(dir: &Path) -> (String, Vec<String>) {
        let path = dir.join("source.jsonl");
        let header = serde_json::json!({
            "type": "Header", "version": SESSION_FORMAT_VERSION, "id": "feedface",
            "cwd": "/elsewhere/project-a", "created_at_secs": 1_700_000_000,
            "parent_session": "/elsewhere/project-a/parent.jsonl"
        });
        std::fs::write(&path, format!("{header}\n")).unwrap();
        let mut session = open_session(&path).unwrap();
        session.append_user_message("question from A");
        let call = ChatMessage::Assistant {
            content: vec![],
            tool_calls: vec![ModelToolCall {
                id: ToolCallId::new("call_1".to_owned()),
                call_type: "function".into(),
                function: crate::message::ToolCallFunction {
                    name: "read_file".into(),
                    arguments: "{}".into(),
                },
            }],
            finish_reason: None,
        };
        let call_id = session.append_assistant_message(call);
        let result = ChatMessage::Tool {
            tool_call_id: ToolCallId::new("call_1".to_owned()),
            content: vec![crate::message::ContentBlock::Text {
                text: "file contents".into(),
            }],
        };
        let result_id = session.append_assistant_message(result);
        let mut forked = session.fork().unwrap();
        forked.branch_to(&call_id).unwrap();
        forked.append_user_message("a different direction");
        forked
            .name_cursor(&forked.cursor_id().to_string(), "detour")
            .unwrap();
        forked
            .set_resolution(
                &result_id,
                crate::EntryResolution::Summarized {
                    summary: "read a file".into(),
                },
            )
            .unwrap();
        forked.flush().unwrap();
        session.append_assistant_message(ChatMessage::assistant_text("answer from A"));
        session.write_custom_state(&Kept(true));
        session.accumulate_usage(&rho_ai::StreamUsage::new(100, 25).with_cost(0.25));
        session.flush().unwrap();
        let jsonl = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<String> = jsonl.lines().map(str::to_owned).collect();
        (jsonl, lines)
    }

    #[test]
    fn import_publishes_a_new_copy_with_a_fresh_identity() {
        let dir = tempfile::tempdir().unwrap();
        let (jsonl, _) = archive(dir.path());
        let copied = import_session(
            &jsonl,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap();
        assert_ne!(copied.session_id, "feedface", "a copy gets its own id");
        let path = PathBuf::from(&copied.path);
        assert!(
            path.is_file(),
            "the copy is published before success returns"
        );
        assert_eq!(
            path.parent().unwrap(),
            dir.path()
                .join("store")
                .join(project_hash(&dir.path().join("project-b")))
        );
        assert_eq!(
            copied.entry_count, 7,
            "six records plus the LeafMoved entry `branch_to` writes"
        );
        let reopened = open_session(&path).unwrap();
        assert_eq!(reopened.header().id.to_string(), copied.session_id);
        assert_eq!(
            reopened.header().cwd,
            dir.path().join("project-b"),
            "bound to the destination project, never the archived cwd"
        );
        assert_eq!(
            reopened.header().parent_session,
            None,
            "an external parent link is not followed"
        );
        assert_eq!(
            reopened.header().created_at,
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)
        );
        assert_eq!(reopened.entry_count(), 7);
        let names: Vec<_> = reopened.cursors().iter().map(|c| c.name.clone()).collect();
        assert_eq!(
            names,
            vec![None, Some("detour".into())],
            "every branch survives"
        );
        let usage = reopened.api_usage();
        assert_eq!(
            usage.request_count, 1,
            "usage is history, not a new request"
        );
        assert!(
            std::fs::read_to_string(dir.path().join("source.jsonl")).unwrap() == jsonl,
            "the source is untouched"
        );
    }

    #[test]
    fn import_preserves_record_order_and_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let (jsonl, lines) = archive(dir.path());
        let copied = import_session(
            &jsonl,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap();
        let out: Vec<String> = std::fs::read_to_string(&copied.path)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(out.len(), lines.len(), "one record in, one record out");
        for (i, (before, after)) in lines.iter().zip(&out).enumerate() {
            let mut a: serde_json::Value = serde_json::from_str(before).unwrap();
            let mut b: serde_json::Value = serde_json::from_str(after).unwrap();
            a["timestamp"] = serde_json::Value::Null;
            b["timestamp"] = serde_json::Value::Null;
            if i == 0 {
                assert_eq!(b["id"], copied.session_id);
                assert_eq!(
                    b["cwd"],
                    serde_json::json!(dir.path().join("project-b").to_string_lossy())
                );
                assert!(b["parent_session"].is_null());
                continue;
            }
            assert_eq!(a, b, "record {i} is carried verbatim");
        }
    }

    /// The handoff asks that a pending tool sequence never be resumed
    /// unsafely. Import does not refuse one: it is the normal startup
    /// policy that handles it - `sanitize_tool_pairing` strips an
    /// unanswered call from the context on every request. This pins that
    /// the policy applies to an imported copy exactly as to a local one.
    #[test]
    fn an_imported_unanswered_tool_call_is_stripped_on_resume_not_executed() {
        let dir = tempfile::tempdir().unwrap();
        let (_jsonl_on_disk_before, _lines) = archive(dir.path());
        // Append an unanswered call at A's tip: the shape an export from a
        // window that crashed mid-turn would have.
        let source = dir.path().join("source.jsonl");
        let mut session = open_session(&source).unwrap();
        let dangling = ChatMessage::Assistant {
            content: vec![],
            tool_calls: vec![ModelToolCall {
                id: ToolCallId::new("call_never_answered".to_owned()),
                call_type: "function".into(),
                function: crate::message::ToolCallFunction {
                    name: "write_file".into(),
                    arguments: r#"{"path":"x"}"#.into(),
                },
            }],
            finish_reason: None,
        };
        session.append_assistant_message(dangling);
        session.flush().unwrap();
        let jsonl = std::fs::read_to_string(&source).unwrap();

        let copied = import_session(
            &jsonl,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .expect("an unanswered call is importable: nothing re-executes");

        // What the model would see from the copy's active path.
        let copy = open_session(Path::new(&copied.path)).unwrap();
        let before: Vec<ChatMessage> = copy.path_messages();
        assert!(
            before
                .iter()
                .any(|m| matches!(m, ChatMessage::Assistant { tool_calls, .. }
                if tool_calls.iter().any(|c| *c.id == *"call_never_answered"))),
            "the record is in the copy, as recorded: {before:?}"
        );
        let after = crate::agent::sanitize_tool_pairing(&before);
        assert!(
            after
                .iter()
                .all(|m| !matches!(m, ChatMessage::Assistant { tool_calls, .. }
                if tool_calls.iter().any(|c| *c.id == *"call_never_answered"))),
            "the unanswered call is stripped before the wire: {after:?}"
        );
        // And nothing else was lost: the copy still carries A's question.
        assert!(
            after.iter().any(|m| matches!(m, ChatMessage::User { content, .. }
                if content.iter().any(|b| matches!(b, crate::message::ContentBlock::Text { text } if text == "question from A")))),
            "A's conversation survives the strip: {after:?}"
        );
    }

    #[test]
    fn import_twice_makes_two_distinct_copies() {
        let dir = tempfile::tempdir().unwrap();
        let (jsonl, _) = archive(dir.path());
        let a = import_session(
            &jsonl,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap();
        let b = import_session(
            &jsonl,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap();
        assert_ne!(a.path, b.path);
        assert_ne!(a.session_id, b.session_id);
        assert_eq!(
            std::fs::read_dir(dir.path().join("store")).unwrap().count(),
            1,
            "both copies live under one project hash"
        );
    }

    #[test]
    fn import_rejects_a_corrupt_archive_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let (jsonl, lines) = archive(dir.path());
        let store = dir.path().join("store");
        // The last record, truncated mid-line the way a crash mid-append
        // leaves it. The recovery reader discards such a line; import must
        // refuse it, because an archive from elsewhere has no "the rest of
        // the file was intact" to fall back on.
        let last = lines.len() - 1;
        let torn_final_line = format!(
            "{}\n{}",
            lines[..last].join("\n"),
            &lines[last][..lines[last].len() / 2]
        );
        for (name, bad) in [
            ("torn final line", torn_final_line.as_str()),
            (
                "invalid json in the middle",
                format!("{}\nnot json\n{}\n", lines[0], lines[2]).as_str(),
            ),
            ("no header", format!("{}\n", lines[1..].join("\n")).as_str()),
            (
                "duplicate header",
                format!("{jsonl}\n{}\n", lines[0]).as_str(),
            ),
            ("empty", "\n"),
        ] {
            let result = import_session(bad, &dir.path().join("project-b"), &store);
            let err = result
                .err()
                .unwrap_or_else(|| panic!("{name}: a corrupt archive was accepted"));
            assert!(matches!(err, ImportError::Invalid(_)), "{name}: {err}");
            assert!(!store.exists(), "{name}: nothing is published on failure");
        }
    }

    #[test]
    fn import_rejects_an_unsupported_version() {
        let dir = tempfile::tempdir().unwrap();
        let (jsonl, _) = archive(dir.path());
        let newer = jsonl.replacen("\"version\":3", "\"version\":99", 1);
        let err = import_session(
            &newer,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap_err();
        assert!(matches!(err, ImportError::UnsupportedVersion(99)), "{err}");
        let older = jsonl.replacen("\"version\":3", "\"version\":1", 1);
        assert!(
            import_session(
                &older,
                &dir.path().join("project-b"),
                &dir.path().join("store")
            )
            .is_ok(),
            "v1 is read by the native reader"
        );
    }

    #[test]
    fn import_rejects_a_dangling_reference() {
        let dir = tempfile::tempdir().unwrap();
        let (_, lines) = archive(dir.path());
        let cursor_line = lines
            .iter()
            .rev()
            .find(|l| l.contains(r#""type":"Cursor""#))
            .unwrap();
        let mut cursor: serde_json::Value = serde_json::from_str(cursor_line).unwrap();
        cursor["leaf"] = serde_json::json!("00000000");
        let bad = join_lines(&lines[..lines.len() - 1], &[cursor.to_string()]);
        let err = import_session(
            &bad,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap_err();
        assert!(matches!(err, ImportError::Invalid(_)), "{err}");
        assert!(
            !dir.path().join("store").exists(),
            "nothing is published on failure"
        );
    }

    #[test]
    fn import_rejects_an_oversized_archive_with_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let big = "x".repeat(MAX_IMPORT_BYTES + 1);
        let err = import_session(
            &big,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap_err();
        assert!(
            matches!(err, ImportError::TooLarge { actual, limit } if actual == MAX_IMPORT_BYTES + 1 && limit == MAX_IMPORT_BYTES)
        );
        assert!(
            err.to_string()
                .contains(&format!("the limit is {MAX_IMPORT_BYTES}")),
            "the error names the limit: {err}"
        );
    }

    #[test]
    fn import_rejects_a_parent_written_after_its_child() {
        let dir = tempfile::tempdir().unwrap();
        let (_, lines) = archive(dir.path());
        // Find the user message and the assistant tool call whose parent it
        // is, by content — the file interleaves usage, resolutions and
        // cursors with the entries, so position is not a given. Swap them:
        // the child now precedes its parent. Every reference still resolves,
        // so only the append-order rule can refuse it — and that rule is
        // what rules out cycles, since following parents must strictly move
        // backward through the file.
        let question = lines
            .iter()
            .position(|l| l.contains("question from A"))
            .unwrap();
        let call = lines.iter().position(|l| l.contains("read_file")).unwrap();
        assert!(question < call, "precondition: the parent is written first");
        let mut swapped = lines.clone();
        swapped.swap(question, call);
        let bad = join_lines(&swapped, &[]);
        let err = import_session(
            &bad,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap_err();
        assert!(matches!(err, ImportError::Invalid(_)), "{err}");
        assert!(
            err.to_string().contains("follows its parent"),
            "the error names the rule: {err}"
        );
        assert!(
            !dir.path().join("store").exists(),
            "nothing is published on failure"
        );
    }

    #[test]
    fn import_rejects_contradictory_usage() {
        let dir = tempfile::tempdir().unwrap();
        let (_, lines) = archive(dir.path());
        let usage_index = lines
            .iter()
            .position(|l| l.contains("\"type\":\"Usage\""))
            .expect("the archive carries usage");
        let mut row: serde_json::Value = serde_json::from_str(&lines[usage_index]).unwrap();
        // Same request_id, a different charge: the ledger refuses to replay it.
        row["cost_usd"] = serde_json::json!(9.5);
        let mut contradictory = lines.clone();
        contradictory.push(row.to_string());
        let bad = join_lines(&contradictory, &[]);
        let err = import_session(
            &bad,
            &dir.path().join("project-b"),
            &dir.path().join("store"),
        )
        .unwrap_err();
        assert!(matches!(err, ImportError::Invalid(_)), "{err}");
        assert!(
            err.to_string().contains("usage"),
            "the error says it is the usage: {err}"
        );
        assert!(
            !dir.path().join("store").exists(),
            "nothing is published on failure"
        );
    }

    // ── export ────────────────────────────────────────────────────────────

    /// A persisted session with a trunk, a named detour branch, a tool
    /// pair, a resolution change and usage: the same shape as `archive`,
    /// but the session is kept open so export can be pointed at it.
    fn live_session(dir: &Path) -> Cursor {
        let path = dir.join("live.jsonl");
        let header = serde_json::json!({
            "type": "Header", "version": SESSION_FORMAT_VERSION, "id": "liveface",
            "cwd": "/project-a", "created_at_secs": 1_700_000_000, "parent_session": null
        });
        std::fs::write(
            &path,
            format!(
                "{header}
"
            ),
        )
        .unwrap();
        let mut session = open_session(&path).unwrap();
        session.append_user_message("question from A");
        let call = ChatMessage::Assistant {
            content: vec![],
            tool_calls: vec![ModelToolCall {
                id: ToolCallId::new("call_1".to_owned()),
                call_type: "function".into(),
                function: crate::message::ToolCallFunction {
                    name: "read_file".into(),
                    arguments: "{}".into(),
                },
            }],
            finish_reason: None,
        };
        let call_id = session.append_assistant_message(call);
        let result = ChatMessage::Tool {
            tool_call_id: ToolCallId::new("call_1".to_owned()),
            content: vec![crate::message::ContentBlock::Text {
                text: "file contents".into(),
            }],
        };
        let result_id = session.append_assistant_message(result);
        let mut forked = session.fork().unwrap();
        forked.branch_to(&call_id).unwrap();
        forked.append_user_message("a different direction");
        forked
            .name_cursor(&forked.cursor_id().to_string(), "detour")
            .unwrap();
        forked
            .set_resolution(
                &result_id,
                crate::EntryResolution::Summarized {
                    summary: "read a file".into(),
                },
            )
            .unwrap();
        forked.append_assistant_message(ChatMessage::assistant_text("answer on the detour"));
        session.append_assistant_message(ChatMessage::assistant_text("answer on the trunk"));
        // No usage row and deliberately NOT flushed: usage has its own test
        // below, and entries auto-flush on append anyway - so what the
        // whole-file test pins is "every branch, in order".
        session
    }

    #[test]
    fn export_is_the_whole_file_every_branch_in_native_order() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = live_session(dir.path());
        let jsonl = export_session(&mut session).unwrap();

        // What the file holds after the export's own flush - the fixture
        // never flushed, so this also proves export did.
        let on_disk = std::fs::read_to_string(session.save_path().unwrap()).unwrap();
        assert_eq!(jsonl, on_disk, "the export IS the file, after the flush");

        let lines: Vec<&str> = jsonl.lines().collect();
        let v: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(v["type"], "Header");
        assert_eq!(v["id"], "liveface");
        let entries = lines
            .iter()
            .filter(|l| l.contains("\"type\":\"Entry\""))
            .count();
        // Six messages (user, call, result on the shared path; one user and
        // one answer on each of trunk and detour) plus the LeafMoved the
        // branch wrote: tree records travel too, not only the active path.
        assert_eq!(
            entries, 7,
            "every branch's entries, not the active path only: {jsonl}"
        );
        assert!(jsonl.contains("answer on the trunk"), "{jsonl}");
        assert!(jsonl.contains("answer on the detour"), "{jsonl}");
        assert!(
            jsonl.contains("\"detour\""),
            "the branch's name travels: {jsonl}"
        );
        assert!(
            jsonl.contains("\"Summarized\""),
            "the resolution change travels: {jsonl}"
        );
    }

    /// Entries auto-flush on append, so they are a weak witness for "export
    /// flushes first". Usage rows do NOT auto-flush: `accumulate_usage`
    /// appends to the in-memory ledger and nothing else. An export that
    /// skipped the flush would lose the last turn's accounting.
    #[test]
    fn export_flushes_the_usage_rows_nothing_else_would_have_written() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = live_session(dir.path());
        session.flush().unwrap();
        let path = session.save_path().unwrap();
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(
            !before.contains("\"type\":\"Usage\""),
            "precondition: no usage row on disk yet: {before}"
        );
        session.accumulate_usage(&rho_ai::StreamUsage::new(7, 3).with_cost(0.07));
        let still = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            still, before,
            "precondition: accumulate_usage does not flush"
        );

        let jsonl = export_session(&mut session).unwrap();
        assert!(
            jsonl.contains("\"type\":\"Usage\""),
            "the usage row is in the export: {jsonl}"
        );
        assert!(
            jsonl.contains("\"input_tokens\":7"),
            "the row that was only in memory: {jsonl}"
        );
    }

    #[test]
    fn export_leaves_the_session_file_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = live_session(dir.path());
        session.flush().unwrap();
        let path = session.save_path().unwrap();
        let before = std::fs::read(&path).unwrap();
        let modified_before = std::fs::metadata(&path).unwrap().modified().unwrap();
        let _ = export_session(&mut session).unwrap();
        let after = std::fs::read(&path).unwrap();
        assert_eq!(before, after, "byte for byte");
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified_before,
            "an export of a flushed session writes nothing"
        );
    }

    #[test]
    fn export_refuses_an_ephemeral_session() {
        let session = Cursor::in_memory("m", None, vec![], "/nowhere");
        let err = export_session(&mut { session }).unwrap_err();
        assert_eq!(err, ExportError::Ephemeral, "{err}");
    }

    #[test]
    fn export_refuses_a_torn_last_record_by_its_number() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = live_session(dir.path());
        session.flush().unwrap();
        let path = session.save_path().unwrap();
        // Simulate a crash mid-write: half a JSON line at the tail.
        let mut text = std::fs::read_to_string(&path).unwrap();
        let lines_before = text.lines().count();
        text.push_str("{\"type\":\"Entry\",\"id\":\"abc");
        std::fs::write(&path, &text).unwrap();
        let err = export_session(&mut session).unwrap_err();
        assert_eq!(
            err,
            ExportError::Torn {
                record: lines_before as u64 + 1
            },
            "names the record: {err}"
        );
    }

    #[test]
    fn export_refuses_a_file_past_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = live_session(dir.path());
        session.flush().unwrap();
        let path = session.save_path().unwrap();
        // Pad with valid (unknown-kind) lines the parser will refuse
        // before the size check matters? No: pad past the limit with
        // whitespace inside a valid record so the size check fires first.
        let mut text = std::fs::read_to_string(&path).unwrap();
        let pad = MAX_EXPORT_BYTES + 1 - text.len();
        text.push_str(&" ".repeat(pad));
        std::fs::write(&path, &text).unwrap();
        let err = export_session(&mut session).unwrap_err();
        assert!(
            matches!(
                err,
                ExportError::TooLarge {
                    limit: MAX_EXPORT_BYTES,
                    ..
                }
            ),
            "{err}"
        );
    }
}
