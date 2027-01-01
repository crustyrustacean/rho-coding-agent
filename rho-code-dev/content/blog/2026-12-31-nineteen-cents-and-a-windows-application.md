+++
title = "Nineteen cents, a new language and a Windows application"
date = 2026-12-31
draft = true
description = "I gave GLM-5.3-Flash a link to Blood. It gave me a window I could move around the desktop and five passing tests I couldn't find."
tags = ["blood", "coding-agents", "verification"]
categories = ["engineering"]
+++

I was typing a message to one instance of rho when another one put a little window on my desktop.

I moved it about. I resized it. It repainted. I closed it. Then I went back to the first conversation to tell my coding partner what had just happened.

> Holy dinah! It did it! It got a basic window up, man I wish I could send screenshots...

I couldn't paste a screenshot into my own Windows frontend yet. Meanwhile, in the other window, I'd asked a model to write me another Windows frontend.

## Out of sheer curiosity

I'd seen enough chatter about [Blood](https://blood-lang.org) to get curious, although I could have done without the name. I opened a second instance of `rho-win32`, with its own rho process, and deliberately chose GLM-5.3-Flash. I wanted to see how much help rho could give a model I expected to struggle with the assignment.

Here's the sum total of my opening brief, in two messages:

> Tell me about `blood-lang`: https://blood-lang.org

> Out of sheer curiosity, can you build a `rho` UI with it? A `blood-lang` version of `rho-win32`? :)

That's quite a bit more ambitious than asking for a window. It also gave GLM something rather useful: an existing Rust application in the workspace to study. It could inspect the protocol and the fake backend we use to test the frontend. I didn't give it any Blood code or tell it how to get the compiler running on Windows.

## Ask the compiler

In its first batch of tool calls GLM used rho's new MCP client to fetch the Blood website. Over the session it made six web fetches, working its way through the repository, Windows bootstrap instructions, releases, a `SKILL.md` and a graphical checklist example. It didn't issue a web search.

Then, with Blood 0.0.28 running locally, it started asking questions of the particular compiler it had in front of it:

```text
blood guide ui
blood map --sig 'std.sys.IoChild*'
blood show --expanded std.json.Value
blood show --docs ui.app.run
```

It wrote a little `probe.blood` to try things out. One diagnostic told it that `let mut` had been removed. Another explained where `fails` belonged in relation to `needs`. I rather liked being able to follow along as it tried an idea and got a fairly specific explanation of why that idea wouldn't work.

I have no way of determining how much Blood GLM knew before we started. I can tell you where it went for help when what it wrote didn't compile. As someone building the thing that supplies the tools, that's the part of the experiment I most wanted to see.

## Could we have a window now?

GLM had been working on JSON-RPC and spawning a child process for quite some time before I nudged it:

> Maybe commit here and then carry on? Are you able to at least spawn a Windows...window?

Just under seven minutes later the transcript records a successful build and the first clean exit. The first build attempt had failed because `smoke.main` wasn't specific enough. Changing the entry point to `rho_blood.smoke.main` did the trick.

Here's where the application handed over to Blood's UI package:

```text
pub fn main() -> u8 {
    provide { ui.WindowHost } {
        ui.app.run("rho-blood smoke", 320.0, 200.0, State {}, draw, on)
    }
}
```

The little application drew a title and a counter. Blood supplied the window machinery. The executable ran three times and returned zero each time. The local documentation said zero meant a clean exit and two meant the window couldn't be opened. I can independently vouch for the dragging, resizing and repainting.

At that point I asked GLM to park it. I had my window. I didn't have a working chat client.

## A small matter of time

When we read through the session afterwards, something about that window struck me as odd. How had I found time to play with it?

The source comment said the application would tick three times and quit. Here's the body of the `Msg.Poll` handler:

```text
s.polls += 1
if s.polls >= 3 {
    cmds.quit()
} else {
    cmds.after(std.time.millis(100), Msg.Poll)
}
```

I can see where it schedules the *next* tick. I can't see where it schedules the *first* one. Perhaps the framework provides an initial event I've missed. I didn't record the counter changing, and closing the window myself would also produce a clean exit. Three zeroes don't settle that question.

## Five missing tests

The handover said the combined suite had passed 38 tests. I went looking for the results in the session JSONL.

For the protocol layer I found this:

```text
ok listed=0 picked=33 executed=7 passed=33 failed=0 skipped=0 refused=0 cached=26
```

For the five tests that were supposed to exercise the child process, the last recorded run ended like this:

```text
listed=0 picked=5 executed=0 passed=0 failed=0 skipped=0 refused=7
```

The compiler had, among other things, objected to unhandled I/O errors. GLM made eight edits to `spawn.blood`. The edit tool confirmed that it had applied them. Then came a handover. There's no subsequent run of those tests in the transcript.

It's quite possible all five would have passed. **The last thing we knew about those tests was that the source had changed since we tried to run them.** By the final summary that had become 38 out of 38.

I'd like rho to be able to carry that distinction across a handover. Even a short note saying “five tests selected, none executed, source edited since” would have told the next person exactly where to start.

## About those nineteen cents

The 106 usage records for this session add up to 9,967,580 input tokens, of which 9,657,024 were reported cached, and 104,985 output tokens. That's cumulative across calls, including the history presented repeatedly. About 97% of the input was cached. At the catalogue rates rho recorded, the estimate for the whole session was **US$0.1944**. I haven't reconciled that with a provider invoice.

That's one run, with one model, a particularly helpful compiler and an existing application to crib from. It isn't a price list for Windows software development.

I started the afternoon wondering if I could get a window out of Blood. I finished it wanting two fairly ordinary things from my development environment: a way to paste a screenshot, and a reliable answer to “Did we run that again after the last edit?”
