# TB273

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB273 | 8 Dec 2026, Q418 | Pin10 `7dbaf74dd6`, `Phlox.ScriptEngine/OsslGate.cs` `Check` (118, 124) | The master switch's denial reads `OSSL Permission Error: All unsafe OSSL funtions disabled`, with "functions" misspelled. A script stopped by the gate shouts it on DEBUG_CHANNEL (`fixtures/script-oracle/ossl.txt`, `disabled` section). | Error-catcher scripts and operators may match the shout text. | Reproduces the text byte for byte (`ossl_gate.rs`, the Q418 stop). | Not filed |
