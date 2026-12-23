# `db.pool`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `db.pool` | 8 connections | `crates/ferroan-db/src/limits.rs` | soft | no | Tranquillity's `Maximum Pool Size` is not honoured. A full pool waits up to 10 seconds. High-water is 7 open connections. |
