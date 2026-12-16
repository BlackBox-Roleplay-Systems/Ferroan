# D156

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D156 | Body rotation quaternions passed to Jolt (Q123) | Normalize usable rotations before body creation, pose updates, overlap queries and kinematic moves. The actor retains the supplied components for its pose and carry decisions. Compare native motion with Pin9 given the same unit rotation. | Pin9 forwards non-unit rotations into native operations that assume a unit quaternion. Viewers send unit rotations. Section 1 of AGENTS.md permits this deliberate difference for unsupported input. Decided by the manager on 2 December 2026. See [TB247](../TRANQUILLITY_BUGS.md) and the [rider recording](../found/Q123.md). |
