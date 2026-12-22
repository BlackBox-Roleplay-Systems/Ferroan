# TB41

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB41 | 21 Nov 2026, Q25 | `Source/OpenSim.Services.AuthenticationService/WebkeyAuthenticationService.cs` `Authenticate` (line 69, `1d7abb8337`) | `new UUID(password)` throws `FormatException` when the string is shorter than 32 characters or is not a UUID, before any store read. The exception is uncaught, so the HTTP handler answers 500. `WebkeyOrPasswordAuthenticationService` calls that method first, so the password is never tried. A 32-hex MD5 parses as a UUID and does not throw. `UUID.Zero` is rejected without a lookup | [#521](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/521), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | No fixture. Ferroan already failed an invalid key and then tried the password (D33), as the fix does |
