# User account oracle

A .NET 10 console program that runs the pinned `UserAccountService` over the
pinned `XInventoryService` and `AvatarService` on SQLite and records what
creating one account leaves in the three stores. `cargo xtask useraccount
service-generate` writes `fixtures/useraccount/service.json`;
`cargo xtask useraccount service-verify` builds it again, runs the pin again and
requires the same file. The program is a C# exception in
[D13](../../docs/DECISIONS.md): it has to run Tranquillity's own types. Nothing
from that checkout is copied into this repository.

It needs the .NET SDK and the pin checkout at [REFERENCES.md](../../docs/REFERENCES.md).
Build products go under `.scratch/useraccount-oracle/`, not into the reference
checkout. It starts no server, binds no port and does not run the live harness:
the shipped grid ini reaches the account service in process and names its two
plugins and the appearance flag under `[UserAccountService]`
(`xtask/src/grid.rs` 638-647), so the suite calls `CreateUser` directly, which
is what Robust does.

`FERROAN_USERACCOUNT_SQLITE_DIR` names the directory holding the three committed
schema fixtures — `UserAccount.db`, `XInventoryStore.db` and `Avatar.db` — and
the program refuses without them. Each store gets its own copy because
`SQLiteGenericTableHandler<T>` keeps one static connection per closed generic
instantiation (`SQLiteGenericTableHandler.cs` 50-51), so the account, avatar,
folder and item stores are four connections. The shipped ini gives all of them
one file (`[DatabaseService] ConnectionString`, `xtask/src/grid.rs` 452 and
774-776), which works because SQLite allows several connections to one file; one
file per store here keeps a case's rows out of another's reads without changing
what any store sees. Those static connections live for the life of the process
and the program does not close them — they are the pin's, and reaching into them
would change what is under test — so a run's three copies are deleted best
effort on the way out, and a platform that refuses to unlink an open file leaves
one behind named on stderr rather than silently.

## What it records

Twelve cases, each a fresh set of principals this file chooses, over one run of
one process. Every case names the three plugins the constructor also reads and
no ini key is set for them, so `m_GridService`, `m_AuthenticationService` and
`m_GridUserService` are null and the home-region branch takes its `else` at
`UserAccountService.cs` 821.

| case | `CreateDefaultAvatarEntries` | inventory | avatar | model | what it pins |
| --- | --- | --- | --- | --- | --- |
| `default-entries-on` | true | ini plugin | ini plugin | — | the whole path: 22 folders, 6 wearables, 6 links, 10 appearance rows |
| `default-entries-off` | false | ini plugin | ini plugin | — | the folders only, and no appearance rows |
| `duplicate-user` | true | ini plugin | ini plugin | — | two calls, the same name: the second answers null and adds nothing |
| `inventory-answers-false` | true | answers false | ini plugin | — | the warning, then the unguarded appearance block |
| `inventory-throws` | true | raises | ini plugin | — | the exception escapes with the account row stored |
| `no-inventory-service` | true | no plugin | ini plugin | — | the account and nothing else |
| `no-avatar-service` | true | ini plugin | no plugin | — | the items and links, and no appearance rows |
| `model-one-word` | true | ini plugin | ini plugin | `OneWord` | the two-part model name refused, falling back to the defaults |
| `model-not-found` | true | ini plugin | ini plugin | `Nobody Here` | the model lookup refused, falling back to the defaults |
| `model-no-appearance` | true | ini plugin | ini plugin | `Bo Plain` | a model with no appearance rows of her own |
| `model-established` | true | ini plugin | ini plugin | `Ada Entries` | the copy path: six items and six links copied into the new account |
| `model-dressed` | true | ini plugin | ini plugin | `Ada Entries` | the two legs that resolve differently: a link wearable at slot 6 and an attached link at point 6 |

The last five run after `default-entries-on` and `default-entries-off`, which
are the accounts they name as models.

The twelfth case seeds its model before it runs, because no `CreateUser` path
puts an attachment or a link wearable into an appearance. `Dress` adds four items
to her Clothing folder through the pin's own `AddItem`, sets slot 6 to a wearable
that is a link and point 6 to an attachment that is one, and writes the
appearance through `SetAppearance`. The record it seeds from goes onto the case as
`seed`, and `crates/ferroan-services/tests/useraccount_service.rs` applies it from
that record rather than from a second description of it, so a column the two sides
disagree about shows up as a differing row rather than as a second account of the
same item.

Each case carries its attempts (principal, name, e-mail, model), each attempt's
outcome and log lines, and the four tables after the case: the `UserAccounts`
row for that name, the `inventoryfolders` and `inventoryitems` rows for the case's
principals, and the `Avatars` rows for them. A top-level `services_god` block
carries the GRID SERVICES row and the count either side of the run, because the
constructor's root-instance block (86-110) creates it once per process and every
later instance skips it.

## The four the pin does not guard

- **An inventory service that answers false still reaches the appearance block.**
  `CreateUser` logs the warning at 832-833 and then runs
  `if (m_CreateDefaultAvatarEntries)` at 841 *outside* the success test, so
  `CreateDefaultAppearanceEntries` runs against a principal with no folders:
  `GetFolderForType` answers null at 860 (BodyPart) and 862 (CurrentOutfit), and
  the first dereference, `eyes.Folder = bodyPartsFolder.ID;` at 870, raises
  `NullReferenceException`. `CreateUser` has no catch, so it escapes to the
  caller with the account row already stored at 791. The case records both
  `[XINVENTORY]` warnings, the account service's own, the exception type and
  message, and the one account row with no folders, items or appearance rows.
- **An inventory service that raises does the same, earlier.** The exception is
  the pin's own SQLite driver's, raised by a connection string naming a path that
  cannot be a database; `AssertTheUnopenablePathThrows` refuses to start unless
  that path really does raise, so the case cannot quietly record a success. A
  second unreachable inventory store cannot be built in the same process, because
  the static connection above binds one file per store type.
- **A model with no appearance rows of her own does not take the
  "does not have an established appearance" branch.** `GetAppearance` never
  answers null — `AvatarService.GetAvatar` (68-89) builds an `AvatarData` with
  `AvatarType` 1 and an empty map when there are no rows — and
  `ToAvatarAppearance` fills the six default wearables from
  `AvatarWearable.defaultWearables` (238-253). So `EstablishAppearance` reaches
  `CopyWearablesAndAttachments` with the six `DEFAULT_*_ITEM` ids, finds no item
  behind each, logs `Error transferring <item> to folder <folder>` six times at
  1137 and still calls `SetAppearance`, which writes four rows and no wearable.
  The branch at 1010-1016 is unreachable for a model whose rows are simply absent.
- **A duplicate name is refused before the account is stored.** The lookup at
  772 is `GetUserAccount(UUID.Zero, firstName, lastName)`, so the scope the
  caller passed is not what it compares, and the second call answers null with
  one `Error` line and leaves the first account's 22 folders, 12 items and 10
  appearance rows untouched.

## Canonicalisation

`CreateUserInventory` gives every folder a `UUID.Random()` id, and
`CreateDefaultAppearanceEntries` and `CreateCurrentOutfitLink` give every item
and every link one too (864 and 1203), so none of those ids survives a re-run.
Folders record as `generated-NN` under the rule `tools/inventory-oracle` states
and `crates/ferroan-services/tests/inventory_service.rs` mirrors: the numbers
are assigned by sorting the generated folder rows by `(folderName, type, agentID)`
ordinal, a tie throws rather than guesses, and parent references are remapped
through the same map. Items take the same shape under an `item-` prefix, because
the inventory suite's items all carry ids that file chooses and this recording's
do not; the sort key is `(inventoryName, assetType, flags, avatarID, creatorID)`,
which tells a wearable apart from the link pointing at it — they share a name and
a flag and differ in `assetType` — tells the same name apart across cases through
the owner, and tells apart the two rows `model-dressed` makes of one attached
link: the attachment leg resolves no link, so the copy of it and the current
outfit link made for it carry all four of those the same and differ only in who
made the row. An item's `parentFolderID` goes through the folder map and a
link's `assetID` through the item map, so the two tables' placeholders stay
connected: the `Default Shape` item and the link whose `assetID` is it carry the
same `item-NN`.

The maps cover the whole run and not one case, because a case's log lines name
ids another case created — the model case's transfer lines carry the model
account's own generated item ids. An id neither map holds throws rather than
passing a random uuid through, which is what keeps the file reproducible.

Two columns are wall clocks and record as `{"clock": "clock", "digits": N,
"after_run_start": true}`: the account's `Created` (`Util.UnixTimeSinceEpoch()`,
`IUserAccountService.cs` 70 and 81) and the item's `creationDate`, which
`AddItem` stamps. The digit count and the run-start comparison are what tell a
wrong value from a right one — a zero, an empty cell or a millisecond scale
fails one or both — because the seconds themselves differ between runs and
between two items written across a second boundary.

Every dump statement carries an explicit `order by` — `folderID` and
`inventoryID` for the two inventory tables, `PrincipalID` for the account and
`PrincipalID, Name, Value` for the appearance rows. A query with none answers in
whatever order SQLite's scan returns, and this fixture is byte-compared, so an
order nothing promises would be an order the file cannot carry. Folders and
items are then put in canonical id order by their canonical `folderID` and
`inventoryID`: a generated folder's raw id is random, so the dump's raw sort and
the file's canonical sort are different orders, and the second is the one a
reader sees.

## Bounds

The rows come from the three files this program created, so no bound here is on
outside input; each is a bound on what one run may accumulate before it refuses
instead of growing. `MaxDumpRows` is 4096 per dump statement (a fresh principal
gets 22 folders, 12 items and 10 appearance rows, and the largest case,
`model-dressed`, dumps 22, 16 and 12), `MaxLoggedLines` is 4096 per attempt (the
heaviest case writes 22), `MaxAttempts` is 32, and `MaxFixtureBytes` is 16 MiB,
which bounds the one value that does arrive from outside the process, the fixture
`verify` reads, before the read.

```sh
cargo xtask useraccount service-generate
cargo xtask useraccount service-verify
```
