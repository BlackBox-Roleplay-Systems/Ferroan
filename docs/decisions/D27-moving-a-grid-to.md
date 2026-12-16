# D27

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D27 | Moving a grid to and from the new asset system | Import from every Tranquillity backend, from OAR and IAR archives and from region cache files, with a dry run that writes nothing and reports the store's health. Two-way sync with a Tranquillity backend (a full copy, then shadow, cut-over and write-through), and an export that C# Robust serves. Packaged as a one-command Docker Compose bundle (`ferroan-robust`, SeaweedFS, SQLite) for small grids | Settled by the maintainer on 21 November 2026. This is how the Phase 1 gate's "switch back at any time" holds for a backend whose storage is Ferroan's own (D23). The return trip loses what the C# backends cannot hold: classes, history and tombstones. Design: [ASSET_SYSTEM.md](../ASSET_SYSTEM.md) §10 and §11 |
