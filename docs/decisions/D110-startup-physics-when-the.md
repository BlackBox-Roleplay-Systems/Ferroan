# D110

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D110 | `[Startup] physics` when the value is not Jolt | Ferroan logs one warning naming the setting and the value, and runs Jolt. ubODE, BulletSim and any other value take that path | D9 still stands: BulletSim, ubODE, POS and basic physics are not ported. The shipped default is ubODE. The Jolt module loads nothing unless the value is exactly `Jolt`. Settled by the maintainer on 26 November 2026. P3.2c. [PHASE3-PHYSICS.md](../plans/PHASE3-PHYSICS.md) section 5, item 8 |
