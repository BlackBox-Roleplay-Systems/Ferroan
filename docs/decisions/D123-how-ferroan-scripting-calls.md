# D123

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D123 | How `ferroan-scripting` calls Linden's SLua engine | A small C interface over Linden's executor, in `ferroan-scripting`. The Rust crate calls only that interface. Every `unsafe` block on the Rust side of the boundary has a `SAFETY` comment. The C++ shim is the D13 exception | `Executor` is C++, about 3,100 lines, and parts of it read VM internals the C API does not expose. Rebuilding it in Rust was the other option and is not the work. The shim is MIT (D162; GPL-3.0-or-later under D4 until 9 December 2026) and links Linden's MIT engine. The same C signatures could later serve the C# work D1 describes. Since D162 the shim is MIT, so that work may reuse it with its notice. Settled by the maintainer on 26 November 2026. P4.1b, P4.1c, P4.3, P4.27a and P4.27b. [PHASE4-SCRIPTING.md](../plans/PHASE4-SCRIPTING.md) section 6, Q5 |
