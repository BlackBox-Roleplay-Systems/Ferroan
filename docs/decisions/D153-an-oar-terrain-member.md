# D153

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D153 | An OAR terrain member name matches `.r32` and `.f32` ordinally | The walk treats a relative path under `terrains/` as a raw member only when it ends with the bytes `.r32` or `.f32`. A name that matches `.r32` only through an ICU ignorable is not a raw member, so `oar.terrain-member` does not apply. `.R32` is not a raw member. | Pin9 `filename.EndsWith` is culture-sensitive (`TerrainModule.cs` 485, TB214). On .NET 10, culture en-US, a trailing U+200B, a U+00AD inside the suffix, and a trailing U+0000 match `.r32` and fail under ordinal. Nothing depends on those names loading as terrain. Recorded by Q216b. D152 is the script HTTP body caps. |
