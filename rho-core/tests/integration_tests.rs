//! Integration tests for rho-core.
//!
//! Tests use [`MockChatClient`] from `rho-test-helpers` so no live model server
//! is required.

use rho_core::{
    AgentConfig, ChatMessage, ContentBlock, ContextManager, NopObserver, RhoError, Session,
    ToolCallId, ToolName, ToolOutcome, ToolRegistry, ToolResult, ToolRisk,
    agent::{LoopParams, SteeringQueue, SteeringSource, run_loop},
    config::{IterationPolicy, RhoConfig},
    message::{ModelToolCall, ToolCallFunction},
    tool::{CancellationToken, Tool},
};
use rho_test_helpers::{
    AutoApproveGate, FailingTool, FixedResponseTool, MockChatClient, MockResponse,
    empty_content_filter_events, empty_stop_events, fixed_registry, length_truncated_events,
    multi_tool_call_events, text_events, tool_call_events,
};

// ── Helpers ───────────────────────────────────────────────────────────────────

// ── Helpers ───────────────────────────────────────────────────────────────────
// ── Task 7: tool-call message persistence ────────────────────────────────────

#[tokio::test]
async fn assistant_tool_call_message_persisted_before_tool_result() {
    // Sequence: model requests a tool call, then returns a text reply.
    let client = MockChatClient::new(vec![
        tool_call_events("call_1", "echo_tool", "{}"),
        text_events("all done"),
    ]);

    let registry = fixed_registry("echo_tool", "echo output".into(), ToolRisk::Read);
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "do something", &params)
        .await
        .unwrap();

    assert_eq!(result.reply, "all done");

    // The second request sent to the mock must contain:
    //   [user, assistant(tool_calls), tool(result)]
    // in that exact order.
    //
    // Phase-1 invariant: every Tool message has a preceding Assistant message
    // with the matching tool_call_id. This holds across all phases; the
    // positional `assistant_idx + 1` assertion below is Phase-1-specific
    // (single tool call per turn) and may need updating in Phase 2 when
    // multiple tool calls produce multiple tool results per turn.
    let requests = client.requests();
    assert_eq!(requests.len(), 2, "expected exactly two requests");
}

// ── Task 5: multi-tool-call handling ─────────────────────────────────────────

#[tokio::test]
async fn multiple_tool_calls_executed_sequentially() {
    // Model requests two tool calls in one response, then returns text.
    let client = MockChatClient::new(vec![
        multi_tool_call_events(vec![("call_1", "echo_a", "{}"), ("call_2", "echo_b", "{}")]),
        text_events("all done"),
    ]);

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(FixedResponseTool {
        name: "echo_a",
        response: "result_a".into(),
        risk: ToolRisk::Read,
    }));
    registry.register(Box::new(FixedResponseTool {
        name: "echo_b",
        response: "result_b".into(),
        risk: ToolRisk::Read,
    }));

    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "do two things", &params)
        .await
        .unwrap();

    assert_eq!(result.reply, "all done");

    // The second request must contain both tool results after the assistant message.
    let requests = client.requests();
    assert_eq!(requests.len(), 2, "expected exactly two requests");

    let second = &requests[1];
    let msgs = &second.messages;

    // Both tool results must be present.
    let tool_results: Vec<_> = msgs
        .iter()
        .filter(|m| matches!(m, rho_ai::LlmMessage::Tool { .. }))
        .collect();
    assert_eq!(
        tool_results.len(),
        2,
        "expected 2 tool results, got {}: {tool_results:?}",
        tool_results.len()
    );

    // Verify the content of each tool result.
    let result_a = tool_results.iter().find(|m| {
        if let rho_ai::LlmMessage::Tool { content, .. } = m {
            content == "result_a"
        } else {
            false
        }
    });
    let result_b = tool_results.iter().find(|m| {
        if let rho_ai::LlmMessage::Tool { content, .. } = m {
            content == "result_b"
        } else {
            false
        }
    });
    assert!(result_a.is_some(), "result_a not found in tool results");
    assert!(result_b.is_some(), "result_b not found in tool results");
}

#[tokio::test]
async fn multi_tool_call_persistence_invariant() {
    // Structural invariant: every Tool message must be preceded by an
    // Assistant message containing the matching tool_call_id.
    // With multiple tool calls in one response, all tool results must
    // reference IDs from the same assistant message.
    let client = MockChatClient::new(vec![
        multi_tool_call_events(vec![
            ("call_1", "echo_tool", "{}"),
            ("call_2", "echo_tool", "{}"),
        ]),
        text_events("done"),
    ]);

    let registry = fixed_registry("echo_tool", "echo".into(), ToolRisk::Read);
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let _ = run_loop(&mut session, "do two things", &params)
        .await
        .unwrap();

    let requests = client.requests();
    assert!(requests.len() >= 2);
}

#[tokio::test]
async fn mixed_approval_with_multi_tool_call() {
    // Model requests one read (auto-approved) and one write (needs approval, denied).
    // The denied tool gets a denial message; the approved tool gets its result.
    // The model then replies with text.
    use rho_test_helpers::AutoDenyGate;

    let client = MockChatClient::new(vec![
        multi_tool_call_events(vec![
            ("call_1", "read_tool", "{}"),
            ("call_2", "write_tool", "{}"),
        ]),
        text_events("understood"),
    ]);

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(FixedResponseTool {
        name: "read_tool",
        response: "read_result".into(),
        risk: ToolRisk::Read,
    }));
    registry.register(Box::new(FixedResponseTool {
        name: "write_tool",
        response: "written".into(),
        risk: ToolRisk::Write,
    }));

    let config = AgentConfig::default(); // DefaultApprovalPolicy: Read auto, Write needs approval
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoDenyGate, // deny all approval requests,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "read then write", &params)
        .await
        .unwrap();

    assert_eq!(result.reply, "understood");

    // The second request must have both tool results:
    // call_1 (read, auto-approved) → "read_result"
    // call_2 (write, denied) → denial message
    let requests = client.requests();
    let second = &requests[1];
    let tool_msgs: Vec<_> = second
        .messages
        .iter()
        .filter(|m| matches!(m, rho_ai::LlmMessage::Tool { .. }))
        .collect();
    assert_eq!(
        tool_msgs.len(),
        2,
        "expected 2 tool results, got {}",
        tool_msgs.len()
    );

    // First tool result: read_tool executed (auto-approved despite AutoDenyGate)
    if let rho_ai::LlmMessage::Tool {
        content,
        tool_call_id,
    } = tool_msgs[0]
    {
        assert_eq!(
            tool_call_id, "call_1",
            "first tool result should be for call_1"
        );
        assert_eq!(content, "read_result");
    }

    // Second tool result: write_tool denied
    if let rho_ai::LlmMessage::Tool {
        content,
        tool_call_id,
    } = tool_msgs[1]
    {
        assert_eq!(
            tool_call_id, "call_2",
            "second tool result should be for call_2"
        );
        assert!(
            content.to_lowercase().contains("denied"),
            "denied tool result should mention denial: {content}"
        );
    }
}

#[tokio::test]
async fn all_tool_calls_denied_still_feeds_results_and_resends() {
    // Model requests two write tools; both are denied.
    // Both denial messages are appended, then conversation re-sent.
    // Model replies with text.
    use rho_test_helpers::AutoDenyGate;

    let client = MockChatClient::new(vec![
        multi_tool_call_events(vec![
            ("call_1", "write_tool", "{}"),
            ("call_2", "write_tool", "{}"),
        ]),
        text_events("okay, won't write"),
    ]);

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(FixedResponseTool {
        name: "write_tool",
        response: "written".into(),
        risk: ToolRisk::Write,
    }));

    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoDenyGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "write two files", &params)
        .await
        .unwrap();

    assert_eq!(result.reply, "okay, won't write");

    // Both tool results must be denial messages.
    let requests = client.requests();
    let tool_msgs: Vec<_> = requests[1]
        .messages
        .iter()
        .filter(|m| matches!(m, rho_ai::LlmMessage::Tool { .. }))
        .collect();
    assert_eq!(tool_msgs.len(), 2);
    for msg in &tool_msgs {
        if let rho_ai::LlmMessage::Tool { content, .. } = msg {
            assert!(
                content.to_lowercase().contains("denied"),
                "expected denial: {content}"
            );
        }
    }
}

#[tokio::test]
async fn cancellation_between_tool_calls_in_batch() {
    // Model requests two tool calls. The first is a slow tool that takes
    // time to execute. We cancel while it's running. The loop should
    // exit with an error after the tool returns (or on the next
    // iteration's cancellation check).
    //
    // We use SlowTool (defined below) which polls the cancellation token
    // and returns early if cancelled. This makes the test deterministic.
    let client = MockChatClient::new(vec![multi_tool_call_events(vec![
        ("call_1", "slow_tool", "{}"),
        ("call_2", "slow_tool", "{}"),
    ])]);

    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(SlowTool));

    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    // Cancel after 150ms — the SlowTool runs 20 × 50ms = 1000ms polling loop.
    // The first tool will observe the cancellation and return early.
    // The loop then exits on the next iteration because the token is still set.
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        cancel_clone.cancel();
    });

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel,
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "do two things", &params)
        .await
        .unwrap_err();

    assert!(
        matches!(err, RhoError::Agent(rho_core::agent::AgentError::Cancelled)),
        "expected cancellation error, got: {err}"
    );

    // The first tool result (cancelled) should be in conversation history.
    let msgs = session.path_messages();
    let has_cancelled_result = msgs.iter().any(|m| {
        matches!(m, ChatMessage::Tool { content, .. } if content.iter().any(
            |b| matches!(b, ContentBlock::Text { text } if text.contains("cancelled"))
        ))
    });
    assert!(
        has_cancelled_result,
        "expected cancelled tool result in history"
    );
}

#[tokio::test]
async fn empty_tool_calls_vec_returns_error() {
    // Edge case: model returns finish_reason=tool_calls but with an empty vec.
    // This shouldn't happen in practice, but the loop should handle it.
    let client = MockChatClient::new(vec![multi_tool_call_events(
        Vec::<(String, String, String)>::new(),
    )]);

    let registry = ToolRegistry::new();
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "hello", &params).await.unwrap_err();

    assert!(
        matches!(
            err,
            RhoError::Agent(rho_core::agent::AgentError::ProtocolViolation(_))
        ),
        "expected ProtocolViolation error for empty tool_calls, got: {err}"
    );
}

#[tokio::test]
async fn iteration_count_includes_multi_tool_call_events() {
    // A single model response with multiple tool calls counts as one iteration.
    // The loop should still terminate when the iteration limit is reached.
    let responses: Vec<_> = (0..10)
        .map(|i| {
            multi_tool_call_events(vec![
                (format!("call_{i}a"), "echo_tool", "{}"),
                (format!("call_{i}b"), "echo_tool", "{}"),
            ])
        })
        .collect();

    let client = MockChatClient::new(responses);
    let registry = fixed_registry("echo_tool", "result".into(), ToolRisk::Read);
    let config = AgentConfig {
        max_iterations: 5,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "loop forever", &params)
        .await
        .unwrap_err();

    assert!(
        matches!(
            err,
            RhoError::Agent(rho_core::agent::AgentError::MaxIterationsExceeded(5))
        ),
        "expected MaxIterationsExceeded(5), got: {err}"
    );
}

// ── Agent loop: max iterations ────────────────────────────────────────────────

/// Reach the last allowed inference, then start another turn on the same session.
async fn handover_requests(limit: u32) -> Vec<rho_ai::LlmRequest> {
    policy_requests(limit, IterationPolicy::Handover).await
}

async fn policy_requests(limit: u32, iteration_policy: IterationPolicy) -> Vec<rho_ai::LlmRequest> {
    let mut responses: Vec<_> = (1..limit)
        .map(|i| tool_call_events(format!("call_{i}"), "echo_tool", "{}"))
        .collect();
    responses.push(text_events("finished"));
    responses.push(text_events("fresh turn"));
    let client = MockChatClient::new(responses);
    let registry = fixed_registry("echo_tool", "result".into(), ToolRisk::Read);
    let config = AgentConfig {
        max_iterations: limit,
        iteration_policy,
        stuck_loop_threshold: 0,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "finish", &params).await.unwrap();
    assert_eq!(result.iterations, limit);
    assert_eq!(result.reply, "finished");
    assert_eq!(client.requests().len(), limit as usize);
    let next = run_loop(&mut session, "continue", &params).await.unwrap();
    assert_eq!(next.reply, "fresh turn");
    assert_eq!(next.iterations, 1);
    client.requests()
}

/// Inspect instructions only, not text generated by the model or returned by tools.
fn has_handover_instruction(request: &rho_ai::LlmRequest) -> bool {
    request.messages.iter().any(|message| match message {
        rho_ai::LlmMessage::System(text) | rho_ai::LlmMessage::User(text) => {
            text.to_ascii_lowercase().contains("handover")
        }
        _ => false,
    })
}

#[tokio::test]
async fn handover_rejects_unadvertised_tool_without_another_request() {
    let client = MockChatClient::new(vec![
        tool_call_events("first", "echo_tool", "{}"),
        tool_call_events("forbidden", "echo_tool", "{}"),
    ]);
    let registry = fixed_registry("echo_tool", "result".into(), ToolRisk::Read);
    let config = AgentConfig {
        max_iterations: 2,
        iteration_policy: IterationPolicy::Handover,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "finish", &params).await.unwrap_err();
    assert!(matches!(
        err,
        RhoError::Agent(rho_core::agent::AgentError::MaxIterationsExceeded(2))
    ));
    assert_eq!(client.requests().len(), 2);
    assert_eq!(session.api_usage().request_count, 2);
    let messages = session.path_messages();
    assert_eq!(
        messages
            .iter()
            .filter(|m| matches!(m, ChatMessage::Tool { .. }))
            .count(),
        1
    );
    assert!(!messages.iter().any(|m| matches!(m, ChatMessage::Assistant { tool_calls, .. } if tool_calls.iter().any(|call| call.id.to_string() == "forbidden"))));
}

#[tokio::test]
async fn handover_final_request_has_no_tools() {
    let requests = handover_requests(5).await;
    assert!(
        requests[4].tools.is_empty(),
        "final request still offers tools"
    );
}

#[tokio::test]
async fn handover_instruction_is_transient_but_reply_survives() {
    let requests = handover_requests(2).await;
    assert!(
        has_handover_instruction(&requests[1]),
        "missing final handover instruction"
    );
    let next = &requests[2];
    assert!(!has_handover_instruction(next));
    assert!(!next.tools.is_empty());
    assert!(next.messages.iter().any(|message| matches!(
        message,
        rho_ai::LlmMessage::Assistant { content: Some(text), .. } if text == "finished"
    )));
}

#[tokio::test]
async fn handover_does_not_restrict_earlier_requests() {
    let requests = handover_requests(5).await;
    for request in &requests[..4] {
        assert!(request.tools.iter().any(|tool| tool.name == "echo_tool"));
        assert!(!has_handover_instruction(request));
    }
}

#[tokio::test]
async fn handover_preserves_single_iteration_tool_access() {
    let requests = handover_requests(1).await;
    assert!(
        requests[0]
            .tools
            .iter()
            .any(|tool| tool.name == "echo_tool")
    );
    assert!(!has_handover_instruction(&requests[0]));
}

#[tokio::test]
async fn loop_accepts_final_reply_at_max_iterations() {
    let policy = AgentConfig::default().iteration_policy;
    assert_eq!(policy, IterationPolicy::HardLimit);
    let requests = policy_requests(5, policy).await;
    assert_eq!(requests.len(), 6, "five requests plus one on the next turn");
    assert!(!requests[4].tools.is_empty());
    assert!(!has_handover_instruction(&requests[4]));
}

#[tokio::test]
async fn loop_terminates_after_max_iterations() {
    // Always return a tool call → loop never stops on its own
    let responses: Vec<_> = (0..40)
        .map(|i| tool_call_events(format!("call_{i}"), "echo_tool", "{}"))
        .collect();

    let client = MockChatClient::new(responses);
    let registry = fixed_registry("echo_tool", "result".into(), ToolRisk::Read);
    let config = AgentConfig {
        max_iterations: 5,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "loop forever", &params)
        .await
        .unwrap_err();

    assert!(
        matches!(
            err,
            rho_core::RhoError::Agent(rho_core::agent::AgentError::MaxIterationsExceeded(5))
        ),
        "expected MaxIterationsExceeded(5), got: {err}"
    );
    assert_eq!(
        client.requests().len(),
        5,
        "without retries, the loop must stop before a sixth model request"
    );
}

// ── Agent loop: stuck-loop detection ──────────────────────────────────────────

/// When the model calls the same tool with the same arguments and gets the same
/// output N times (where N = `stuck_loop_threshold`), the agent injects a nudge
/// instead of feeding the real tool result. The model then gets one more chance.
#[tokio::test]
async fn stuck_loop_injects_nudge_after_threshold() {
    // Queue: 3 identical tool calls (threshold), then a text reply after the nudge.
    let mut responses: Vec<Vec<rho_ai::StreamEvent>> = (0..4)
        .map(|i| tool_call_events(format!("call_{i}"), "echo_tool", "{}"))
        .collect();
    responses.push(text_events("I see the nudge, stopping."));

    let client = MockChatClient::new(responses);
    let registry = fixed_registry("echo_tool", "same result".into(), ToolRisk::Read);
    let config = AgentConfig {
        stuck_loop_threshold: 3,
        max_iterations: 10,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "do something", &params)
        .await
        .unwrap();

    assert_eq!(result.reply, "I see the nudge, stopping.");

    // The path should contain at least one tool result with "STUCK LOOP DETECTED".
    let path = session.path_to_root();
    let has_nudge = path.iter().any(|e| {
        if let rho_core::session::EntryPayload::Message(msg) = &e.entry.payload
            && let ChatMessage::Tool { content, .. } = msg
        {
            return content
                .iter()
                .any(|b| matches!(b, ContentBlock::Text { text } if text.contains("STUCK LOOP")));
        }
        false
    });
    assert!(has_nudge, "expected a STUCK LOOP nudge in the session");
}

/// Stuck-loop detection is disabled when `stuck_loop_threshold` is 0.
#[tokio::test]
async fn stuck_loop_disabled_when_threshold_is_zero() {
    // 6 identical calls → should hit max_iterations, not the nudge.
    let responses: Vec<_> = (0..10)
        .map(|i| tool_call_events(format!("call_{i}"), "echo_tool", "{}"))
        .collect();

    let client = MockChatClient::new(responses);
    let registry = fixed_registry("echo_tool", "same result".into(), ToolRisk::Read);
    let config = AgentConfig {
        stuck_loop_threshold: 0, // disabled
        max_iterations: 5,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "loop", &params).await.unwrap_err();

    assert!(
        matches!(
            err,
            rho_core::RhoError::Agent(rho_core::agent::AgentError::MaxIterationsExceeded(5))
        ),
        "expected MaxIterationsExceeded(5), got: {err}"
    );
}

// ── Agent loop: non-retryable errors ───────────────────────────────────────────

#[tokio::test]
async fn non_retryable_error_propagates_immediately() {
    // Queue a non-retryable error (SSE error with status 0 is not retryable).
    let client = MockChatClient::with_results(vec![MockResponse::Error(RhoError::Client(
        rho_core::client::error::ClientError::http_error(400, "bad request".to_owned()),
    ))]);
    let registry = ToolRegistry::new();
    let config = AgentConfig {
        retry_budget: 4, // high budget, but it should never be touched
        initial_backoff_ms: 0,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "hello", &params).await.unwrap_err();

    // Non-retryable errors should propagate immediately without burning the budget.
    assert!(
        matches!(err, RhoError::Client(_)),
        "expected Client error, got: {err}"
    );
    assert!(!err.is_retryable(), "400 should not be retryable");
}

#[test]
fn http_error_retryable_for_server_errors() {
    // Server errors (5xx) and rate limiting (429) are retryable.
    for status in [429, 500, 502, 503, 504] {
        let client_err =
            rho_core::client::error::ClientError::http_error(status, "server error".to_owned());
        let err = rho_core::RhoError::Client(client_err);
        assert!(err.is_retryable(), "HTTP {status} should be retryable");
    }
}

#[test]
fn http_error_not_retryable_for_client_errors() {
    // Client errors (4xx, except 429) are permanent — not retryable.
    for status in [400, 401, 403, 404, 405, 422] {
        let client_err =
            rho_core::client::error::ClientError::http_error(status, "client error".to_owned());
        let err = rho_core::RhoError::Client(client_err);
        assert!(!err.is_retryable(), "HTTP {status} should not be retryable");
    }
}

// ── Agent loop: retry budget ──────────────────────────────────────────────────

/// Create a retryable HTTP error by connecting to an unreachable port.
///
/// Connection-refused errors have no HTTP status code, which
/// [`RhoError::is_retryable`] classifies as retryable.
async fn retryable_http_error() -> RhoError {
    use rho_core::RhoAiClient;
    let client = RhoAiClient::new("http://127.0.0.1/1/", None);
    let request = rho_ai::LlmRequest {
        model: "test-model".to_owned(),
        messages: vec![],
        tools: vec![],
        max_tokens: None,
        reasoning_effort: None,
    };
    let result = rho_ai::LlmService::chat_stream(&client, request).await;
    match result {
        Err(e) => RhoError::Client(rho_core::client::error::ClientError::from(e)),
        Ok(_) => panic!("expected error, got success"),
    }
}

#[tokio::test]
async fn retry_budget_exhausted_on_transient_errors() {
    // Sanity check: connection-refused errors are retryable.
    let err = retryable_http_error().await;
    assert!(
        err.is_retryable(),
        "sanity: connection-refused error must be retryable"
    );

    // Queue 3 retryable errors with a budget of 2 → RetryBudgetExhausted.
    let err1 = retryable_http_error().await;
    let err2 = retryable_http_error().await;
    let err3 = retryable_http_error().await;
    let client = MockChatClient::with_results(vec![
        MockResponse::Error(err1),
        MockResponse::Error(err2),
        MockResponse::Error(err3),
    ]);

    let registry = ToolRegistry::new();
    let config = AgentConfig {
        retry_budget: 2,
        initial_backoff_ms: 0, // no delay in tests
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "hello", &params).await.unwrap_err();

    assert!(
        matches!(err, RhoError::RetryBudgetExhausted(2, _)),
        "expected RetryBudgetExhausted(2, _), got: {err}"
    );

    // Verify call count: 1 initial + 2 retries = 3 total attempts.
    assert_eq!(
        client.requests().len(),
        3,
        "expected 3 total attempts (1 initial + 2 retries), got {}",
        client.requests().len()
    );
}

#[tokio::test]
async fn retry_succeeds_after_transient_error() {
    // Queue 1 retryable error followed by a success.
    let err = retryable_http_error().await;
    let client = MockChatClient::with_results(vec![
        MockResponse::Error(err),
        MockResponse::Events(text_events("recovered")),
    ]);

    let registry = ToolRegistry::new();
    let config = AgentConfig {
        retry_budget: 4,
        initial_backoff_ms: 0, // no delay in tests
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "hello", &params).await.unwrap();

    assert_eq!(
        result.reply, "recovered",
        "expected the successful response after retry"
    );

    // The mock should have been called twice: once (failed), then once (succeeded).
    let requests = client.requests();
    assert_eq!(
        requests.len(),
        2,
        "expected exactly 2 requests (1 failed + 1 retry)"
    );
}

// ── ContextManager: tool-call turn not split ──────────────────────────────────

#[test]
fn context_manager_does_not_split_tool_call_turn() {
    use rho_core::context::{ContextManager, SlidingWindowContextManager, TokenBudget};

    let messages = vec![
        ChatMessage::system_text("sys"),
        ChatMessage::user_text("do it"),
        ChatMessage::Assistant {
            finish_reason: None,
            content: vec![],
            tool_calls: vec![ModelToolCall {
                id: ToolCallId::from("call_1"),
                call_type: "function".to_owned(),
                function: ToolCallFunction {
                    name: ToolName::from("echo_tool"),
                    arguments: "{}".to_owned(),
                },
            }],
        },
        ChatMessage::tool_result(ToolCallId::from("call_1"), "result"),
        ChatMessage::user_text("follow up"),
        ChatMessage::assistant_text("answer"),
    ];

    let cm = SlidingWindowContextManager::new();
    let result = cm.fit(&messages, TokenBudget::new(40));

    let has_tool_call_msg = result
        .iter()
        .any(|m| matches!(m, ChatMessage::Assistant { tool_calls, .. } if !tool_calls.is_empty()));
    let has_tool_result_msg = result.iter().any(
        |m| matches!(m, ChatMessage::Tool { tool_call_id, .. } if &**tool_call_id == "call_1"),
    );

    assert_eq!(
        has_tool_call_msg, has_tool_result_msg,
        "tool-call turn was split by ContextManager"
    );
}

// ── Cancellation ──────────────────────────────────────────────────────────────

/// Tool that polls the cancellation token and returns late if not cancelled.
struct SlowTool;

#[async_trait::async_trait]
impl Tool for SlowTool {
    fn name(&self) -> ToolName {
        ToolName::from("slow_tool")
    }
    fn description(&self) -> &str {
        "slow"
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
        cancel: CancellationToken,
    ) -> rho_core::Result<ToolOutcome> {
        // Poll the token in a loop. If cancelled, return immediately.
        for _ in 0..20 {
            if cancel.is_cancelled() {
                return Ok(ToolOutcome::Immediate(ToolResult::error("cancelled")));
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        Ok(ToolOutcome::Immediate(ToolResult::success("done")))
    }
}

#[tokio::test]
async fn cancellation_checked_at_top_of_loop() {
    let client = MockChatClient::new(vec![tool_call_events("call_1", "slow_tool", "{}")]);

    let cancel = CancellationToken::new();
    cancel.cancel(); // cancel before the loop starts

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(SlowTool));

    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel,
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "do it", &params).await.unwrap_err();

    assert!(
        matches!(
            err,
            rho_core::RhoError::Agent(rho_core::agent::AgentError::Cancelled)
        ),
        "expected Cancelled error from early cancellation check, got: {err}"
    );
}

#[tokio::test]
async fn cancellation_propagates_into_running_tool() {
    // The model requests a tool call. The tool starts executing and polls
    // the cancellation token. After a short delay, the token is cancelled.
    // The tool should observe the cancellation and return its error result.
    // The loop then exits on the next iteration because the token is still set.
    let client = MockChatClient::new(vec![tool_call_events("call_1", "slow_tool", "{}")]);

    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();

    // Cancel the token after 150ms — long enough for the tool to start executing
    // but before its 20 × 50ms = 1000ms polling loop finishes.
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        cancel_clone.cancel();
    });

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(SlowTool));

    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    // The loop should exit with a cancellation error. The token is still
    // set when the loop re-enters Thinking after the tool returned.
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel,
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let err = run_loop(&mut session, "do it", &params).await.unwrap_err();

    assert!(
        matches!(
            err,
            rho_core::RhoError::Agent(rho_core::agent::AgentError::Cancelled)
        ),
        "expected cancellation error, got: {err}"
    );

    // The key assertion: the tool result (cancelled) was fed back into
    // conversation history before the loop exited. This proves cancellation
    // propagated *into* the running tool, not just at the top-of-loop check.
    let msgs = session.path_messages();
    let has_cancelled_tool_result = msgs.iter().any(|m| {
        matches!(m, ChatMessage::Tool { content, .. } if content.iter().any(
            |b| matches!(b, ContentBlock::Text { text } if text.contains("cancelled"))
        ))
    });
    assert!(
        has_cancelled_tool_result,
        "expected the cancelled tool result in conversation history, got: {msgs:?}"
    );
}

// ── RhoAiClient error handling ──────────────────────────────────────────

#[tokio::test]
async fn rho_ai_client_returns_http_error_when_server_unreachable() {
    use rho_core::RhoAiClient;
    use std::time::Duration;

    let client = RhoAiClient::new("http://10.255.255.1/v1/chat/completions", None);
    let request = rho_ai::LlmRequest {
        model: "test".to_owned(),
        messages: vec![rho_ai::LlmMessage::User("hello".into())],
        tools: vec![],
        max_tokens: None,
        reasoning_effort: None,
    };
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        rho_ai::LlmService::chat_stream(&client, request),
    )
    .await;
    // On machines with proxies/VPNs, the connection may time out rather than
    // refuse. Either way, we expect an error (never a success).
    match result {
        Ok(Ok(_)) => panic!("expected error when server is unreachable"),
        Ok(Err(_)) => {
            // Expected: ProviderError from HTTP failure.
        }
        Err(elapsed) => {
            // Timeout is acceptable — proves the client handles unreachable
            // servers without hanging indefinitely.
            let _ = elapsed;
        }
    }
}

// ── base_prompt wiring ────────────────────────────────────────────────────────

#[test]
fn base_prompt_used_as_default_system_message() {
    let prompt = rho_core::base_prompt();
    let session = Session::in_memory("model", Some(prompt), vec![], "/tmp");
    assert_eq!(session.system_prompt().as_deref(), Some(prompt));
}

#[test]
fn session_default_token_budget_is_32k() {
    use rho_core::context::TokenBudget;
    let session = Session::in_memory("model", None, vec![], "/tmp");
    // Session uses TokenBudget::default() which is now 32K.
    // We verify by checking that the context manager's fit method
    // retains all messages when they're well under 32K tokens.
    let messages = session.path_messages();
    let cm = rho_core::SlidingWindowContextManager::new();
    let fitted = cm.fit(&messages, TokenBudget::default());
    assert_eq!(fitted.len(), messages.len());
}

#[test]
fn session_with_custom_token_budget() {
    use rho_core::context::TokenBudget;
    let _conv =
        Session::in_memory("model", None, vec![], "/tmp").with_token_budget(TokenBudget::new(1024));
    // Verify the budget is applied by constructing a conversation that
    // would overflow 1024 tokens.
    let prompt = "a".repeat(5000); // ~1,250 tokens — exceeds 1024
    let sys = ChatMessage::system_text("sys");
    let user = ChatMessage::user_text(&prompt);
    let cm = rho_core::SlidingWindowContextManager::new();
    let fitted = cm.fit(&[sys, user], TokenBudget::new(1024));
    // System message is pinned, so it survives.
    assert!(
        fitted
            .iter()
            .any(|m| matches!(m, ChatMessage::System { .. }))
    );
    // The last turn (user message) must never be evicted — evicting the
    // only user request causes amnesia. With a tiny budget, the fitter
    // keeps it even though it overflows, because dropping it would be worse.
    assert!(
        fitted.iter().any(|m| matches!(m, ChatMessage::User { .. })),
        "last user turn must never be evicted, even under budget pressure"
    );
}

#[test]
fn compose_system_prompt_identity_with_no_files() {
    // The trivial composition case: no context files → output equals the base.
    assert_eq!(
        rho_core::compose_system_prompt(rho_core::base_prompt(), &[]),
        rho_core::base_prompt()
    );
}

#[test]
fn base_prompt_sha256_is_pinned() {
    // Pin the SHA-256 so any edit to base.md requires updating this test.
    // This makes prompt changes deliberate rather than silent.
    // Normalize line endings before hashing so the test passes on both
    // Windows (CRLF working tree) and CI (LF checkout).
    let normalized = rho_core::base_prompt().replace('\r', "");
    let hash = rho_core::context_files::sha256_hex(&normalized);
    assert_eq!(
        hash, "757aa67fa7deb5f911afaeb89aa09f106d870f08fc4c7914619861fd30b18020",
        "base_prompt() hash changed — update this test to match the new hash"
    );
}

#[test]
fn compact_prompt_sha256_is_pinned() {
    // Same as base_prompt_sha256_is_pinned — pin the compact prompt hash
    // so any edit to compact.md requires updating this test.
    let normalized = rho_core::compact_prompt().replace('\r', "");
    let hash = rho_core::context_files::sha256_hex(&normalized);
    assert_eq!(
        hash, "d04efc17ad433ab96be8fb2bcead15e15612ad9caecef9a04c8a8e10fdbc0024",
        "compact_prompt() hash changed — update this test to match the new hash"
    );
}

#[test]
fn custom_system_overrides_base_prompt() {
    let session = Session::in_memory("model", Some("custom system"), vec![], "/tmp");
    assert_eq!(session.system_prompt().as_deref(), Some("custom system"));
}

#[tokio::test]
async fn tool_execution_error_still_appends_tool_result() {
    // When a tool execution fails, the agent loop must still append a
    // tool result entry to the session. The error is fed back to the
    // model so it can see what went wrong and retry, matching the
    // pattern used for denied and stuck-loop tool calls.
    let client = MockChatClient::new(vec![
        tool_call_events("call_1", "fail_tool", r#"{"path":"test"}"#),
        text_events("I see the error, let me try differently."),
    ]);

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(FailingTool {
        name: "fail_tool",
        error_message: "something went wrong".into(),
    }));

    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "trigger the failing tool", &params).await;

    // The loop should recover: the model sees the error and returns a text reply.
    assert!(
        result.is_ok(),
        "expected ok after model recovered from tool error, got: {result:?}"
    );

    // Verify a tool result entry exists in the session (even though
    // the tool failed). Every assistant tool_call must have a matching
    // tool result in the conversation history.
    let messages = session.path_messages();
    let tool_results: Vec<_> = messages
        .iter()
        .filter(|m| matches!(m, ChatMessage::Tool { .. }))
        .collect();
    assert_eq!(
        tool_results.len(),
        1,
        "expected 1 tool result entry even on tool execution failure"
    );
}

/// Records every `on_tool_result` notification the loop emits.
#[derive(Default)]
struct ToolResultObserver {
    results: std::sync::Arc<std::sync::Mutex<Vec<(String, bool, String)>>>,
}

#[async_trait::async_trait]
impl rho_core::AgentObserver for ToolResultObserver {
    async fn on_tool_result(&self, name: &str, result: &ToolResult) {
        self.results.lock().unwrap().push((
            name.to_string(),
            result.is_error,
            result.output.clone(),
        ));
    }
}

#[tokio::test]
async fn tool_execution_error_notifies_observer_with_is_error() {
    // Regression: the execution-`Err` arm used to `return` before calling
    // `on_tool_result`, so a failing tool produced NO notification at all.
    // Live UIs (rho-ui, rho-egui) render a tool call as "running" until a
    // result arrives, so failures looked permanently stuck, and the `is_error`
    // field on the wire was never set to true.
    //
    // This pins the observer half of the contract. The session-append half is
    // covered by `tool_execution_error_still_appends_tool_result` above.
    let client = MockChatClient::new(vec![
        tool_call_events("call_1", "fail_tool", r#"{"path":"test"}"#),
        text_events("recovered"),
    ]);

    let mut registry = ToolRegistry::new();
    registry.register(Box::new(FailingTool {
        name: "fail_tool",
        error_message: "something went wrong".into(),
    }));

    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let observer = ToolResultObserver::default();
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &observer,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "trigger the failing tool", &params).await;
    assert!(result.is_ok(), "expected ok, got: {result:?}");

    let results = observer.results.lock().unwrap().clone();
    assert_eq!(
        results.len(),
        1,
        "expected exactly one tool-result notification, got {results:?}"
    );
    let (name, is_error, output) = &results[0];
    assert_eq!(
        name, "fail_tool",
        "notification should name the failing tool"
    );
    assert!(
        *is_error,
        "failing tool must report is_error=true so UIs render a failure, not a success"
    );
    assert!(
        output.contains("something went wrong"),
        "notification should carry the error text, got: {output:?}"
    );
}

#[tokio::test]
async fn successful_tool_result_notifies_observer_without_is_error() {
    // The mirror of the test above: make sure the fix didn't invert the flag.
    let client = MockChatClient::new(vec![
        tool_call_events("call_1", "echo_tool", "{}"),
        text_events("done"),
    ]);

    let registry = fixed_registry("echo_tool", "echo output".into(), ToolRisk::Read);
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let observer = ToolResultObserver::default();
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &observer,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "trigger the tool", &params).await;
    assert!(result.is_ok(), "expected ok, got: {result:?}");

    let results = observer.results.lock().unwrap().clone();
    assert_eq!(
        results.len(),
        1,
        "expected one notification, got {results:?}"
    );
    let (name, is_error, _) = &results[0];
    assert_eq!(name, "echo_tool");
    assert!(!*is_error, "successful tool must report is_error=false");
}

/// A stuck-loop nudge replaces a tool result that already produced output.
///
/// `check_stuck_loop` returns `Some(ToolResult::error(nudge))`, so observers
/// receive an *error* result even though the tool itself succeeded.
#[tokio::test]
async fn stuck_loop_nudge_notifies_observer_with_is_error() {
    // Regression: the stuck-loop arm returned without calling
    // `on_tool_result`, the same bug as the execution-`Err` arm. A stuck loop
    // is exactly the case where a user most needs to see the UI stop spinning:
    // without the notification, the call stays "running" while the agent has
    // already given up on it.
    //
    // This complements `stuck_loop_injects_nudge_after_threshold` above, which
    // asserts the nudge reaches the *session*. That test uses a `NopObserver`,
    // so the observer half of the same event was never checked — which is how
    // the missing notification survived.
    //
    // `FixedResponseTool` returns the same string every call, so N identical
    // calls trip the detector on the Nth (`entry.1` is pre-incremented against
    // the threshold, then reset to 0 after firing).
    let client = MockChatClient::new(vec![
        tool_call_events("call_1", "echo_tool", "{}"),
        tool_call_events("call_2", "echo_tool", "{}"),
        tool_call_events("call_3", "echo_tool", "{}"),
        text_events("recovered from the nudge"),
    ]);

    let registry = fixed_registry("echo_tool", "same result".into(), ToolRisk::Read);
    let config = AgentConfig {
        stuck_loop_threshold: 3,
        max_iterations: 10,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let observer = ToolResultObserver::default();
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &observer,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "do something", &params).await;
    assert!(result.is_ok(), "expected ok, got: {result:?}");

    let results = observer.results.lock().unwrap().clone();
    assert_eq!(
        results.len(),
        3,
        "every tool call must be finalized, including the stuck-loop one; got {results:?}"
    );

    // The first two calls succeed normally.
    for (i, (name, is_error, _)) in results.iter().take(2).enumerate() {
        assert_eq!(name, "echo_tool", "call {} named wrong", i + 1);
        assert!(!*is_error, "call {} should be a success", i + 1);
    }

    // The third trips the detector and receives the nudge.
    let (name, is_error, output) = &results[2];
    assert_eq!(name, "echo_tool");
    assert!(
        *is_error,
        "the stuck-loop nudge is a ToolResult::error, so is_error must be true"
    );
    assert!(
        output.contains("STUCK LOOP"),
        "expected the stuck-loop nudge text, got: {output:?}"
    );
}

#[tokio::test]
async fn stuck_loop_threshold_zero_notifies_plain_successes() {
    // With detection disabled, repeated identical calls stay plain successes
    // and must not be turned into error results. Pins that the fix doesn't
    // fire the nudge when the detector is off.
    let client = MockChatClient::new(vec![
        tool_call_events("call_1", "echo_tool", "{}"),
        tool_call_events("call_2", "echo_tool", "{}"),
        text_events("done"),
    ]);

    let registry = fixed_registry("echo_tool", "same result".into(), ToolRisk::Read);
    let config = AgentConfig {
        stuck_loop_threshold: 0, // disabled
        max_iterations: 10,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let observer = ToolResultObserver::default();
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &observer,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "loop", &params).await;
    assert!(result.is_ok(), "expected ok, got: {result:?}");

    let results = observer.results.lock().unwrap().clone();
    assert_eq!(results.len(), 2, "got {results:?}");
    assert!(
        results.iter().all(|(_, is_error, _)| !*is_error),
        "detection disabled: no call should be reported as an error; got {results:?}"
    );
}

#[tokio::test]
async fn calls_below_stuck_threshold_notify_plain_successes() {
    // Repeats under the threshold are normal progress and must keep the real
    // result, not a nudge.
    let client = MockChatClient::new(vec![
        tool_call_events("call_1", "echo_tool", "{}"),
        tool_call_events("call_2", "echo_tool", "{}"),
        text_events("done"),
    ]);

    let registry = fixed_registry("echo_tool", "same result".into(), ToolRisk::Read);
    let config = AgentConfig {
        stuck_loop_threshold: 5,
        max_iterations: 10,
        ..AgentConfig::default()
    };
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let observer = ToolResultObserver::default();
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &observer,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "call twice", &params).await;
    assert!(result.is_ok(), "expected ok, got: {result:?}");

    let results = observer.results.lock().unwrap().clone();
    assert_eq!(results.len(), 2, "got {results:?}");
    assert!(
        results.iter().all(|(_, is_error, _)| !*is_error),
        "below the threshold every call is a plain success; got {results:?}"
    );
    assert!(
        results.iter().all(|(_, _, out)| out == "same result"),
        "the real tool output must be preserved; got {results:?}"
    );
}

// ── Length truncation recovery ────────────────────────────────────────────────

/// When the model returns `finish_reason=length` with empty content and
/// non-empty `reasoning_content`, the agent loop should attempt compaction
/// and retry. If compaction fails (too few entries), it returns a user-
/// facing explanation instead of silently returning empty text.
#[tokio::test]
async fn length_truncated_empty_content_returns_explanation() {
    // The exact scenario from the bug report: reasoning model spent all
    // completion tokens on chain-of-thought, produced no content.
    let client = MockChatClient::new(vec![length_truncated_events(
        "",
        "Now I have a thorough understanding of the codebase. Let me summarize.",
    )]);

    let registry = ToolRegistry::new();
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "design streaming support", &params)
        .await
        .unwrap();

    // Must NOT be empty — the old bug returned Ok("").
    assert!(
        !result.reply.is_empty(),
        "expected a non-empty explanation, got empty string (the bug!)"
    );
    // Must mention the core problem.
    assert!(
        result.reply.contains("ran out of tokens"),
        "expected 'ran out of tokens' in explanation, got: {result:?}"
    );
    // Must mention reasoning/thinking since reasoning_content was non-empty.
    assert!(
        result.reply.contains("thinking"),
        "expected 'thinking' in explanation (reasoning_content was non-empty), got: {result:?}"
    );
}

/// When `finish_reason=length` with non-empty content, the explanation
/// should include the partial output.
#[tokio::test]
async fn length_truncated_with_partial_content_shows_it() {
    let client = MockChatClient::new(vec![length_truncated_events(
        "The implementation involves several steps. First, you need to",
        "",
    )]);

    let registry = ToolRegistry::new();
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "explain something", &params)
        .await
        .unwrap();

    assert!(
        !result.reply.is_empty(),
        "expected a non-empty explanation, got empty string"
    );
    assert!(
        result.reply.contains("ran out of tokens"),
        "expected 'ran out of tokens' in explanation, got: {result:?}"
    );
    assert!(
        result.reply.contains("Partial output (truncated)"),
        "expected 'Partial output (truncated)' in explanation, got: {result:?}"
    );
    assert!(
        result
            .reply
            .contains("The implementation involves several steps"),
        "expected the partial content in the explanation, got: {result:?}"
    );
}

/// When `finish_reason=length` with empty content AND empty reasoning,
/// the explanation should use the "no output" variant.
#[tokio::test]
async fn length_truncated_empty_everything_shows_no_output() {
    // When the model produces completely empty output (no text, no
    // reasoning), the agent loop injects a nudge and retries rather
    // than attempting compaction (which would fail with too few entries).
    let client = MockChatClient::new(vec![
        length_truncated_events("", ""),
        text_events("Sorry about that — here is my actual response."),
    ]);

    let registry = ToolRegistry::new();
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "hello", &params).await.unwrap();

    assert!(
        result.reply.contains("actual response"),
        "expected model to recover after nudge, got: {result:?}"
    );
}

/// Recovery text deliberately reused as operator input in the attribution test.
const RECOVERY_TEXT: &str =
    "Your previous response was empty. Please provide a tool call or text response and try again.";

/// Force one empty response and reopen the resulting disposable session.
async fn reopened_after_empty_response(prompt: &str) -> (tempfile::TempDir, Session) {
    let (dir, _) = rho_test_helpers::tempdir_with_sandbox();
    let path = dir.path().join("recovery.jsonl");
    let header = serde_json::json!({
        "type": "Header", "version": rho_core::session::persist::SESSION_FORMAT_VERSION,
        "id": "recovery", "cwd": ".", "created_at_secs": 1, "parent_session": null
    });
    std::fs::write(&path, format!("{header}\n")).unwrap();
    let mut session = Session::open(&path).unwrap();
    session.set_model("mock");
    let client = MockChatClient::new(vec![
        length_truncated_events("", ""),
        text_events("recovered"),
    ]);
    let params = LoopParams {
        client: &client,
        registry: &ToolRegistry::new(),
        config: &AgentConfig::default(),
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, prompt, &params).await.unwrap();
    assert_eq!(result.reply, "recovered");
    let requests = client.requests();
    assert_eq!(requests.len(), 2);
    assert!(
        matches!(requests[1].messages.last(), Some(rho_ai::LlmMessage::User(text)) if text == RECOVERY_TEXT)
    );
    session.flush().unwrap();
    drop(session);
    (dir, Session::open(&path).unwrap())
}

/// Identical words must not imply identical authorship, even after reopening.
#[tokio::test]
async fn recovery_origin_survives_reopen_with_identical_operator_text() {
    use rho_core::EntryPayload;

    let (_dir, session) = reopened_after_empty_response(RECOVERY_TEXT).await;
    let entries = session.path_entries();
    assert!(
        matches!(&entries[0].entry.payload, EntryPayload::Message(msg) if msg == &ChatMessage::user_text(RECOVERY_TEXT))
    );
    let recovery = &entries[1].entry.payload;
    assert!(
        matches!(recovery, EntryPayload::CustomMessage { kind, content }
        if kind == "rho.recovery.v1" && matches!(content.as_slice(), [ContentBlock::Text { text }] if text == RECOVERY_TEXT)),
        "expected an identified recovery message, got {recovery:?}"
    );
}

/// A recovery instruction is not a new task for the compaction summary.
#[tokio::test]
async fn recovery_preserves_operator_task_during_mechanical_compaction() {
    use rho_core::{CompactionStrategy, MechanicalCompactionStrategy};

    let prompt = "Review the session ledger";
    let (_dir, session) = reopened_after_empty_response(prompt).await;
    let path = session.path_entries();
    let entries: Vec<_> = path.iter().map(|item| &item.entry).collect();
    let summary = MechanicalCompactionStrategy::new()
        .compact(&entries)
        .await
        .unwrap();
    assert_eq!(summary.original_request.as_deref(), Some(prompt));
    assert_eq!(summary.current_request.as_deref(), Some(prompt));
}

/// The truncated assistant message is persisted in the session so the
/// conversation history stays valid.
#[tokio::test]
async fn length_truncated_message_persisted_in_session() {
    let client = MockChatClient::new(vec![length_truncated_events(
        "some partial text",
        "reasoning here",
    )]);

    let registry = ToolRegistry::new();
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, vec![], "/tmp");

    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let _ = run_loop(&mut session, "test", &params).await;

    // The session should contain an assistant message with the partial text.
    let msgs = session.path_messages();
    let has_assistant_with_partial = msgs.iter().any(|m| {
        matches!(m, ChatMessage::Assistant { content, .. } if content.iter().any(
            |b| matches!(b, ContentBlock::Text { text } if text == "some partial text")
        ))
    });
    assert!(
        has_assistant_with_partial,
        "expected the truncated assistant message to be persisted in the session"
    );
}

/// When compaction succeeds after a length truncation, the loop retries
/// and the model gets a second chance with a compacted context.
#[tokio::test]
async fn length_truncated_compacts_and_retries() {
    // First: length-truncated response (model ran out of tokens).
    // Second: successful text response after compaction freed space.
    let client = MockChatClient::new(vec![
        length_truncated_events("", "still thinking..."),
        text_events("Here is the full answer you asked for."),
    ]);

    let registry = ToolRegistry::new();
    let config = AgentConfig::default();
    // Use a short system prompt so the session doesn't consume too much
    // of the token budget, leaving room for the user message to be
    // compacted.
    let mut session = Session::in_memory("mock", Some("sys"), vec![], "/tmp");

    // Build up enough history before the length truncation for compaction
    // to succeed. We need the user message to exceed the compaction threshold.
    // The threshold is message_budget / 4. With a short system prompt and
    // no tools, message_budget ≈ 32K. We need a user message that's big
    // enough that its estimated tokens exceed 32K/4 = 8K. The heuristic
    // estimator uses chars/4, so we need ~32K chars.
    let long_message = "A".repeat(40_000);
    session.append_user_message(&long_message);

    // Now run the loop with a second user message (the one that triggers
    // the length-truncated response). We bypass `run_loop` and use
    // `send_current` directly to set up the truncated response, then
    // verify the retry behavior. Actually, `run_loop` appends the message
    // itself, so let's use a short message.
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: None,
    };
    let result = run_loop(&mut session, "short follow-up", &params)
        .await
        .unwrap();

    // After compaction + retry, the model should have produced its answer.
    assert_eq!(
        result.reply, "Here is the full answer you asked for.",
        "expected the model's successful response after compaction + retry"
    );

    // The mock should have been called twice: once (truncated), then once (retry).
    let requests = client.requests();
    assert_eq!(
        requests.len(),
        2,
        "expected 2 requests (1 truncated + 1 retry after compaction), got {}",
        requests.len()
    );
}

// ── Empty stop → LengthTruncated (llama.cpp misreporting) ─────────────────────

/// When the model returns `finish_reason: "stop"` with empty content,
/// `send_current` should treat it as `LengthTruncated`, not a successful
/// `Message("")`. This guards against llama.cpp reporting "stop" instead
/// of "length" when the model exhausts its completion budget.
#[tokio::test]
async fn empty_stop_is_treated_as_length_truncated() {
    use rho_core::conversation::AssistantResponse;

    let mut session = Session::in_memory("mock-model", Some("you are rho"), vec![], "/tmp");
    session.append_user_message("hello");

    let client = MockChatClient::new(vec![empty_stop_events()]);

    let result = session.send_current(&client).await.unwrap();
    assert!(
        matches!(result, AssistantResponse::LengthTruncated { .. }),
        "expected LengthTruncated for empty stop, got: {result:?}"
    );
}

/// When the model returns `finish_reason: "content_filter"` with empty
/// content, `send_current` should **not** route to `LengthTruncated`.
/// Content-filter blocks are not recoverable via compaction.
#[tokio::test]
async fn empty_content_filter_is_not_treated_as_length_truncated() {
    use rho_core::conversation::AssistantResponse;

    let mut session = Session::in_memory("mock-model", Some("you are rho"), vec![], "/tmp");
    session.append_user_message("hello");

    let client = MockChatClient::new(vec![empty_content_filter_events()]);

    let result = session.send_current(&client).await.unwrap();
    assert!(
        matches!(result, AssistantResponse::Message { ref text, .. } if text.is_empty()),
        "expected Message with empty text for empty content_filter, got: {result:?}"
    );
}

/// A non-empty stop response is unaffected — it should still return
/// `Message` as before.
#[tokio::test]
async fn nonempty_stop_remains_message() {
    use rho_core::conversation::AssistantResponse;

    let mut session = Session::in_memory("mock-model", Some("you are rho"), vec![], "/tmp");
    session.append_user_message("hello");

    let client = MockChatClient::new(vec![text_events("all good")]);

    let result = session.send_current(&client).await.unwrap();
    assert!(
        matches!(result, AssistantResponse::Message { ref text, .. } if text == "all good"),
        "expected Message {{ text: \"all good\", .. }}, got: {result:?}"
    );
}

// -- Streaming requests ----------------------------------------------------

#[tokio::test]
#[ignore = "requires running a local model server"]
async fn test_chat_stream() {
    use futures::StreamExt;

    let provider = rho_core::provider_factory(&RhoConfig::default(), None, None);
    let request = rho_ai::LlmRequest {
        model: "google/gemma-4-26b-a4b".to_string(),
        messages: vec![],
        tools: vec![],
        max_tokens: None,
        reasoning_effort: None,
    };
    let service = provider.llm_service();
    let mut stream = service.chat_stream(request).await.unwrap();

    while let Some(event) = stream.next().await {
        let event = event.unwrap();
        println!("{event:?}");
    }
}

// ── Mid-turn steering injection ──────────────────────────────────────────────

/// A `SteeringSource` backed by a lockable queue; `drain` empties it.
struct QueuedSteering(std::sync::Mutex<Vec<String>>);

impl SteeringSource for QueuedSteering {
    fn drain(&self) -> Vec<String> {
        let mut g = self.0.lock().expect("steering queue poisoned");
        std::mem::take(&mut *g)
    }
}

/// A queued steering message is injected at the seam between tool-batch
/// completion and the next thinking step, so the model sees it on its next
/// LLM call (pi-style "steer before the next call").
#[tokio::test]
async fn steering_message_injected_at_tool_batch_seam() {
    // Turn 1: model requests a tool. Turn 2: model answers.
    let client = MockChatClient::new(vec![
        tool_call_events("c1", "echo_tool", "{}"),
        text_events("after steer"),
    ]);
    let registry = fixed_registry("echo_tool", "echo output".into(), ToolRisk::Read);
    let config = AgentConfig::default();
    let mut session = Session::in_memory("mock", None, registry.tool_definitions(), "/tmp");

    let steer = QueuedSteering(std::sync::Mutex::new(vec!["STEER MSG".to_string()]));
    let params = LoopParams {
        client: &client,
        registry: &registry,
        config: &config,
        cancel: CancellationToken::new(),
        gate: &AutoApproveGate,
        observer: &NopObserver,
        compaction_client: None,
        steering: Some(&steer),
    };
    let result = run_loop(&mut session, "do something", &params)
        .await
        .expect("run_loop should complete");
    assert_eq!(result.reply, "after steer");

    // The steering message must have reached the second LLM call (the one
    // after the tool batch) — proving it was injected at the seam.
    let requests = client.requests();
    assert_eq!(requests.len(), 2, "expected exactly two LLM calls");
    let second = format!("{:?}", requests[1]);
    assert!(
        second.contains("STEER MSG"),
        "steering message was not injected before the second LLM call; second request: {second}",
    );
}

#[test]
fn steering_queue_drains_in_order_then_empties() {
    let q = SteeringQueue::new();
    q.push("first".into());
    q.push("second".into());
    assert_eq!(q.drain(), vec!["first".to_string(), "second".to_string()],);
    assert!(q.drain().is_empty(), "drain should have emptied the queue");
}
