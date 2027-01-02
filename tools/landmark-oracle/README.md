# landmark-oracle

Records what the pinned landmark code answers, and nothing else: `AssetLandmark`'s text
decode, its private `TryParseScalar` under the culture the pin forces, all three
`Util.CompareRegionHandles` overloads and the handle-to-world round trips, the two
sentences a failed landmark teleport produces together with their hypergrid twin, and — the
seventh section, added with Q949 — what each of 28 arranged service answers makes a pinned
handler do. It does not run Ferroan, does not start a region and does not open a script host.
Ordinary `cargo xtask check` does not run it.

```sh
cargo xtask landmark generate   # write fixtures/landmark/round.json from the pin
cargo xtask landmark verify     # rebuild and require the same bytes
```

The task resolves the pin through `FERROAN_REF` (Pin10) and builds under
`.scratch/landmark-oracle/artifacts`, so the reference tree stays untouched.

## What `verify` compares, and the one field it exempts

`verify` compares the whole recording byte for byte and prints `landmark: fixture matches`.
The one exemption is the `runtime` field, which may differ in its patch number; when it
does, the run prints both runtimes and still passes. Nothing measured here depends on the
.NET patch level. Two siblings take a different position on the same problem:
[`tools/wind-oracle`](../wind-oracle/README.md) records no runtime at all, and
`tools/xmlrpc-oracle` makes the recorded runtime "drift visibility, not a compared field",
on the ground that "a CI runner whose patch moves independently of the fixtures must not
fail verify on the patch number alone". This suite keeps the stricter of the two forms: the
whole file is compared first, and the exemption is a fallback that only fires once that has
failed. It is narrow — the top-level keys must be the same in the same order, every other
field must be byte-identical, and both runtimes must be in the .NET 10 family — and the run
refuses to write or compare a recording unless `RuntimeInformation.FrameworkDescription`
contains ".NET 10.".

## What the fixture records

[`fixtures/landmark/round.json`](../../fixtures/landmark/README.md) is `pin`, `runtime` and
`method` plus seven sections. The `method` field states what was measured and how, and
carries the culture answer in as many words.

- `utf8` — `Util.UTF8` (`Source/OpenSim.Framework/Util.cs` 253) is `Encoding.UTF8`, so the
  read at `AssetLandmark.cs` 66, inside `InternData`, never throws on invalid bytes. The
  section records the encoding's web name, that a probe array of invalid bytes decoded
  without throwing, and what it decoded to.
- `culture` — the three worlds every scalar and decode row is measured in, each with
  `CultureInfo.CurrentCulture.Name`, `CultureInfo.DefaultThreadCurrentCulture?.Name`, the
  decimal and group separators, and what the two-argument `float.TryParse` makes of
  `"10,5"` and `"1,000"` in that world. `pin-forced` is the process after
  `Culture.SetCurrentCulture()` and `Culture.SetDefaultCurrentCulture()`;
  `pin-forced-new-thread` is the same on a thread started afterwards, which is what
  witnesses `DefaultThreadCurrentCulture` and not only `CurrentCulture`; `de-de` is the
  culture the pin's own `APositionWrittenInTheInvariantCultureIsReadInAnyCulture` sets
  (`Tests/OpenSim.Framework.Tests/AssetLandmarkTests.cs` 101), and it moves `CurrentCulture`
  alone, leaving the default at `en-US`. The probe calls both setters before every
  measurement and restores both afterwards, so no recorded name depends on the runner's
  locale.
- `decode` — 63 cases. Each builds an `AssetBase` carrying `inputBytes` and calls the pin's
  own `AssetLandmark(AssetBase)` constructor, whose private `InternData()`
  (`Source/OpenSim.Framework/AssetLandmark.cs` 64–113) does the walk, and records
  `Version`, `RegionID`, `Position`, `RegionHandle` and `Gatekeeper`, or the
  `FormatException`'s type and message. `decodedText` is what `Util.UTF8.GetString` makes
  of the bytes, with every code point above U+007E spelled `<U+XXXX>` so the fixture stays
  ASCII. Two cases are text the two inventory modules write
  (`InventoryAccessModule.GenerateLandmark` 309–312 and
  `HGInventoryAccessModule.GenerateLandmark` 278–282); five are
  `AShortOrReorderedLandmarkIsRead`'s `InlineData` and nine are
  `ALandmarkWithoutRegionOrPositionIsRefused`'s, both verbatim; the remaining 47 are
  adversarial, covering the line-splitting rule, key repetition, the two `region_handle`
  number styles, the version line's tolerance, invalid UTF-8 and a null `Data`.
- `scalars` — 22 literal texts. Each row carries the invariant `NumberStyles.Float` half,
  the current-culture half and the pin's own private `TryParseScalar` — reached by
  reflection over `AssetLandmark.cs` 121–125, so the recorded verdict is the pin's method
  and not a copy of it — measured under `pin-forced` and `de-de`. Floats are recorded as
  IEEE-754 bit patterns in hex, most significant byte first, so `-0`, subnormals and the
  three infinities stay distinguishable from each other.
- `compareRegionHandles` — `overloads`, the three signatures read off the compiled
  assembly rather than out of the source, with the one the landmark leg calls named;
  `cases`, 20 rows of `(handle, position, regionX, regionY, sizeX, sizeY)` carrying the
  returned bool and the offset vector; `roundTrips`, 8 `UIntsToLong` /
  `RegionHandleToWorldLoc` pairs. Every row goes through the seven-argument overload at
  `Util.cs` 484–496, the one `EntityTransferModule.RequestTeleportLandmark` 1660 calls.
- `sourceText` — six rows, five `kind: "source-text"` and one `kind: "source-category"`.
  Each records the pinned file, the 1-based line, the verbatim source line, a SHA-256 of the
  whole file, the string literals the line holds and the sentence composed from them. The
  category row holds no literal: `SendRegionHandle`'s line names a `ThrottleOutPacketType`
  member, so its `sentence` is that member's name and its `stringLiterals` is empty.
- `lookupOutcomes` — 28 cases, and the first of the seven that runs a handler rather than a
  method. Each arranges the answers a landmark or map lookup can meet — the asset, the
  user-asset-server asset, the grid row, the grid user and, on the two rows that leave the
  region, the destination leg's `GetRegionByPosition`, each of found, absent, null, of
  another type, malformed or throwing — hands a real packet 65 or 309 to a real
  `LLClientView`, and records what the pinned handler then did: the packets off the server's
  outbox with their throttle category, `length` and `bytes`, the `MapBlock` buffer that
  reaches no outbox, and the calls the three services received with their arguments. The
  position answer is recorded as `position` and is null on all 28, Q949's review having found
  the first recording carrying that leg's arguments and not its result, so a replay could
  restate the miss the pin's first guard (`EntityTransferModule.cs` 795-816) produces without
  ever asking the grid. The rig, its two wait orders and its three blind spots are
  `LookupOutcomes.cs`'s file header.

## The culture answer

The expectation the recording was written to test was that forcing
`CultureInfo("en-US", false)` as both the thread's current culture and
`CultureInfo.DefaultThreadCurrentCulture` makes the second half of `TryParseScalar` inert.
The measurement falsifies it. Both halves do run under the pin's culture, but they ask for
different styles — `NumberStyles.Float` against `NumberStyles.Float |
NumberStyles.AllowThousands` — so they disagree on four of the 22 texts, and the recording
names which half supplied each value. `"10,5"` is *not* refused under en-US: .NET strips
the group separator without checking `NumberGroupSizes`, which en-US declares as `[3]`, so
a legacy comma-decimal position decodes as 105 rather than 10.5. The full answer is in the
`method` field and in the `scalars` rows.

## What the oracle does not cover

A `sourceText` row is not a behavioural one even where its call site can be run, because it
carries the sentence's own line number and a SHA-256 of the whole file and a run carries
neither. Three of the six call sites are run beside their rows under `lookupOutcomes`
(Q949) — `RequestTeleportLandmark`, `HandleTeleportLandmarkRequest` and `SendRegionHandle` —
and the two that are not are `llTeleportAgent`'s, which needs a script host, a `TaskInventory`
and a `World`, and the hypergrid sibling's, which no Ferroan call site reaches. All six rows
are therefore read out of the pinned text and labelled with the kind that says so. What they
witness is the text and its position: the extractor requires its marker to occur exactly once
in the file, and a pin move that rewrites, moves or duplicates a sentence or a category
changes a recorded byte and fails `verify`.

Two things about the landmark door are deliberately not here. The hypergrid leg's
`"HG "` name prefix and `" @ "` description suffix
(`HGInventoryAccessModule.GenerateLandmark` 272–276) go on the inventory *item* and not
into the asset text, so the only hypergrid-specific byte in the recording is the
`gatekeeper` line. And the two inventory modules' `String.Format` calls are not replayed:
the recording holds the text they produce, measured, and a port that regenerates it from a
`RegionID` and a position has its own test to write.

## Regenerating the fixture

1. Point `FERROAN_REF` at the Pin10 checkout.
2. `cargo xtask landmark generate` — overwrites `fixtures/landmark/round.json`.
3. `cargo xtask landmark verify` — must pass against the same tree.

The output is deterministic on Linux: no timestamps, no paths, no random ids, and the
culture is set by the probe before every measurement. Regenerating under three different
host locales (`POSIX`, `en_US.utf8` and `C.utf8`) produced byte-identical files.

## New code

`Program.cs` and `LookupOutcomes.cs` are new Ferroan code and reimplement no decision the
pin makes: every recorded byte comes out of `AssetLandmark`, `Util`, `Culture`, the pin's own
handlers or the reflection call into its private `TryParseScalar`. `LookupOutcomes.cs` does
reach into the pin further than the rest — it installs the three stub services by reflection
into the four fields the handlers read, because `SceneBase.RegisterModuleInterface` refuses
to replace a list that is already non-empty and `RequestModuleInterface` answers the first
entry, and it seeds one bound send-only socket so the region handshake completes — but it
seeds nothing the pin decides. No file of the pin's is copied into this repository. The build
does
copy four pinned `.cs` files — `LSLSystemAPI.cs`, `EntityTransferModule.cs`,
`HGEntityTransferModule.cs` and `LLClientView.cs` — into the build output under `.scratch/`
as `Content`, because the `sourceText` section reads their text at run time; `.scratch/` is
gitignored and the copies never leave it.

One row's marker spans two lines. `OutPacket(reply, ThrottleOutPacketType.Land);` is not
unique in `LLClientView.cs` — `SendParcelInfo` delivers on the same category at 3868 — so
the category row's marker is that line beside the `RegionHandle` assignment above it and
its `anchor` names the line the recording is about. The extractor takes the marker's
uniqueness and the anchor's line as two separate requirements, and fails the build if the
anchor is not inside the marker it was given.
