# Environment module evidence

`module.json` is the Pin10 (`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) recording
of `EnvironmentModule.cs`'s gates, its stored-row load, the ops, the lookups,
the getters and the light-share surface, made by `cargo xtask environment-module
generate` and checked by `cargo xtask environment-module verify`. The rig is
described in
[tools/environment-module-oracle/README.md](../../tools/environment-module-oracle/README.md);
the Rust replay is `environment_module::pin_replay::the_pin_recorded_observations_replay`
in [crates/ferroan-scene/src/environment_module.rs](../../crates/ferroan-scene/src/environment_module.rs),
which reads this file directly, so `cargo xtask check` compares the port against
the pin without the .NET SDK. The findings the recording settled are
[docs/found/Q569c.md](../../docs/found/Q569c.md) and
[docs/found/Q569d.md](../../docs/found/Q569d.md).

The head carries the revision, the two ids the rig uses — the region
`11111111-1111-1111-1111-111111111111` (the region `fixtures/regionstore/parcels.sql`
seeds West and East in, so the parcel lookups run against the same cells the
parcels tests use) and the other region `22222222-2222-4222-8222-222222222222` —
the pin's three default-asset UUIDs (`EnvironmentModule.cs` 64-69: the day
asset `5646d39e-d3d7-6aff-ed71-30fc87d64a92`, the sky asset
`3ae23978-ac82-bcf3-a9cb-ba6e52dcb9ad` and the water asset
`59d1a851-47e7-0e5f-1ed7-6b715154f41a`), which the oracle reads out of the
module's own statics through reflection and the replay compares against the
port's three constants, and the module's category
`OpenSim.Region.CoreModules.World.LightShare.EnvironmentModule`, which the log
recorder trips on if a line arrives under any other.

Each case is a `spec` and the `observed` the pin left. The spec names the cap
section and value, which of the four gate dependencies are registered, the day
asset's presence and body, the stored cell text, whether the fake data service
throws on store, whether `RegionLoaded` is expected to throw, whether a second
`RegionLoaded` runs, the preset clock, the ops, the lookup probes, the getter
probes and the light-share probes. Each observed phase carries `thrown`, `enabled`, `version`, the
`region_env` and `default_env` shapes (scalars, version, altitudes, cycle name,
both tracks, the three track slots and both frame dictionaries' keys in
insertion order), `framets_end_equals_start`, the `asset_calls` and
`service_calls` slices for the phase, and the module's `logs` with level,
category-checked text and the pin's exact message.

Two recording rules matter for reading the file. The getters read the wall
clock inside (`GetDayFractionTime` has no seam), so every getter probe carries
`t_before` and `t_after` around the call and the recorded answer is the pin's at
some instant in that window: probes marked `deterministic: true` (the clamp's
NaN arm, the single-frame and static cycles, the refusal defaults) answer the
same value at every instant and compare byte for byte, and the others (`blend`,
an ordinary day fraction, and the clamp's floor arm — its `0` holds only while
`now + day_offset` stays negative, and the wall clock turns that sign at 1.8e9,
on 2027-01-15) are checked by membership — the recorded value must equal
the port's formula at some `f32` the port's own formula answers inside the
window. `verify` excludes the two timestamps and the non-deterministic outputs
from the comparison and keeps the window order. And `m_framets` is a stopwatch
reading (`Util.GetTimeStamp()`), not reproducible across runs: every case but
the four the cap gate disables presets it to 1e12 (`preset_framets`), and the
rig restores the preset before each phase that observes the clock — the load,
the second load, each op — so the recording keeps only the
`framets_end_equals_start` boolean and that boolean proves the phase's own
reset: `false` is 205 or 241 having run, `true` is the reset having been
skipped, whatever 242's gate then did. The replay presets the port the same
way per phase and answers the same rule (205 and 241 reset to 0, a skipped
reset keeps the preset).

The 50 cases, in file order:

- **Cap gate (1–5).** `cap-absent` (no `[ClientStack.LindenCaps]` section:
  `Initialise` returns with no log line), `cap-key-absent` (section, no key:
  the `GetString` default `""`), `cap-someother`, `cap-case-mixed` (`Localhost`
  — the comparison is ordinal), `cap-localhost` (enabled, and the only one of
  the five whose `RegionLoaded` runs).
- **Disable gates (6–9).** One gate dependency missing per case:
  `gate-no-estate`, `gate-no-event-queue` and `gate-no-land-channel` each
  record `Enabled=false` from `RegionLoaded` with no log line, and
  `gate-no-asset-service` records the module staying enabled and
  `RegionLoaded` throwing `Exception: No IAssetService available.` — the
  property throws before the null check at 138–142 can see null.
- **Default day asset (10–20).** `load-no-row-no-asset` (no stored row, no
  asset: the fresh default 14400/57600), `load-default-asset-day-cycle` (the
  asset body is a `daycycle` map: `CycleFromOSD` replaces the cycle and the
  recording carries the new tracks), `load-default-asset-junk` (the decode
  throws: the default is nulled, the warning logs with its trailing space, and
  170's `??=` leaves the fresh default), `load-default-asset-not-day-cycle`
  (the body parses but is not a day cycle: `CycleFromOSD` answers `false`, the
  cycle is untouched, no warning), the two type reads that never reach that
  comparison — `load-default-asset-no-type` (no `type` key: `TryGetValue`
  answers silent `false`) and `load-default-asset-type-not-string` (`type` an
  integer: `AsString` reads its decimal text and the comparison fails the same
  way; both leave the fresh cycle in place with no warning) — and the four
  non-JSON dispatch forms: `load-default-asset-empty` (the empty body —
  LitJSON's `None`, an undefined OSD and not a throw: the fresh default, no
  warning), `load-default-asset-xml` and `load-default-asset-notation` (the
  same minimal day-cycle map in the XML and notation forms, each written by
  the pin's own serializer and each naming its cycle apart, so the recordings
  tell the arms from one another), and the two binary arms, whose bodies are
  not text and ride in the spec as a hex-encoded `asset_body_hex` field the
  replay decodes: `load-default-asset-binary` (the spaced `<? llsd/binary ?>`
  header the dispatcher routes to the binary reader: the cycle decodes, named
  `BinaryCycle`, no warning) and `load-default-asset-binary-head2` (the
  unspaced `<?llsd/binary?>` header the library's own writer prepends, which
  the dispatcher does not route: the bytes fall to the JSON arm, the decode
  throws and the warning logs — [TB351](../../docs/TRANQUILLITY_BUGS.md)).
- **Stored row (21–24).** `load-stored-map-cell` (a map cell: `FromOSD`, the
  version seeded from `env_version` or incremented, no write-back),
  `load-stored-windlight-array` (an array: `FromWLOSD`, then `StoreOnRegion`
  rewrites the cell — the recording carries the write-back text byte for byte
  and the migration log), `load-stored-bad-cell` (`{"unclosed"`: the load
  throws, the catch logs with LitJSON's message, the row answers null at -1)
  and `load-static-reuse` (a second `RegionLoaded` that asks the asset service
  nothing).
- **Ops (25–29).** `store-twice` (the counter walks 0 then 1, each write's text
  recorded), `store-null` (the removal: the row gone, the version -1, the clock
  reset), `store-throws` (the fake service throws: the counter keeps its
  increment, the old environment stays, the clock reset is skipped and the
  catch logs) and `reset-enabled` / `reset-disabled` (`ResetEnvironmentSettings`
  removes the module's own row when enabled and does nothing when the cap gate
  left it disabled — the parameter naming another region changes nothing, 228).
- **Lookups (30–31).** `lookup-parcel-wins` probes West (5, 0 — the parcel's
  own cell, `day_length` 111 against the region row's 333: the parcel answers)
  and East (9, 0 — a land object with no cell: falls through to the region
  row), and `lookup-default` (no parcel cell and no region row: the default
  answers). Each probe records both the parcel form (`GetEnvironment`) and the
  region form (`GetRegionEnvironment`).
- **Getters (32–38).** `getter-clamp-zero-length` (day fraction 1 — OpenMetaverse's
  `Clamp` answers `max` for `NaN`), `getter-clamp-negative-offset` (0,
  membership-checked — the floor arm's `0` holds only until 1.8e9, on
  2027-01-15),
  `getter-single-frame` (the single-frame `FindSkies` arm), `getter-static-cycle`,
  `getter-blend` (the blend arm, checked by membership),
  `getter-default-rejection` (the four `out` defaults a refused `getPositions`
  leaves: `Vector3.Zero` directions and the identity rotation) and
  `getter-region-forms` (every getter form: the seven region forms over the
  stored single-frame cell, the two environment scalar forms over a cell whose
  two numbers differ so a swapped answer fails, and the six position forms at
  (5, 0, 500) — the moon pair on a cell whose sun and moon rotations differ,
  so the recording tells the moon paths from the sun paths).
- **Light share (39–50).** Q569d's group, each case carrying a fake
  `IClientAPI` beside the four gate dependencies so a send can be recorded.
  Every send snapshot carries two things: `sent`, the text the call's own
  arguments carried, and `method_field_hex`, the wire field the pin's writer
  makes of the method name — the length byte `LLClientView.cs` 1352 stores
  over the name and its terminator, produced by running the pinned
  `Util.osUTF8Getbytes` overload 1351 calls at the same arguments. The two
  arms are `0A57696E646C6967687400` for `Windlight` (a 10 over nine bytes and
  a 0) and `0F57696E646C69676874526573657400` for `WindlightReset` (a 15 over
  fourteen and a 0). The text half carries the name only, so it cannot tell a
  terminated field from the bare word; the hex half is what
  `the_method_field_is_the_bytes_the_pins_writer_recorded` compares the
  walk's own packet against:
  `lightshare-no-row` (no region environment — `MakeLightShareData` answers
  `null` at 859-860, and `SendLightShare` 908-914 turns a null param into
  `WindlightReset` with an empty param list), `lightshare-fresh-row` (a
  `StoreOnRegion` of a fresh environment first, so the block is the default
  word's 249 bytes and the send is `Windlight`), `lightshare-cell-row` (the
  stored single-frame cell: the block carries that cell's own sky — the
  horizon `12A57D3E 12A57D3E 0AD7A33E 0000803F` and `sun_moon_color`
  `609B7A3E 4260853E 9A99993E CECCCC3D`, whose W is the reciprocal-multiply
  arm of `Vector4 / 3f` and not a component-wise divide),
  `lightshare-roundtrip` (`FromLightShare` of a fresh word and then
  `ToLightShare`, recording `word_in`, `word_out` and the block: the four
  colours come back exact and `sun_moon_position` does not, 0.317 in against
  0.183 out, because `convertToAngles` and `convertFromAngles` are not
  inverses at that value),
  `lightshare-water-fog-density` ([TB406](../../docs/tranquillity-bugs/tb406-the-water-fog-density-round-trip.md)'s pair, recorded off the coincidence: the same round trip at exponent 10, whose density 1024 is neither of the two sqrt and log2 agree on, 4 and 16 — recording `word_in`, the water frame's own density the pin's `Pow` at `ViewerEnvironment.cs` 217 left, `word_out`'s exponent 32 where a `Log2` port answers 10, and the block's exponent bytes `00000042`, little-endian `32.0f`),
  `lightshare-max-altitude-cast` (the sixteen shapes of
  `ViewerEnvironment.cs` 313's `(ushort)sky.max_y`, each placed in the sky
  frame the pin's own lookup at 296-299 reads and run through the pin's
  compiled `ToLightShare`: every row carries the input's IEEE-754 bits, the
  `int32` the conversion takes first and the `ushort` it lands in, so the
  port's `(value as i32) as u16` is compared against the pin's runtime and not
  against a transcribed table. NaN answers 0, and both infinities and the four
  shapes past `int32`'s range saturate to `2147483647` and `-2147483648`
  rather than taking the hardware's indefinite value — which is why the row
  records both steps and not only the answer),
  `lightshare-send-empty` (an empty param list takes
  the same `WindlightReset` arm as null, 910-911), `lightshare-after-reset`
  (a store then `ResetEnvironmentSettings`, whose own refresh at 256 runs
  first: the block is `null` again, the row gone), and the four default-asset
  cases — `default-asset-sky`, `default-asset-water`, `default-asset-day` and
  `default-asset-other` — recording `GetDefaultAssetData` (809-844) and
  `GetDefaultAsset` (846-855) for asset types 0, 1 and 2, and for types 3 and
  7 in the last: the notation body the pin writes under its
  `<? llsd/notation ?>` header, the day one carrying both the `DefaultWater`
  and `DefaultSky` frames, and an unknown type answering a null body and the
  zero UUID. The three ids the first of those cases answer are the head's own
  sky, water and day UUIDs — the values the oracle reads out of the module's
  statics by reflection — so the replay compares the port's three constants
  against the pin's and not against a restatement of them.