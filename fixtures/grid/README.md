# Grid regions fixtures

`null.json` is the recorded sequence of the pinned
`OpenSim.Data.Null.NullRegionData` provider at
[Pin10](../../docs/REFERENCES.md) `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
`cargo xtask grid generate` writes it and `cargo xtask grid verify` compares a
repeat run byte for byte. Every step carries its arguments and its result, so a
provider that answered a different value, or threw where the pin threw, cannot
match the file.

Three instances are recorded in one process: a `"!static"` instance built first,
then two default ones. The first step is a flag list on the `"!static"` instance
while no process `Instance` exists, which the pin answers with a
`NullReferenceException` because `NullRegionData.cs` 286–289 has no
`m_useStaticInstance` guard. The rest cover a store and the row it was given, a
read under a second scope, a read of a row the caller changed after storing it,
a 200-character name that is not truncated, the position and box searches, eight
name patterns, `GetSpecific`, the five flag lists, a delete that misses and one
that hits, the slot a removal frees for the next insert, and the flag lists
over malformed cells, which carry the pin's own exception names — `KeyNotFoundException`
over a row with no `flags` cell, `FormatException` over a cell that is not an integer, and
`OverflowException` over each cell outside `Int32`, every throwing row deleted before the
next is stored — beside the pin's list answers for the padded, negative and null cells,
which the replay compares whole. The replay checks each pinned exception before returning
Ferroan's own lists (D161, TB268).

`three_null_providers_match_the_pin10_sequence` in
`crates/ferroan-services/tests/regions_null.rs` replays the file. The MySQL
cross-read has no fixture: `cargo xtask grid cross mysql` runs the pinned plugin
and the Rust provider against one database and compares them in both directions.

`service.json` and `service-mysql.json` are the recorded `POST /grid` replies of
the pinned `GridService` and `GridServerPostHandler` on a loopback server over
the Null provider and over MySQL, at the same pin, beside a `uri` step per
recorded `RegionURI` form: the parse the pin's parser gives it, field by field,
because over the wire a name the parser refuses and one it accepts with no
matching row answer the same document. `cargo xtask grid
service-generate` writes them and `cargo xtask grid service-verify` compares a
repeat run byte for byte, then replays both through the Rust handler: the seed
rows through the store the service holds, the POST bodies through its router,
and the status, the content type and the reply bytes against the recording, and
it parses each recorded `NAME` form with the Rust `RegionURI` and compares every
field. The fixture carries the realm and the behavior keys the run used, so the
replay builds the same settings the pin ran with. Where the two providers disagree — a
malformed flags cell the Null provider keeps and MySQL refuses, a row without an
endpoint, a scoped read, and a take of a zero-scope row under another scope,
which Null refuses and MySQL registers because its overlap search carries the
`ScopeID` clause while the Null provider never reads the scope — each file
records its own provider's answer, so a port that answers one provider's shape
fails the other file. Every registration carries the zero scope, the scope the
seed rows are stored under, so the reservation, authenticate, `NoMove` and
`LockedOut` refusals are recorded on both; the one non-zero-scope registration
is the disagreement above.
Both files also carry the region lists, the flags and the extra features as
`post` steps, and the six console commands as `console` steps: each records
the `Output` lines the pin wrote and, where the pin's handler threw, the
exception's type name beside the lines written before the throw, because the
pin's dispatcher carries no catch around a handler
([found record](../../docs/found/Q29e.md)). The console walk ends with three
steps the named-bits steps cannot carry: the bare number 66560 — whose 65536
bit no `RegionFlags` member defines — is OR-ed onto the row's accumulated
value by `ParseFlags`, and the recording's row answers 66676, rendered on
every console path: the `Set region ... to ...` format and the display list's
Flags row on both runs, and the summary table's Flags column on the MySQL
run, where the Null run's `show regions` throws (D242) — the summary even
sets the whole number beside a named row in the same view. The pin's
`[Flags]` `ToString()` drops every member name for a value any undefined bit
touches, and the replay compares all three lines byte for byte.
Both files also carry the six registrations themselves as `consoleCommands`,
in registration order: the words, the module, the shared flag and the three
help strings the pin's `AddCommand` calls carry (`GridService.cs` 92–135). The
replay compares the build's command table against them entry by entry,
rebuilding each help XML fragment from the recorded fields the way
`CommandConsole.ProcessTreeLevel` renders it, so the words, the modules and
the help text come from the capture rather than from a copy of the table.
`null_grid_service_matches_the_pin` and `mysql_grid_service_matches_the_pin` in
`crates/ferroan-services/tests/grid_service.rs` are the replay.

`gridinfo.json` is the grid info connector's surface at the same pin: the
three REST routes on both methods and seven root XML-RPC calls — the found
call, the unknown-method fault, the empty body, the non-XML-RPC body, the
blank method name, the gzipped call and a non-gzip body under a gzip header —
exchanged over raw sockets, so the status, the wire headers and the reply
bytes are what the pin's server sent: a .NET client re-renders the content
type with a space the server never emits. The 200 XML-RPC replies are
canonicalized to ordinal key order, because the live member order changes
every process, and the `normalized` flag says which a step carries. The
surface reads config only, so both provider runs write the same bytes and
either run's generation writes the file.
`the_grid_info_surface_matches_the_pin` in
`crates/ferroan-robust/tests/grid_info.rs` is the replay.

`host-names.txt` is the host gate's recording: 457 `HOST` rows of
`Uri.CheckHostName` on .NET 10.0.15, each the probe's label, the name as
hex-encoded UTF-8, the answer and the name's UTF-16 length, under `RUNTIME`,
`ENUM` and `ROWS` header lines. `the_accept_set_is_the_pins` in
`crates/ferroan-services/src/grid/host_name.rs` reads it and compares the port
against every row, which is how the accept and refuse sets, the enum values and
the absence of a `Basic` answer are checked rather than asserted.
`cargo xtask grid host-names-verify` regenerates the file through the committed
case list in `xtask/src/host_names.rs` and the reader in
[tools/host-name-oracle](../../tools/host-name-oracle/README.md) and compares
it byte for byte, so the runtime it names, its row count and every answer are
checked by a command ([D202](../../docs/DECISIONS.md)); `host-names-generate`
rewrites it on the runtime at hand, and
[docs/found/Q29d.md](../../docs/found/Q29d.md) records the encoding and the row
format.

`host-uri.txt` is the host URI's recording: 46 `URI` rows of `new OSHHTPHost(url)`
at [Pin10](../../docs/REFERENCES.md) `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
on .NET 10.0.15, each the case's label, the arriving text as hex-encoded UTF-8,
what `GridInfo.cs` 202's `url.ToLowerInvariant()` answered for it, whether the
constructor kept it, the `.URI` it built at 240 and 253-256, and the `IdnHost`
the runtime reads back off that `URI` — every field `-` when empty — under
`RUNTIME`, `PIN` and `ROWS` header lines. Unlike `host-names.txt` this reader
needs the reference checkout, because the answer is the pinned constructor's and
not the BCL's alone; `cargo xtask grid host-uri-generate` checks the pin out
under `.scratch/oracle-sources` and builds against that clone.
`the_invariant_mapping_is_the_pins` in `crates/ferroan-config/src/grid_info.rs`
reads the lower-casing column and compares `to_lower_invariant` against every
row, and `the_recording_reaches_the_endpoint_unchanged` in
`crates/ferroan-region/src/profile_writes.rs` drives the same rows through
`HostUri::parse_with_host_gate` under the pin's own host gate and compares the
verdict and the `URI`. `cargo xtask grid host-uri-verify` regenerates the file
through the committed case list in `xtask/src/host_uri.rs` and the reader in
[tools/host-uri-oracle](../../tools/host-uri-oracle/README.md) and compares it
byte for byte. The case list carries the sigma contexts the final-sigma rule
is probed with — nine of them, and the two casings agree on every one — the
twenty-one code points .NET 10.0.15's invariant table carries no
mapping for and the shapes the grammar already answers, and
[docs/found/Q861.md](../../docs/found/Q861.md) records the review's finding and
the sweep that found the twenty-one.

`linker.json` is the hypergrid linker's operator surface at the same pin: the
five `AddCommand` registrations `HypergridLinker.cs` 118–130 makes and the four
commands `CommandConsole` collapses them to, every `link-region` and
`unlink-region` argument form and refusal with the exception type and message
each throwing one carries, the raw `link_region` request bodies a stub
gatekeeper on loopback received as lower-case hex, and what Nini answers for
each XML link file. `cargo xtask grid linker-generate` and `linker-verify`
write or check it; `the_hypergrid_linker_console_matches_the_pin` in
`crates/ferroan-services/tests/grid_linker_console.rs` replays it, so the oracle
run and the replay are the verdict together. The recorded request bodies answer a
question the wire alone cannot: the three-word `http…` form sends `region_name`
as a nil member, `<value />`, because it leaves `GridRegion.RegionName` null, and
the deprecated four-word form (662–663) and every link-file section (768–769)
send it as the self-closing `<string />`, because those pass `string.Empty` and
keep the `String.Empty` default — sixteen bodies, step 24 and the fifteen
sections of steps 39 to 85, and none of the file's twenty-three carries the
pair. Q37a2b's review finding 4 closed the first two of the three divergences
the replay used to assert: the port carries the nil at steps 13 and 19 as
`XmlValue::Nil` rather than as the empty string, and `ferroan-http`'s request
writer self-closes an empty string the way the pin does, so all twenty-three
bodies are compared whole with no substitution and the replay's foot counts read
the two spellings off the capture and require two and sixteen of them. One
divergence is left: step 92's `show hyperlinks` answers a table where the pin
throws over a malformed `flags` cell, which
[D161](../../docs/decisions/D161-a-regions-row-with.md) records.
[tools/grid-oracle/README.md](../../tools/grid-oracle/README.md)'s
Linker section is the walk-through.