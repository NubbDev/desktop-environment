---
trigger: always_on
description: Match the project's idiomatic Rust 2024 coding style across all crates and binaries.
---

# Rust Coding Style Rule

- **Flat control flow:** Prefer Rust 2024 `let`-chains (`if let Some(a) = ... && let Some(b) = ...`) and `let Some(x) = ... else { return ...; };` early returns over deeply nested `if let` / `match` blocks.
- **Nested domain enums + `From`:** Group events/actions by domain (`WindowAction`, `MonitorAction`, `ShellAction`, `ImageAction`) with `impl From<SubEvent> for ParentEvent` so call sites use `.into()`. Prefer named struct-style fields on variants.
- **Explicit conversions over opaque macros:** Prefer standard `From`, `TryFrom`, `TryInto`, and `FromStr` implementations over proc-macros that hide generated enum variants.
- **Ergonomic free-function constructors:** Provide free functions (like `build_window(state)`, `interactive(...)`, `pill_region(...)`) so callers avoid verbose turbofish syntax.
- **Small private UI helpers:** Break complex `view()` closures into small private helper functions (`bar_pill`, `create_stat`, `media_controls`) so the top-level layout reads cleanly.
- **Tight visibility:** Use `pub(super)` and `pub(crate)` for internal plumbing; only expose `pub` items intentionally part of a crate's public API.
