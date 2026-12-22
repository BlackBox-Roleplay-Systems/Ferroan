# `region.child-destinations`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.child-destinations` | 64 child destinations for one root circuit generation | `crates/ferroan-region/src/children.rs` | hard | no | `EnableChildAgents` keeps every in-view neighbour in one dictionary. A draw distance covers a handful. Ferroan refuses another destination past 64 for that generation and reports this limit. A destination already claimed is not counted again. |
