# TB11

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB11 | 19 Nov 2026, Pin3 | `Scene.ReplaceChildConnection` and `LoginPresenceRemoved` | A pre-root reconnect from another UDP endpoint dropped the watcher, Presence session and online flag | `#437`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | `fixtures/pin3/lifecycle.json` keeps them with the circuit. Rust still refuses the other endpoint |
