# `region.dynamic-assets`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.dynamic-assets` | 64 local dynamic textures | `crates/ferroan-scene/src/dynamic_texture.rs` | hard | no | Ferroan bound. The oldest local dynamic texture is evicted when another would pass 64, and the eviction is reported here. C# does not cap this cache: the pin's `iac.Cache(asset)` (`DynamicTextureModule.cs` 534 at Pin10) writes to `FlotsamAssetCache`, whose file cache holds every asset the region ever rendered. The bound mirrors `bakes.local-assets`: same count, same evict-oldest shape, same readout. The eviction drops the only copy of the texture the viewer holds; a re-request renders a new asset id. |
