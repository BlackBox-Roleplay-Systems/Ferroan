# TB136

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB136 | 25 Nov 2026, QR36 | `AuthenticationServiceBase.cs` SetPassword and the three SQL authentication plugins (Pin8 `c401bceecd`) | A password reset can restore a one-use key consumed during the reset. The [Pin8 observation](../../fixtures/auth-edges/cases.json) shows the reset writes the key it previously read. The `setauthinfo` handler on both Pin8 and Ferroan can also overwrite a concurrent change when saving the row it read. That handler requires `AllowSetAuthInfo`, disabled by default; QR39 closed the Ferroan half of it. | No known viewer or server needs a consumed key to become valid again. | Reset only the hash and salt of an existing account, and have a `setauthinfo` post write only the columns its request named (D79). | Not filed yet |
