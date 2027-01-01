# Scripted objects a live run installs

One folder per set. A set is the data a live grid run installs before the
servers start: the objects, where they stand, who owns them, and the scripts
they carry. `cargo xtask live run <scenario> grid --scripted <set>` names the
set, and the harness installs it for the home region and writes each script
into the asset service that region really uses.

Nothing here is a capture. Every file is hand-written from the reference at
**Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`**, which is read-only, and
every number that came from the pin is cited to the file and line that carries
it.

## What a set carries

Every registered scenario takes a set, `login` included. It used to be refused:
the witness logged both harness accounts in before each leg ran, that scenario's
comparison counts logins, and its capture check would read the witness's own
logins as the scenario's, so the harness refused the combination by name. The
witness now logs in as the chat account alone and ahead of every leg's scenario,
which leaves that check and the exactly-`login_circuits` owner circuit
count `avatars_capture::prove_owner_appearance` makes
(`avatars_capture.rs` 397-402) reading the scenario's own logins alone, and
leaves the owner's stored position — which the pin moves on every arrival and
every logout (`ActivityDetector.cs` 90-91 and 120-122 at Pin10) — standing
where the scenario's own login expects it rather than at the witness's feet.
[docs/found/Q895.md](../../docs/found/Q895.md) records both runs.

`set.json` is the whole of a set's data:

| field | meaning |
| --- | --- |
| `objects[].id` | the prim's `prims.UUID`, fixed so a run is reproducible |
| `objects[].name` | `prims.Name` |
| `objects[].position` | `[x, y, z]` metres, the part's **local** position in the home region, and where the witness walks when its line has not arrived ([The witness](#the-witness)) |
| `objects[].size` | `[x, y, z]` metres, `primshapes.ScaleX/Y/Z` |
| `objects[].owner` | `estate`, `chat`, or a UUID; `prims.OwnerID`, `CreatorID` and `LastOwnerID`, with `RezzerID` stored NULL — `buildPrim` reads it behind a NULL test at `SQLiteSimulationData.cs` 1762 at Pin10, so the pin takes its documented branch rather than a value this installer would have to invent |
| `objects[].physics` | `ObjectFlags` bit `0x1` (`PrimFlags.Physics`) |
| `objects[].temporary` | `ObjectFlags` bit `0x20000000` (`PrimFlags.TemporaryOnRez`) |
| `objects[].scripts[].name` | the `primitems.name` of the script entry |
| `objects[].scripts[].source` | the LSL file beside `set.json`, read as UTF-8; a bare file name, never a path |
| `objects[].scripts[].item` | the `primitems.itemID`, fixed |
| `objects[].scripts[].asset` | the `primitems.assetID` and the asset store's `assets.UUID`, fixed |
| `objects[].scripts[].witness` | the fixed line the script says from `state_entry` |

The two flag bits are the ones the store column carries: `SQLiteSimulationData.cs`
1757 at Pin10 casts `ObjectFlags` to `PrimFlags` when it reads a row back, and
`crates/ferroan-scene/src/xml.rs` 1128 and 1157 carry the same two values in the
table Ferroan names those bits with.

`temporary` writes `TemporaryOnRez`, the bit at 0x20000000, and not the row below
it, `Temporary` at 0x40000000: the pin reads `TemporaryOnRez` for
`SceneObjectGroup.IsTemporary` (`SceneObjectGroup.cs` 526), for the
`CleanTempObjects` sweep (`Scene.cs` 6022) and for a script's own
`PRIM_TEMP_ON_REZ` (`LSL_Api.cs` 12153), while `Temporary` is read in one place
only, `SimulationDataService.StoreObject` 75, which skips *saving* an object
carrying either bit. A set that asked for `temporary` therefore used to install
an object every reader called permanent.

It still installs one that is due for deletion the moment it loads, and no set
committed here asks for it. The store carries no expiry column, `m_expires` is
set only by `SceneObjectPart.ResetExpire()` (2153-2156, a 600 s life) which
`AddFlag` (2165-2166) and `FromXml` (2589-2590) call, and the DB load path calls
neither — it assigns `Flags` through the property setter at 1605-1614, which does
not touch the expiry — so `Expires` is still `DateTime.MinValue` when the sweep
tests `grp.RootPart.Expires <= now` and deletes the group. A run that witnesses a
temporary object is a run inside that window, and both servers do the same
deletion, so it is not a comparison the two arms disagree about.

`estate` is `live::ESTATE_OWNER` and `chat` is `live::CHAT_USER`, both from
`xtask/src/live.rs` 25-27. The committed sets name the estate owner, because
that is the owner a fresh region's own parcel carries and therefore the one
`SceneObjectPartInventory.CreateScriptInstance` admits without a parcel flag:
`PermissionsModule.cs` 1836-1873 at Pin10 returns true when `part.OwnerID ==
ldata.OwnerID`, and again through `GenericEstatePermission(part.OwnerID)`. The
test account is the other named owner; a set that gives an object to it depends
on the parcel's `AllowOtherScripts` flag instead, which a region that created
its own land has not been shown to set.

A source's name is the one field that is also a path, so it is checked twice:
it must end in `.lsl` and carry no separator, and the join to this folder is
then resolved and required to land inside it, so a link placed in a set folder
cannot pull a source from outside. Every field is bounded before it is written
and each refusal names its bound and what it saw; the five ids are the
`live.scripted-*` files under `docs/limits/`.

## How the harness installs it

`xtask/src/scripted_objects.rs` writes the set into the store the run already
gave the region's working directory as `OpenSim.db`, and the ladder in
`xtask/src/grid.rs` decides which store that is: a scenario with its own fixture
leaves that copy, a Ferroan region with no fixture of its own carries
`fixtures/regionstore/objects.db` copied by `install_seeded_region_store`
(`grid.rs` 4901-4914), and a C# region whose scenario installs none has no file
yet — the pin creates the schema on its first start — so `install_scripted_store`
hands it the schema-only `fixtures/db/sqlite/RegionStore.db` (`grid.rs`
4931-4951, the copy at 4934), the same file `prepare_neighbour_landing` already
hands a C# neighbour. Each object goes in under `live::REGION_UUID`,
`6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01`
— the live home region, not the `11111111-1111-1111-1111-111111111111` the
committed fixture's own prims belong to, which is why those prims never appear
in a live run (`docs/found/Q830.md` 31). No committed fixture is written.

The prim and shape rows take every other column from one realistic root part,
`65000000-0000-4000-8000-000000000007` in `fixtures/prim-updates/scene.db`,
the same template `fixtures/prim-probes/physical.sql` and
`fixtures/seeded-sit/sit.sql` copy from. The two stores carry the same schema —
105 `prims` columns, 30 `primshapes`, 20 `primitems`, `RegionStore` migration
48 in both — which `scripted_objects.rs`'s own test asserts rather than assumes.
`PositionX/Y/Z` is `SceneObjectPart.OffsetPosition`, zero for a root part, and
`GroupPositionX/Y/Z` is its local position
(`SQLiteSimulationData.cs` 1769-1777 and 2240-2245 at Pin10).

A script is a `primitems` row with `invType` 10 and `assetType` 10, both
`InventoryType.LSL` and `AssetType.LSLText`
(`fixtures/region-start/start.txt` records 10 from the pin, and the enum member
is `AssetType.LSLText`, not `LSLScript`), whose `assetID` names a row the asset
service can serve.

## How the asset is served

The script's bytes go into the asset store the run's region really reads from:
`<root>/assets.db` when the run serves assets from `ferroan-robust`
(`--rust assets`), and `<root>/robust.db.assets` otherwise, where C# Robust
hosts the service from its own SQLite store (`xtask/src/grid.rs` 486 and
519-526). The row is the pin's own SQLite shape,
`OpenSim.Data.SQLite/Resources/AssetStore.migrations` squashed at `:VERSION 6`:
`UUID`, `Name`, `Description`, `Type`, `Local`, `Temporary`, `asset_flags`,
`CreatorID`, `Data`, written `Type` 10 as an integer, `Local` and `Temporary`
as 0, `asset_flags` 0 and `Data` as the LSL text's bytes — the same nine columns
and the same binding order as `SQLiteAssetData.cs` 49 and 178-186 at Pin10, and
the same shape `Scene.Inventory.cs` 2695-2701 writes when a viewer rez a script.
No checksum is stored (`SQLiteAssetData.cs` 285-286 leaves `SHA1` empty), so the
bytes are the payload verbatim.

The run refuses, naming the store path and the asset id, when a row it wrote
does not read back as the row it meant to write. That is the check that catches
a set whose asset the region cannot be served. Before it writes anything it also
refuses an asset id the served store already holds, the same promise the region
store makes for a prim id, so a set cannot replace a row another fixture put
there; today's ordering cannot reach that clash, because every run clears the
grid root and both stores start from the schema-only committed fixture.

Every asset id here is one no asset set claims, so the pin's `AssetService`
constructor (`AssetService.cs` 74-81), which re-stores an asset set's own entry
when its bytes differ, never touches these rows.

## The witness

Every script says the fixed line its set names from `state_entry`. A bot that
logs in after the region started would otherwise miss it, because the region
runs its stored scripts at start (`Scene.Inventory.cs` 64-84, called from
`OpenSimBase.cs` 533) and no agent is in the region yet, so each script also
lists on channel 0 and says the same line again when it hears
`ferroan scripted ask`. The plate says its line from `changed` as well, which
Q873's split point (a) asks for so a reset is witnessed too.

`ferroan_bot::scripted_objects::witness` is the bot's one function: it logs the
chat account in, sends the ask, waits until every script of the set has said its
line and names the ones that did not. What it waits for is a **pair** — the
line and the UUID of the object that owes it — because `ChatModule.cs` 246 at
Pin10 sends an object's chat with the object's own `prims.UUID` as its sender,
and a waiter that matched text alone would take a line from any sender as a
start. In a copy of the plate set where the plate says both objects' lines and
the falling script has a syntax error, the pin logs the compilation failure for
item `89500002-0000-4000-8000-000000000102` and a text-only waiter still
reported `all 2 witness lines heard` and exited 0; the pair leaves the falling
object's line missing. A set's witness line is still refused if it *is* the ask,
now as a check on the data rather than as the guard: the ask comes from the
witness's own avatar and can never carry an object's UUID. An object that is
visible but whose script never started is a failure of the set-up, and the run
reports it as such rather than as a result.

The pair is also what makes a set **reachable**, because the pin bounds chat by
distance and the format above accepts a position anywhere in the region.
`[Chat] say_distance` is 20 m (`WorldCommModule.cs` 103, read at 115, squared at
125, applied to the ask at 737) and `ChatModule.cs` 47 carries the same default
for the reply, applied at 445-453; both bounds are three-dimensional,
`Vector3.DistanceSquared`. An object standing further than that from where the
region puts the avatar would never hear the ask, so the review of 28 December
2026 moved the `trivial` object from `[128,132,26.5]` to `[24,24,26.5]` and the C#
run turned from a pass into `1 of the 1 scripted witness lines never arrived` —
a failure of the set-up that was only a long way off. The witness walks instead
of reporting it: a local teleport for each object whose line has not arrived and
which stands farther than `SAY_RANGE - SLACK` from where the avatar is — one
already inside that range is asked again where it stands, with no teleport at
all — the ask again on landing, and the avatar walked back to where the region
put it before it logs out, because `ActivityDetector.OnConnectionClose` 100-124
at Pin10 stores the position an agent had when its connection closed and a
following `enter(…, "last")` begins there. Every walk is bounded — 10 s for the
login's own arrival, 10 s for the first ask, 15 s for one teleport, 8 s for one
object's answer and 15 s for the walk back — and each visit ends when the object
it walked to has answered and not when the whole set has, so every outstanding
object gets a visit of its own however far apart the others stand. The total is
`ARRIVAL + FIRST + N × (LAND + VISIT) + LAND` for N distinct objects: 58 s for
`trivial`, 127 s for `corners`, and 771 s at the 32 objects
`live.scripted-objects` allows. A teleport that lands more than 5 m horizontally
off its target is reported as a walk that failed and not as a script that did not
start, since an ask from across the region is out of range whatever the script
does.

## The sets

- `trivial/` — one object, one script, one line. The smallest set that proves
  the mechanism: a prim installed, its script started, the line heard.
- `collision-plate/` — the plate and the falling object of Q873's split, points
  (a) and (e). The plate says `ferroan collision SCRIPT_START 1` and every
  collision event with its detect data; the falling object says
  `ferroan collision SCRIPT_START 2` and the three land events. The line format
  is the one `tools/bot/src/collision_live.rs` 14-19 and 121-134 of Q873's
  branch reads, and the field set is the one the pin's own recording carries,
  `fixtures/script-oracle/touchcollision.txt` at Pin10.
- `corners/` — four copies of the trivial script at the four corners formed by x
  and y 24 and 224, all at z = 26.5, each with its own ids and its own line. It
  is the set the review of 29 December 2026 used to show that one ask cannot
  reach a set whose members stand 200 m apart: no corner hears the ask from
  another, so the witness has to walk to all four, and a witness that shares one
  deadline across the whole set hears three of them and reports the fourth's
  script as never started. Reversing the manifest order made a different corner
  the missing one, which is why
  `every_outstanding_corner_gets_its_own_visit_in_either_manifest_order` holds
  both orders and no live run is the only witness either way. The bot's corners
  tests walk `ferroan_bot::scripted_objects::CORNERS`, a public const holding
  these same four ids, positions and lines, because the bot crate carries no
  JSON dependency to read this file with; `the_committed_sets_load_and_their_scripts_agree_with_them`
  in `xtask/src/scripted_objects.rs` parses the fixture and holds that const
  against it, so neither half can drift from the set the tree commits while the
  tests are green. The same test asserts that the set names it loads and the
  folders this directory commits are the same, which is what keeps
  `corners/` from being renamed out from under that check.
- `local-teleport/` — one object whose script calls `osLocalTeleportAgent` on the
  avatar that spoke to it, once per leg: at a point inside the free east parcel of
  `fixtures/regionstore/ban-neighbour.sql` and once deep inside the banned west
  one. Q893's two rows, `script-teleport-narrow` and `script-teleport-refuse`,
  install it beside a ban seed and ask it twice. The answer line the script says
  after the call is the witness that the call ran and not a report of its
  outcome, because `ScenePresence.LocalTeleport` discards the sentence
  `TestLandRestrictions` hands it (`ScenePresence.cs` 1940 at Pin10), so a
  refusal and a narrowing are silent alike and the script has nothing to say
  about either. Its position, the two targets, the four lines and the flags are
  read out of this folder by the scenario's own tests in `tools/bot` and not
  restated there, so a fixture that moved the object or a target reddens in that
  crate and not on the grid, where the driver's range gate would meet it.

The later way to put a script into an object is the viewer's own messages: the
bot rez a prim and `RezScript` it, which needs a handler Ferroan does not have
yet — the pin's door is `Scene.Inventory.cs` 2575 at Pin10, with the
agent-inventory half at 2594, and no door in this tree decodes it. That is not
built here; the store install above is what the three later items the manager's
brief of 28 December 2026 names — temporary objects, a scripted local teleport
and the viewer's script control — waited for. One of the three took it, and
`local-teleport/` above is that one: Q893's two rows install it beside a ban
seed and ask its script twice. Temporary objects turned out to need no script,
the flag Q892 measures being the viewer's own `ObjectFlagUpdate`, and the
viewer's script control still waits on the handler named above.