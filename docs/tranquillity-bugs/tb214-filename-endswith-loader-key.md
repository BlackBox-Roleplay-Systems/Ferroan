# TB214

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB214 | 26 Nov 2026, Q216a; recorded by Q216b | `TerrainModule.cs` `LoadFromStream` (485) at `41f18f983bb2bfc82e033fed410d361ba57d5aa4` | `filename.EndsWith(loader.Key)` is culture-sensitive. The pin does not set invariant globalization, so .NET uses ICU. On culture en-US, `terrains/a.r32` plus U+200B, `terrains/a.r` plus U+00AD plus `32`, and `terrains/a.r32` plus U+0000 match `.r32`. `.R32` matches neither culture nor ordinal. Source inspection, recorded in [docs/found/Q216a.md](../found/Q216a.md). | Nothing depends on those names loading as terrain. | The walk matches the suffix with ordinal `ends_with` (D153). A name that matches only through an ICU ignorable is not a raw member, and `oar.terrain-member` does not apply. | Not filed yet |
