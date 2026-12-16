# `oar.xml-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.xml-depth` | 64 elements | `crates/ferroan-scene/src/oar/assets.rs` | hard | no | Pin9's `XmlReader` has no depth cap. A trailing element nested past 64 is not stored. The member byte cap does not bound that nesting. Distinct namespace URIs in one tail are kept once, and the names on one element are a set. A declaration-free child reuses the inherited prefix scope and does not copy those bindings. The depth cap remains the only bound on that descent. Those tables stay inside the member already read under `oar.asset-bytes`. |
