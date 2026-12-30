---
trigger: always_on
description: Keep Rust source files small by limiting each file to at most 2 structs.
---

# File Structure Rule

- Every Rust source file MUST define **at most 2 structs**.
- Keep each struct together with its `impl` blocks in its own focused file; do not accumulate unrelated structs in a single file.
- If a file would need a 3rd struct, split it into a separate module/file and re-export from `mod.rs`.
