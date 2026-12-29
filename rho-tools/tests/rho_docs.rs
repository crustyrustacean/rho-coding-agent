//! Offline checks for manual delivery in an unrelated project.

use rho_core::tool::{Tool, ToolOutcome, ToolResult};
use rho_core::{
    CancellationToken, RhoConfig, SandboxRoot, ToolRegistry, compose_full_system_prompt,
};
use rho_tools::{RhoDocs, register_all};
use serde_json::{Value, json};

/// Invoke through the same tool interface used by the registry.
async fn call(tool: &dyn Tool, args: Value) -> ToolResult {
    let ToolOutcome::Immediate(result) =
        tool.execute(args, CancellationToken::new()).await.unwrap()
    else {
        panic!("expected an immediate manual lookup");
    };
    result
}

#[tokio::test]
async fn rho_docs_is_discoverable_and_ignores_project_files() {
    let dir = tempfile::tempdir().unwrap();
    let docs = dir.path().join("docs/src");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(docs.join("configuration.md"), "Project decoy").unwrap();
    let root = SandboxRoot::new(dir.path()).unwrap();
    let config = RhoConfig::default();
    let mut registry = ToolRegistry::new();
    register_all(&mut registry, root.clone(), &config, None).unwrap();
    let tool = registry.get_by_name(&"rho_docs".into()).unwrap();
    let chapter = include_str!("../../docs/src/configuration.md");
    for compact in [false, true] {
        let prompt = compose_full_system_prompt(&root, &[], &config, None, compact);
        assert!(prompt.contains("rho_docs"));
        assert!(!prompt.contains(chapter));
    }
    let index = call(tool, json!({})).await;
    assert!(!index.is_error);
    assert!(index.output.contains(env!("CARGO_PKG_VERSION")));
    assert!(index.output.contains("configuration.md"));
    let page = call(tool, json!({"chapter":"configuration.md"})).await;
    assert!(!page.is_error);
    assert!(page.output.ends_with(chapter));
    assert!(page.output.contains("--token-budget"));
    assert!(!page.output.contains("Project decoy"));
}

#[tokio::test]
async fn rho_docs_resolves_every_index_link() {
    let index = call(&RhoDocs, json!({})).await;
    let mut links = index.output.split("](").skip(1).peekable();
    assert!(links.peek().is_some());
    for link in links {
        let (id, _) = link.split_once(')').unwrap();
        let page = call(&RhoDocs, json!({"chapter": id})).await;
        assert!(!page.is_error, "{id}");
        let path = id.trim_start_matches("./");
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/src")
            .join(path);
        assert!(
            page.output
                .ends_with(&std::fs::read_to_string(source).unwrap())
        );
    }
}

#[tokio::test]
async fn rho_docs_rejects_invalid_lookups() {
    for args in [
        json!({"chapter":"../Cargo.toml"}),
        json!({"chapter":"/configuration.md"}),
        json!({"chapter":"missing.md"}),
        json!({"chapter":42}),
        json!({"path":"configuration.md"}),
    ] {
        assert!(call(&RhoDocs, args).await.is_error);
    }
}
