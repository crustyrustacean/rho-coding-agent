+++
title = "What I want from rho"
date = 2026-12-30
draft = true
description = "A one-line edit, a missing clipboard and why I want a pair programmer who can help me work out what to build."
tags = ["pair-programming", "engineering", "research"]
categories = ["engineering"]
+++

I recently asked rho to save a prompt as a Markdown file so I could carry it over to another project and give it to another instance of rho.

I'd have preferred to copy and paste it.

By this point I'd got a Rust coding agent talking to a remote service over MCP. It could find a paper published in 1960, retrieve the relevant passage from a university archive and discuss it with me. Meanwhile, at my end of this rather sophisticated arrangement, I was having trouble getting text in and out of a Windows application.

I think I've got my next development priority sorted.

## I rarely know what I want up front

I struggle with programming. I also worry about how much of it I lean on AI to do for me. I can end a very productive afternoon with a substantial pile of Rust, a green test suite and an uneasy feeling that I couldn't explain why half of it was there.

One response would be to get much better at specifying the software I want before I ask an agent to build it. That would certainly help. It would also leave out a part of programming I particularly enjoy: finding out what the problem is.

Here's an example. I was watching a model use rho to work on another project. It seemed to be having an awful time editing files. It hit the agent's iteration limit three times. My first thought was that I'd picked a model that wasn't particularly good at editing.

We had a session log, so we counted. Of 47 calls to the editing tool, 44 succeeded. One of those successful calls came back with nearly 60,000 characters of feedback.

What on earth did we have to say about a single edit?

## One line in, 887 lines out

We made a file with 532 numbered lines and inserted one line just before line 90. The old feedback code reported 444 additions and 443 removals.

The file on disk was fine. To describe the change, I'd compared line 90 of the old file with line 90 of the new one, then 91 with 91, and so on. After the insertion, I was comparing each line with its neighbour. We also sent back a fresh set of editing references covering the whole stretch of apparently changed text.

Once we aligned the two sequences of lines, the same experiment reported one addition and no removals. The combined diff and editing references went from 26,848 bytes to 450.

That's a result for one synthetic file. I still don't know how much that extra reading affected the model, or whether better feedback would have saved it a single trip to the iteration limit. It had also spent quite a bit of time looking through dependency sources.

But I now understand something about my own editor that I didn't understand when I sat down. And there's a test in the working tree that will complain if we start doing it again.

I'd have had a hard time writing a specification for that afternoon's work.

## The other half of the conversation

The paper rho found was J. C. R. Licklider's [*Man-Computer Symbiosis*](https://doi.org/10.1109/THFE2.1960.4503259). One of his aims was to bring computers into what he called *formulative thinking*. By the time you've managed to state a problem precisely enough to hand it to a computer, you may already have done a good deal of the interesting work.

That's where I want company.

Sometimes I want to ask whether a crate is a reasonable fit, look at the alternatives and decide to leave well enough alone. Sometimes I want to work through a compiler diagnostic. At the end of the day I might want a second pair of eyes on a Git diff, particularly if the most useful advice is that three of those files have no business being in the commit.

I'm quite happy for rho to run the tests and count the lines. I'd like it to show me the evidence, tell me what it couldn't establish and leave room for me to say, halfway through, “Hang on. I think we're asking the wrong question.”

That's what I mean when I say I'm building a pair programmer. I have very little interest in building a software factory that does away with my end of the conversation.

## Back to the clipboard

So the next place I want to spend some time is `rho-win32`. I want to select text, cut it, copy it, paste a multiline example without accidentally sending it, and carry a useful answer into another application. Then I'd like to drop a patch into the conversation or paste a screenshot for a model that can see it.

That last one would be particularly handy while working on `rho-win32` itself. Have you ever tried describing a slightly clipped Windows control to someone who can't see your screen?

The question I want to ask at the end of a session is simple: **Do I understand my software better than I did when I sat down?**

For the moment, I'd settle for Ctrl+V.
