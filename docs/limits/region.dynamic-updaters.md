# `region.dynamic-updaters`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.dynamic-updaters` | 64 in-flight dynamic-texture registrations | `crates/ferroan-scene/src/frame.rs`, `crates/ferroan-scene/src/dynamic_texture.rs` | hard | no | Ferroan bound. The oldest registration leaves when a new one would pass 64, and the eviction is reported here. C# does not cap this dictionary: the pin's `Updaters` (`DynamicTextureModule.cs` 70) grows without bound, and a "vector" URL request leaves its updater behind permanently because the vector plugin's `AsyncConvertUrl` (`VectorRenderModule.cs` 140-143) never fires `ReturnData`. The eviction is not observable at the pin either: the dictionary's only reader is `ReturnData` (106-142), keyed by the updater's fresh random id, which no request can supply. |
