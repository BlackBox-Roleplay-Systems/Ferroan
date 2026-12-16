# D11

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D11 | Reusing Aurora Viewer | Withdrawn by D162: Aurora Viewer is a reference only, and no Aurora code is copied. Was: reuse Aurora's Rust crates where the code is the same on both ends: LLSD, message template code generation, prim volumes | Copied files keep Aurora's notices and record the Aurora revision. Viewer-side logic is a reference for the region server, whose circuit differs. `ferroan-bot` adapts Aurora's login, XML-RPC and circuit because the bot is a viewer |
