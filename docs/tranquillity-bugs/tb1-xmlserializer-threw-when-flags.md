# TB1

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB1 | 17 Nov 2026, P0.9 asset oracle | `StoredAssetFlags.FromStored` | `XmlSerializer` threw when flags held a bit with no name | `#440`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | `fixtures/asset` unnamed-flags and mixed-flags. Ferroan already masked at Pin5. `threw` stays false |
