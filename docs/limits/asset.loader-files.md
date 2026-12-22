# `asset.loader-files`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `asset.loader-files` | 10,000 assets | `crates/ferroan-services/src/asset/loader.rs` | hard | no | `AssetLoaderFileSystem` does not cap the asset count. The library set at the pin is 455 files. |
