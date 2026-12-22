# D16

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D16 | rustls crypto provider | `ring` is allowed. `reqwest` and `sqlx` reach TLS through `rustls`, and `rustls` uses `ring` | `ring` is already in `Cargo.lock` through those crates. It is not a physics or scripting library and does not loosen D8 for `ferroan-physics` or `ferroan-scripting`. No other native crate is pulled in with it |
