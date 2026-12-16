# D95

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D95 | Acknowledge a local Presence login only after its row is stored | When MySQL refuses a statement (for example a deadlock, lock timeout or read-only server), its provider returns false. Pin8 still reports login success (TB126). No viewer or server needs that result. Ferroan leaves the session out of the cache and fails closed, as Pin8 does when Store throws. The PostgreSQL fixture records the Pin8 result and both SQL providers test the refusal. Future login and Gatekeeper callers must map `Ok(false)` to GridProblem / "Unable to login presence" and `Err` to InternalError. With duplicate presences disabled, the login port must preserve per-user serialization and clear all cached sessions of the replaced user. Pin8 can leave an older session visible after replacement. HTTP login remains refused. Recorded by Q26d. | Approved by the manager, 25 Nov 2026 |
