# `bot.pose-samples`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.pose-samples` | 4096 samples per observing circuit, for the one scenario that arms the sampler | `tools/bot/src/scenario/observer.rs` | soft | no | The test viewer keeps no pose samples; the bound is Ferroan's own, on the file the `physics-course` scenario writes for its comparator. A run past the bound keeps the first 4096 samples, reports the first refusal through the diagnostics helper and once only, and writes the count it dropped into the file's trailer, so the bound hit is a readout and not a failed run. |
