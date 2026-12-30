//! Loopback-only SDK probe, not a production MCP host.
use rmcp::{ServiceExt, model::CallToolRequestParams, transport::StreamableHttpClientTransport};
use serde_json::json;
use std::{error::Error, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[tokio::main]
async fn main() -> Result<()> {
    let port: u16 = std::env::args()
        .nth(1)
        .ok_or("expected fixture port")?
        .parse()?;
    tokio::time::timeout(Duration::from_secs(8), run(port)).await?
}

async fn run(port: u16) -> Result<()> {
    let url = format!("http://127.0.0.1:{port}/mcp?tools=web_search");
    let http = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let transport = StreamableHttpClientTransport::with_client(
        http,
        rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig::with_uri(url),
    );
    let client = ().serve(transport).await?;
    let tools = client.list_tools(None).await?;
    let mut selected = tools.tools.iter().filter(|tool| tool.name == "web_search");
    let search = selected.next().ok_or("missing search tool")?;
    if selected.next().is_some() || tools.next_cursor.is_some() {
        return Err("ambiguous or incomplete discovery".into());
    }
    let schema_bytes = serde_json::to_vec(search)?.len();
    let args = json!({"objective":"Find the fixture document", "search_queries":["offline fixture document"]});
    let result = client
        .call_tool(
            CallToolRequestParams::new("web_search")
                .with_arguments(args.as_object().unwrap().clone()),
        )
        .await?;
    if result.is_error == Some(true)
        || !result.content.iter().any(|item| {
            item.as_text()
                .is_some_and(|text| text.text == "https://example.invalid/source")
        })
    {
        return Err("expected a successful fixture citation".into());
    }
    client.cancel().await?;
    println!("web_search descriptor: {schema_bytes} bytes; fixture citation verified");
    Ok(())
}
