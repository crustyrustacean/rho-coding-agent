//! Live status from the executing turn, never inferred from configuration.

use async_trait::async_trait;
use rho_core::tool::{Tool, ToolContext, ToolOutcome, ToolResult};
use rho_core::{CancellationToken, ToolName, ToolRisk};
use serde_json::{Value, json};

/// Read the selected identity and resolved session budget without exposing the cursor.
pub struct RhoStatus;

#[async_trait]
impl Tool for RhoStatus {
    fn name(&self) -> ToolName {
        "rho_status".into()
    }

    fn description(&self) -> &str {
        "Read rho's current provider/model selection, resolved context window, completion reserve, prompt budget and estimated usage. Not provider routing or billing."
    }

    fn parameters_schema(&self) -> Value {
        json!({"type":"object", "properties":{}, "additionalProperties":false})
    }

    fn risk(&self) -> ToolRisk {
        ToolRisk::Read
    }

    async fn execute(&self, _: Value, _: CancellationToken) -> rho_core::Result<ToolOutcome> {
        Ok(ToolOutcome::Immediate(ToolResult::error(
            "rho_status requires an active session",
        )))
    }

    async fn execute_with_context(
        &self,
        arguments: Value,
        cancel: CancellationToken,
        context: ToolContext<'_>,
    ) -> rho_core::Result<ToolOutcome> {
        let result = if cancel.is_cancelled() {
            ToolResult::error("cancelled")
        } else if arguments != json!({}) {
            ToolResult::error("rho_status takes no arguments. Use {}.")
        } else {
            let stats = context.context_stats();
            ToolResult::success(
                json!({
                    "rho_version": env!("CARGO_PKG_VERSION"),
                    "selection": context.selection(),
                    "context_window": stats.context_window,
                    "completion_reserve": stats.completion_reserve,
                    "prompt_budget": stats.prompt_budget(),
                    "estimated_used": stats.estimated_used,
                    "estimated_remaining": stats.estimated_remaining(),
                    "estimated_prompt_utilization_percent": stats.utilization_percent(),
                })
                .to_string(),
            )
        };
        Ok(ToolOutcome::Immediate(result))
    }
}
