# D25

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D25 | How viewers get assets | Four delivery modes: `open` (anyone with the UUID, as Second Life's CDN; the default), `session` (a logged-in session's token), `scene` (only what the region has shown that avatar; built once Ferroan has its own regions) and `region` (through the region's caps, as OpenSim does today, and always for C# regions) | Settled by the maintainer on 21 November 2026. No mode stops a viewer copying what it is sent, and the operator guide says so. Design: [ASSET_SYSTEM.md](../ASSET_SYSTEM.md) §8 |
