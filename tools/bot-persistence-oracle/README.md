# Bot persistence oracle

Runs the pinned `BotPersistenceManager` — compiled from the pin as a single file,
the way [the npc oracle](../npc-oracle/README.md) compiles `NPCModule.cs` —
against the pin's own Nini, its own OpenMetaverse and a real SQLite engine, and
writes the evidence under `fixtures/bot-persistence` for Q632: the file the
manager creates and where it puts it, the schema it creates in that file, the
three capacity limits it enforces and in which order, the TTL arithmetic it runs,
and the eight error codes it answers with.

For every scenario it records what the pin decided. The configuration scenarios
read the nine resolved values back out of the private fields the reads at
`BotPersistenceManager.cs` 136–144 assign; the schema scenario dumps the created
file with `PRAGMA table_info` and `sqlite_master`; the cap, TTL, appearance and
removal scenarios drive the real `SetPersistent` (250–380), `RemovePersistent`
(385–422) and `TouchHeartbeat` (528–555) over the doubles so the pin writes and
deletes its own rows, and then read those rows back with a second connection. Nothing here reimplements the manager, and no
value the run draws at runtime is recorded as a literal — see
[the fixture README](../../fixtures/bot-persistence/README.md).

It is not part of `cargo xtask check`. Set `FERROAN_REF` to the absolute
reference root:

```sh
FERROAN_REF=/abs/path/to/reference-root cargo xtask bot-persistence-oracle verify
FERROAN_REF=/abs/path/to/reference-root cargo xtask bot-persistence-oracle generate
```

`generate` rewrites `fixtures/bot-persistence/store.txt` and its
`store-digest.txt`; `verify` regenerates the fixture into memory, compares it
byte for byte, names the first differing line, and then checks the digest. The
recording host had SDK 10.0.114 with `Microsoft.NETCore.App` 10.0.14 and 10.0.15
installed; the project's `runtimeconfig` asks for 10.0.0 and rolls forward, so no
`--fx-version` flag is needed and none of the verdicts depends on which patch
answered.

The run writes its database files next to the built assembly, in
`AppDomain.CurrentDomain.BaseDirectory`, and deletes each one before the next
scenario and after it. Point the build somewhere ignored — `xtask` uses
`-p:ArtifactsPath=.scratch/bot-persistence-oracle/artifacts` — and no database
file ever appears in the worktree.

## What is compiled, what is doubled and what comes from a package

`BotPersistenceOracle.csproj` has **no pin `ProjectReference`**, so the shared
depth-1 reference root builds it as it stands and Nerdbank.GitVersioning is never
involved. It compiles two files from the checkout in place:

- `Source/OpenSim.Region.OptionalModules/World/NPC/BotPersistenceManager.cs` —
  the whole row: the `BotPersistError` constants (33–43), `Initialize` (116–167),
  `InitializeDatabase` with the `CREATE TABLE` and the three `CREATE INDEX`
  statements (169–224), `SetPersistent` (250–380), `RemovePersistent` (385–422),
  `TouchHeartbeat` (528–555), `CheckRezRights` (571–591) and
  `CheckCapacityLimits` (599–647).
- `Source/OpenSim.Framework/EntityTransferContext.cs` — the context the pin
  constructs at 300 and hands to `AvatarAppearance.Pack`. Its only collaborator
  outside OpenMetaverse.StructuredData is `OpenSim.VersionInfo`, whose three
  `const string` members are Nerdbank.GitVersioning's `ThisAssembly` generated
  fields, so that one class is doubled and this file is the pin's.

Everything else is either a package or a double:

| What | Where it comes from |
| --- | --- |
| `nini-core` 0.9.2.16 | the package the pin's `Directory.Build.props` names; `IniConfigSource` parses every scenario's section text |
| `UtopiaSkye.OpenMetaverse` / `.Types` / `.StructuredData` 1.2.9 | `UUID`, `Vector3`, `Quaternion`, `ParcelFlags`, `DllmapConfigHelper.RegisterAssembly`, `OSDMap`, `OSD`, `OSDParser` |
| `System.Data.SQLite` 2.0.4 + `SQLite` 3.54.1 | the same two the pin's own `OpenSim.Region.OptionalModules.csproj` 39–41 references for this very file; a real database file on disk |
| `Microsoft.Extensions.Logging.Abstractions` 10.0.15 | `ILogger`, and the `LogInformation`/`LogWarning`/`LogError`/`LogDebug` extension methods the manager calls |
| nineteen world types | `Stubs.cs`, listed under "What the doubles stand in for" |

`ParcelFlags` deserves the note it gets everywhere else in this repository: it is
**not** defined under the pin's `Source/` — a `find`-and-`grep` over all 3574
`.cs` files of the Pin10 checkout for `enum ParcelFlags` returns nothing — it is
OpenMetaverse's, and `BotPersistenceManager.cs` 582 and 587 cast it. This tool
reads the two bits it needs out of the assembly instead of transcribing them, and
prints them on every run: `CreateObjects` 64 and `CreateGroupObjects` 67108864.

`DllmapConfigHelper.RegisterAssembly`, called at 171 before the connection opens,
is likewise not in the pin's `Source/`. A byte search of every assembly in the
NuGet cache finds the symbol in exactly one, `OpenMetaverse.dll` from
`UtopiaSkye.OpenMetaverse` 1.2.9, and the pinned file resolves it through its
`using OpenMetaverse;`: the `OpenMetaverse.StructuredData` namespace is never
imported, and the file fully qualifies `OpenMetaverse.StructuredData.OSDParser`
at 303 and 719 precisely because that namespace is not in scope. So the package's
real code runs here and nothing is doubled for it.

## What the doubles stand in for

`Stubs.cs` holds the world the pinned manager touches and nothing else. Each
entry carries only the member the pinned file names, at the pin's own shape and
namespace, with a note at the type about what it leaves out:

- `OpenSim.VersionInfo` — the two version floats `EntityTransferContext`'s
  constructor reads. Doubled because the pin's class needs a version generator.
- `OpenSim.Framework.LoggerProvider` and `CapturingLogger` — the ambient logger
  the manager's static field calls at 82. Every call is recorded as
  `"<level> <message>"`, which is how the three scenarios that assert on a log
  line tell the missing-section line (125) from "Disabled in config." (132) and
  how the appearance scenario reads the serialisation warning (307–308). No
  recorded message is ever printed: the initialization line at 159–160 carries
  the absolute database path, so the fixture takes booleans and counts derived
  from the messages, never the messages.
- `RegionInfo`, `EstateSettings` — `RegionID` for the per-region file name and
  every capacity query, `RegionName` for the log lines, `IsBanned` for the
  respawn validator.
- `AvatarAppearance` — `Pack(EntityTransferContext)` and `Unpack(OSDMap)`, the
  pin's own signatures (781, 939). The real pack walks twenty-odd appearance
  fields; the double writes one marker word the scenarios choose, which is what
  makes "the stored bytes are this bot's own look" a checkable claim.
- `LandData`, `ILandObject`, `ILandChannel`, `IClientAPI` — the four parcel
  members the rez-right check reads, the one parcel member the manager reads off
  the land object, the one `GetLandObject` overload it calls, and the one client
  member it reads. `StubLandChannel` answers with world-coordinate bands rather
  than the real 4 m grid, because the manager passes a position and reads back one
  `LandData`; a band can be made to cover nothing, which is the `NO_PERMISSION`
  return at 273.
- `Scene`, `ScenePresence`, `SceneObjectPart`, `StubClient` — the scene the
  manager queries, the presence whose position, rotation, look and names go into
  the row, and the two types it only null-tests.
- `INPCModule` — only `SetNPCAppearance`, the one member 1112 calls.
- `BotManager` — the five members the manager calls (263, 313, 1096, 1128, 1268).
  The real one is not compiled: Q631 records it in its own fixture against the
  real file, and compiling it would drag in the NPC module, the outfit store and
  the scene's rez path for members this row never reaches. 313 is `GetBotTags`,
  and Q638 gives the double a per-bot tag map for it to answer from, seeded by
  `SetTags` — which is **not** a pin member and no scenario calls through the
  manager's own doors: it is the harness putting a list into the double so the
  three Q638 scenarios record a `tags` column that is not SQL NULL. The double
  answers an empty list for a bot it has no entry for, so 314's `Count > 0` test
  still binds `null` in every other scenario, exactly as the pin's own empty
  `HashSet<string>` would.

## The scenarios

`fixtures/bot-persistence/store.txt` holds 24. The list below documents 20 of
them and stops at `appearance-data`; the four it does not cover — `cleanup-pass`,
`save-positions`, `list-clear` and `respawn-pass` — were added to the fixture by
an earlier item and this file was never updated for them, which is a gap Q638
records rather than repairs, since none of the four is a scenario this row's
bounds or columns touch. Q638 added the three it documents,
`row-columns-tagged`, `tags-json-escape` and `tags-cell-bound`, beside the
`row-columns` bullet because that is where the fixture holds them.

The six scenarios that hand the pin an ini — `section-missing`, `enabled-false`,
`enabled-key-missing`, `section-lower-miss`, `defaults` and `explicit-values` — each
also record `section_text`, the exact text they handed Nini, with newlines escaped
`\n` and tabs `\t` the way `schema-columns` escapes its index SQL. It is there so
the Rust side replays the input the pin actually saw instead of rebuilding one that
happens to agree with it.

- `error-codes` — the eight `BotPersistError` constants (33–43) read out of the
  compiled pin by reflection, not transcribed.
- `section-missing` — an ini with no `[BotPersistence]` section: the pin takes
  121–127, logs the missing-section line and creates no file.
- `enabled-false` — the section present with `Enabled = false`: the 129–134
  branch, and the log line says which of the two it was.
- `enabled-key-missing` — the section present and `Enabled` absent, so Nini's
  `GetBoolean("Enabled", false)` default decides; the log line is the same
  130–134 branch's, which is what separates it from `section-missing`.
- `section-lower-miss` — the section spelled `[botpersistence]`. Nini matches a
  section name exactly, as `fixtures/npc/config.txt`'s `section-lower-miss`
  records for `[NPC]`, so `Configs["BotPersistence"]` answers null and
  `Enabled = true` inside the lowercase section changes nothing.
- `defaults` — `Enabled = true` and nothing else: the nine resolved values read
  back out of the private fields, `journal_mode wal`, and the two relations about
  the created file's base name and directory.
- `explicit-values` — every key set to a distinct non-default value, which is
  what proves each of the nine reads at 136–144 is a read rather than a field the
  pin never assigns.
- `dotfile-database` — `DatabaseFile = .hidden`, a configured name that is
  entirely extension. `Path.GetExtension` has no dotfile case, so 149–150 answer
  an empty stem and `.hidden`, and the join at 151–152 writes
  `_<region id>.hidden`. The recorded `db_basename` is read off the file the pin
  created, so this scenario is the reference for the stem/extension split rather
  than a restatement of it; `Created()` therefore globs the configured extension
  and not a literal `.db`.
- `remove-persistent` — the pinned `RemovePersistent` (385–422), which nothing
  else here runs. It counts rows per bot rather than counting the table, because
  the DELETE is `WHERE bot_id = @id` (400–405) and a port that deleted by region,
  by parcel or by owner would answer OK and leave the wrong rows gone. It also
  records the order the pin tests in: permission at 389 before the set test at
  392–396, so a caller that does not own a *persistent* bot is answered
  `NOT_FOUND` with its row still there (`wrong_owner_code`, `wrong_owner_bot_rows`),
  which is the half of the `ALREADY`-before-permission gap `SetPersistent` has
  that this door does not leak.
- `row-columns` — every column of one row, dumped with `SELECT *` and read back
  through `IDataReader.GetName`, so the column list comes from the table the pin
  created and not from a list this file keeps in step with it. The insert at
  318–364 names 22 of the table's 23 columns and binds 21 parameters in a fixed
  order; the column it omits is `deactivation_reason`, and the one of the 22 it
  does not bind is `active`, which takes the SQL literal `1` at 336. `tags` and
  `custom_data` are bound rather than literal even though both usually carry
  `DBNull.Value` (355–357), so 22 named columns, 21 binds and one literal is the
  whole arithmetic. Nine of those binds read from the presence — the two names,
  the three position components and the four rotation components — and the two
  creator keys come from the method's arguments, so this scenario seats its bot at
  an explicit position under explicit names, all distinct and all exactly
  representable in a float, and records which column each landed in. The four
  columns the run draws are skipped and `columns_dumped` shows the skip.
- `row-columns-tagged` — Q638's, and the first scenario whose `tags` column is
  not SQL NULL. `row-columns` above records the column as NULL because the
  doubled `BotManager` left its tag map empty for every bot, so 313–316's
  `GetBotTags` answered an empty list and 314's `tags.Count > 0` test bound
  `null`; the double now seeds a three-tag list through `SetTags` for this one
  bot, and the scenario records `column_tags` — the text `System.Text.Json`'s
  `Serialize` wrote over a `List<string>` — and `column_custom_data`, still NULL,
  because 357 binds `DBNull.Value` for that column on every insert whether or not
  its neighbour carries text. The three tags are distinct, ordinary and in a
  deliberately non-alphabetical order, so the recorded text witnesses the order
  `HashSet<string>.ToList()` produced and not a sorted one.
- `tags-json-escape` — the same column over twelve tags chosen for what each one
  does to the encoder, recorded because Ferroan hand-rolls the serialisation
  rather than calling a JSON library and needs the pin's own bytes to check
  against. The escape set is the point: a tag carrying a double quote comes back
  as the six-character unicode escape and not as a backslash-quote; the `<` and
  `&` inside the third tag, the apostrophe and the plus come back as unicode
  escapes of their own code point; and the grave accent comes back as `\u0060`,
  the review's second finding and the one the first recording missed — U+0060 sits
  inside the printable-ASCII range an encoder walks literally and the pin escapes
  it all the same, so a tag reading `crew`, U+0060, `east` stores as the escape
  and not as the accent, the two texts decode to one tag, and the stored column is
  the only place they differ. The pin escapes `>` the same way although no seed
  carries it. The rest cover the backslash, a non-ASCII letter, the newline and
  tab short forms, a control byte and DEL, and a non-BMP character, which comes
  back as a surrogate pair and which the eleven before it do not settle.
  `tag_count` is recorded beside `column_tags` so a one-sided edit of either
  fails.
- `tags-cell-bound` — the review's first finding, and the one scenario here that
  records a width rather than a text. Two sub-runs of the real `SetPersistent`
  (250–380), each over 256 distinct printable ASCII tags whose first is 252 or 253
  bytes long and whose other 255 are exactly 253: the cell comes to 65,536 bytes at
  the bound and to 65,537 a byte above, and both runs answer `BotPersistError.OK`
  because 313–316 reads no cap. Only the two byte counts, the two tag counts and
  the two codes are recorded. `length(CAST(tags AS BLOB))` is what measures the
  cell, not `length(tags)`: the latter counts characters for a TEXT column, and
  while this scenario's tags are ASCII so the two agree here, the number has to be
  bytes for the bound it is compared against to be the bound
  `region.bot-persistent-cell-bytes` states. The cell's own text is not recorded —
  it is 64 KiB of `"bound-…"` tags and adds nothing the two widths do not — so
  `a_tag_cell_at_the_bound_writes_and_a_byte_above_refuses` rebuilds it and
  compares it against its own composition.
- `file-name-split` — the 149–150 split for the three names `dotfile-database` does
  not cover: `trailing.`, `a..b` and `..`. Each is the `Path.GetFileName` of the
  file that run created. The first two are names where Ferroan and the pin agree;
  `..` is one of [D251](../../docs/DECISIONS.md)'s three divergences, and its
  recorded base name is the pin's column. The scenario also replays 147–152 over
  all five awkward names through `PinPathParts`, which takes the directory off the
  combined path's last separator and the stem and extension off the configured
  string exactly as the pin does, and records nine keys beside the three basenames:
  a `<name>_dirname` for each of the three it runs (all `.`, the base directory
  itself) and a `<name>_filename` for `..`, plus a `<name>_dirname`/`<name>_filename`
  pair for each of the two it does not run — the empty value and `data/`. Those two
  are the reason the replay exists: an empty `DatabaseFile` resolves against the
  base directory and `data/` needs a directory SQLite will not create, so neither
  leaves a file to read and their columns come from the arithmetic alone. The three
  that do are what makes that arithmetic trustworthy: `Require` compares each
  replayed file name against the basename read off the file the pin really created,
  so a `PinPathParts` that drifted from the pin fails the generation rather than
  recording a wrong column.
- `connect-string` — which file the pin's `Data Source={dbPath}` (172) really
  opens for the characters a configured `DatabaseFile` can carry, and whether
  persistence stays on. Six names, each a sub-run of the real `Initialize` over
  its own ini: `bots?v2.db`, `50%2Ff.db`, `bots#v2.db` and `50%off.db`, which all
  create the literal file they name; `"bots;x.db"`, quoted so the `;` survives
  Nini's comment rule, which throws in the connection-string parse and leaves
  persistence off; and `bots;x.db` unquoted, which never reaches the path because
  Nini cuts the value at the `;`. Each carries eleven keys under its own label
  — `<label>_ini_text`, the text handed Nini; `<label>_section_text`, the whole
  section, escaped the way the six configuration scenarios escape theirs; and
  `<label>_configured`, the
  manager's own `m_databasePath`, cross-checked against what this file expected
  at generation time; `<label>_enabled` and `<label>_initialized`;
  `<label>_file_created`, a literal `File.Exists` over the path 147–152 builds and
  not `Rig.FileCreated`, whose glob would treat the `?` in a search pattern as a
  one-character wildcard; `<label>_basename`; `<label>_stray`, the base
  directory's entries the run added beyond that file and its `-wal`/`-shm` pair, so
  a name that decoded into a subdirectory shows up as a stray and not as nothing;
  and the three `log_*` columns, which say whether the pin's 159–160 or its
  162–166 catch line ran. Their text carries the region name and the absolute
  path, both runtime values, and is not recorded. This is the scenario
  [D254](../../docs/DECISIONS.md)'s fix is measured against, and the one that
  showed an ini value is not the name the manager gets: the unquoted `;` is cut by
  the parser on both sides, so the refusal belongs on the resolved path.
- `schema-columns` — the created file's real schema, dumped from SQLite. See
  "Two counts that differ from the brief" below.
- `caps-defaults` — the three boundary pairs at the field defaults 10/15/50, each
  cap reached on its own with distinct owners and parcels so no cap masks another,
  plus the order case where the region and owner caps stand at their limits at the
  same moment and the answer is `-5`. The rows each sub-run inserts are listed in
  the doc comment on `CapsDefaults` in `Program.cs`.
- `caps-configured` — the same three boundaries with each cap configured to 2, one
  cap per sub-run, which is what shows the enforcement reads the configuration
  rather than carrying the field initials.
- `ttl` — the 288–292 arithmetic: a zero or negative `ttlSeconds` falls back to
  `DefaultTTL`, a positive one is used as given, a `DefaultTTL` of 0 stores NULL,
  and the heartbeat re-derives the expiry from the default alone.
- `appearance-data` — the stored bytes are the bot's own packed look: valid
  UTF-8, parseable by the pin's own `OSDParser.DeserializeLLSDXml`, carrying that
  bot's marker and neither another bot's nor its owner's; and the two ways the
  pack produces nothing store SQL NULL, the throwing one logging a warning and
  leaving the call succeeding.

## Two counts that differ from the brief

The brief for this row asked for 22 columns and `index_count 3`. The real dump
says otherwise, and the fixture records what SQLite answered:

- **23 columns.** The `CREATE TABLE` at 187–216 declares `bot_id` plus five id
  columns, two name columns, three position and four rotation columns,
  `appearance_data`, `tags`, `custom_data`, `active`, `deactivation_reason`,
  `created_at`, `updated_at` and `expires_at`.
- **Four indexes**, not three. `sqlite_master` reports the three `CREATE INDEX`
  statements at 218–220 *plus* `sqlite_autoindex_persistent_bots_1`, the implicit
  unique index `bot_id TEXT PRIMARY KEY` at 188 makes, whose `sql` column is
  NULL. That index is not incidental: it is what lets the pin's
  `INSERT OR REPLACE` at 324 replace on the key. `index_count` is the four
  SQLite reports, and `explicit_index_count` 3 and `implicit_autoindex_count` 1
  split them so neither reading is lost.

Both counts were cross-checked outside this tool: the same DDL block, extracted
from the pinned file by an independent script and run through a different SQLite
build (python's, 3.54.1), gives the same 23 columns with the same types, nullability,
defaults and key flag, and the same four indexes.

The dump also shows that SQLite normalises both statements as it stores them:
`sqlite_master.sql` for the table reads `CREATE TABLE persistent_bots (...)` and
for the indexes `CREATE INDEX idx_pb_owner ON persistent_bots(owner_id)` — the
`IF NOT EXISTS` the pin writes at 186, 218–220 is not part of the stored text.

## What this recording does not exercise

The manager's respawn half is not run: `LoadPersistentBots` (903–1016),
`ValidateForRespawn` (1018–1046), `SpawnBot` (1069–1153), `UpdateBotIDInDb`
(1155–1175) and the three `System.Timers` timers (656–674) need a live region, a
respawn rate and an NPC module, and the row's evidence is the file, the schema and
the caps. With them go `EstateSettings.IsBanned`, `Scene.GetSceneObjectPart`,
`Scene.RequestModuleInterface`, `INPCModule.SetNPCAppearance`,
`BotManager.RespawnBot` and `BotManager.AddTagToBot` — declared in `Stubs.cs`
because the pinned file names them, never called. `RunCleanup` (778–853),
`SaveAllPositions` (684–764), `OnRegionShutdown` (862–893),
`GetPersistentData`/`SetPersistentData` (436–518) and
`ClearAllPersistentBots`/`ClearOwnerPersistentBots`/`ListActiveBots`/`OnBotRemoved`
are likewise not run.

Within `SetPersistent` itself, three returns are unreachable in these scenarios
and are recorded only as constants in `error-codes`: `ALREADY` at 258–259 (no
scenario persists the same bot twice), `NOT_FOUND` at 263–268 (every seeded bot
has an owner and a presence) and `NO_PERMISSION` at 271–277 (every parcel carries
`CreateObjects`, and the group branch at 580–584 needs a `GroupID` and an active
group neither the pin's caller nor this double supplies). The `tags` column is
SQL NULL in every row here, because the doubled `GetBotTags` answers an empty
list; `custom_data` is always NULL because 357 binds `DBNull.Value` unconditionally.
