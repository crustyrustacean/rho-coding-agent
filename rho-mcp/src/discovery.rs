//! Capability inspection and managed connection establishment.
use crate::{Error, Server};
use rmcp::{
    ServiceExt,
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::Value;
use std::collections::BTreeMap;

/// Selected remote metadata. Treat descriptions and schemas as untrusted data.
#[derive(Debug)]
pub struct Descriptor {
    /// Local model-facing candidate name, not yet registered.
    pub alias: String,
    /// Original name for a future call.
    pub remote_name: String,
    /// Remote description.
    pub description: String,
    /// Remote input schema.
    pub schema: Value,
}

/// Inspect a single server within its configured deadline. Drop the client on timeout.
/// The size check limits retained schemas, not transport buffering.
///
/// # Errors
/// Returns an error on timeout, protocol failure or incomplete/ambiguous discovery.
pub async fn discover(server: &Server) -> Result<Vec<Descriptor>, Error> {
    let (_, descriptors) = connect(server).await?;
    Ok(descriptors)
}

/// Running service is owned by the registered tools and cancelled on final drop.
pub(crate) type Client = rmcp::service::RunningService<rmcp::RoleClient, ()>;

/// Share one deadline across handshake and discovery.
pub(crate) async fn connect(server: &Server) -> Result<(Client, Vec<Descriptor>), Error> {
    tokio::time::timeout(server.deadline, inspect(server))
        .await
        .map_err(|_| Error::Timeout)?
}

/// Never forward requests through an ambient proxy or follow redirects.
async fn inspect(server: &Server) -> Result<(Client, Vec<Descriptor>), Error> {
    let http = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| Error::Discovery)?;
    // Bound individual responses before decoding. An expired session must not
    // transparently replay an already approved (potentially billable) request.
    let config = StreamableHttpClientTransportConfig::with_uri(server.url.as_str().to_owned())
        .max_json_response_size(256 * 1024)
        .max_sse_event_size(256 * 1024)
        .max_error_response_size(4096)
        .reinit_on_expired_session(false);
    let transport = StreamableHttpClientTransport::with_client(http, config);
    let client = ().serve(transport).await.map_err(|_| Error::Discovery)?;
    let list = client
        .list_tools(None)
        .await
        .map_err(|_| Error::Discovery)?;
    if list.next_cursor.is_some() {
        return Err(Error::InvalidTools);
    }
    Ok((client, select(server, list.tools)?))
}

/// Fail closed on truncated pages, duplicate selections and oversized descriptors.
fn select(server: &Server, tools: Vec<rmcp::model::Tool>) -> Result<Vec<Descriptor>, Error> {
    let mut selected = BTreeMap::new();
    for tool in tools {
        let name = tool.name.as_ref();
        if !server.allowed.contains(name) {
            continue;
        }
        if selected.contains_key(name)
            || tool.input_schema.get("type").and_then(Value::as_str) != Some("object")
            || serde_json::to_vec(&tool)
                .map_err(|_| Error::InvalidTools)?
                .len()
                > 16_384
        {
            return Err(Error::InvalidTools);
        }
        selected.insert(
            name.to_owned(),
            Descriptor {
                alias: format!("mcp_{}__{name}", server.name),
                remote_name: name.to_owned(),
                description: tool.description.unwrap_or_default().into_owned(),
                schema: Value::Object((*tool.input_schema).clone()),
            },
        );
    }
    if selected.len() != server.allowed.len() {
        return Err(Error::InvalidTools);
    }
    Ok(selected.into_values().collect())
}
