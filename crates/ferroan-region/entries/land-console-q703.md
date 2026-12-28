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
answers a read that cannot reach the scene. A scene holding no parcel map answers
`land console: the region holds no parcels` rather than claiming a clear, because
the pin's module always holds a land list and the window Ferroan leaves is the
shutdown's.

`land show` ports its two argument legs and both its report legs. `args.Length
<= 2` (2744) is the summary leg; `ConsoleUtil.TryParseConsoleInt`
(`ConsoleUtil.cs` 182-193) never throws and its complaint carries the **raw** text,
not the trimmed one, so `ERROR: {0} is not a valid integer` is printed with what the
operator typed; and 2757's `m_landList.TryGetValue` answers `No parcel found with
local ID {0}` for an id the region does not hold. 2767 is one
`MainConsole.Instance.Output(report.ToString())` of the whole report and not one
call per row, so a report arrives as one line and the newlines inside it are the
report's own.

`AppendParcelsSummaryReport` (2770-2804) writes 2772's `Land information for {0}`
over the scene's name and then a `ConsoleDisplayTable` of seven columns — parcel
name, ID, area, start point, end point, owner and fake ID, the widths 2775-2781 pass
to `AddColumn`, three of them the pin's own literals and four `ConsoleDisplayUtil`
constants. Ferroan prints five. The start and end points (2778-2779) are cut from
the parcel's bitmap, which `ferroan_scene`'s `Parcel` does not carry and Q656
(P5.12f) owns; the other five keep the pin's widths and its `DefaultTableSpacing`
(43), `GetFormatString` (105-123) laying a row out as `Indent` spaces and then, for
every column but the first, that spacing before `{i,-width}`. That format does not
truncate, so a cell longer than its column takes the room it needs and every column
after it starts later: the recording's name is 55 characters over a 40-wide column,
and Ferroan's owner cell is the owner's 36-character id over the stand-in's 35, so
the parcel's row is longer than the header's for two reasons and not one.

`AppendParcelReport` (2806-2878) writes a `ConsoleDisplayList` of the parcel's name,
local and fake ID, description, snapshot ID, area, both bounding-box corners, owner,
group ownership, status, flags, landing type, the user's location and look-at, media
settings, claim and sale information and eight prim-count rows — 44 rows in the
recording. Ferroan prints every one but the eight (2842-2850), which are two the land
object computes off the region's capacity and object bonus and six an `IPrimCounts`
answers, and Q656 owns them with. The key column is `GetFormatString`'s (86-102)
longest key over the rows the list holds, left-aligned and followed by
`DefaultKeyValueDivider` (43), `" : "`; the pin's list holds all 44 rows, so its
width is `Simwide Max Prims (owner)` at 25 and the capture's divider sits at 25,
while Ferroan's 36 are shorter — `Authorized Buyer ID` at 19 is its longest. 25 is
therefore the pin's number and not one taken from what Ferroan happens to print, and
it stays the number when Q656 lands the eight, because `GetFormatString` would still
find the same longest key. The tests witness it twice: by comparing the whole report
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

The eighteen tests in `src/land_console.rs` carry the strings, the grammar, the two
reports and not the reset. Nine are the first three: the question, the two output
lines and the default, that only a typed `y` confirms, the three argument legs, that
words after the local id are ignored, the two help trees against the pin's text, and
the nil fake ID a stopped region still prints. The other nine are over the
`landConsole` recording — both report builders against the text the pin wrote, the
captured table rebuilt from the captured columns, cells, indent and spacing so that
the offsets every comparison reads are the pin's and not a re-implementation's, the
four name tables member by member, what each answers for a value the assembly does
not name, and the five boolean rows. The reset, the two queues, the sends and the
restart are witnessed in ferroan-scene, where the frame's own door is.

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
recording's parcel, and it is the one that drives the detail report through
production: `land show` serves the pin's summary table with a parcel under its
header, `land show 1` serves the pin's detail list less the eight rows Q656 owns and
with the Owner cell answered by Ferroan's fallback, `land show 99` serves the
recording's not-found, and the words after an id the region does hold are ignored the
way 2750 leaves them. Neither frame is a production one and the two differ on
purpose: the first holds no parcel map, which is its own witness for the refusal
above, and the second holds the parcel the pin was handed, under the recording's
region name and its region handle, so 2772's header and 2813's fake ID are the
recording's too. The second builds its frame before its runtime, because
`Pending::blocking_wait` refuses a thread that is driving asynchronous tasks, while
production's handler runs on the `spawn_blocking` thread the console dispatch puts it
on — the door the port waits through.

The fake ID is the one cell of the two reports Ferroan derives rather than reads,
and the one place the port answers a leg the pin does not have. The pin prints
`lo.FakeID`, a field `LandData`'s constructor assigns `UUID.Random()`
(`LandData.cs` 748) and `UpdateGeometryValues` (1203-1331) rewrites at 1292
from the parcel's own cells; Ferroan walks the region's parcel map with
`ParcelMap::parcel_fake_id`, which reproduces that walk, so a derivation can be
refused where a field read cannot. Four legs can refuse it — the region holds no
parcel map, the frame refuses the region handle, the region does not answer the
handle it was asked for, and the map holds no cell for the parcel's local id —
and each logs the reason and answers the nil id rather than dropping the row,
because the pin prints a `Fake ID` row in both reports and a report with a row
missing reads as a different parcel's. None of the four is reachable from a
region that is running, and `a_stopped_region_still_prints_the_nil_fake_id` is
the witness for the one a shutdown reaches: a stopped frame still holds its map,
`TerrainFrame::parcels` being a field read and no door, and refuses the handle
read with `TerrainError::Stopped`. [docs/found/Q703.md](../../../docs/found/Q703.md)
records the deviation.