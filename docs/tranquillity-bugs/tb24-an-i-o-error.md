# TB24

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB24 | 21 Nov 2026, FSAssets probe | `Source/OpenSim.Services.FSAssetService/FSAssetService.cs` `Writer` (`f67db54399`; unchanged at Pin5 `c70fee205f`) | An I/O error while writing a file, such as a full disk (measured on a 40 MB tmpfs: `No space left on device`), is rethrown on the writer thread and ends the process (exit 134). Files are written in place under their final name and not forced to disk before the spool copy is deleted. `SpoolDirectory` defaults to `/tmp` | `#485`, merge `ff53b5168f` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | No fixture captures the writer. Q23b's writer follows the fix |
