# `physics.observation-wall`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `physics.observation-wall` | 120 s | `crates/ferroan-physics/src/bounded_observation.rs` | hard | no | Test-harness bound only; no production path reaches it. The Q402 bounded observations re-run the test binary as a child under a `prlimit --as` cap and wait for it. The cap is the child's first guard, but a child whose growth the allocator does not refuse would wait forever, so the parent allows this wall time, then kills the child and records the timeout. The findings show operations with no internal bound, so the wait needs its own deadline. C# has no matching cap. |
