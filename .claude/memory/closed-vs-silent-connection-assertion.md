---
name: closed-vs-silent-connection-assertion
description: A "connection was closed" assertion must tell CLOSED (EOF / TLS error) from SILENT (read timeout); a helper returning "no message" for both passes when nothing closes.
metadata:
  type: feedback
---

A test that asserts "Claudesk closed the connection" must distinguish **closed** (the read
returns EOF, or the TLS error a refused handshake surfaces as) from **silent** (the read timed
out with nothing). A helper that returns "no message" for both makes every close assertion pass
on a connection that is still open and merely quiet.

**Why:** M21 WP2 Phase 2 (2026-12-18). The controller tests' `next()` returned `None` on EOF and
on a 2 s timeout, so 12 "closed" assertions were green over nothing. A mutant that stopped
closing the replaced connection (`std::mem::forget` on its close sender) survived. It looked
fine because the real code did close; only the mutant showed the assertion could not fail.

**How to apply:** in any socket / TLS / PTY / stream test, read through a helper that returns
three outcomes (`companion_link::controller` tests: `read() -> Closed | Silent | Msg`) and
assert the close with one that requires `Closed` (`closed()`, which skips pings and treats any
other message or a timeout as NOT closed). When a close is preceded by a reply (a refusal
`result`, an `unpair` answer, queued pushes), read up to that reply first, then assert
`closed()`. Prove it with a mutant that removes the close, per [[verify-the-mutation-landed]];
the same "could this pass if the code were deleted?" question as
[[behavioral-test-can-still-be-an-equivalent-mutant]].
