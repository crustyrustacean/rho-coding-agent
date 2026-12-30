//! Adapt discovered tools to the kernel without exposing MCP types to it.
use crate::{
    Descriptor, Server, configured_servers,
    discovery::{Client, connect},
};
use rho_core::{
    ApprovalAction, ApprovalConfig, CancellationToken, Tool, ToolName, ToolOutcome, ToolRegistry,
    ToolResult, ToolRisk,
};
use rmcp::model::CallToolRequestParams;
use serde_json::Value;
use std::{sync::Arc, time::Duration};

/// Connect concurrently, then install in configuration order. Failure is local to a server.
pub async fn register_configured(registry: &mut ToolRegistry, approval: &ApprovalConfig) {
    let Ok(servers) = configured_servers() else {
        tracing::warn!("MCP disabled: unreadable or invalid user configuration");
        return;
    };
    let mut tasks = Vec::new();
    for mut server in servers {
        server.allowed.retain(|name| {
            approval
                .per_tool
                .get(&format!("mcp_{}__{name}", server.name))
                != Some(&ApprovalAction::Deny)
        });
        if !server.allowed.is_empty() {
            tasks.push(tokio::spawn(async move { prepare(&server).await }));
        }
    }
    for task in tasks {
        if let Ok(tools) = task.await {
            install(registry, tools);
        } else {
            tracing::warn!("MCP discovery task failed");
        }
    }
}

/// Ignore failed servers and never log transport errors containing URLs.
pub(crate) async fn prepare(server: &Server) -> Vec<Box<dyn Tool>> {
    let (client, descriptors) = match connect(server).await {
        Ok(result) => result,
        Err(err) => {
            tracing::warn!(server = server.name(), %err, "MCP server unavailable");
            return vec![];
        }
    };
    let client = Arc::new(client);
    descriptors
        .into_iter()
        .map(|descriptor| {
            Box::new(RemoteTool {
                client: client.clone(),
                descriptor,
            }) as Box<dyn Tool>
        })
        .collect()
}

/// Reject the entire namespace before mutating the registry on a collision.
pub(crate) fn install(registry: &mut ToolRegistry, tools: Vec<Box<dyn Tool>>) {
    if tools
        .iter()
        .any(|t| registry.get_by_name(&t.name()).is_some())
    {
        tracing::warn!("MCP tool collision; skipping server");
        return;
    }
    for tool in tools {
        registry.register(tool);
    }
}

/// The registry owns the connection through its tools.
struct RemoteTool {
    /// Live session shared across calls.
    client: Arc<Client>,
    /// Validated name and model-facing schema.
    descriptor: Descriptor,
}

#[async_trait::async_trait]
impl Tool for RemoteTool {
    fn name(&self) -> ToolName {
        ToolName::new(self.descriptor.alias.clone())
    }
    fn description(&self) -> &str {
        &self.descriptor.description
    }
    fn parameters_schema(&self) -> Value {
        self.descriptor.schema.clone()
    }
    fn risk(&self) -> ToolRisk {
        ToolRisk::Network
    }
    fn always_confirm(&self) -> bool {
        true
    }
    async fn execute(
        &self,
        arguments: Value,
        cancel: CancellationToken,
    ) -> rho_core::Result<ToolOutcome> {
        if cancel.is_cancelled() {
            return Ok(ToolOutcome::Immediate(ToolResult::error(
                "MCP call cancelled before dispatch",
            )));
        }
        let result = tokio::select! {
            biased;
            () = cancel.cancelled() => ToolResult::error("MCP call cancelled; remote outcome unknown"),
            response = tokio::time::timeout(Duration::from_secs(30), self.call(arguments)) =>
                response.unwrap_or_else(|_| ToolResult::error("MCP call timed out; remote outcome unknown")),
        };
        Ok(ToolOutcome::Immediate(result))
    }
}

impl RemoteTool {
    /// Do not retry: cancellation and timeouts cannot prove the remote operation stopped.
    async fn call(&self, arguments: Value) -> ToolResult {
        let Value::Object(args) = arguments else {
            return ToolResult::error("Expected MCP argument object");
        };
        let request =
            CallToolRequestParams::new(self.descriptor.remote_name.clone()).with_arguments(args);
        let Ok(result) = self.client.call_tool(request).await else {
            return ToolResult::error("MCP request failed; remote outcome unknown");
        };
        if result.is_error == Some(true) {
            return ToolResult::error("Remote MCP tool returned an error");
        }
        let mut output = String::new();
        for block in result.content {
            let Some(text) = block.as_text() else {
                return ToolResult::error("Unsupported non-text MCP result");
            };
            if output.len() + text.text.len() + usize::from(!output.is_empty()) > 65_536 {
                return ToolResult::error("MCP text exceeds 64 KiB; narrow the request");
            }
            if !output.is_empty() {
                output.push('\n');
            }
            output.push_str(&text.text);
        }
        if output.is_empty() {
            return ToolResult::error("MCP tool returned no text");
        }
        ToolResult::success(output)
    }
}
