# MCP-06: Can rho find a paper through an operator-approved external tool?

[Question index](questions.md) · [Offline SDK probe](fixtures/mcp-client/README.md) · [Configuration](../docs/src/configuration.md#remote-mcp-tools-experimental)

**Result: one successful live search.** The operator saw the approval prompt, and the returned excerpts identified the requested publication and a university-hosted reprint. This was an interoperability trial, not a benchmark of search quality.

## Setup and criterion

The candidate was built from `bfad62d` on `mcp-client` (rho 0.95.0, `rmcp` 3.17.1). The baseline `100cfb5` had no built-in MCP client. Both binaries report 0.95.0, so the version label alone cannot distinguish them. The Windows release grew from 12,575,232 to 15,168,512 bytes (+2,593,280 bytes, 20.6%). This comparison covers the whole change, not the SDK in isolation.

Use the Parallel HTTPS endpoint with only `web_search` selected and allowlisted. Resume the conversation and ask for the original publication details of J. C. R. Licklider's *Man-Computer Symbiosis* and a credible place to read it. Success requires an operator-visible approval request, a result reaching the model and a citation the operator can check. The separate [loopback tests](../rho-mcp/src/tests.rs) exercise denial without sending a remote tool invocation.

## Reproducing the tool selection

The vendor setup guide covers both application development and tools for an existing agent. These trials used the latter: rho's generic MCP client, not a Parallel SDK or an application API key. The vendor's documentation-only service is a different endpoint. Tool availability and billing can change; check the [Parallel documentation](https://docs.parallel.ai/) before a separately approved run.

For MCP-06 the server query and client allowlist both selected only `web_search`. For MCP-07 the following server block selected both tools in the existing user-level MCP configuration. The query replaces the server's default list; the local allowlist independently limits what rho registers. Use one comma-separated `tools` parameter, exact names and no trailing slash after `/mcp`. Restart before checking discovery. Do not put credentials in the URL.

```toml
[mcp.servers.parallel]
enabled = true
url = "https://mcp.parallel.ai/mcp?tools=web_search,web_fetch"
allowed_tools = ["web_search", "web_fetch"]
```

Use search to locate public sources and fetch to inspect a known URL when search excerpts are insufficient. Check the returned section and source, not just the document title. Neither operation is for private service addresses or local files. Other vendor tools, authentication flows and migration options were outside this trial. Compare the [independent server pilot](brain-pilot.md) for a different use of the same client.

## Observations

- The first startup did not advertise search. The log reported invalid or unreadable user configuration. The operator corrected a missing TOML bracket and restarted. This was not a failed search request.
- The operator independently confirmed the frontend displayed the approval gate. One tool invocation with a bibliographic objective and three keyword queries returned ten results. The [IEEE record](https://ieeexplore.ieee.org/document/4503259) excerpt identified *IRE Transactions on Human Factors in Electronics*, HFE-1(1), pp. 4–11, 31 March 1960, [DOI 10.1109/THFE2.1960.4503259](https://doi.org/10.1109/THFE2.1960.4503259). An [MIT-hosted reprint](https://web.mit.edu/STS.035/www/PDFs/Licklider.pdf) excerpt corroborated the volume, pages and month.
- After the operator corrected the server alias and restarted, the resumed conversation advertised `mcp_parallel__web_search` instead of the former spelling. The live call preceded the rename. This is an observation about startup discovery, not evidence for hot reload or a controlled [ENV-05 comparison](capability-discovery.md).

## Search limitations

No complete paper was fetched. The search results did not report a charge; billing was not independently checked. Latency, exact token cost and model settings at invocation were not recorded. One successful call does not establish reliability across providers or hosts.

## MCP-07: Can a targeted fetch recover evidence beyond the abstract?

**Pass for targeted retrieval.** After configuration and restart, both `mcp_parallel__web_search` and `mcp_parallel__web_fetch` were advertised. One `web_fetch` request for the [MIT-hosted PDF](https://web.mit.edu/STS.035/www/PDFs/Licklider.pdf) returned excerpts from section 3 of *Man-Computer Symbiosis*, “Need for Computer Participation in Formulative and Real-Time Thinking.” The result also included material from a different paper in the volume. Section attribution matters.

Licklider tracked his own work in spring and summer 1957. He estimated that preparing to think occupied about 85% of what he classified as thinking time. For example, reconciling six experiments that measured speech-to-noise ratio differently took hours; interpreting the comparable results took seconds. He explicitly questioned whether his experience was typical.

The criterion was recovery of the working-time study via document fetch, not a second search. The service returned no errors, but `full_content` was null. This does not demonstrate full-document retrieval, a fresh download from MIT, or how often other PDFs will yield usable text.