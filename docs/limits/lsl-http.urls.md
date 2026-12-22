# `lsl-http.urls`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `lsl-http.urls` | 15,000 urls | `crates/ferroan-region/src/lsl_http.rs` | hard | `[LL-Functions] max_external_urls_per_simulator`, refused above 15,000 | `DefaultTotalUrls` is 15,000. The pin stores any configured total. Ferroan refuses a total above 15,000 at construction. A negative total is kept, and then every grant is denied. |
