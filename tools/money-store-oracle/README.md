# Money store oracle

Runs the pinned `MySQLMoneyManager` — compiled from the pin as single files,
with `IMoneyManager.cs`, `TransactionData.cs`, `LoggerProvider.cs` and
`DeferredLogger.cs` beside it — over a real MySQL, and is the C# half of
`cargo xtask money cross` (Q38a). The Rust half is
`crates/ferroan-money/src/mysql_tests.rs`, whose two gated tests write and read
one family of rows each. The two meet in `fixtures/money-store`: this oracle
reads the family the store wrote and compares it cell for cell, writes a family
of its own, and records what it wrote so the store can read it back.

It runs four legs.

**Leg 0 — what the pin's own constructor found.** `balances_rev` (assigned at
110) and `userinfo_rev` (145) are private fields of the manager, and each holds
the revision `Initialise` *found*, never the one it migrated to. They are not
reflected into and no field is reached that the pin does not reach: the two are
read the way the pin reads them, with `CheckTables`'s own query over
`INFORMATION_SCHEMA.TABLES` at 918–920 and `getTableVersionNum`'s own
`Rev.<n>` pattern at 293–305, and the four tables' comments are read with the
same query. This matters because the container is fresh and the Rust store
creates the tables: on that database the store's own two fields are 0, while the
pin's constructor — run against the same database, a moment later — finds
Rev.4 and Rev.3 and assigns 4 and 3. The divergence is not a defect in either
side; it is the two revision rules meeting, and it is why the two families
below do not carry the same `userinfo` cells.

**Leg 1 — the cross-read.** The row family the Rust store left is read through
the pin's own methods: `getBalance`, `FetchTransaction(UUID)`,
`FetchTransaction(string, int, int, uint, uint)`, `getTransactionNum` and
`fetchUserInfo`, and every cell is compared with
`fixtures/money-store/ferroan-rows.txt`. A difference is a failure and exits
non-zero, not a note.

**Leg 2 — what the pin writes.** `addUser`, `addUserInfo`, `addTransaction`,
`withdrawMoney`, `giveMoney`, `updateTransactionStatus`, `ValidateTransfer`,
`addTotalSale`, `setTotalSale`, `updateTotalSale` and `updateUserInfo` run over
the oracle's own family, and every row and every boolean the pin answered is
recorded to `fixtures/money-store/oracle-rows.txt`. The booleans are recorded as
one `verdict|method|subject|true|false` line each, after the rows and sorted with
them, because they are the pin's answers and not rows a read of the tables can
produce. Neither side compares them: this oracle's `verify` action and the
store's read leg both compare the four tables' rows and report how many
non-row lines they passed over, rather than comparing the verdicts against
nothing. They are recorded because a boolean the pin answered is evidence a
reader wants, and because a subject that is not stable across runs would make
the file differ every time — which is why no verdict's subject carries the
`totalsales.UUID` either.

**Leg 3 — the pin's holes, witnessed.** Nothing here is compared with a fixture.
Each observation is a measurement a Tranquillity bug entry is written from, and
each is printed so the gate log keeps it: (a) four concurrent `withdrawMoney` of
1000 from a balance of 2500, each on its own manager after its own `getBalance`
read, which is exactly the sequence `MoneyDBService.DoTransfer` 483–488 performs
and the reason the pin's own `Mutex` does not serialise it; (b) both System
branches; (c) `addTransaction` binding `-1` for `senderBalance` and
`receiverBalance`; (d) `FetchTransaction(UUID)` on an absent transaction
returning a default-filled object whose `Sender` is the empty string rather than
`null`; (e) `getBalance`'s three answers; (f) `updateUserInfo` writing only
`simip`, `pass`, `class` and `serverurl` and never `avatar` or `type`; (g)
`setTotalSale`'s `if (dbtm < tmstamp) tmstamp = dbtm;` at 1329 moving a
timestamp back; (h) the multi-table `UPDATE`'s assignment order, measured
with the two assignments in both orders rather than assumed — on the MySQL this
ran against every assignment is evaluated against the row as it was before the
statement, so the recorded `senderBalance` is the post-debit figure and the
unspecified order is latent in the pin's text and not exercised by it; and
(i) `transactions.status` being the four tables' only `tinyint(1)` column
(371), which the connector hands over as a `Boolean` while `TreatTinyAsBoolean`
is at its default — an option a whole-tree grep finds named nowhere in the
pin's `Source/` — so a stored 2 reads back through `FetchTransaction` as 1 and
a transaction the server marked failed looks pending: [TB424](../../docs/tranquillity-bugs/tb424-a-stored-failed-status-reads-back-as-pending.md).

Leg 3's rows live in a third id family and are deleted when the leg finishes.
That deletion is on the success path only and a probe that throws skips it:
what leaves nothing behind on a failure is `xtask/src/money.rs`, which removes
the container whether the chain passed or failed and whether a leg stopped it
early or not. Cleanup everywhere is a prefixed `DELETE` per table: no `DROP`,
no `TRUNCATE`, and no statement without a `WHERE` on one of the three owned
user prefixes or two owned transaction prefixes.

## The three id families

`38a00000-0000-4000-8000-` and `38b00000-0000-4000-8000-` are the Rust store's
(`FAMILY` and `TRANS_FAMILY` in `mysql_tests.rs`); `38c00000-0000-4000-8000-` and
`38d00000-0000-4000-8000-` are this oracle's recorded family
(`ORACLE_FAMILY`, `ORACLE_TRANS_FAMILY`); `38e00000-0000-4000-8000-` and
`38f00000-0000-4000-8000-` are leg 3's. No prefix is inside another in either
direction, and `mysql_tests.rs` asserts both halves of that, so a cleanup keyed
on one family cannot reach another's rows.

## What the recordings hold

Plain text, one file per side, `|`-separated, rows sorted by the whole line, and
a `NULL` cell would be the literal `\N` — though no cell in either file is
`NULL`: `addTransaction` 1352–1354 null-coalesces `ObjectUUID`, `ObjectName` and
`Description`, 1362–1377 binds all sixteen columns, and `totalsales.objectUUID`
is `NOT NULL`. Each file's header comment names who wrote it and why, names the
pin revision, states the column order of each of the four tables, and states the
two omissions:

- **`userinfo.pass` is omitted, and the omission is stated in the header.** That
  column holds a password hash. AGENTS.md section 4 keeps a credential out of
  Git and out of public logs, so no `SELECT` in this program reaches it, no
  printed cell can carry it, and the store's read leg reads the column through
  `MoneyStore::fetch_user_info` and leaves it unread here: the field comes back
  populated, and the read leg compares and prints nothing of it. The pin does
  not manage the same discipline: `Initialise` 78 puts the whole connection string,
  password included, into the exception it throws, and the outer `catch` at
  83–86 re-wraps it with `e.ToString()`. Every exception message this program
  prints goes through `Scrub` first, which is why the connection string never
  reaches a log line even from a failure.
- **`totalsales.UUID` is omitted, and the omission is stated in the header.**
  `addTotalSale` 1242 makes it with `UUID.Random()`, so neither side can predict
  it and a recording that carried it could never be compared.

The four column orders are `balances`: `user`, `balance`, `status`, `type`;
`transactions`: `UUID`, `sender`, `receiver`, `amount`, `senderBalance`,
`receiverBalance`, `objectUUID`, `objectName`, `regionHandle`, `regionUUID`,
`type`, `time`, `secure`, `status`, `commonName`, `description`; `totalsales`:
`user`, `objectUUID`, `type`, `TotalCount`, `TotalAmount`, `time`; `userinfo`:
`user`, `simip`, `avatar`, `type`, `class`, `serverurl`.

No row is ever read with `SELECT *`. Each table's column list is one array that
serves both the `SELECT` and the cell rendering, so the two cannot drift, and the
`totalsales` rows are read raw rather than through a pin method because no
`IMoneyManager` method reads them back.

## How to run it

`cargo xtask money cross` runs the whole chain and `cargo xtask money cross
--write` regenerates both recordings; that is the supported route, and it starts
and removes its own `mysql:8.4` containers, the cross-read's and a fresh one for
the store's gated tests.

By hand, the oracle takes one optional argument, `verify` (the default) or
`generate`, and two environment variables:

```sh
export FERROAN_REF=~/Git/reference          # the reference checkouts root
export FERROAN_MONEY_ADO='Server=127.0.0.1;Port=<port>;Database=<db>;User ID=<user>;Password=<pw>;SslMode=None;Pooling=false'
export FERROAN_MONEY_FIXTURE_DIR=<repo>/fixtures/money-store
dotnet build -c Release tools/money-store-oracle/MoneyStoreOracle.csproj
dotnet tools/money-store-oracle/bin/Release/net10.0/MoneyStoreOracle.dll verify
```

`cargo xtask money cross` builds the same project under
`.scratch/money-store-oracle/artifacts` instead, with `-p:FerroanRef` naming the
prepared clone it checked out, and runs the dll from there.

Anything else — a second argument, an argument that is neither action, an empty
`FERROAN_MONEY_ADO` or an empty `FERROAN_MONEY_FIXTURE_DIR` — prints the usage
line on stderr and exits 2. The connection string is never an argument and never
printed; it arrives in `FERROAN_MONEY_ADO` and is handed to the child in its
environment by the xtask.

### `FERROAN_REF`

The build resolves the reference root from `FerroanRef`, then `FERROAN_REF`,
then `$(HOME)/Git/reference`, then `$(USERPROFILE)/Git/reference`. The fallback
is `~/Git/reference`, and **a machine whose home directory is not the
maintainer's must set `FERROAN_REF`** to the absolute path of the folder that
holds `OpenSim-Tranquillity` — the *parent* folder, not the tree inside it. The
root is carried into the assembly as metadata and `Program.cs` binds it, then
reads the revision `docs/REFERENCES.md` records and refuses to run unless the
two agree; it prints the root it was given, so a build made from a copied output
with no metadata is refused rather than silently built against the wrong pin.

### The trade-off this project does not make

No pin `.csproj` is built. The five pin files are compiled as single
`<Compile Include>` items with three `PackageReference`s standing in for the
eight `ProjectReference`s the pin's own project reaches through
`Directory.Build.props`, so the reference checkout's depth does not matter and
Nerdbank.GitVersioning never runs. That is the opposite trade-off to the one
[tools/money-oracle/README.md](../money-oracle/README.md) documents: that oracle
builds the pin's `SampleMoneyModule` through a `ProjectReference`, which drags
in `Directory.Build.props`, which injects Nerdbank.GitVersioning, which stops a
shallow checkout with "Shallow clone lacks the objects required to calculate
version height" — so a full clone is required there and is not required here.

The cost of the route is that the pin's own build settings are not exercised:
a package version the pin's `Directory.Build.props` pins differently from the
three named here would compile and not be the pin's. The three are taken from
the pin's own files — MySqlConnector 2.6.2 from
`OpenSim.Data.MySQL.MoneyData.csproj` 9, UtopiaSkye.OpenMetaverse 1.2.9 from
`Directory.Build.props` 30, and Microsoft.Extensions.Logging.Abstractions from
what `LoggerProvider.cs` and `DeferredLogger.cs` need for the manager's static
logger at `MySQLMoneyManager.cs` 41 — and log4net 3.5.0 arrives transitively
through UtopiaSkye.OpenMetaverse, raising pre-existing NU1902 vulnerability
warnings that are not this project's to fix and are not hidden.

## The pin

Pin10, `OpenSim-Tranquillity` at
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`, the row of `docs/REFERENCES.md`
whose checkout cell is `` `OpenSim-Tranquillity` ``. `ReferencePins.Revision`
reads that row out of `docs/REFERENCES.md` at run time and the program prints
the revision it is running against; the four files it records behaviour from are
`MySQLMoneyManager.cs`, `IMoneyManager.cs`, `TransactionData.cs` and, for the
manager's static logger, `LoggerProvider.cs` with `DeferredLogger.cs`.

It is not part of `cargo xtask check`.
