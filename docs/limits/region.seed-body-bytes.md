# `region.seed-body-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.seed-body-bytes` | 64 KiB | `crates/ferroan-client/src/caps.rs` | hard | no | The seed POST and the event-queue poll body (routes `seed` and `poll`) are read up to 64 KiB. The cap layer bounds neither at the pin: `SeedCapRequest` (`BunchOfCaps.cs` 334-425 at Pin10 `7dbaf74dd6`) deserializes `httpRequest.InputStream` with `OSDParser.DeserializeLLSDXml` and the poll handler ignores the body, so the bound is Ferroan's own. A seed is a short list of capability names — the two environment names the light-share push reads (`EnvironmentSettings`, `ExtEnvironment`, 400-405) ride in it — and `MAX_SEED_NAMES` (256) bounds the count after the read. `region.cap-body-bytes` (8 MiB) covers every capability POST other than the seed. [D67](../DECISIONS.md). |
