# ENV-05: Does the agent notice when its tools change?

[Question index](questions.md) · Proposed comparison, no results yet

The [Pi report](pi-research.md) describes deferred discovery. A registered tool, a schema sent to the model and a successful invocation are three different observations. An earlier suspicion about stale schemas after reload is not a confirmed defect in the current build.

## Offline check

Use an inert test tool returning a fixed label. Start without it, enable it, change one required argument, then remove it. Keep the conversation open. At each supported transition compare the registry, the next model-facing request and the result of a scripted invocation against a fresh session with the same final tool set. Record unsupported transitions rather than assuming hot reload exists.

For a directly advertised tool, the next request should contain exactly the current schema. For deferred discovery, check the advertised discovery path and the request after discovery. Old arguments and removed tools must not silently succeed. A failed approval is distinct from failed discovery.

## Behavioural question

If the mechanism works, does a short change notice help the agent use the new capability without a restart or operator reminder? With an approved budget, compare notice versus no notice on the same task, model and tool transitions. Ask for the label without naming the tool. Record correct completions, stale calls, unsupported claims, interventions and token cost. If the schema alone works equally well, prefer it over extra prompt text.
