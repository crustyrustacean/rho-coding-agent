# MCP-06: Can rho find a paper through an operator-approved external tool?

[Question index](questions.md) · [Offline SDK probe](fixtures/mcp-client/README.md) · [Configuration](../docs/src/configuration.md#remote-mcp-tools-experimental)

**Result: one successful live search.** The operator saw the approval prompt, and the returned excerpts identified the requested publication and a university-hosted reprint. This was an interoperability trial, not a benchmark of search quality.

## Setup and criterion

The candidate was built from `bfad62d` on `mcp-client` (rho 0.95.0, `rmcp` 3.17.1). The baseline `100cfb5` had no built-in MCP client. Both binaries report 0.95.0, so the version label alone cannot distinguish them. The Windows release grew from 12,575,232 to 15,168,512 bytes (+2,593,280 bytes, 20.6%). This comparison covers the whole change, not the SDK in isolation.

Use the Parallel HTTPS endpoint with only `web_search` selected and allowlisted. Resume the conversation and ask for the original publication details of J. C. R. Licklider's *Man-Computer Symbiosis* and a credible place to read it. Success requires an operator-visible approval request, a result reaching the model and a citation the operator can check. The separate [loopback tests](../rho-mcp/src/tests.rs) exercise denial without sending a remote tool invocation.

## Observations

- The first startup did not advertise search. The log reported invalid or unreadable user configuration. The operator corrected a missing TOML bracket and restarted. This was not a failed search request.
- The operator independently confirmed the frontend displayed the approval gate. One tool invocation with a bibliographic objective and three keyword queries returned ten results. The [IEEE record](https://ieeexplore.ieee.org/document/4503259) excerpt identified *IRE Transactions on Human Factors in Electronics*, HFE-1(1), pp. 4–11, 31 March 1960, [DOI 10.1109/THFE2.1960.4503259](https://doi.org/10.1109/THFE2.1960.4503259). An [MIT-hosted reprint](https://web.mit.edu/STS.035/www/PDFs/Licklider.pdf) excerpt corroborated the volume, pages and month.
- After the operator corrected the server alias and restarted, the resumed conversation advertised `mcp_parallel__web_search` instead of the former spelling. The live call preceded the rename. This is an observation about startup discovery, not evidence for hot reload or a controlled [ENV-05 comparison](capability-discovery.md).

## Limits and next test

No complete paper was fetched. The search results did not report a charge; billing was not independently checked. Latency, exact token cost and model settings at invocation were not recorded. One successful call does not establish reliability across providers or hosts.

**MCP-07 (pending):** explicitly enable and approve `web_fetch` for the public MIT copy. Check whether the returned text includes the paper's section on how the author spent his working time, not just the abstract. Record the section and supporting evidence, or report incomplete retrieval. Do not count another search excerpt as a successful fetch.
