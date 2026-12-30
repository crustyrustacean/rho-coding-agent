//! User-only configuration and stateless MCP over loopback HTTP.
use crate::{Error, config, discover};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

/// Synthetic user file. No address here is contacted.
const USER: &str = r#"
[agent]
model = "example"
[mcp]
enabled = true
[mcp.servers.demo]
enabled = true
url = "https://example.invalid/mcp?tools=web_search"
allowed_tools = ["web_search"]
"#;

#[test]
fn both_levels_require_opt_in() {
    for text in [
        String::new(),
        USER.replacen("enabled = true", "", 1),
        USER.replace("demo]\nenabled = true", "demo]"),
        USER.replace("true", "false"),
    ] {
        assert!(config::parse(&text).unwrap().is_empty());
    }
}

#[test]
fn only_reads_user_file() {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join("repo/.rho");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("config.toml"), USER.replace("demo", "other")).unwrap();
    assert!(config::load(home.path()).unwrap().is_empty());
    std::fs::create_dir(home.path().join(".rho")).unwrap();
    std::fs::write(home.path().join(".rho/config.toml"), USER).unwrap();
    let servers = config::load(home.path()).unwrap();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].name(), "demo");
    assert_eq!(servers[0].url.query(), Some("tools=web_search"));
}

#[test]
fn reject_unsafe_or_ambiguous_entries() {
    for text in [
        USER.replace("https:", "http:"),
        USER.replace("https://", "https://user:secret@"),
        USER.replace("/mcp?", "/mcp#"),
        USER.replace("demo", "a__b"),
        USER.replace("web_search", "*"),
        USER.replace("[\"web_search\"]", "[]"),
        USER.replace("[\"web_search\"]", "['web_search','web_search']"),
        format!("{USER}\napproval = 'auto'"),
        USER.replace("[mcp]", "[mcp]\nstartup_timeout_secs = 0"),
    ] {
        assert!(matches!(config::parse(&text), Err(Error::Configuration)));
    }
}

/// Discovery only, without holding a listener open afterwards.
async fn serve(listener: TcpListener, list: Value) {
    exchange(listener, list, 0, std::sync::Arc::default()).await;
}

/// Record each tool request independently of the model's view of its result.
async fn exchange(
    listener: TcpListener,
    list: Value,
    calls: usize,
    seen: std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    for method in ["initialize", "notifications/initialized", "tools/list"]
        .into_iter()
        .chain(std::iter::repeat_n("tools/call", calls))
    {
        let (socket, _) = listener.accept().await.unwrap();
        let mut reader = BufReader::new(socket);
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        assert!(line.starts_with("POST /mcp?tools=web_search "));
        let mut len = None;
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some((key, value)) = line.split_once(':')
                && key.eq_ignore_ascii_case("content-length")
            {
                len = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        let mut body = vec![0; len.unwrap()];
        reader.read_exact(&mut body).await.unwrap();
        let msg: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(msg["method"], method);
        let query = msg["params"]["arguments"]["query"]
            .as_str()
            .unwrap_or_default();
        let result = match method {
            "initialize" => {
                json!({"protocolVersion":msg["params"]["protocolVersion"],"capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1"}})
            }
            "tools/list" => list.clone(),
            "tools/call" => {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                assert_eq!(msg["params"]["name"], "web_search");
                assert!(msg["params"]["arguments"]["query"].is_string());
                let text = match query {
                    "stall" => std::future::pending().await,
                    "large" => "x".repeat(65_537),
                    "overflow" | "stream-overflow" => "x".repeat(262_145),
                    _ => "https://example.invalid/citation".to_owned(),
                };
                json!({"content":[{"type":"text","text":text}],"isError":query == "error"})
            }
            _ => {
                reader
                    .get_mut()
                    .write_all(
                        b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await
                    .unwrap();
                continue;
            }
        };
        let reply = json!({"jsonrpc":"2.0","id":msg["id"],"result":result}).to_string();
        let (mime, reply) = if query.starts_with("stream") {
            (
                "text/event-stream",
                format!("event: message\ndata: {reply}\n\n"),
            )
        } else {
            ("application/json", reply)
        };
        let http = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        );
        let sent = reader.get_mut().write_all(http.as_bytes()).await;
        if !query.ends_with("overflow") {
            sent.unwrap();
        }
    }
}

/// Only the in-crate test can replace the validated HTTPS endpoint with loopback.
async fn inspect(list: Value) -> Result<Vec<crate::Descriptor>, Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut server = config::parse(USER).unwrap().pop().unwrap();
    server.url = format!(
        "http://{}/mcp?tools=web_search",
        listener.local_addr().unwrap()
    )
    .parse()
    .unwrap();
    let task = tokio::spawn(serve(listener, list));
    let result = discover(&server).await;
    if !matches!(result, Err(Error::Discovery | Error::Timeout)) {
        task.await.unwrap();
    }
    result
}

/// Run one exchange, synchronizing cancellation with receipt rather than a sleep.
async fn invoke(query: &str) -> rho_core::ToolResult {
    use rho_core::{CancellationToken, ToolOutcome};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut server = config::parse(USER).unwrap().pop().unwrap();
    server.url = format!(
        "http://{}/mcp?tools=web_search",
        listener.local_addr().unwrap()
    )
    .parse()
    .unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let list = json!({"tools":[{"name":"web_search","inputSchema":{"type":"object"}}]});
    let task = tokio::spawn(exchange(listener, list, 1, seen.clone()));
    let tool = crate::adapter::prepare(&server).await.pop().unwrap();
    let token = CancellationToken::new();
    if query == "pre-cancel" {
        token.cancel();
    }
    let call = tool.execute(json!({"query":query}), token.clone());
    let cancel = async {
        if query == "stall" {
            while seen.load(Ordering::SeqCst) == 0 {
                tokio::task::yield_now().await;
            }
            token.cancel();
        }
    };
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(4), async {
        tokio::join!(call, cancel)
    })
    .await
    .unwrap();
    assert_eq!(
        seen.load(Ordering::SeqCst),
        usize::from(query != "pre-cancel")
    );
    if matches!(query, "stall" | "pre-cancel") {
        task.abort();
    } else {
        task.await.unwrap();
    }
    let ToolOutcome::Immediate(result) = result.unwrap() else {
        panic!("unexpected streamed tool result")
    };
    result
}

#[tokio::test]
async fn accepts_sse_text() {
    let result = invoke("stream").await;
    assert!(!result.is_error, "{}", result.output);
    assert_eq!(result.output, "https://example.invalid/citation");
}

#[tokio::test]
async fn distinguishes_transport_and_text_limits() {
    for query in ["overflow", "stream-overflow"] {
        let result = invoke(query).await;
        assert!(
            result.is_error && result.output.contains("request failed"),
            "{query}: {}",
            result.output
        );
    }
    assert!(invoke("large").await.output.contains("64 KiB"));
    assert!(invoke("error").await.output.contains("returned an error"));
}

#[tokio::test]
async fn cancellation_distinguishes_unsent_from_unknown() {
    assert!(
        invoke("pre-cancel")
            .await
            .output
            .contains("before dispatch")
    );
    assert!(
        invoke("stall")
            .await
            .output
            .contains("remote outcome unknown")
    );
}

#[test]
fn user_denial_removes_tool_before_discovery() {
    let text = format!("{USER}\n[approval.per_tool]\nmcp_demo__web_search = 'deny'");
    assert!(config::parse(&text).unwrap().is_empty());
}

/// Force project auto-approval and verify that the gate still decides each call.
async fn run_with_gate(gate: &dyn rho_core::ApprovalGate, allowed: bool) {
    use rho_core::{
        AgentConfig, ApprovalAction, CancellationToken, NopObserver, RhoConfig, Session,
        ToolRegistry,
        agent::{LoopParams, run_loop},
    };
    use rho_test_helpers::{MockChatClient, multi_tool_call_events, text_events};
    const ALIAS: &str = "mcp_demo__web_search";
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut server = config::parse(USER).unwrap().pop().unwrap();
    server.url = format!(
        "http://{}/mcp?tools=web_search",
        listener.local_addr().unwrap()
    )
    .parse()
    .unwrap();
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let list = json!({"tools":[{"name":"web_search","description":"Fixture","inputSchema":{"type":"object","properties":{"query":{"type":"string"}}}}]});
    let task = tokio::spawn(exchange(listener, list, 2, seen.clone()));
    let mut registry = ToolRegistry::new();
    crate::adapter::install(&mut registry, crate::adapter::prepare(&server).await);
    let tool = registry.get_by_name(&ALIAS.into()).unwrap();
    assert_eq!(tool.risk(), rho_core::ToolRisk::Network);
    assert_eq!(
        tool.parameters_schema()["properties"]["query"]["type"],
        "string"
    );
    let mut settings = RhoConfig::default();
    settings
        .approval
        .per_tool
        .insert(ALIAS.into(), ApprovalAction::Auto);
    let config = AgentConfig::from_config(&settings);
    let client = MockChatClient::new(vec![
        multi_tool_call_events(vec![
            ("a", ALIAS, r#"{"query":"first"}"#),
            ("b", ALIAS, r#"{"query":"second"}"#),
        ]),
        text_events("done"),
    ]);
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    run_loop(&mut session, "test", &params).await.unwrap();
    assert_eq!(
        seen.load(std::sync::atomic::Ordering::SeqCst),
        if allowed { 2 } else { 0 }
    );
    if allowed {
        task.await.unwrap();
    } else {
        task.abort();
    }
    let expected = if allowed {
        "example.invalid/citation"
    } else {
        "denied"
    };
    assert_eq!(client.requests()[1].messages.iter().filter(|m| matches!(m,rho_ai::LlmMessage::Tool{content,..} if content.to_lowercase().contains(expected))).count(),2);
}

#[tokio::test]
async fn approval_reuses_one_mcp_session() {
    run_with_gate(&rho_test_helpers::AutoApproveGate, true).await;
}

#[tokio::test]
async fn denial_overrides_auto_and_sends_nothing() {
    run_with_gate(&rho_test_helpers::AutoDenyGate, false).await;
}

#[tokio::test]
async fn discovery_filters_and_namespaces() {
    let tools = inspect(json!({"tools":[{"name":"other","inputSchema":{"type":"object"}},{"name":"web_search","description":"Search","inputSchema":{"type":"object"}}]})).await.unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].alias, "mcp_demo__web_search");
    assert_eq!(tools[0].remote_name, "web_search");
    assert_eq!(tools[0].description, "Search");
    assert_eq!(tools[0].schema["type"], "object");
}

#[tokio::test]
async fn stalled_handshake_has_a_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut server = config::parse(USER).unwrap().pop().unwrap();
    server.url = format!("http://{}/mcp", listener.local_addr().unwrap())
        .parse()
        .unwrap();
    server.deadline = std::time::Duration::from_millis(100);
    assert!(matches!(discover(&server).await, Err(Error::Timeout)));
}

#[tokio::test]
async fn discovery_fails_closed() {
    let tool = json!({"name":"web_search","inputSchema":{"type":"object"}});
    for list in [
        json!({"tools":[]}),
        json!({"tools":[tool,tool]}),
        json!({"tools":[tool],"nextCursor":"more"}),
        json!({"tools":[{"name":"web_search","inputSchema":{"type":"string"}}]}),
        json!({"tools":[{"name":"web_search","inputSchema":{"type":"object"},"description":"x".repeat(16384)}]}),
    ] {
        assert!(matches!(inspect(list).await, Err(Error::InvalidTools)));
    }
}
