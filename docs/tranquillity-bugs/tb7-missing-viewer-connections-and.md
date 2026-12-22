# TB7

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB7 | 19 Nov 2026, maintainer Ferrobot tests | `Scene.LoginArrivals.cs`, `ActivityDetector.cs`, `PresenceDetector.cs` and GridUser connectors/handlers | Missing viewer connections and region crashes left users online | `4de23a806d` / `dfd2353889`, [PR #428](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/428), on `develop` | `f67db54399` (Pin4) | Actual watcher states and startup connector request bytes in `fixtures/pin3/lifecycle.json`; Rust deadline, session protection, zero setting and nonfatal startup tests. Phase 1 GridUser handler/store work remains recorded in TASKS.md. Pin4 regenerate: same observations, revision field only |
