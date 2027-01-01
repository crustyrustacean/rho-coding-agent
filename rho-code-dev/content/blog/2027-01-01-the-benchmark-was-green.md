+++
title = "The benchmark was green. The window was lagging."
date = 2027-01-01
draft = true
description = "A keystroke in rho-win32 was enough to lay out an entire conversation. Our performance test stopped the clock just before Windows painted it."
tags = ["win32", "performance", "testing"]
categories = ["engineering"]
+++

I finally got to announce, with some enthusiasm, that I could copy and paste in `rho-win32`. I could select text too. A little further down the same conversation I was reporting that the clipboard sometimes contained yesterday's news, a table was still raw Markdown, and typing into the chat had become decidedly laggy.

I had a pretty good test case handy. I'd been talking to rho for days.

We also had an automated scenario with the reassuring name `typing_stays_quick_with_a_long_context`. It was green.

## What had the test been waiting for?

The performance notes I asked jinn to write up contain a lovely detail about the test harness. It sent a burst of keyboard input and posted a marker to the window's message queue. Once the application had processed the marker, the harness could stop the clock. Twenty keystrokes took about 21 milliseconds in one of those runs.

How many paints did that include?

Zero.

Processing a key can invalidate part of a window. That tells Windows there's an area that needs painting. The application can return from handling the key with the work of drawing the result still outstanding. In the ordinary message loop, Windows generally delivers `WM_PAINT` when there's no higher-priority work left in the queue. A posted marker can get through first.

```text
Handle the keys and invalidate the window
Process the posted marker
Stop the clock
Paint the window
```

I was sitting on the wrong side of the stopwatch.

The revised harness uses `RedrawWindow` with `RDW_UPDATENOW` to force the pending paint before it stops timing. That gives us a way to measure the application's rendering work. It still doesn't tell us exactly when a pixel lit up on my monitor, or imply that twenty key events produced twenty separate frames. Windows can combine invalidations. For finding out why the paint was expensive, getting it inside the measurement was a pretty good start.

## I changed one character. What else changed?

The transcript hadn't changed at all. Nevertheless, when the composer triggered a repaint, the frame builder called `layout::blocks` to turn the entire conversation's Markdown into rows. Then it did it again to work out the selection ranges.

For each text row the renderer created an `IDWriteTextLayout`. DirectWrite had to work out line breaks and shape the glyphs. We asked for the metrics so we could position the rows. A single row might be a 13 KB fenced code block.

Then we submitted every row to Direct2D, including the ones several screens above and below the bit I could see.

There's a line in the notes I'd like to keep handy:

> A clip is not a cull.

A clip tells the renderer where it's allowed to draw. By the time we told Direct2D to draw a layout inside that clip, we'd already paid for parsing, shaping, measuring and submitting it. We knew the bounds of the row. We could have decided not to submit it at all.

## What can we keep from the last frame?

The fix divides that question among the parts of the application that can answer it.

**Has the transcript changed?** The transcript keeps a generation counter. Its mutating methods call a private `touch()` to advance it. There's a test that exercises the known mutators by name. That's a useful place to look when adding a new way of changing a message.

**Can we reuse the Markdown rows?** The application remembers the last result of `layout::blocks`. The transcript generation alone isn't enough to identify it. There are also editable redirect drafts which feed into those rows. Typing in one of those *should* change the result. Typing in the ordinary composer shouldn't.

**Can we reuse a DirectWrite layout?** The renderer keeps the layout and measured height for a row, taking account of its content, the available width and the format scale. The first cache missed that last detail. A zoom test caught the renderer serving up text at the old size. I like that test almost as much as the typing test.

Finally, before calling `DrawTextLayout`, we check whether the row intersects the visible body of the window. Scrolling changes which rows make the cut. It doesn't require us to work out how to spell the entire conversation again.

## What we measured

These are the figures reported for the `rho-win32` release build at 100% DPI on one machine. The fixture was ten turns with a 13 KB reply per turn, about 130 KB of transcript and roughly forty rows.

| Stage | Time for one paint |
|---|---:|
| Original | 12.7 ms |
| With Markdown row reuse | 12.7 ms |
| With DirectWrite layout reuse as well | 6.2 ms |
| With off-screen rows culled as well | 2.9 ms |

That's about **4.4 times as fast** for the measured paint. Back in the same long conversation, I could type comfortably again.

There are two numbers I'd be careful with if I were trying to reproduce this result.

First, the separate timing for `layout::blocks` went from 11.2 milliseconds to 41 microseconds on a cache hit. That's a spectacular improvement for that operation. Yet the first two whole-paint figures are identical. If the original frame really paid 11.2 milliseconds twice, it couldn't have fitted into 12.7 milliseconds. I'd like to collect the call counts, cache state and timings inside the same frame before assigning a share of the savings to the parser.

Second, the revised twenty-keystroke scenario came in at 16 milliseconds **including** a forced paint. I'm resisting the temptation to put that alongside the old 21 milliseconds and calculate a percentage. We'd changed the finish line. I'd want the new harness on both revisions for that comparison.

## What I would measure next

I'd hold the viewport size constant and try 1, 10, 50, 100 and 250 turns. At each size I'd measure a warm composer repaint, a wheel scroll and an incoming chunk of a streaming answer separately. I'd also try the same amount of text split between many short paragraphs and one enormous code block.

There's a reason for each of those cases. We still copy strings and position rows on each paint. Scrolling brings different layouts into view. A streaming answer really does change the transcript, so I'd like to know how much historical Markdown we revisit on a cache miss. And while a long code block is remarkably cheap to skip when it's off screen, appending a line to it can mean shaping the whole block again.

For anyone following along in `rho-win32`, the notes point to v0.6.0, commits `a0ca03b` and `20e6a75`, and `typing_stays_quick_with_a_long_context` in `tests/e2e.rs`. Set `RHO_PERF=1` for the per-phase timings. The remaining per-paint copying and control layouts are tracked in issue #11.

I'm quite content to leave some of that work until it bothers us. I can type again. The question I'll take with me to the next frontend is the one I wish I'd asked when the first performance test went green:

**When the stopwatch stopped, had we drawn anything yet?**
