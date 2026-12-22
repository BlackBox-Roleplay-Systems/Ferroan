# TB94

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB94 | 25 Nov 2026, QR13 | `Source/OpenSim.Services.AuthenticationService/WebkeyAuthenticationService.cs`, `Authenticate` (Pin8 `c401bceecd`) | Authentication can succeed while the one-time web login key is still valid if the data plugin declines the clear. Two concurrent callers can also receive tokens for one key | No known viewer or server | Issues a token only to the caller that clears the matching key (D79). The [fault fixture](../../fixtures/auth-edges/cases.json) records the Pin8 result | Not filed yet |
