# D26

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D26 | Clean-up of assets | Assets have a class (`original`, `foreign`, `bake`, `maptile`, `remote`). Deletes leave tombstones that can be restored during a grace period. Grid owners write their own clean-up policies, within floors the server enforces: nothing referenced or pinned is purged, quarantine comes before purge for at least 7 days, an original must be unreferenced for at least 90 days, a new policy reports before it acts, and tombstone rows are kept. Owners may raise the floors, never lower them below the hard minimums | Settled by the maintainer on 21 November 2026. Originals are only reported until the reference index exists (AS11). Design: [ASSET_SYSTEM.md](../ASSET_SYSTEM.md) §7 |
