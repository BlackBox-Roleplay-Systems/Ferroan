## Linkset data

`linkset_store.rs` is the root prim's live key-value store (Q600, Q601):
`add_or_update_key`, `read_key`, `over_limit`, the byte account and the entry
cost, and — since Q601 — `clear`, `delete_key`, `sub_list`, `find_keys`,
`count_matches` and `multi_delete`, ported from `LinksetData.cs` at Pin10,
where that file is byte-identical to Pin9. The order of the four tests in a write
is the pin's — the full-store
test first, then the blank key, then the stored password, then the unchanged
value — and only then does the old cost leave and the new one arrive. So a
write that still sees a positive `BytesFree` is stored and can carry
`BytesUsed` past `LINKSETDATA_MAX` 131072 while `BytesFree` clamps at 0, and
every later write is refused even when it would shrink an entry (TB224,
section 5 item 6 of the plan, decided by the maintainer on 10 December 2026).
An entry whose stored password is empty accepts any supplied pass, and a
stored password cannot be changed without knowing it. `GetCost` counts UTF-8
bytes, charges a whitespace-only value nothing and applies a 32-byte floor to
a password. `to_payload` hands the store to the payload the object XML writer
already serialises and the region-store reader already parses, so the JSON a
later read sees is the blob that parser accepts; the pin orders its keys
culturally and this one ordinally, which changes the key sequence inside the
document, and for a key built from U+001C–U+001F only, the membership itself ([docs/found/Q600.md](../../../docs/found/Q600.md)).
Q601's six methods keep the pin's order of tests. `delete_key` tests a blank key
before the lock and before the empty store, so it answers −1 either way; then an
empty store; then an absent key; then a stored password that does not match,
which answers 1 and leaves the key; and only then removes it and gives its cost
back, which answers 0. An unprotected key goes by any supplied pass. `clear`
assigns the account rather than running the delta, so a store carrying `BytesUsed`
past the maximum comes back to exactly 131072 free and 0 used.
`LinksetDataMultiDelete` deletes a matching key whose stored password accepts the
supplied pass, counts a matching key whose password does not in `not_deleted` and
leaves it in the store, and counts a key the pattern never matched by neither.

The three pattern methods run the pattern through `ferroan-regex`, the port of
.NET's engine D131 authorises: P4.34 (Q322) for a pattern the runtime refuses,
which raises `RegexParseException` with the parser's own offset and text exactly
as the pin's `Regex` constructor does, and P4.34d (Q325) for the match. Where
each one builds that `Regex` is observable and is kept: `FindLinksetDataKeys`
builds it at 208 whatever its key list holds, so a refused pattern throws from an
empty store there, while `LinksetDataCountMatches` answers 0 at 254 and
`LinksetDataMultiDelete` answers at 277 before they build one at 257 and 280.
The pin builds it with no match timeout and sets no
`REGEX_DEFAULT_MATCH_TIMEOUT`, so section 5 item 15 of the plan — decided by the
maintainer on 10 December 2026 — has Ferroan bound that match under
[`linkset.pattern-match-timeout`](../../../docs/LIMITS.md), one deadline per call
rather than per key, and keeps the pin's unbounded match in the fixture. The
option the pin passes is kept too: all three build with
`RegexOptions.CultureInvariant`, and the current culture's mapping answers
differently on exactly one pair of characters, U+0069 against U+0130, so
`prepare_match_with` takes a `CaseMapping` and this row passes the invariant
one, which folds `i` and `I` and leaves U+0130 to match itself
([docs/found/Q601.md](../../../docs/found/Q601.md)). The subject is bounded as
well, under [`linkset.subject-units`](../../../docs/LIMITS.md) rather than the
script engine's `regex.subject-chars`: a key a stored column can carry is at
most 8,388,608 UTF-16 code units and a script-written one at most the heap's
524,288, so no key either path can put in a store is refused where the pin
matches it. `add_or_update_key` tests only the account and blankness, so a key
written past the cap directly is stored and then refused by all three calls,
which the pin matches; that is the divergence
[docs/found/Q601.md](../../../docs/found/Q601.md) records beside it. Any
`MatchError` raised inside the key loop abandons `multi_delete` where the pin
cannot, and every key is matched before the first deletion runs, so a refusal
leaves the store exactly as it was instead of deleting the entries before it and
dropping the report.

A negative `start` throws nothing. The row's claim that it throws from `Skip` is
measured false at the pin: .NET 10's `Enumerable.Skip` returns the whole sequence
for a count at or below zero, so `sub_list(-1, 2)` answers the first two keys and
`sub_list(int.MinValue, 2)` the same ([docs/found/Q601.md](../../../docs/found/Q601.md)).
A `count` below 1 means every key, as 210–211 and 236–237 do.

`Count` 52–58 had no one row owning it: three of its four callers at the pin
are the `llLinksetData*` functions and the `linkset_data` event's own rows,
P4.G4.1, P4.G4.2 and P4.G4.3, at `LSL_Api.cs` 21354 and `LSLSystemAPI.cs`
17123 and 17248, and the fourth is the link-merge path at `SceneObjectGroup.cs`
4335, in the same block that calls `MergeLinksetData` 321–355 and so belonging
to P5.50 with it. P4.G4.1 (Q440), the row both Phlox call sites belong to,
ports it as `count`, and the fixture replay answers the pin's recorded
`store.Data.Count` (`tools/linkset-data-oracle/Program.cs` 1266, 1324, 1357
and 1475) through it.

`merge` is `MergeLinksetData` 321–355 (Q667), and it keeps four things that
are easy to lose: the copy `break`s at the cap rather than continuing, so a
source holding keys past the first that does not fit loses all of them; the
blank-key and already-present tests run *before* the cap test, so a source of
nothing but those two never stops the copy; the incoming store is then cleared
whole, merged entries or not, and its account is reset to a fresh store's
figures rather than recomputed — section 5 item 17's loss, decided by the
maintainer on 10 December 2026; and the entry is cloned, so the two stores
share nothing. The pin's null guard at 324–325 has no counterpart here, because
a Rust reference is never null and the figure that decides whether there is a
store to merge is the caller's: `payloads::merge_linkset_data` ports
`SceneObjectGroup.LinkPartsToGroup` 4335–4350 around it, and that call posts no
`linkset_data` event either — the only post in the file is the LLS layer's, on a
write that answers 0.

`to_column` and `from_column` are the `prims.linksetdata` cell both ways
(`SQLiteSimulationData.cs` 2391–2394 and 1952–1958), and the document is the one
`to_payload` feeds the object XML writer, so the column and the `LinksetData`
element carry one text and the pin's `SceneObjectSerializer.cs` 1828–1830 writes
it under the same `IsNullOrWhiteSpace` guard `xml.rs` does. A load reads the
account the document carried verbatim, keeps a blank key, reaches the old-format
fallback a document with no `BytesUsed` takes, and maps a null `Value` or
`Password` to the empty string, which changes no cost and no password verdict.
A column is a cell another server wrote, and the pin's own deserialiser bounds
nothing, so `from_column` measures the cell's bytes before it parses them and
a cell past [`region.linkset-column-bytes`](../../../docs/LIMITS.md) 8 MiB
reports through that id and loads as no store. The bound is sized above the
largest document the pinned writer can produce: the account is 131072
accounted bytes plus the cost of the write that crossed the cap, and `GetCost`
charges that cost in UTF-8 bytes whose length nothing bounds; the serializer
turns a one-byte character into `\u00XX`, so an accounted byte becomes at most
six serialised bytes; the syntax around an entry is 30 bytes as the writer
spells it and 34 with two null members; and every entry needs a non-blank key,
so the account bounds the entry count too. A cell is therefore at most forty
times the account, the document frame's under-sixty bytes aside, and 8 MiB is
exactly sixty-four times 131072 — forty of them carry the account at the worst
ratio and the other twenty-four, exactly 3 MiB, absorb an overshoot of up to
about 78,000 accounted bytes. The reader the cell already goes through in
`objects.rs` puts no cap on it, so the bound is Ferroan's own. A document
carrying `BytesUsed` but no `BytesFree` reads here as the whole account free,
and the compiled pin answers the same 131072: `LinksetData`'s parameterless
constructor sets `BytesFree = LINKSETDATA_MAX` and its deserialiser leaves a
property the document does not carry alone, so `LinksetDataOverLimit` answers
false on both sides and the fixture's `load-bytes-used-only` case records the
pin's figure. [D195](../../../docs/DECISIONS.md) claimed the opposite and was
withdrawn when the compiled pin measured it.

`Clear`, the delete, find, list and count-matches methods are P5.49, and the
`llLinksetData*` functions and the `linkset_data` event are P4.G4.1 and
P4.G4.2 — and P4.G4.1 (Q440) is the row that put a store on a part: the
stored scene's runtime overlay (`stored_scene.rs`) holds one `LinksetStore`
per root prim whose scripts wrote to it, keyed by the root's local id, absence
being the pin's null store. The five bindings (`linksetdata_*.cpp`, ids
44000-44004) reach it through the frame's handlers
(`frame/scene_linkset_data_write_read.rs`), which post `linkset_data` on a
write that answered 0 and on a reset of a store that held keys, to every LSL
item of every part of the group. The pin caps no fan-out count — it walks
`group.Parts` and posts to every LSL item of each (`PhloxEngine.cs`
2070-2088 at Pin10) — while Ferroan's own caps bound the walk's two factors
separately, `region.linkset-prims` 10,000 prims and `object.task-items`
10,000 items, with nothing on their product, so the walk's reach is bounded
here at 4,096 items, one refusal for the event before its first post and
before its texts are copied, on
[`script.linkset-data-fanout`](../../../docs/limits/script.linkset-data-fanout.md):
64 held scripts times the 64 events one held script queues, the posts the
region can hold at one instant. The event is dropped rather than cut, as the
oversized text is, and a group exactly at the bound is posted to in full; the
two texts keep their own bound
([`script.linkset-data-bytes`](../../../docs/limits/script.linkset-data-bytes.md))
beside it. The link commit runs the pin's
`LinkPartsToGroup` 4335-4350 against the live overlay — `merge`'s first
production caller — and a group's removal retires its entry beside the rest of
its runtime state. `to_column` and `from_column` have their callers now (Q668,
P5.50a): `StoredScene::admit` reads every admitted root's `prims.linksetdata`
cell into the overlay, and `stamp_linkset_column` stamps it back as
`collect_backup` prepares a group — the two ends the pin reads and writes the
cell at. `BuildPrim` assigns `DeserializeLinksetData` of the cell on MySQL
(`MySQLSimulationData.cs` 1286–1290, which nulls the field first), on
PostgreSQL (`PGSQLSimulationData.cs` 1484–1491) and on SQLite
(`SQLiteSimulationData.cs` 1952–1958), and the write binds `prim.LinksetData`
and nothing else at `MySQLSimulationData.cs` 1765–1771 and
`PGSQLSimulationData.cs` 1982–1985. Three figures follow from those lines. The
stamp is the whole figure, so a cell this bridge did not read into a store —
NULL, whitespace, or one `DeserializeLinksetData` 69–115 answers no store for —
is written back as nothing, which is what the pin writes for a null or empty
store (`SerializeLinksetData` 60–67) and what MySQL's
`AddWithValue("linksetdata", null)` records; the two backends keep their own
spelling of that absence, PostgreSQL's `CreateParameter` turning a null
argument into empty text (`PGSQLManager.cs` 269). One further figure is where the
two sides cannot be equal: a cell past the bound above is *kept* rather than
written back as nothing, because `from_column` refuses it before it parses and
deleting a cell Ferroan cannot read is not parity with a pin whose deserialiser
carries no size limit and would have read it. `stamp_linkset_column` tells the
bound apart from the three refusals with `LinksetStore::column_past_bound`, and
a script's write on such a group still takes the pin's `??=` path and stamps a
fresh store over the text; the divergence is recorded in
[docs/found/Q668.md](../../../docs/found/Q668.md) and the API cannot reach it,
`GetCost` 440–461 capping the account at 131072 and this entry sizing a cell at
that account at most forty times it. A second figure is the two parsers'
boundary and is recorded rather than closed: a document the pin's deserialiser
accepts where `from_column` refuses is written back as nothing, because the keep
guards the bound alone, and no recording carries a `DeserializeLinksetData`
parse-failure verdict to narrow that with ([docs/found/Q668.md](../../../docs/found/Q668.md)).
Only the root is stamped, the
overlay being keyed by the root's local id and a child's own cell being
addressable by no `llLinksetData*` call, so a child keeps the text the load
read and writes it back byte for byte. And the pin re-serialises the store it
loaded rather than echoing the cell, so a store that lost a key writes a
shorter cell. Admission reads a cell the load already bounded, so no new size
arrives from outside and no new limit id is owed: the bound above already
covers it ([docs/found/Q668.md](../../../docs/found/Q668.md)). The
[linkset data oracle](../../../tools/linkset-data-oracle/README.md)
records thirty-three cases under `fixtures/linkset-data`, and `cargo xtask
linkset-data generate|verify` rebuilds and compares them.
