# God parcel observations from Pin10

`observations.json` records what the pinned
`LandManagementModule.ClientOnParcelGodForceOwner`
(`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`
1729-1747) and `ClientOnParcelGodMark` (2392-2488 at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) store and answer for 24 inputs.
`tools/god-land-oracle` produces the file: a real `Scene` over a real
`RegionInfo`, the real `LandManagementModule` wired the way
`ServicesConnectorModule` wires it (`Initialise`, `AddRegion`, `RegionLoaded`),
the real `DefaultPermissionsModule` installed through the same two calls, real
`LandObject`s added through the module's own `AddLandObject`, and three
recording `IClientAPI` proxies that capture every packet the handlers send.
Nothing here reimplements a decision. The same file also carries a second group,
`landConsole`, which records the two `land show` report legs the same module's
`HandleShowCommand` (2737-2768) writes; [The land console recording](#the-land-console-recording)
below describes it.

Each record carries the input (`cases[].input`) and what the pin observed
(`cases[].observed`). The observed half is:

- `localId`, the id the call was asked for, and `parcels`, how many parcels the
  region held.
- `parcelExists`, whether `GetLandObject` found a parcel at that id afterwards.
  It is true for every case but the two unknown-parcel ones, because a parcel
  the handler refused still sits in the list.
- `written`, whether the handler stored. `UpdateLandObject` (252-275) replaces
  the land object's data with a copy, so a different reference is what says it
  ran; `parcelExists` alone cannot tell the two apart.
- `storedLocalId`, the id found, or -1.
- `claimDateMoved` and `dwellTimeMoved`, the two writes that carry the run's own
  clock (2437 and the `LastDwellTimeMS` field `LandData.Copy` drops), recorded
  as relations and never as values: a fixture that named either second would
  differ on every run.
- `alerts`, the text of every `SendAlertMessage`, in order.
- `sends`, every packet, in order: `overlay` entries carry the chunk's sequence
  and length and a SHA-256 of its bytes, `properties` entries carry the eight
  arguments `SendLandProperties` takes, and `alert` entries carry the text. The
  overlay is a digest and not the 1,024 bytes: their content is the overlay
  encoder's, which [parcel-overlay](../parcel-overlay/README.md) already pins
  byte for byte, and 64 chunks of hex would be more than half this file. The
  digest still tells the two parcel types apart and shows a regenerated fixture
  whose overlay moved.
- `before` and `after`, the whole `LandData` either side of the call, as
  `Record` wrote it. `claimDate` and `lastDwellTimeMs` are the two fields it
  leaves out, for the reason above.

`numbers` holds the six numbers behind the five constants the handlers
write, read off the package the pin binds rather than off a reading of it: the
two masks each also broken out bit by bit under the enum member's own name,
`LandData`'s own default flags — the same seven bits the mark writes — and
`LandingType.Direct`, `ParcelCategory.None` and `ParcelStatus.Leased`.
`console.commands` is what the real `AddRegion` registered through
`RegisterCommands` (181 into 2698-2716).

## The land console recording

`landConsole` is Q703's. The 24 cases above install a stand-in console, because
`RegisterCommands` (2700) faults on `MainConsole.Instance` being a null static;
this group replaces that stand-in with the pin's real
`CommandConsole("fixture> ")`, so `AddCommand` (290-292, 325-333),
`ProcessTreeLevel` (545-589), `RunCommand`'s parser and the argument array
`HandleShowCommand` reads are all the pin's, and it reads the report back off
`System.Console.Out`,
which is where `ConsoleBase.Output` (82-84) writes. 2767 is one `Output` call of
the whole `StringBuilder` and not one per row, so each recorded text is one
console line with the report's own newlines inside it.

The region is a real `RegionInfo` named `Fixture` at WorldLoc (1024, 2048), so
the handle is 4398046513152 and 2772's header and 2813's fake id are both the
recording's. One whole-region parcel goes in through the module's own
`AddLandObject`, and two stand-ins answer the two services a bare process has
none of: `IUserManagement.GetUserName`, which 2796 and 2827 read for the Owner
cell, and `IPrimCountModule.GetPrimCounts`, which the module dereferences with no
null test at 2844 and the six rows 2845-2850 read; the other two prim rows
(2842-2843) the land object computes off the region's own capacity and object
bonus, `LandObject.cs` 437's `GetParcelMaxPrimCount` and its neighbour
`GetSimulatorMaxPrimCount` (463). `land show`, `land show 1`,
`land show 99` and `land show not-a-number` are then typed through the console.

- `package` is the assembly `ParcelFlags` lives in, by its simple name and
  version — `OpenMetaverse` 1.2.0.0, which the `UtopiaSkye.OpenMetaverse` 1.2.9
  package reference delivers.
- `standIns` are the two answers above, and `parcel` is the parcel the two
  builders were handed: the whole `LandData` field by field, plus the fake id,
  the claim date, both AABB corners and the owner name the stand-in answered. Its
  name is 55 characters over the 40-wide `Parcel Name` column on purpose, so
  `GetFormatString`'s (105-123) no-truncate overflow is recorded and not assumed.
- `summary` is the table's own geometry and text: `header` (2772), `columns` as
  name-and-width pairs in `AddColumn` order, `indent`, `spacing`
  (`DefaultTableSpacing`, 43), `cells` — the seven values 2798-2799 passed to
  `AddRow` — and `text`, what the pin served.
- `detail` is `localId` and the 44-row `text` 2806-2878 served.
- `missing` and `badText` are the two argument legs: 2757-2760's
  `No parcel found with local ID 99` and 2750-2751's
  `ERROR: not-a-number is not a valid integer`, which carries the raw text and
  not a trimmed one.
- `enums` are the four OpenMetaverse name tables read off the assembly the pin
  binds, member and value each: `ParcelFlags` (32 members), `LandingType` (3),
  `ParcelStatus` (4) and `ParcelCategory` (15). `unnamed` is what each answers
  for a value the assembly does not name, which is where `Enum.ToString()`'s
  third leg shows: `ParcelFlags`' 2^24 is a gap between `LindenHome` 8388608 and
  `AllowGroupScripts` 33554432, so `1 | (1 << 24)` answers `16777217` and not the
  names of the bits beside it.

The group is the whole of what the region tests read. `cargo test -p
ferroan-region --lib land_console` runs the nine tests over it — both report
builders against the served text, the captured table rebuilt from the captured
columns, cells, indent and spacing so the offsets every comparison reads are the
pin's, the four name tables member by member, each unnamed leg, and the five
boolean rows — and `cargo test -p ferroan-region --test land_console_parcels`
drives both report legs through a live `ferroan_log::Guard` and an HTTP session,
comparing the served text with the recording byte for byte. No test decodes an
expectation of its own.

## Case design

- The two handlers' gates are inputs, so each recorded outcome tells one of them
  apart. The force owner's gate is `Permissions.IsGod` (1731): a stranger at
  level 0 is refused, the estate owner is refused until `region_owner_is_god`
  turns on the first rule of `IsAdministrator` (622-623), an estate manager is
  refused until `region_manager_is_god` turns on the second (625-626), and a
  grid god at 200 is admitted by the third (628-629). The three admissions and
  the two refusals are five cases, and the two refusals store nothing and send
  nothing.
- The permissions mode is two cases. `force-owner-under-bypass-admits-a-stranger`
  runs the refused stranger above again under `serverside_object_permissions = false`,
  which is what sets `m_bypassPermissions` (158): `IsGridAdministrator` (640-643) then
  returns `m_bypassPermissionsValue` before any rule, and that value is true from the
  field initializer (81-82) and only the console changes it (483-485), so 1731 admits a
  non-nil stranger and 1741 moves the parcel. `mark-under-bypass-is-still-denied` is its
  twin on the mark: 2398 reads `sp.IsGod`, the `GodController`'s flag, which the
  constructor fills from the mode keys it reads itself (`GodController.cs` 74-126) and
  which the permissions module's bypass does not touch, so the same section still denies
  it the misspelled alert.
- The mark's four presence gates (2394-2397) are one case each — no presence, a
  child agent, an NPC — and all three are silent. `sp.IsGod` (2398-2402) is the
  case that gets the misspelled alert, and the alert text is the pin's own
  string, misspelling included.
- The config gate (2417-2430) is six cases: neither id configured, no
  `[LandManagement]` section at all (which is what the shipped region ships,
  `fixtures/config/region-shipped/resolved.txt` 286-288), a configured owner
  with no account, a configured group with no record, no groups module (the
  null-manager half of 2420), and a zero configured owner. Every one of the six
  answers the ini alert and stores nothing. `mark-with-a-zero-configured-owner`
  pairs with `mark-through-the-configured-owner`, which differs in nothing but
  the key being set and the account existing.
- The three passing marks place the ownership branch (2466-2480): through the
  configured owner alone, through the configured group alone, and through both,
  where the owner branch wins the ownership and the group branch still sets the
  group id. `mark-through-the-configured-group` is the one case that ends
  group-owned, so it is the one that answers the overlay's `IsGroupMember`
  question (1479) and records the owned-by-group byte; every other case records
  the owned-by-other byte over a parcel nobody owns.
- The parcel lookup (1737-1738, 2405-2415) is one case per handler, both asking
  for local id 99. The mark's returns before the config gate, so that case gets
  no ini alert — a god with neither id configured is told nothing.
- The force owner's four writes are observable, and the pair that places them is
  `force-owner-clears-group-sale-and-directory` — a group-owned parcel carrying
  all four bits, an owner, an auth buyer, a sale price, a pass pair, a clean
  time, both obscure bits, media and a ban entry — against
  `force-owner-on-a-quiet-parcel`, which starts with none of the four bits set
  and an empty group, so a port that wrote them on instead of clearing them
  stores a different mask in one case and not the other.
  `force-owner-to-zero` sends a zero owner and stores it, because 1741 has no
  nil test.
- The three passing marks seed every field the reset writes, so a write the port
  drops changes a recorded field: a sale price, a pass price and hours, a dwell,
  a ban entry and an access entry, `SeeAVs` off, both obscure bits on, media of
  a stored type and size, a stored snapshot id and auth buyer, a stored
  description and name, a clean time, and `EditedFlags` — `LandData`'s own seven
  plus the four sale and directory bits plus terraform, damage and local sound.
  The seven outside the reset's mask are the point: over a parcel that already
  holds them the flag write at 2440-2444 stores what is already there, and a port
  that dropped the write would record the same number. An earlier draft seeded
  `BaseFlags` on `mark-with-both-owner-and-group` and so recorded nothing about
  that write.
- `groupMember` answers the one membership question the overlay asks. The
  groups service is not wired into this oracle, so the case carries it as a
  single bit rather than as a membership row.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask god-land generate
FERROAN_REF=<the reference checkouts root> cargo xtask god-land verify
```

`verify` rebuilds the observations and compares the file byte for byte. The
build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the
shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with
"Shallow clone lacks the objects required to calculate version height"
(`docs/found/Q341.md` records the repair). The revision in the file must be the
Pin10 row of `docs/REFERENCES.md`.

The scene tests replay the file: `cargo test -p ferroan-scene parcels::god`
runs `the_force_owner_stores_what_the_pin_stores` and
`the_god_mark_stores_what_the_pin_stores` over every case, comparing the stored
parcel field by field, the two alert strings and the five numbers, and
`the_fixture_records_the_pin_s_numbers` checks the masks bit by bit. The frame's
gates and sends, and the circuit's two packets, have their own tests
(`frame::tests::a_god_force_owner_clears_the_group_and_sends_to_the_pin_s_way`
and its five neighbours, `circuit_tests::the_god_parcel_packets_forward`).
