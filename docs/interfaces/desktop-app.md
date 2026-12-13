---
title: Desktop App
summary: A window that shows and edits the catalogue of intents, and records what a codebase decides about them.
layer: leaf
parent: interfaces
tags: [desktop, interfaces]
---

# Desktop App

`alloy-desktop` is a window for reading and editing intents and the reasons for them.
It works beside the code, like the [[cli|command-line tools]], and reads the same files: a
git checkout of the catalogue, and the `.intent/` records of a codebase. There is
no server behind it.

It has four pages:

- **Overview** counts what the catalogue holds and lists what needs a look.
- **This codebase** groups the intents by how they stand in the open codebase:
  which need attention, which are held, which nobody has checked, and which the
  codebase declined or put off. It is there only when a codebase is open.
- **Intents** shows one intent with its reasons, costs, evidence, examples and
  sources, and what this codebase decided and found.
- **Knowledge** shows the claims that intents rest on, which intents depend on each,
  and the broader threats that other threats are a case of.

## What can be changed

A person can decide about an intent for the open codebase: adopt it, decline it or
put it off, say how the codebase does it and where it applies, and record what they
found when they looked. Changes wait in a bar at the bottom of the window until
they are saved. Saving writes the codebase's `.intent/` records, in the way that
`assay` does. The developer commits them.

A person can also edit the catalogue: create an intent, change its title, strategy,
capability, threat, expectation and tradeoff, its evidence, its status and confidence,
and what it specializes, is related to or replaces. Saving changes the intent's own
file in the catalogue, and only the lines that the edit is about. It is the same file
that a person edits by hand, and the change shows in git like any other.

One save can cover both. The window names the files first, and writes none when a part
cannot be saved. The developer commits the catalogue and the codebase, each in its own
repository.

Two intents can share a reason, and a threat can be one case of a broader threat. A
person makes such a claim from the words of an intent or writes a new one, and it gets a
file of its own in the catalogue. The window says how many intents use a claim before
its words change, because they change for all of them.

What a file of the catalogue has no place for, such as a second threat for one intent,
is not offered.

## Working beside other programs

The window shows the files as they were when it read them. **Read again** reads
them again, after `assay`, git or an editor changed them. It waits while there are
unsaved changes, so that none are lost. When a file changed on disk since it was
read, saving changes to that file is refused and nothing is written. Closing the window
with unsaved changes asks what to do with them.

It reads the catalogue's files as they are on disk, and says so when they have
changes that are not committed. The command-line tools read a commit.

## Related

- [[cli|CLI]] for `assay` and `smelt`.
- [[architectural-decision]] for why there is no server.

Up: [[interfaces]]
