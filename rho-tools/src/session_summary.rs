//! Bounded recovery view of the executing branch, independent of persistence.

use crate::error::ToolError;
use async_trait::async_trait;
use rho_core::session::tree::HistoryEntry;
use rho_core::tool::{Tool, ToolContext, ToolOutcome, ToolResult};
use rho_core::{CancellationToken, ChatMessage, ContentBlock, ToolName, ToolRisk};

/// Count conversational messages, not physical log records.
const MAX_SUMMARIES: usize = 50;
/// Keep individual previews short, even for large tool results.
const MAX_LINE_CHARS: usize = 200;

/// Stateless: the registry supplies the active branch at execution time.
pub struct SessionSummary;

#[async_trait]
impl Tool for SessionSummary {
    fn name(&self) -> ToolName {
        "session_summary".into()
    }

    fn description(&self) -> &str {
        "Recover the active branch name and ID and up to 50 recent messages in chronological order, with one-line previews of messages, tool calls and results."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({"type": "object", "properties": {}})
    }

    fn risk(&self) -> ToolRisk {
        ToolRisk::Read
    }

    async fn execute(
        &self,
        _arguments: serde_json::Value,
        _cancel: CancellationToken,
    ) -> rho_core::Result<ToolOutcome> {
        Err(ToolError::Internal {
            message: "session_summary requires an active session".into(),
        }
        .into())
    }

    async fn execute_with_context(
        &self,
        _arguments: serde_json::Value,
        _cancel: CancellationToken,
        context: ToolContext<'_>,
    ) -> rho_core::Result<ToolOutcome> {
        let (id, name) = context.branch();
        let name = preview(name.as_deref().unwrap_or("(unnamed)").chars());
        let output = format!("Branch: {name} ({id})\n{}", summarize(context.history()));
        Ok(ToolOutcome::Immediate(ToolResult::success(output)))
    }
}

/// Materialise previews only, reversing the bounded tail for reading order.
fn summarize(history: impl Iterator<Item = HistoryEntry>) -> String {
    let mut lines: Vec<_> = history.take(MAX_SUMMARIES).map(summary_line).collect();
    if lines.is_empty() {
        return "No conversational messages.".into();
    }
    lines.reverse();
    lines.join("\n")
}

/// Preserve stable IDs and distinguish engine recovery from operator input.
fn summary_line(entry: HistoryEntry) -> String {
    let (role, content) = match entry.message {
        ChatMessage::User { content } if entry.agent_recovery => ("agent recovery", content),
        ChatMessage::User { content } => ("user", content),
        ChatMessage::Assistant { tool_calls, .. } if !tool_calls.is_empty() => {
            let names = tool_calls.iter().map(|call| &*call.function.name);
            let names = names.collect::<Vec<_>>().join(", ");
            return preview(format!("{} [assistant] tool_calls: {names}", entry.id).chars());
        }
        ChatMessage::Assistant { content, .. } => ("assistant", content),
        ChatMessage::Tool {
            tool_call_id,
            content,
        } => {
            let prefix = format!("{} [tool:{tool_call_id}] ", entry.id);
            return message_preview(&prefix, &content);
        }
        ChatMessage::System { .. } => unreachable!("history excludes system messages"),
    };
    message_preview(&format!("{} [{role}] ", entry.id), &content)
}

/// Include a bounded preview of the original message blocks.
fn message_preview(prefix: &str, content: &[ContentBlock]) -> String {
    let text = content
        .iter()
        .flat_map(|ContentBlock::Text { text }| text.chars());
    preview(prefix.chars().chain(text))
}

/// Truncate on character boundaries without scanning the rest of a long message.
fn preview(mut chars: impl Iterator<Item = char>) -> String {
    let mut line: String = chars
        .by_ref()
        .take(MAX_LINE_CHARS)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    if chars.next().is_some() {
        line.pop();
        line.push('…');
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use rho_core::Session;

    #[test]
    fn summary_uses_recent_messages_in_order_without_system_text() {
        let mut session = Session::in_memory("test", Some("private"), vec![], ".");
        assert_eq!(
            summarize(session.history_newest_first()),
            "No conversational messages."
        );
        for i in 0..=MAX_SUMMARIES {
            session.append_user_message(&format!("message {i}"));
        }
        let summary = summarize(session.history_newest_first());
        assert_eq!(summary.lines().count(), MAX_SUMMARIES);
        assert!(summary.lines().next().unwrap().ends_with("message 1"));
        assert!(summary.ends_with("message 50"));
        assert!(!summary.contains("private"));
    }

    #[test]
    fn preview_keeps_one_unicode_line() {
        let text = format!("a\nb{}", "茶".repeat(MAX_LINE_CHARS));
        let line = preview(text.chars());
        assert_eq!(line.chars().count(), MAX_LINE_CHARS);
        assert!(line.starts_with("a b茶"));
        assert!(line.ends_with('…'));
    }

    #[tokio::test]
    async fn standalone_execution_requires_a_session() {
        let result = SessionSummary
            .execute(serde_json::Value::Null, CancellationToken::new())
            .await;
        assert!(result.is_err());
    }
}
