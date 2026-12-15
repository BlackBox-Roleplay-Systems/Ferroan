# `asset.metadata-rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `asset.metadata-rows` | count 0..=10,000 and start 0..=1,000,000 | `crates/ferroan-services/src/asset/store.rs` | hard | no | `FetchAssetMetadataSet` does not cap `start` or `count`. |
