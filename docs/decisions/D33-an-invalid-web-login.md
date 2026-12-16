# D33

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D33 | An invalid web login key is an authentication failure | `WebkeyAuthenticationService.Authenticate` at `1d7abb8337` does `new UUID(password)` before reading the store. A string shorter than 32 characters, or one that is not a UUID, throws, so the HTTP handler answers 500 and `WebkeyOrPasswordAuthenticationService` never tries the password (TB41). A viewer login sends the 32-hex MD5, which parses and does not throw. Ferroan treats that string as a failed web key and, for `WebkeyOrPasswordAuthenticationService`, then tries the password. A nil key is still rejected without a store lookup | Nobody depends on the 500. Recorded by Q25. Since Pin8 the pin does the same (#521, TB41) |
