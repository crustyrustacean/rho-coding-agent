# MCP-01: can a client-only build discover and call a search tool?

Standalone experiment, not a rho feature. The nested workspace has its own lockfile. Python 3 is only the test server; the Rust client uses `rmcp` 3.17.1. The client accepts only a loopback port and sends fixed synthetic data. No account or web service is needed.

From the repository root in PowerShell, with dependencies cached:

```powershell
$probe = 'research/fixtures/mcp-client'
$manifest = "$probe/Cargo.toml"
cargo fmt --manifest-path $manifest --check
cargo clippy --offline --locked --manifest-path $manifest -- -D warnings
cargo build --offline --locked --release --manifest-path $manifest --target-dir target/mcp-probe
python "$probe/fixture.py" target/mcp-probe/release/rho-mcp-probe.exe
```

On Unix omit `.exe`. Run the Python harness explicitly; workspace `cargo test` does not run this standalone experiment.

## SDK update

The workspace audit rejected the initially cached SDK. The probe and workspace now use 3.17.1. Both lockfiles passed the local audit and all five probe scenarios passed again. The standalone Windows release measured 5,370,368 bytes. Compared with `rho` alone, six normal package/version pairs were additional: `rmcp`, `serde_path_to_error`, `sse-stream`, `tinyvec`, `unicode-general-category` and `unicode-normalization`. This is still not an integrated size measurement.

## Historical observations at 100cfb5 (initial SDK 3.5.1)

Windows, Cargo 1.101.0, release LTO and stripping matching rho. The client exchanged `initialize`, `notifications/initialized`, `tools/list` and `tools/call` over Streamable HTTP with JSON responses. The server checked the query string and exact search arguments. An extra unrelated tool was ignored. Missing, duplicate and paginated discovery were rejected before a call. A tool error carrying the expected citation was still rejected. The synthetic descriptor serialized to 257 bytes, not a model token count.

- `rho` 0.95.0: 12,575,232 bytes; 14 direct normal dependencies. Warm release build: 4.06 s.
- Probe: 5,106,176 bytes; first release build in its separate target directory: 173 s. Do not subtract these timings or add these executable sizes. Neither measures integrated overhead.
- Compare `cargo tree --offline --locked -e normal --prefix none` for `-p rho` versus `--manifest-path $manifest`, deduplicating package name/version pairs and excluding each root. Of 105 probe dependencies, 102 also appeared among rho's 223. The three additional pairs were `rmcp 3.5.1`, `sse-stream 0.2.6` and `chrono 0.4.46`. This excludes build and dev edges and does not measure feature unification.

## Limits

Trusted fixture only. No TLS handshake, SSE response, approval gate, production response limits, dynamic schema validation or live provider was tested. Rejecting a second page is a fixture constraint, not a pagination implementation. Next compare equivalent rho builds with and without an adapter; verify denial sends zero tool calls before permitting external traffic.
