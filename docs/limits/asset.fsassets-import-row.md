# `asset.fsassets-import-row`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `asset.fsassets-import-row` | 50,000,000 bytes | `crates/ferroan-services/src/asset/fsasset.rs` | hard | no | One legacy import `data` value. Import reads that column with no cap. A larger value is refused and that import stops. |
