# Grid regions oracle

Drives the pinned regions plugins, `OpenSim.Data.Null.NullRegionData`,
`OpenSim.Data.MySQL.MySqlRegionData` and `OpenSim.Data.PGSQL.PGSQLRegionData`,
at the Pin10 revision in [docs/REFERENCES.md](../../docs/REFERENCES.md). Build
output goes under `.scratch/grid-oracle/artifacts`, never into the checkout.

## Null

`cargo xtask grid generate` writes `fixtures/grid/null.json`.
`cargo xtask grid verify` repeats the calls and compares the complete file byte
for byte.

The oracle builds three instances of the pinned provider in one process: a
`"!static"` instance first, then two default ones. The order is the point. The
first call is a flag list on the `"!static"` instance while no process
`Instance` exists, which the pin answers with a `NullReferenceException`
because `NullRegionData.cs` 286–289 tests `Instance != this` with no
`m_useStaticInstance` guard. Every later call records the inputs and results of
the operations the regions store serves: a store and the row it was given, a
read by id under a second scope, a read of a row the caller changed after
storing it, a 200-character name, the position and box searches, the eight name
patterns that tell an escaped percent from a wildcard, `GetSpecific`, the five
flag lists, a delete that misses and one that hits, the slot a removal frees
for the next insert, and the flag lists over malformed cells, which carry the
pin's exception names for every shape the port folds — `KeyNotFoundException`,
`FormatException` and two `OverflowException`s, each throwing row deleted before
the next is stored — beside the pin's list answers for the padded, negative and
null cells (D161).

`three_null_providers_match_the_pin10_sequence` in
`crates/ferroan-services/tests/regions_null.rs` replays those calls through the
`RegionStore` trait. It is a separate test binary because the provider keeps a
process-wide instance and the recording depends on the order the instances are
built in.

## MySQL

`cargo xtask grid cross mysql` runs the pinned MySQL plugin and the Rust
provider against one disposable MySQL 8.4 database, in the default `regions`
realm and in a second realm named by the Rust side and copied from the first.
Set `FERROAN_REGIONS_ADO_MYSQL` and `FERROAN_MYSQL_URL` to that database; both
default to the containers `cargo xtask schema servers` uses, and a value already
in the environment wins, so a machine whose canonical port belongs to another
run can point this one somewhere else. The account needs permission to run the
`GridStore` migration on an empty database. Credentials stay in the environment
and are not printed.

The command may be repeated. The Rust side clears the rows of `regions` before
the plugin seeds it, and drops and recopies the second realm, so a leftover row
cannot make a name search answer twice. The schema is left alone: the plugin's
constructor rebuilds `regions` only when its `GridStore` version row is absent.

The plugin writes and the Rust provider reads: a full row whose omitted cells
read back as null, a 200-character name cut to 128, a re-store of an unchanged
row and one under a new name that the update never writes, a row whose field
list is empty, a row without `regionHandle` and `Token`,
a row under another scope, a delete that hits and one that misses, the escaped
`LIKE` patterns, `GetSpecific`, both position searches and the range search
that only the `MaximumRegionSize` widening can answer, and the five flag lists.
The Rust provider then writes two rows and four rows behind its back, and the
plugin reads them, deletes one, and the Rust provider confirms both. The row the
Rust provider wrote under a scope is read back under that scope, under the zero
scope which reads no `ScopeID` clause, and under a second non-zero scope, which
answers nothing on both sides. One row has
no position at all, and both sides refuse it: the plugin throws
`InvalidCastException` out of `RunCommand` and Ferroan answers
`RegionStoreError::Row` (TB271). Three rows have a `uuid` cell that is not a
hyphenated id: `RunCommand` reads the cell through `DBGuid.FromDB`, so the
garbage cell answers the zero UUID on both sides and stays in the flag list and
the name search, a 32-hex compact id in upper case answers its real id because
`UUID.TryParse` accepts it, and the same compact id behind a tab answers the
zero UUID because only ASCII spaces pad.

`mysql_regions_lookup_bound_answers_what_it_read` needs no plugin. It writes a
private copy of the migrated schema, past `regions.results`, and checks that the
lookup answers the rows up to the ceiling and reports the cut once, so it runs
after the cross-read and never touches its table.

`mysql_regions_bulk_lookup_matches_the_pin` runs the plugin's `bulk` phase over
realm the Rust side seeded, at 1,100 and at 5,000 rows. The phase asserts
nothing: it reads the eight list calls — `GetOnlineRegions`,
`GetDefaultRegions`, `GetFallbackRegions`, `GetHyperlinks`,
`GetDefaultHypergridRegions`, `Get("bulk%")`, the range box and the world-sized
box — and prints one line per list carrying the count, the first and last id
and an FNV-1a 64 digest of every id in the order it answered. The Rust side
reads the same eight through its own provider and compares all four figures per
list, so a list of thousands of ids arrives on one line and the whole order is
compared. The seed varies the flags on residue classes, so all five flag lists
are non-empty and none is the whole table, and splits the positions across the
box the range read asks for, so that read is a subset and not the world-sized
box a second time. Each checkpoint creates its realm `LIKE regions`, seeds it,
runs the plugin, compares, and drops it.

## PostgreSQL

`cargo xtask grid cross postgres` runs the pinned PostgreSQL plugin and the Rust
provider against one disposable PostgreSQL 16 database, in the default
`regions` realm and in a second realm the Rust side names and copies from the
first with `LIKE regions INCLUDING ALL`, in lower case because PostgreSQL folds
an unquoted identifier. After the cross-read the same command runs the three
database-bound tests that read the migrated table and nothing the plugin wrote,
so they start after it has migrated it. Set `FERROAN_REGIONS_ADO_POSTGRES` and
`FERROAN_POSTGRES_URL` to that database; both default to the containers
`cargo xtask schema servers` uses, and a value already in the environment wins,
so a machine whose canonical port belongs to another run can point this one
somewhere else. The account needs permission to run the `GridStore` migration
on an empty database. Credentials stay in the environment and are not printed.

The command may be repeated: the Rust side truncates `regions` before the plugin seeds it —
`TRUNCATE`, not `DELETE`, because the unordered reads answer in heap order and a `DELETE`
leaves dead rows a later insert can slot into — and drops and recopies the second realm, so
a leftover row cannot make a name search answer twice. The schema is left alone.

The plugin writes and the Rust provider reads. The first store holds a `bigint`
column as a text cell: the pin's parameter pairs a `Varchar` type with an
`Int64` value and Npgsql refuses to write it, `Store` swallows the exception
and answers true with nothing written (TB281); the boxed `ulong` the
registration path produces does write, and reads back as text. Omitted cells
read back as the empty string where MySQL answers null: `regionRecvKey`, the
texture uuids, and a `regionHandle` that was never written. A 200-character
name is not cut: the insert fails against the `varchar(128)` column, the
swallow answers true, the row is absent and the caller's name stays whole
(TB282), where MySQL cuts it to 128; exactly 128 characters fit. An empty
field list answers true where MySQL answers false (TB269): the insert text
leaves an empty identifier and a trailing `,:`. A row with only `serverIP`
stores, because the version 10 schema gives `Token` and `flags` column
defaults where version 11 has `NOT NULL` without one. A name comparison folds
with `lower()` on both sides and the statement carries no `ESCAPE` clause, so
PostgreSQL's own default backslash escape applies and `Util.EscapeForLike`
output behaves as it does under MySQL's `escape x'5C'`. The rest matches the
MySQL cross-read: `GetSpecific`, both position searches (the widened one
answers only through the `MaximumRegionSize` widening), the range search, the
five flag lists, and a delete that hits and one that misses. The lists carry no
`ORDER BY`, so both sides read them in the server's heap order, which the
`TRUNCATE` the Rust side runs before the seed makes the insertion order.

The Rust provider then writes rows of its own: `Rust One` and a 128-character
name, a 129-character name and an evil-named field that both answer true with
nothing written (TB282), a row under a scope that is re-stored under another, a
row whose caller map still carries the nine reserved keys, a coercion row, and
a fresh row whose map holds the `bigint` handle as text. That last row is the
fix round's Rust-writes, C#-reads handle check: the store binds the cell as the
`Int64` the parse answers and writes it, where the pin's own store of the same
string shape is refused (TB281), and the pinned plugin reads the handle back
equal to the one written through the boxed-`ulong` registration shape (D175).
Two rows are written behind its back with raw SQL. The plugin reads them all,
throws `InvalidCastException` out of `RunCommand` for the row with no position
while Ferroan answers `RegionStoreError::Row` (TB271), reads the `NULL`
`ScopeID` row as the nil UUID on both sides — a typed `uuid` column leaves no
room for a garbage cell, where MySQL's `char(36)` throws `FormatException` —
deletes the 128-character row, and the Rust provider confirms both. The
re-store under another scope matches nothing in the update, collides with the
primary key on `uuid` and answers true with the row unchanged, on both sides
(TB282). The plugin seeds one coercion row and the Rust provider writes one:
the typed parameters from `INFORMATION_SCHEMA` fold an unparseable integer
cell to zero, parse a padded integer, bind a compact upper-case uuid as the
hyphenated id, bind an unparseable uuid as the nil UUID, and keep a text cell's
spaces, and both sides read the same cells back.

Eight threads race the first reads of a fresh plugin instance, and every row
they get back holds the whole 33-cell field map: the pin fills its column list
and then publishes it whole (TB8), and Ferroan reads a fixed list with no
publication step to get wrong.

`postgres_regions_lookup_bound_answers_what_it_read` needs no plugin. It
writes a private copy of the migrated schema, past `regions.results`, and
checks that the lookup answers the rows up to the ceiling and reports the cut
once, so it runs after the cross-read and never touches its table.

`postgres_regions_bulk_lookup_matches_the_pin` runs the same `bulk` phase at the
same two sizes over a lower-case realm the Rust side seeds, and compares the
same four figures per list. One realm per size is created and dropped inside
the checkpoint, because the flag lists and the box read carry no `order by` on
PostgreSQL either and both sides read heap order: a table this test created and
filled in one pass has the insertion order and nothing else in it.

## Grid service

`cargo xtask grid service-generate` and `service-verify` run the pinned
`GridService` and `GridServerPostHandler` on a loopback `BaseHttpServer` over
the Null provider and over MySQL, and write or check
`fixtures/grid/service.json` and `service-mysql.json`.
`crates/ferroan-services/tests/grid_service.rs` replays both.

The recording carries five step kinds. A `seed` step stores a row the register
flow cannot write and records what the pin's `Store` answered, including the
exception name where it threw. A `sql` step exists only on the MySQL provider
and records one setup statement with no reply beside it: the realm table is
created `LIKE regions` and then emptied, because the service constructor has
already run the pin's `GridStore` migration and the pin's `Store` swallows a
failed statement and answers `false`, so a seed against a table that does not
exist would record `false` for every row. The replay runs the same two
statements and so starts from the same empty table. A `post` step sends one
`POST /grid` body and records the status, the content type and the reply as
lower-case hex. A `uri` step parses one `NAME` form with the pinned
`RegionURI` and records `IsValid`, the `URIFlags` word, `Schema`, `Host`,
`Port`, `RegionName`, `Username`, `X`, `Y`, `Z`, `HostUrl`,
`RegionHostPortSpaceName` and `IsLocalGrid`, or the exception the constructor
threw. A `console` step invokes one of the six commands the pin's constructor
registered on the capturing console and records the `Output` lines it wrote —
each formatted as `string.Format` would — and, where the pin's handler threw,
the exception's type name beside the lines written before the throw: the
dispatcher carries no catch around a handler (`CommandConsole.cs` 487–494,
`RemoteConsole.cs` 317), so the escape is the pin's shape and Ferroan's
closure logs and answers the pre-throw rows
([docs/found/Q29e.md](../../docs/found/Q29e.md)).

The six commands register onto `CaptureConsole.cs`, which mirrors
`ICommandConsole` and `ICommands` in the shape `MockConsole` gives the pin's
unit tests and invokes the registered delegates the way `CommandConsole.Resolve`
does for an exactly-spelled command: the same array, the same module, the same
escape-to-the-caller failure. The run installs it as `MainConsole.Instance`
before the first `GridService` construction, because the constructor registers
only when no root instance exists yet, a console exists and
`SuppressConsoleCommands` is off. Both service fixtures carry the six
registrations beside the steps as `consoleCommands` — the words, the module,
the shared flag and the three help strings, in registration order — and the
replay compares the build's command table against them entry by entry,
rebuilding each help XML fragment from the recorded fields the way
`CommandConsole.ProcessTreeLevel` renders it, so the words and the help text
are pinned by the capture rather than typed twice. The steps walk the
set-flags mutation path
over a seeded row and read it back, take the deregister branches — usage,
junk, unknown, persistent, hyperlink, two ids, already-deregistered — and
print both display tables before and after the mutations, so a port that
answers a different line or a different order fails.

The `uri` steps exist because the wire cannot tell two answers apart: a `NAME`
the parser refuses and one it accepts with no matching row both answer
`<result>null</result>` from `get_region_by_name`, and both answer the same
document from `get_regions_by_name`. The task row asks for cases over each
`RegionURI` form the parser accepts and refuses, so the recording carries the
parse beside the reply and the replay compares every field of it. No form
carries a password: `HasUserPass` is a bit of the flags word, so the parse is
recorded from the user-only and empty-password forms and a credential's text
stays out of a committed fixture (AGENTS.md section 4).

The sixteen methods this build serves are the only ones recorded. The name
lookups cover the two read styles the handlers differ in — `GetRegionByName`
and `GetLocalRegionByName` type-test `NAME`, `GetRegionsByName` calls
`ToString()` on it — and the three answers a host-bearing URI gets, which the
oracle's `0.0.0.0` host settles at the DNS step before the map search is
reached (D201). The list steps cover every filter and
sort the pin runs: the range box's snap corners, negative and inverted forms,
the default, hypergrid-default, fallback, online and hyperlink lists with the
rows each filter keeps and drops, the online cut at its positive, zero,
negative and junk counts, the flags scalar's present, absent and malformed
rows, and the extra-features pairs both providers build — including the dead
`"Const, Startup"` section name and the trailing comma when the last alias
entry is refused (TB359, TB352).

The same run records the grid info connector's surface into
`fixtures/grid/gridinfo.json`: the three REST routes on both methods and seven
root XML-RPC calls, exchanged over a raw socket so the fixture carries the
wire's own header values — a .NET client re-renders the content type with a
space the pin's server never sends (`OSHttpServer/HttpResponse.cs` 261–262,
and the oracle's first recording through `HttpClient` carried that rendered
value until the exchange went raw). The 200 XML-RPC replies are canonicalized
to ordinal key order through the pin's own serializer, because the handler's
`Hashtable` member order changes every process, and the step's `normalized`
flag says which a reply carries. The surface reads config only, so both
providers record the same steps and either run's generation writes the file.
`crates/ferroan-robust/tests/grid_info.rs` replays it.

The three wire steps that carry a host use `http://0.0.0.0/Ferroan`. The pin
resolves the host before it asks the hypergrid linker (`GridService.cs` 543,
601 and 642), so a host that resolves records what *this* machine's resolver and
this oracle's incomplete linker setup answer rather than what the pin answers:
`127.0.0.1` recorded the bare Failure document while a name that does not
resolve recorded the null one. `Util.GetHostFromDNS` (`Util.cs` 1774–1800)
refuses `0.0.0.0` without a DNS query, so that step records the same bytes
everywhere. Resolvable hosts stay in the `uri` steps, which perform no lookup.

## Linker

`cargo xtask grid linker-generate` and `linker-verify` run the pinned
`HypergridLinker` over the Null provider and a loopback stub gatekeeper, and
write or check `fixtures/grid/linker.json`. This leg replays nothing: it builds
the pinned oracle and records or compares these bytes, and the comparison of the
port's own answers against them is `cargo test`'s, in
`crates/ferroan-services/tests/grid_linker_console.rs`. The command reaches no
grid, no database and no container, and takes the same `RobustPrivate` port slot
`grid service-generate` takes; the two are separate invocations and never bind at
once.

The stub is a `BaseHttpServer` on 127.0.0.1 that answers every inbound
`link_region` with a canned success, or with a nil UUID or a fault for the two
names that ask for one, and this grid's own configured gatekeeper is 127.0.0.2
on the same allocated port. `OSHHTPHost.Equals` (`GridInfo.cs` 338–345) compares
host and port, so the two are different grids and `IsLocalGrid` answers false at
`HypergridLinker.cs` 327 and the links happen; the own host is also aimed at
deliberately in one step, so the same-grid refusal is recorded rather than merely
avoided.

The oracle does not construct the linker. `GridService.cs` 140 builds one itself
when `[GridService] HypergridLinker` is true, and a second construction would
register the five commands twice on a console that does not deduplicate, so the
run lets the pin's own wiring do it and asserts what came back: eleven
registrations, the last five of them the linker's, none of them shared. The
`registrations` step carries those two counts and the five command words.

`[GridService] ConnectionString` is not `"!static"`, which every other mode of
this oracle uses. `NullRegionData`'s constructor leaves the static `Instance`
null for that string, and the private `Get(int regionFlags, UUID scopeID)` at
286–289 — the one every flag list routes through — reads `Instance != this` with
none of the `m_useStaticInstance` guards its eight siblings carry, so
`GetHyperlinks` throws `NullReferenceException` and `show hyperlinks` would
record nothing but an exception. The Null section above records that defect on
purpose as that mode's first call; here it would take the headline case with it.

The file carries the five registrations verbatim and the four commands
`CommandConsole` collapses them to, with the delegate count each ends up holding
and the help text the collapse keeps. The two `link-region` registrations are one
command and one delegate. The rule is `CommandConsole.cs` 290–323, read rather
than guessed, and `LinkerMode.Collapse` restates it in a comment before applying
it, because a port that kept both help texts or answered a fifth command fails
here.

Five step kinds. A `console` step invokes one command line and records the
`Output` lines it wrote, the raw request bodies the step caused as lower-case
hex, and — unlike the `service` fixture's `console` steps, which carry only the
type name — the exception's type **and message** where the handler threw, because
`RunHGCommand` 653 splices `e.Message` into a line the console shows and the
message is .NET's own text. A `seed` step stores one row and records what the
pin's `Store` answered. A `probe` step reads the store's hyperlink rows back,
which is how the recording says which of two same-named rows `TryUnlinkRegion`
picked: it reads only `regions[0]` (424–427) and only when that row's own `flags`
cell carries the `Hyperlink` bit, so the duplicated name is unlinked from neither
row and answers "region not found" with a hyperlink of that name still standing
(TB466). A `nini` step opens one link file through `XmlReader.Create(path)`
exactly as `LoadXmlLinkFile` 697 does — not through `new XmlConfigSource(path)`,
which does not refuse a document type declaration — and records the section
names, every key and value Nini answered, and the seven keys `ReadLinkFromConfig`
reads with the value it answered for each. A `registrations` step is the one
above. The malformed `flags` rows are seeded last, because the provider's own
scan converts every row's cell and a malformed one would take the probe with it;
the scan over them is the fixture's final step and throws `KeyNotFoundException`.

The request bodies are the one observation the Rust side cannot infer, and they
carry two different answers under one member name. The three-word `http…` form
leaves `remoteName` null (`RunLinkRegionCommand` 570–571), which
`TryCreateLinkImpl` 319's `remoteRegionName != string.Empty` passes, so the
assignment overwrites `GridRegion`'s `m_regionName = String.Empty` default
(`IGridService.cs` 198) with null and the connector
(`GatekeeperServiceConnector.cs` 84) puts that null straight into the request's
hashtable; the serializer writes it as a bare `<value />`. Every link-file
section and the deprecated four-word command send `string.Empty`, which fails the
same test, keeps the default, and serializes as `<value><string /></value>`.

The link-file steps cover the exclude word in lower, mixed and empty case, a
section whose `xloc` is not a number — which stops the whole file, because
`LoadXmlLinkFile`'s one `try` at 695 and `catch` at 733 leave the `for` loop at
713, so the recording says how many sections linked before the throw and that the
console carries no line at all — a section with no `Name` attribute and one
carrying the same key twice, both of which Nini throws on and the port has to
refuse, a document with a `<!DOCTYPE …>`, which `XmlReader.Create`'s default
`DtdProcessing.Prohibit` refuses before Nini sees anything, and a section whose
`xloc` carries a minus sign. That last one records less than the two negative
command steps do, and the difference is the `catch` and not the conversion: 748's
`Convert.ToUInt32` throws the same `OverflowException` on `-1` that 644 and 646
do, but 733 takes it and 735 logs `e.ToString()` to `m_log`, which nothing here
captures, so the step carries no output, no request and no `threw`, and the Nini
step beside it is the whole record — `xloc` answered `"-1"`. Both arms of the
`real-xloc`/`real-yloc` rule at 761–763 are walked by seven single-section files
at coordinates chosen by reasoning about `uint` wrap-around, each recording the
values it carries and the arm it reached: `real-wrap-x` is the one a signed
reading would refuse, `real-xloc` 4294967290 against `xloc` 5 making
`xloc - realXLoc` wrap to 11. The two-section files are spaced 512 region
coordinates apart, not 256, because `TryCreateLinkImpl` 335–343 refuses a
coordinate a row already holds and a 256 stride lands one file's second section
exactly on the next file's first.

The `link-mapping` steps write no console output on any path — 582–599 has no
`Output` call — so each records an empty `outputs` array and the statics' effect
is witnessed through a link file run at each stage and the probe after it: the
row lands at its own coordinates before any mapping, at
`(xloc % 100) + m_autoMappingX` after `link-mapping 5 7`, and back at its own
coordinates after a mapping word that is not a number, because the `catch` at
592–597 resets both statics.

Two things are not recorded. The map tile directory, which the constructor would
create in the run directory and which `GetMapImage` never reaches because no
`AssetService` is configured, so `MapTileDirectory` is set empty and the
`Directory.CreateDirectory` block at `HypergridLinker.cs` 103–114 is not entered.
And the allocated port, which appears in the gatekeeper URI, in the `host:port`
command words and in the file texts the run writes; all three carry the
`@@PORT@@` token in the fixture and the resolved port on disk, and the link
files' temporary directory carries `@temp@/` for the same reason, so a
regeneration on another host, on another day or on another port writes the same
bytes.
