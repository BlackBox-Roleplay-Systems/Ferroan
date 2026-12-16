# `http.asset-body`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `http.asset-body` | 50,000,000 bytes | `crates/ferroan-services/src/asset/http.rs` and the viewer bake read | hard | no | `ServerUtils.cs` sets `XmlReaderSettings.MaxCharactersInDocument` to 50,000,000. A stored bake larger than this is refused and the bake read answers 404. |
