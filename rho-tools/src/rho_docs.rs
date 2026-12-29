//! Read-only access to the manual shipped with this build, independent of the project.

use async_trait::async_trait;
use rho_core::tool::{Tool, ToolOutcome, ToolResult};
use rho_core::{CancellationToken, ToolName, ToolRisk};
use serde_json::{Value, json};

/// Navigation and chapter IDs come from the same source as the website.
const INDEX: &str = include_str!("../../docs/src/SUMMARY.md");
/// Generated from the chapter links at build time. No runtime filesystem lookups.
const CHAPTERS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/chapters.rs"));

/// The bundled rho operating manual.
pub struct RhoDocs;

#[async_trait]
impl Tool for RhoDocs {
    fn name(&self) -> ToolName {
        "rho_docs".into()
    }

    fn description(&self) -> &str {
        "Read the running rho build's offline manual. Omit chapter for the index, or pass a chapter ID from the index for its full Markdown. Not live session state."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"chapter": {
                "type": "string",
                "description": "Index link, e.g. configuration.md or core-concepts/sessions.md"
            }},
            "additionalProperties": false
        })
    }

    fn risk(&self) -> ToolRisk {
        ToolRisk::Read
    }

    async fn execute(
        &self,
        arguments: Value,
        cancel: CancellationToken,
    ) -> rho_core::Result<ToolOutcome> {
        let result = if cancel.is_cancelled() {
            ToolResult::error("cancelled")
        } else {
            lookup(&arguments)
        };
        Ok(ToolOutcome::Immediate(result))
    }
}

/// Accept only exact chapter IDs, with or without the index's `./` prefix.
fn lookup(arguments: &Value) -> ToolResult {
    let Some(args) = arguments.as_object() else {
        return ToolResult::error("Expected an object. Use {} for the rho_docs index.");
    };
    if args.keys().any(|key| key != "chapter") {
        return ToolResult::error("Only chapter is supported. Use {} for the rho_docs index.");
    }
    let (id, text) = match args.get("chapter") {
        None => ("SUMMARY.md", INDEX),
        Some(Value::String(path)) => {
            let id = path.strip_prefix("./").unwrap_or(path);
            let Some(&entry) = CHAPTERS.iter().find(|(name, _)| *name == id) else {
                return ToolResult::error("Unknown chapter. Call rho_docs with {} for valid IDs.");
            };
            entry
        }
        Some(_) => return ToolResult::error("Expected a chapter string or {} for the index."),
    };
    ToolResult::success(format!(
        "rho {} — {id}\n\n{text}",
        env!("CARGO_PKG_VERSION")
    ))
}
