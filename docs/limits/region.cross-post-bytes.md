# `region.cross-post-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.cross-post-bytes` | 50,000,000 bytes | `crates/ferroan-region/src/simulation_client.rs` | hard | no | C# does not cap the object body: `CreateObject` (`SimulationServiceConnector.cs` 487–528 at Pin9) posts the serialized group through `WebUtil.PostToService`. Same ceiling as `object.xml-bytes`. Ferroan refuses a larger `CreateObject` body before it is built and posted — a bound over the stored XML2, extra, state and destination name decides, so the copy the ceiling bounds is never made — reports this limit, and the object stays on the source region. |
