# `region.environment-altitudes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.environment-altitudes` | 3 altitudes | `crates/ferroan-scene/src/viewer_environment.rs` | hard | no | Pin10 reads at most three and the port reads at most three with it: `ViewerEnvironment.cs` 356-364 copies `for(int i = 0; i < alt.Count && i < 3; ++i)` and `SortAltitudes` 370-388 sorts those three, so the count the cell allocates is fixed and no refusal is added. A document carrying more is read exactly as the pin reads it — the first three, sorted — and the truncation is reported here, because the pin truncates silently and a bound that drops input without a readout is the one this file exists to prevent. `region.environment-bytes` bounds the document and `oar.settings-bytes` bounds the member the document arrives in. |
