# D13

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D13 | Rust first | All Ferroan code is Rust, including tools, scripts, test helpers and CI tasks (`cargo xtask`). Another language needs an entry here with the reason | Allowed now: the C# oracles under `tools/*-oracle` (reference, schema, config, http, asset, griduser, regionstore, shard, walk, jolt and jolt-config; each must run OpenMetaverse, Nini or Tranquillity C# code to produce the expected result) and the Tranquillity capture patch, because they must run or change C# code. `tools/script-oracle` (P4.19) is one of those oracles: it runs a real Phlox engine, and YEngine when asked, on a Tranquillity test scene through the pin's `SchedulerHarness`, and ordinary CI does not start it. The live harness builds and runs Tranquillity but is itself Rust; Jolt and the SLua engine (D8). The C++ shim over Linden's executor, in `ferroan-scripting`, is D123 |
