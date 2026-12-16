# TB36

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB36 | 21 Nov 2026, TB24 fix probe (manager) | `Source/OpenSim.Services.FSAssetService/FSAssetService.cs` `Store` (`f67db54399`; unchanged at Pin5 `c70fee205f`) | On a full disk `Store`'s own spool write throws, so the HTTP connection closes with no response and a partial `spool/spool/<hash>.asset` is left. The spool file contents are not forced to disk | `#486`, merge `275f51239f` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | Q23c answers the zero UUID on a spool failure. Pin8 flushes file contents. QR14 also syncs new directory entries and renames on Unix. Windows flushes file contents only |
