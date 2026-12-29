### The land console commands (P5.12a, Q703)

`land clear` and `land show` are `src/land_console.rs`, registered beside the
estate commands from `startup.rs` inside the arm that already holds the frame. The
registration site is the pin's: `LandManagementModule.RegisterCommands`
(`LandManagementModule.cs` 2698-2716) is called from `AddRegion` (181) on the scene
the land module was added to, unconditionally, so a region with no scene registers
neither command — the same window that leaves the estate words answering
`Invalid command`. The pin's own guard inside the handlers, `ConsoleScene is null ||
ConsoleScene == m_scene` (2720, 2739), has no counterpart here: `ferroan-log`'s
console holds no per-session scene, so every session is this region's and the guard
is always true.

`land clear` is registered through `Guard::register_console_prompt_command`, the
asking form, because it is the pin's `MainConsole.Instance.Prompt` (2723-2724) and
not a plain answer. The question is `ConsoleBase.Prompt`'s (142-151) over the
region's name, and its default is the `n` 2724 passes, which 147-148 answers an
empty line with. Every answer but a typed `y` takes the pin's `else` leg: the
comparison is `response.Equals("y", StringComparison.InvariantCultureIgnoreCase)`
(2726), which folds ASCII case and nothing else, and the pin's `Prompt` trims
nothing, so a line with white around it is not `y`. Ferroan's other four answers are
all a line that never arrived, and the pin has no fifth way to fail a prompt.

The handler then blocks. `HandleClearCommand` runs `Clear(true)` on the console's
own thread and prints `Cleared all parcels from {0}` (2729) only after it, and
`ferroan-log` dispatches a registered command on a `spawn_blocking` thread, which is
not a runtime worker, so `TerrainFrame::land_clear`'s `Pending::blocking_wait` is
safe there and is what keeps the line honest about a reset that has run and its two
queues handed over. The reset, the two queues and the viewer sends are
[ferroan-scene's](../../ferroan-scene/entries/land-console-q703.md); what arrives here
is the five fields the line is printed from.

Two of the handler's legs are Ferroan's own and not the pin's. The pin has no leg
where the read fails — its scene is beside the module — so a frame that cannot be
reached answers `land console: the region has no scene` and a scene that cannot
answer `land console: the region could not be read`, the way `estate console`
answers a read that cannot reach the scene. A reset that did not run answers a line
naming why, and there are two reasons and they are not the same news. A scene
holding no parcel map answers `land console: the region holds no parcels`, because
the pin's module always holds a land list and the window Ferroan leaves is the
shutdown's. A region behind a writer that has not moved answers
`land console: the region's land writes are full; nothing was reset`, because its
pending land writes left no room for the reset's — its stores at the
`region.land-stores` bound, or its removals leaving none under
`region.land-removals` for the parcels the reset drops — and the reset was refused
before the map was published, so the parcels, both queues and the viewer sends all
stayed as they were. A region behind a full writer queue is not a region holding no
parcels. The handler therefore matches on [`LandClearRefusal`] and not on `reset`,
which both legs share.

`land show` ports its two argument legs and both its report legs. `args.Length
<= 2` (2744) is the summary leg; `ConsoleUtil.TryParseConsoleInt`
(`ConsoleUtil.cs` 182-193) never throws and its complaint carries the **raw** text,
not the trimmed one, so `ERROR: {0} is not a valid integer` is printed with what the
operator typed; and 2757's `m_landList.TryGetValue` answers `No parcel found with
local ID {0}` for an id the region does not hold. 2767 is one
`MainConsole.Instance.Output(report.ToString())` of the whole report and not one
call per row, so a report arrives as one line and the newlines inside it are the
report's own.

Both legs read one live snapshot of the region and not the load-time map.
`HandleShowCommand` builds each report inside the lock at 2783 and 2755-2761 off
`m_landList` — the module's own live dictionary — and `TerrainFrame::parcels`
answers the `ParcelMap` the region started with: a parcel edit or a `land clear`
replaces the scene's copy and leaves that handle alone, so a report built from it
prints the parcels the region began with and refuses the id a reset just handed it.
Each leg therefore posts one `TerrainFrame::land_snapshot`, and the snapshot carries
the map, the region handle, the two capacity inputs, `PrimCountModule`'s per-parcel
counts and every parcel's bitmap-derived endpoints, so one post answers everything
both reports read and the summary's loop posts once for the region and not once per
row. `read_snapshot` is the one door and it blocks, for the reason `read_cleared`'s
doc gives: the console dispatches a registered command on a `spawn_blocking` thread
(`ferroan-log`'s `console.rs` 906-928), which is not a runtime worker.

`AppendParcelsSummaryReport` (2770-2804) writes 2772's `Land information for {0}`
over the scene's name and then a `ConsoleDisplayTable` of seven columns — parcel
name, ID, area, start point, end point, owner and fake ID, the widths 2775-2781 pass
to `AddColumn`, three of them the pin's own literals and four `ConsoleDisplayUtil`
constants. Ferroan prints all seven. The start and end points (2778-2779) are
`LandObject.StartPoint` and `EndPoint` (`LandObject.cs` 147-159), which
`ParcelMap::parcel_endpoints` derives from the map's own cells the way
`UpdateGeometryValues` (1203-1331) samples them, collecting every parcel's pair in
one pass over the grid and not one walk per parcel. The seven keep the pin's widths
and its `DefaultTableSpacing` (43), `GetFormatString` (105-123) laying a row out as
`Indent` spaces and then, for every column but the first, that spacing before
`{i,-width}`. That format does not
truncate, so a cell longer than its column takes the room it needs and every column
after it starts later: the recording's name is 55 characters over a 40-wide column,
which is the one reason its row is longer than the header's, the owner cell being
the resolved name over the 35 `ConsoleDisplayUtil.UserNameSize` allows and the fake
ID's 36 characters over its 38.

`AppendParcelReport` (2806-2878) writes a `ConsoleDisplayList` of the parcel's name,
local and fake ID, description, snapshot ID, area, both bounding-box corners, owner,
group ownership, status, flags, landing type, the user's location and look-at, media
settings, claim and sale information and eight prim-count rows — 44 rows in the
recording, and Ferroan prints every one. The two capacity rows (2842-2843) are
`LandObject.GetParcelMaxPrimCount` (437-459) and `GetSimulatorMaxPrimCount`
(463-484) over the scene's `RegionInfo.ObjectCapacity` and
`RegionSettings.ObjectBonus`, which the region derives from its own parcel and its
own two settings, so nothing stands in for them and the capture compares byte for
byte. The six count rows (2844-2850) are `Scene::prim_tally`, Q656's (P5.12f) walk
over the region's objects keyed by parcel global id the way
`LandManagementModule.cs` 751 keys `GetPrimCounts`. A console test's frame holds a
parcel map and no objects, so that tally would answer `PrimCounts::default`'s zero
for all six and the six rows would print one number six times — a report that cannot
tell `owner` from `group`, which is what a reviewer's mutation of the `Owner Prims`
row found: it served the group's count and every test still passed, because the
expected text substituted zeros for all six as well. The oracle's `IPrimCounts`
stand-in therefore goes in through `LandConsole::with_prim_counts`, a
`#[doc(hidden)]` door no region installs and a console test does, reproducing it
exactly — the same six numbers for any parcel, because the oracle's module proxy
answers one `PrimCounts()` for every single-argument `GetPrimCounts`
(`tools/god-land-oracle/Program.cs` 845-846, 1107-1116). All 44 rows are then the
capture's own bytes with no substitution anywhere, and the tests pair each served
count row with the stand-in field it must print and assert the six numbers are
pairwise distinct, so the comparison witnesses six fields and not one. The key
column is
`GetFormatString`'s (86-102) longest key over the rows the list holds, left-aligned
and followed by `DefaultKeyValueDivider` (43), `" : "`; the pin's list holds all 44
rows, so its width is `Simwide Max Prims (owner)` at 25 and the capture's divider
sits at 25, and Ferroan now holds the same 44 rows, so the two are the same number
for the same reason and not because a shorter list happened to share its longest
key. The tests witness it twice: by comparing the whole report
with the capture's text byte for byte, the capture's own padding included, and by
reading the width off the capture's longest key and not off 25. The five boolean rows
(2830, 2853, 2856, 2862, 2864) go through `AddRow` (104-107) and .NET's
`bool.ToString()`, which answers `True` and `False` and not Rust's two words. The
four `Vector3` rows (2817-2818, 2837-2838) and `Pass Hours` (2870), a `float` at
`LandData.cs` 589, print by .NET Core 3.0+'s shortest round-trip rule, which the
pin's own build fixes: every project under the reference tree's
`Directory.Build.props` compiles for `net10.0` and its `global.json` pins SDK
10.0.113. The recording's components are exact in a few digits, so they witness the
angle brackets and the separators and not that rule against one rounding coarser,
and none approaches a magnitude where .NET switches to scientific notation and
Rust's `Display` does not; `src/land_console.rs`'s `format_vector3` bounds the claim
there rather than reimplementing .NET's general format, which the closing evidence
could not witness outside the recorded magnitudes.

The Owner cell is the pin's two legs and not one id. 2789-2797 and 2820-2828 answer
`m_userManager.GetUserName(ld.OwnerID)` (2796, 2827) for a parcel a user owns, and
for a group-owned one `m_groupManager.GetGroupRecord(ld.GroupID)`'s `GroupName`, or
`"Unknown Group"` when there is no record (2791-2792, 2822-2823). `AddRegion`
(186-188) resolves both modules off the scene and Ferroan ports neither, so
`owner_name_for_parcel` takes both legs through the two seams
`LandConsole::with_owner_names` and `LandConsole::with_group_names` carry — the shape
and the reason `estate_console.rs` gives for its own two — and
`land_console::name_seams` installs them at the registration over an
`OwnerNameReach` built from the same four configuration values the start already
builds for the frame's text-box path: the groups connector, `[UserAccountService]
UserAccountServerURI`, the grid-user service and `[GridHome]`, each leg gated inside
`OwnerNameReach::new`, so a region holding neither installs neither seam. The two
closures block on the region's runtime handle, which is legal where a console handler
runs because `ferroan-log` dispatches one on a `spawn_blocking` thread
(`console.rs` 914-928) and not on a runtime worker. An id the grid holds no record of
still answers the pin's own miss text — `UnknownUMM2 <uuid>` from
`UserManagementModule.GetUserName` (399-404) on the row that first meets it, and
`Unknown <uuid>`, 402's join over the record 1010-1018 builds, on every row after it,
because 1080 caches that record with 1076's flag set and 1006 then answers — while a
group id with no record answers `Unknown Group`, and neither miss is a bare UUID or a
`Group {uuid}`, which is what an earlier draft printed.

Two ids are not misses, which is the review's FIX of 28 December 2026 and the reason
`OwnerNameReach::resident_name` answers them ahead of either service.
`UserManagementModule.Init` (1344-1347) seeds `UUID.Zero` as `Unknown User` and
`Constants.m_MrOpenSimID` (`Constants.cs` 84-85) as `Mr Opensim` through
`AddSystemUser` (1135-1148), each with `HasGridUserTried` set (1143) and each added
under `NOEXPIRE` (`int.MinValue`, 47), so `GetUser`'s cache test at 1003-1006 takes
the `return true` at 1006 **before** 1024 reads the account service and neither entry
ever expires or is replaced. `Init` runs from `Initialise` (95-104), whose guard at
97-98 compares the `[Modules] UserManagementModule` string against the module's own
`Name` — `BasicUserManagementModule` for this class (111-114) — and the `GetString`
default **is** `Name`, so an absent key satisfies the guard and a present one has to
match it. The loader instantiates every shared module it discovers and calls
`Initialise` on each (`RegionModulesControllerPlugin.cs` 149-184, skipping one whose
`Setup_<ID>` reads `disabled` at 157-158; 401 and 463 are the non-shared paths and not
this module's), so exactly one of the two classes seeds: this one when the key is
absent or names it, and `HGUserManagementModule` when it names that instead — its own
`Initialise` (46-55) reads the key with a `null` default, its `Name` is
`"HGUserManagementModule"` (57-59), both shipped configs that set the key set that
string (`GridHypergrid.ini` 32, `StandaloneHypergrid.ini` 28), and it seeds the same
two through `base.Init` at 52. A region that enables either class therefore holds both
entries whatever its services are. The zero id is
the common case and not an edge: `CreateDefaultParcel` (`LandManagementModule.cs`
312-325) gives a new parcel `RegionInfo.EstateSettings.EstateOwner`, which
`EstateSettings.cs` 228 defaults to `UUID.Zero`, and 1497 reads that owner as public
land — so a fresh region's one parcel is the parcel the review exercised, and before
this fix its Owner row read `UnknownUMM2 00000000-0000-0000-0000-000000000000` where
the pin reads `Unknown User`. The group leg is not behind the two entries: 6977's
`owner == group`, and 2789's and 2820's `ld.IsGroupOwned`, are both in front, so a
both-nil root and a group-owned parcel read the group leg and never reach them.

One divergence remains recorded and not hidden: the reach holds no *expiring* cache
and the pin's does. `m_userCacheByID` answers a resident `GetUser` resolved once at
1006 without reading the account again, and it holds a **miss** no less than a name,
because 1080's `Add(uuid, userdata, 1800000)` sits after both legs and outside
either's `if` — so a report over many parcels of a few owners spends one call per
distinct owner there, and so does one over many parcels of a few unknowns.
A report here spends the same one and not one per row: `land_console::ResolvedNames`
holds one entry per distinct owner and group id the report meets, and both builders
resolve the Owner cell through it. The resident entry is a record and not the text one
row printed — `Named` for the name 402's join answers and `UnknownUser` for 1081's
false — because the pin answers the row *after* the one that built the entry through
1006 and 402, so a map of printed strings serves 403's line twice and its second row
is wrong. The detail report passes no entries at all, so its one Owner row is 403's
for an id no service holds on every call, where the pin's module would answer 402's
join to a second `land show` inside the entry's 30 minutes; that is the retention
divergence below and not a second one. The group id's repeat comes from a different place
in the pin: the module caches nothing and calls `m_groupManager.GetGroupRecord` once
per group-owned row (2791 and 2822), but the connector behind it caches the record,
and the pin carries two groups stacks that both do it — XmlRpcGroups for 30 s
(`XmlRpcGroupsServicesConnectorModule.cs` 125-126, built at 197, read at 956, cleared
by any other call at 939-943 and disabled by `GroupsCacheTimeout` 0 at 183-191), and
the Addons stack (`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 778-781) for 60 s
per entry through `RemoteConnectorCacheWrapper` (49 applied at 83, keyed at 188-192,
read at 200 and written at 223, and forgotten at once on a change Robust pushes: 131
and 137). What still differs is the length of the retention — the pin's resident
entry outlives the command and can stale for up to its 30 minutes, which is the
1800000 ms 1080 writes and not the 120000 at 65: that is `ExpiringCacheOS`'s purge
cadence (`ExpiringCacheOS.cs` 55-62, first fired at 67, `Purge` 101-144) and a read
does not refresh it, 1003 calling the two-argument `TryGetValue` at 286-294 that
touches `m_values` alone. Its group entry stales for up to its 30 or 60 s or not at
all once a change arrives, and Ferroan's die with the report they served, so no name
here is ever a second old. One entry per distinct id
among a report's rows is at most `region.parcels`' 65,536 and never more than the
`Vec` of rows beside it already holds one per parcel, so the map adds no bound
of its own and carries no second [`docs/LIMITS.md`](../../../docs/LIMITS.md) row: the
argument `ParcelMap::parcel_endpoints` makes at `crates/ferroan-scene/src/parcels.rs`
587-592 for the endpoint pass the same function calls in the same report. The two
permanent entries are not that cache either way — they are a fixed pair of two ids with
no expiry and no growth, which is why they carry no bound and no row and nothing
stales — and the reach still holds no per-resident entry. Nor does it hold the pin's
shape for a region with no account service: 1003-1006 answers these two ids there and
faults at 1024's unguarded read for every other
([TB426](../../../docs/tranquillity-bugs/tb426-getuser-reads-the-account-service-unguarded.md)),
while `name_seams` installs neither seam and both cells read the miss text. That gate
is the one recorded above and the FIX does not reopen it; the gap is
[docs/found/Q703.md](../../../docs/found/Q703.md)'s to carry. Neither miss is in the
capture: the oracle's stand-in answers a name for every uuid and the fixture's parcel
is individually owned, so the tests reproduce that stand-in exactly in the seam and
compare the cell byte for byte, and drive the two misses and the group record's name
against the pin's own lines in the tests named for them. Nine further tests in
`src/land_console.rs` drive the installed seams over a reach built from stub legs —
the fixture's own recorded name for the resident cell (326 over 325's id, joined by
402's one space), the grid-user leg behind the account's miss (1040-1077), the group
leg's zero account reads for a group-owned parcel, `(None, None)` for a reach holding
neither service, the two permanent identities through the served Owner row of both
reports with the account seeded to answer a *different* pair for the zero id so the
cell witnesses 1006's ordering and not merely its spelling and both service counters
reading zero, a group-owned parcel whose group is the zero id reading `Unknown
Group` with all three counters at zero, and the three that count instead of printing:
five parcels of two owners over a band-built frame spending `(0, 2, 1)` — two reads of
1024 and one of 1043-1050 — whose two unresolved rows are served 403's line once and
402's join once, in that order; a fourth parcel sharing the same id, spending the same
`(0, 2, 1)`, served 402's join twice; and three group-owned parcels of one group
spending `(1, 0, 0)`. The first two fail at `(0, 5, 2)` and `(3, 0, 0)`
with the two memo reads of `owner_name_for_parcel` removed, which is the per-row cost
the pin's `m_userCacheByID` does not have. Four more in `src/owner_name_drive.rs` anchor
`SYSTEM_USERS` against `Constants.cs` 84's literal and 1346-1347's pairs and 402's
join, drive both entries through a reach holding no leg at all, hold an unseeded id on
the account leg, and hold a both-nil root on the group leg. The registration site is a
local of `stage_http` and no test reaches it, so `startup.rs`'s
`stage_http_hands_the_land_console_the_regions_own_legs` reads the block's own source,
in the shape `stage_listeners_hands_the_authentication_client_over` carries for the
same reason, and nothing drives a real account service through it.

The four enum rows are the assembly's spellings and not a reading of a declaration
order. 2833 passes `ld.Status` and 2866 passes `ld.Category`, both already the enum,
while 2834 casts `ld.Flags`, a `uint`, and 2836 casts `ld.LandingType`, a `byte`
(`LandData.cs` 290, 410, 426, 456), so all four reach `Enum.ToString()`: the
member's name for an exact match, the names of the set bits joined `", "` in
increasing bit order while every set bit is one the assembly names, and the whole
value's number as soon as one is not. `tools/god-land-oracle` reads all four tables
off the assembly the pin binds and records what each answers for a value it does not
name, and the bit field's unnamed bit is the surprise: 2^24 is a gap the assembly
leaves between 8388608 and 33554432, so `1 | (1 << 24)` answers `16777217` and not
the names of the bits beside it. An earlier draft read `ParcelStatus` off
`LandData.cs` 454's comment, which carries no number at all and names three members
— `Leased`, `Abandoned` and `For Sale` — while the assembly has four: `Leased` 0,
`LeasePending` 1, `Abandoned` 2 and `None` -1, with no `ForSale` among them, so the
comment omits two members and names one that does not exist. The earlier draft also
printed `UrlWebPage` and `UrlRawHtml` as `URLWebPage` and `URLRawHTML`, and printed
`ParcelCategory` as a bare number. All four tables and all four unnamed legs are
pinned by tests that read the recording.

The words each command is registered under are the pin's command strings already
split the way the pin's console splits a line: `ferroan-log` matches a command by
prefix and hands the handler the words after them, so `args[0]` here is the pin's
`args[2]` there, and the extra words 2750 leaves unread are ignored here too.
The two help trees are the pin's own text in the shape
`CommandConsole.ProcessTreeLevel` (545-589) writes from `AddCommand`'s arguments
(290-292, 325-333) — `Module` the registration's category, `Shared` false,
`HelpText` the `help` argument, `LongHelp` the `longhelp` one and `Description` the
`descriptivehelp` one, with the pin's escaped `&lt;local-land-id&gt;` and its own
newline inside the second's description. They are read and not measured:
`tools/god-land-oracle` does install the pin's real `CommandConsole`, so `AddCommand`
and `ProcessTreeLevel` run for both commands beside it, but it records neither the
tree nor the help text either one builds, which is the reason `estate_console.rs`
gives for the same two of its own.

The twenty-four tests in `src/land_console.rs` carry the strings, the grammar, the two
reports and not the reset. Eleven are the first three: the question, the two output
lines and the default, each of the three answers `land clear` can serve naming its
own reason and the two refusals not each other's, that only a typed `y` confirms, the
three argument legs, that words after the local id are ignored, the two help trees
against the pin's text, the header and the refusal a stopped region still answers, and
the nil fake ID a parcel the grid marks no cell for prints. The refusal leg is here
and not in the dispatch test below because a console test cannot put a region behind a
full writer queue — that needs a map, a cleared reset and a queue the writer has not
drained — while `TerrainFrame::start_without_map` is the one state it can, and so
witnesses `NoParcelMap` and nothing else. The other thirteen are over the
`landConsole` recording — both report builders against the text the pin wrote with no
substitution in either, the captured table rebuilt from the captured columns, cells,
indent and spacing so that the offsets every comparison reads are the pin's and not a
re-implementation's, the four name tables member by member, what each answers for a
value the assembly does not name, the five boolean rows, the Owner cell's three legs
(the resolved name, the miss text with no user-management seam installed, and the
group record's name or `Unknown Group`), the summary's one row for a region a join
removed a parcel from, and a clear followed by both show forms reading the live map.
The reset, the two queues, the sends and the restart are witnessed in ferroan-scene,
where the frame's own door is.

`tests/land_console_dispatch.rs` is the wiring between the two, in the shape
`tests/estate_console_dispatch.rs` (Q727) set: the registration, a live
`ferroan_log::Guard`, an HTTP session and the two commands typed at it. It witnesses
that each help tree is served exactly once and that the two registrations each carry
their own, that `land clear` asks the question over the name the registration
captured, that an `n` takes 2733's leg and a `y` reaches the frame, that a frame
holding no parcel map answers the refusal and warns rather than claiming a clear,
that `land show`'s summary leg serves 2772's header and the table header with no
parcel under them, and that its bad-text, not-found and extra-word legs serve
2750-2751, 2755-2761 and the ignored remainder.

`tests/land_console_parcels.rs` is the same wiring over a frame that holds the
recording's parcel, and it is the one that drives both reports through
production: `land show` serves the pin's whole seven-column summary byte for byte,
`land show 1` serves the pin's 44-row detail list byte for byte with no substitution
in it — the Owner cell the seam resolves to the recording's own `Resident One` and
the six counted rows the oracle's `IPrimCounts` stand-in answers, each served cell
paired with the stand-in field it must print — `land show 99` serves the recording's
not-found, and the words after an id the region does hold are ignored the way 2750
leaves them. The file carries the
OpenSimulator BSD notice, the source path and the pinned revision for the one C#
method in it — `table_row`, a reproduction of `ConsoleDisplayTable.GetFormatString`
(105-123) that stays in the test because nothing in production reads it, the port
laying its own seven columns out with its own `format!` field lists — so the
reproduction exists only to rebuild the captured text from the capture's own columns,
cells, indent and spacing and make a comparison against the capture read the pin's
geometry. Neither frame is a production one and the two differ on
purpose: the first holds no parcel map, which is its own witness for the no-parcels
refusal above and for nothing of the other, and the second holds the parcel the pin
was handed, under the recording's region name and its region handle, so 2772's
header and 2813's fake ID are the recording's too. The second builds its frame
before its runtime, because
`Pending::blocking_wait` refuses a thread that is driving asynchronous tasks, while
production's handler runs on the `spawn_blocking` thread the console dispatch puts it
on — the door the port waits through.

The fake ID is the one cell of the two reports Ferroan derives rather than reads,
and the one place the port answers a leg the pin does not have. The pin prints
`lo.FakeID`, a field `LandData`'s constructor assigns `UUID.Random()`
(`LandData.cs` 748) and `UpdateGeometryValues` (1203-1331) rewrites at 1292
from the parcel's own cells; Ferroan walks the region's parcel map with
`ParcelMap::parcel_fake_id`, which reproduces that walk, so a derivation can be
refused where a field read cannot. Four legs can refuse it, each logging the reason
and answering the nil id rather than dropping the row, because the pin prints a
`Fake ID` row in both reports and a report with a row missing reads as a different
parcel's. Three of the four — the region holds no parcel map, the frame cannot be
reached and the region does not answer the read — are legs of the one snapshot post
and belong to `read_snapshot`, which answers `None` for all of them and the console
then serves a region with no parcels: the summary's header alone, and 2759's
not-found line for the detail leg. The fourth, the map holding no cell for the
parcel's local id, is `fake_id_for_parcel`'s own; the region handle has no leg of
its own now that it rides the snapshot instead of a post per row, which is also what
keeps the summary's loop from blocking on the frame once for every parcel. None of
the four is reachable from a region that is running, and
`a_stopped_region_serves_the_header_and_refuses_the_id` is the witness for the ones a
shutdown reaches: a stopped frame answers `TerrainError::Stopped` to the read, the
handler warns, and the summary still serves 2772's header and the table's header row
over no parcels while the detail leg refuses the id.
`a_parcel_the_grid_marks_no_cell_for_prints_the_nil_fake_id` drives the fourth with a
parcel whose local id the map's cells name nowhere, over a frame that derives a
non-nil id for the parcel it does hold, so the nil is the refusal's and not the
frame's. That fourth was reachable from a running region once, and the summary was
the door: 2783 walks the pin's `m_landList.Values`, which holds no parcel a join
removed, while Ferroan's vector keeps the slot with its local id zeroed, so the walk
handed `fake_id_for_parcel` an id the grid marks no cell for and the report printed a
row for a parcel the region no longer holds — the id 0, zeroed endpoints, the nil
fake id, and a warn on a region that had done nothing wrong. `LandSnapshot::rows`
filters the slot out now, and
`the_summary_serves_one_row_for_a_region_a_join_removed_a_parcel_from` is this
crate's witness: a real join built over the public API, through `read_snapshot` and
the summary builder, serving one data row at the pin's widths with the removed
parcel's name absent and no `no cell for local id` warn under a captured run — the
same slot handed to `fake_id_for_parcel` by name afterwards, so the capture's
silence is a fact about the summary and not about the subscriber.
[docs/found/Q703.md](../../../docs/found/Q703.md) records the deviation.