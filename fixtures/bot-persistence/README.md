# Bot persistence

The output of [tools/bot-persistence-oracle](../../tools/bot-persistence-oracle/README.md)
on Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: what Q632 compares
against — the file the pinned `BotPersistenceManager` creates and where it puts
it, the schema it creates in that file, the three capacity limits it enforces and
in which order, the TTL arithmetic it runs, the eight error codes it answers with,
and — since Q638 — the text 313–316 writes into the `tags` column. The stack is
.NET 10 (no patch recorded, see below), Nini 0.9.2.16,
OpenMetaverse 1.2.9 and System.Data.SQLite 2.0.4 over the native SQLite 3.54.1
engine; the first lines of `store.txt` record the pin, those packages, the two pin
files compiled in, the doubles and the pinned methods the run drove.

`store.txt` holds one block per scenario, each a list of `key value` lines in the
format `fixtures/npc` uses. Twenty-four scenarios, in this order: `error-codes`,
`section-missing`, `enabled-false`, `enabled-key-missing`, `section-lower-miss`,
`defaults`, `explicit-values`, `dotfile-database`, `remove-persistent`,
`row-columns`, `row-columns-tagged`, `tags-json-escape`, `tags-cell-bound`,
`file-name-split`, `connect-string`, `schema-columns`, `caps-defaults`,
`caps-configured`, `ttl`, `appearance-data`, `cleanup-pass`, `save-positions`,
`list-clear` and `respawn-pass`. Q638 added `row-columns-tagged`,
`tags-json-escape` and `tags-cell-bound`, the only three whose `tags` column is
not SQL NULL; the last four were added to the fixture by an earlier item and the
tool's README documents neither group, which
[tools/bot-persistence-oracle/README.md](../../tools/bot-persistence-oracle/README.md)
records as a gap rather than a claim.

**Every value the run draws at runtime is recorded as a relation, never as a
literal.** The born instants behind `created_at`, `updated_at` and `expires_at`
are inputs no scenario controls, so `ttl` records that a zero-seconds expiry is
its creation plus the default TTL and that a stored timestamp parses back and
re-formats identically, and never the timestamp. The database path is
`AppDomain.CurrentDomain.BaseDirectory` plus whatever `DatabaseFile` resolves
against, so `defaults`, `explicit-values` and `dotfile-database` record the
created file's *base* name — `botpersistence_00000632-0000-4000-8000-000000a00001.db`,
`custom_00000632-0000-4000-8000-000000a00001.db` and
`_00000632-0000-4000-8000-000000a00001.hidden` — and their directory only as
`db_dir_matches_resolved true`; `file-name-split` records the base names of its own
three and `connect-string` the base names of its six the same way, and neither
records a directory line for them. The `*_dirname` keys further
down that scenario are a different thing: the directory the pin's own arithmetic
*computed* for each name, recorded rather than read off disk, and two of them belong
to names that create no file at all. The region id in all of them is a fixed
literal this tool chooses. Every UUID in the run is likewise a fixed
literal, so no scenario draws one.

## What each scenario proves

`error-codes` reads the eight `BotPersistError` constants (33–43) out of the
compiled pin by reflection: `ok 0`, `not_found -1`, `no_permission -2`,
`parcel_cap -3`, `owner_cap -4`, `region_cap -5`, `disabled -6`, `already -7`.

The four configuration scenarios separate the two disabled branches by their log
line, because `IsEnabled()` alone answers false for both. `section-missing` (an
ini with no `[BotPersistence]` section at all) and `section-lower-miss` (the
section spelled `[botpersistence]`, which Nini does not match — the same exact-case
behaviour `fixtures/npc/config.txt`'s `section-lower-miss` records for `[NPC]`)
each record `log_is_missing_section true` and `log_is_disabled_in_config false`:
the pin took 121–127. `enabled-false` and `enabled-key-missing` record the
opposite pair — the section was found, `GetBoolean("Enabled", false)` at 129
answered false, and the pin took 130–134 — the second of the two with `Enabled`
absent from the section entirely, so the recorded pair is what distinguishes "Nini
found no section" from "Nini found a section whose `Enabled` defaulted false". All
four record `enabled false` and `file_created false`: neither branch reaches the
database.

Those four, plus `defaults` and `explicit-values`, also record `section_text`: the
exact ini text the run handed Nini, with newlines escaped as `\n` and tabs as `\t`
by the same escaping `schema-columns` uses for its index SQL. It is there so the
Rust side reads the input the pin actually saw instead of rebuilding one that
happens to agree — the four "off" scenarios and the two resolved-value scenarios in
`crates/ferroan-region/src/config.rs` all take their section from this key.

`defaults` and `explicit-values` read the nine resolved values back out of the
private fields the reads at 136–144 assign. The nine are the same keys in both,
and the second sets every one to a distinct non-default value — `MaxPerParcel = 3`
against a field initial of 10, `DefaultTTL = 600` against 604800, `DatabaseFile =
custom.db` against `botpersistence.db` — so a field the pin never assigned could
not produce them. `defaults` also records `journal_mode wal`, the mode the
`PRAGMA journal_mode=WAL` at 179 left in the file.

`dotfile-database` is the reference for the 149–150 stem and extension split.
`DatabaseFile = .hidden` is a name that is entirely extension, and
`Path.GetExtension` scans back to the last `.` with no dotfile case, so
`GetFileNameWithoutExtension` answers the empty string and `GetExtension` answers
`.hidden`; the join at 151–152 then writes `_00000632-0000-4000-8000-000000a00001.hidden`
and the pin opens it. The recorded `db_basename` is `Path.GetFileName` of the file
that run created on disk, not a re-derivation, so a port that read the leading dot
as part of the name would find no such file and fail `file_created`.
`file-name-split` below records the other three awkward names the split has to get
right.

The pin's side of the split is recorded, not measured by a probe:
`file-name-split` replays 147–152 for every awkward name and cross-checks the
replay at generation time against the three files the pinned `Initialize` really
creates, so a helper that drifted fails there before any test sees it. The replay
answers three names where the pin and Ferroan build *different* paths — `..`, an
empty value and `data/` — because the pin reads the name parts off the configured
string (149–150) while Ferroan reads them off Rust's `Path` decomposition of the
combined path. Each has a committed pin-side column, as `<name>_dirname` relative
to the base directory (`.` for the base itself) and `<name>_filename`, and
`three_configured_names_build_a_different_file_than_the_pin` holds both columns
and asserts the two disagree. All three come from the replay rather than from
disk; `data/` could not come from disk, because the pin would put its file inside
a directory SQLite will not create. [D251](../../docs/DECISIONS.md) keeps the
decision and [docs/found/Q632.md](../../docs/found/Q632.md) the measurement,
including the empty-value case's pin column, which read `/opt/_REGION` until a
discarded probe's measurement was replaced by this one on 14 December.

`remove-persistent` is the only scenario that runs the pinned `RemovePersistent`
(385–422), and it counts rows *per bot* rather than counting the table: three bots
go in under two owners, bot 1 is removed, and `removed_bot_rows` is 0 while
`other_bot_rows` is still 1. That pair is what the DELETE's `WHERE bot_id = @id`
(400–405) buys, and a port that deleted by region, by parcel or by owner would
answer `remove_code 0` and pass a test that counted the table alone. The rest of
the block is the door's own order and its three refusals: `repeat_remove_code` is
-1 because 392–396 finds the key already out of the set, `disabled_code` is -6
because 387–388 answers before any table is touched, and `wrong_owner_code` is -1
with `wrong_owner_bot_rows` still 1 because permission at 389 runs *before* the
set test — so a caller that does not own a persistent bot learns nothing about the
region's persistent set. That last pair is the half of `SetPersistent`'s
`ALREADY`-before-permission gap this door does not leak, and it is recorded for
Q550 rather than compared: Ferroan's `remove_persistent` takes no owner, because
the pin's permission test reads the scene through `BotManager.CheckPermission`.

`row-columns` dumps every column of one row with `SELECT *`, so the column list
comes from the table the pin created rather than from a list kept in step with it,
and `columns_dumped` names the nineteen that are not the run's four drawn
timestamps and appearance. The insert at 318–364 names 22 of the table's 23
columns and binds 21 parameters in a fixed order; the column it omits is
`deactivation_reason`, and the one of the 22 it does not bind is `active`, which
takes the SQL literal `1` at 336. `tags` and `custom_data` are bound rather than
literal even though both usually carry `DBNull.Value` (355–357) — a bound NULL
still spends a placeholder and still needs its `AddWithValue` — so 22 named
columns, 21 binds and one literal is the whole arithmetic, and the SQL text
carries no `?` at all: the pin binds by name. Nine of those binds come from the presence — the two names, the
three position components and the four rotation components — and the two creator
keys come from the method's arguments, so this scenario's bot sits at an explicit
position under explicit names, every value
distinct from every other and every one exactly representable in a float. That is
what makes the comparison a transposition test rather than a count: `the_row_columns_match_the_persistence_oracle`
writes the same values and asserts each column holds the one the pin held, and
swapping `.bind(write.creator_script)` with `.bind(write.creator_object)` or
`.bind(write.position.x)` with `.bind(write.rotation.x)` each turn it red on the
one column that moved.

`row-columns-tagged`, `tags-json-escape` and `tags-cell-bound` are Q638's, and
they are the only three scenarios in the file whose `tags` column carries text.
313–316 reads `m_botManager.GetBotTags(botID)` and serialises the list when it is
non-empty, so the column is SQL NULL exactly when the bot holds no tags — which is
what every scenario above recorded, the doubled `BotManager` having no tag map to
answer from. The three below seed one list each; `column_custom_data` is recorded
beside `column_tags` in the first of them alone, to hold the other half of
355–357 — `custom_data` is bound `DBNull.Value` on every insert, tagged or not, so
a row whose `tags` is text still has a NULL neighbour. The column therefore appears
three times in the file and not once per tagged scenario: `row-columns` NULL,
`row-columns-tagged` NULL and the `schema-columns` type dump, and never inside
`tags-json-escape`, which records `tag_count` and `column_tags` alone, or inside
`tags-cell-bound`, which records a width and not a text.

`row-columns-tagged`'s three tags are distinct, ordinary and deliberately not in
alphabetical order, so the recorded text witnesses the order
`HashSet<string>.ToList()` produced — the order tags were added, a removal moving
the last entry into the freed slot — and not a sorted one. That is the order
Ferroan's `tags` cell has to reproduce, and the reason its container is not a
`BTreeSet`.

`tags-json-escape`'s twelve tags are chosen for what each does to the encoder, and
they are recorded because Ferroan hand-rolls the serialisation instead of calling a
JSON library: a Rust encoder's default output differs from `System.Text.Json` on
net10.0 at the quote, which the pin writes as the six-character unicode escape and
not as a backslash-quote, at the `<` and `&` inside the third tag, the apostrophe
and the plus, which it escapes as unicode escapes and a Rust encoder leaves
literal, and at the grave accent, which is the review's second finding and the one
the first recording missed: U+0060 sits inside the printable-ASCII range an encoder
walks literally and the pin escapes it all the same, so a tag reading `crew`,
U+0060, `east` stores as the escape and not as the accent. The two texts decode to
one tag and the stored column is the only place they differ, which is why the byte
is recorded and not only the round trip. The remaining tags cover the backslash, a
non-ASCII letter, the newline and tab short forms, a control byte and DEL — a
control byte below 0x20 other than the five short forms is the only case left and
DEL is not one — and a non-BMP character, which comes back as a surrogate pair and
which the eleven before it do not settle. `tag_count` is recorded beside
`column_tags` in both scenarios so that editing one list and not the other fails
on the count.

`tags-cell-bound` is the review's first finding and the one scenario in the file
that records a width rather than a text. It seeds 256 distinct printable ASCII
tags — the first 252 bytes long and the other 255 exactly 253 — persists the bot
through the pin's own `SetPersistent`, and records what the cell came to in bytes:
65,536, which is the bound `docs/limits/region.bot-persistent-cell-bytes.md`
states. It then repeats the run with the first tag one byte longer, which comes to
65,537. `at_bound_code` and `one_above_code` carry the pin's own return, `BotPersistError.OK`
for both, because 313–316 reads no cap and the pin stores both rows; they are
recorded so the Rust test can tell "the pin stored this" from a width that happens
to agree. The cell's text is not recorded, being 64 KiB of `"bound-…"` tags, and
the test rebuilds it and compares against its own composition instead. What the
two numbers witness is the encoder's charge: Ferroan charged six bytes for every
UTF-16 unit rather than the piece each unit becomes, so over an all-ASCII list it
stopped refusing as soon as 65,531 bytes were in the buffer — five short of the
65,536 the pin stores — and left a bot unpersisted that the pin persists.

`the_tags_column_matches_the_persistence_oracle` writes both lists through
`set_persistent` and asserts each `tags` cell equals the recorded text
character for character, and `a_tag_list_wider_than_the_cell_bound_refuses_the_write`
holds the bound Ferroan puts on the column the pin writes uncapped.
`a_tag_cell_at_the_bound_writes_and_a_byte_above_refuses` reads the two recorded
widths and drives the write at both: the 65,536-byte cell stored and read back
whole, the 65,537-byte one refused with `NotFound` and no row left behind, and the
refusal reported under `region.bot-persistent-cell-bytes`.

`file-name-split` is the 149–150 stem and extension split for the three names
`dotfile-database` does not cover, each read off the file that run created:
`trailing.` gives `trailing_<region id>` with no extension, `a..b` gives
`a._<region id>.b`, and `..` gives `._<region id>`. The first two are names where
Ferroan and the pin agree, so `the_last_dot_wins_and_a_leading_one_is_an_extension`
compares them directly; the third is one of [D251](../../docs/DECISIONS.md)'s three
divergences, so `three_configured_names_build_a_different_file_than_the_pin`
asserts that the two sides *disagree* about it. The scenario carries nine more keys
beside those three basenames: a `<name>_dirname` for each of the three names it
creates (all `.` — the pin builds its file inside its own base directory for every
one), a `<name>_filename` for `..`, and a full `<name>_dirname`/`<name>_filename`
pair for each of the two that create nothing, the empty value and `data/`. The
three `Require` calls at the end of `FileNameSplit` check each replayed file name
against the basename read off the file the pinned `Initialize` actually created, so
the arithmetic and the disk cannot drift apart without the generation failing.

`connect-string` is what the pin's `Data Source={dbPath}` (172) does to the
characters a configured `DatabaseFile` can carry, measured through the compiled
pin's own `Initialize` and not through a probe of the engine. Six names, each a
sub-run over its own ini, and each carrying eleven keys under its own label —
`<label>_section_text` among them, the whole section handed Nini, escaped the
way the six configuration scenarios escape theirs, so a consumer replays the
input the pin saw instead of rebuilding one that happens to agree with it.
The four
that read literally — `bots?v2.db`, `50%2Ff.db`, `bots#v2.db` and `50%off.db` —
each record `file_created true`, `stray 0` and the pin's 159–160 initialised line,
so the base name is one the pin really opened and nothing else appeared beside it;
a `50%2Ff.db` that decoded would have created a `50` directory and shown up as a
stray. `"bots;x.db"` records the opposite on all four: `enabled`, `initialized` and
`file_created` false, `stray 0`, and `log_is_initialize_failure true` with
`log_is_initialized false` — the catch at 162–166 ran, which is the pin's own
answer and not an inference from fields that could agree by accident.

The sixth is the one a hand-built connection string cannot show. Unquoted
`bots;x.db` records `configured bots`: Nini cuts the value at the `;` as a comment,
so the manager never sees the `;`, and the pin opens `bots_<region id>` — with no
extension, `Path.GetExtension("bots")` answering the empty string — with
persistence on. An ini value is therefore not the name the manager gets, and the
refusal [D254](../../docs/DECISIONS.md)'s fix adds belongs on the resolved path
and not on the configured text. `<label>_ini_text` carries the text each sub-run
handed Nini and `<label>_configured` carries the `m_databasePath` the manager read
back, with `ConnectString` requiring the two to agree on the expected name at
generation time.

`schema-columns` dumps the created file from SQLite itself rather than from the
`CREATE TABLE` text at 186–221: one `column_<name> <type> <notnull>
<dflt_or_none> <pk>` line per column in `PRAGMA table_info` order, with the
literal `none` where a column has no default, then `table_name`, `column_count`,
`index_count`, one `index_<name>` line per index holding its `sqlite_master.sql`
with newlines escaped as `\n` and tabs as `\t`, `journal_mode`, and `table_sql`.

Two counts here differ from the number this row was briefed with, and the
fixture records what SQLite answered. The table has **23 columns**, not 22. And
`sqlite_master` reports **four indexes** for it, not three: the three `CREATE
INDEX` statements at 218–220 plus `sqlite_autoindex_persistent_bots_1`, the
implicit unique index `bot_id TEXT PRIMARY KEY` at 188 makes, whose `sql` column
is NULL and whose line therefore reads `none`. That fourth index is not
incidental — it is what lets the pin's `INSERT OR REPLACE` at 324 replace on the
key — so `index_count` is the four SQLite reports and
`explicit_index_count 3` with `implicit_autoindex_count 1` split them, keeping
both readings. The dump also shows SQLite normalising both statements as it
stores them: the `IF NOT EXISTS` the pin writes at 186 and 218–220 is not part of
the stored text.

The full schema the pin creates, as `table_sql` and the three `index_` lines
record it:

```sql
CREATE TABLE persistent_bots (
    bot_id          TEXT PRIMARY KEY,
    owner_id        TEXT NOT NULL,
    creator_script  TEXT NOT NULL,
    creator_object  TEXT NOT NULL,
    region_id       TEXT NOT NULL,
    parcel_id       TEXT NOT NULL,

    bot_first_name  TEXT NOT NULL,
    bot_last_name   TEXT NOT NULL,

    position_x      REAL NOT NULL,
    position_y      REAL NOT NULL,
    position_z      REAL NOT NULL,
    rotation_x      REAL NOT NULL DEFAULT 0,
    rotation_y      REAL NOT NULL DEFAULT 0,
    rotation_z      REAL NOT NULL DEFAULT 0,
    rotation_w      REAL NOT NULL DEFAULT 1,

    appearance_data BLOB,

    tags            TEXT,
    custom_data     TEXT,

    active          INTEGER NOT NULL DEFAULT 1,
    deactivation_reason TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    expires_at      TEXT
)
```

with `CREATE INDEX idx_pb_owner ON persistent_bots(owner_id)`,
`CREATE INDEX idx_pb_parcel ON persistent_bots(parcel_id, active)`,
`CREATE INDEX idx_pb_region ON persistent_bots(region_id, active)` and the
implicit unique index on `bot_id`.

`caps-defaults` drives the real `SetPersistent` at the field defaults 10/15/50 and
records the three boundary pairs and the order. Each pair is an admission made
with one fewer active row than the cap and a refusal made with the cap reached,
which is what the pin's `>=` tests at 611, 624 and 636 mean: the parcel cap
admits at 9 existing rows and refuses the call made with 10 (`-3`), the owner cap
at 14 and 15 (`-4`), the region cap at 49 and 50 (`-5`). Each cap is reached on
its own — the parcel sub-run gives owner 1 one parcel and eleven bots, the owner
sub-run gives owner 2 two parcels and sixteen bots, the region sub-run gives
fifty-one bots fifty-one owners and fifty-one parcels — so no cap can be what
answered for another. The four sub-runs' rows are listed in the doc comment on
`CapsDefaults` in `Program.cs`.

The order case is the one that separates 606–638 from any other order. Owner 9
takes fifteen bots over two parcels, thirty-five further bots with thirty-five
distinct owners and parcels bring the region to fifty, and a fifty-first bot owned
by owner 9 is then persisted: `order_region_rows 50` and `order_owner_rows 15`
record that both caps stand at their limits when that call runs, and
`order_code -5` with `order_is_region_cap true` and `order_is_owner_cap false`
records that the region test answered. An owner-first order would have answered
`-4`, and a parcel-first order `-3` had the parcel been at its limit too.

`caps-configured` repeats the three boundaries with each cap configured to 2, one
cap per sub-run and the other two left at their defaults — with all three at 2 the
region test fires first and the other two boundaries could not be observed at all.
`configured_values_read_back true` records that each sub-run's reflection read
returned exactly the configured value for its own cap and the field default for
the other two, which is what shows the enforcement reads the configuration rather
than carrying 10/15/50.

`ttl` records the 288–292 arithmetic as relations: a `ttlSeconds` of 0 and of -5
each store an expiry exactly `DefaultTTL` seconds past the row's own `created_at`
(the two comparisons are in ticks, not seconds, so they are exact), a
`ttlSeconds` of 120 stores one exactly 120 seconds past, and with `DefaultTTL = 0`
and `ttlSeconds` 0 the `expires_at` column is SQL NULL. `timestamp_format_round_trips
true` records that `created_at`, `updated_at` and `expires_at` each hold the
round-trip `"o"` format the pin writes at 358–361 — the text parses back and
re-formats identically — without recording a timestamp. The four heartbeat lines
cover `TouchHeartbeat` (528–555): it rewrites the expiry, sets it to the touch
instant plus `DefaultTTL` rather than plus the TTL the original call was given,
and moves `updated_at`; with `DefaultTTL = 0` it leaves the expiry NULL. The
heartbeat relations are bounded rather than exact, and that is the pin's doing,
not the harness's: `TouchHeartbeat` draws `DateTime.UtcNow` twice, once for the
expiry at 536 and once for `updated_at` at 543, so its two stored columns are not
exactly one TTL apart. `SetPersistent` draws `now` once at 288 and derives both
columns from that single value, which is why every other TTL relation here can be
exact. `same_row_keeps_created_and_updated true` is the nullity half of the
zero-TTL case rather than a repeat of it: that row holds both NOT NULL timestamp
columns while its expiry is NULL, so the INSERT ran and stored the row and only
the expiry is absent.

`appearance-data` records that `appearance_data` is the bot's own look. Bot 1's
stored bytes are non-null, decode as strict UTF-8, parse with the pin's own
`OSDParser.DeserializeLLSDXml` into an `OSDMap`, and carry the marker word put in
*that* bot's appearance — and carry neither the marker of the other bot persisted
in the same run nor the marker of the owner, who is seated in the scene under its
own id with its own look and is never persisted. The two ways the pack produces
nothing both store SQL NULL: a presence whose `Appearance` is null never enters
the block at 296, and a `Pack` that throws is caught at 305–309, logs one warning
(`throwing_pack_warning_count 1`) and still answers `0`, so a look that will not
serialize costs the row its appearance and not the persistence.

## Reproducibility

`store-digest.txt` is the lowercase hex SHA-256 of `store.txt`'s text plus its
trailing newline, the same convention `fixtures/npc` uses. The fixture records no
runtime line on purpose: no Nini read, no field assignment, no schema dump, no
capacity COUNT and no TTL difference consults a runtime table, so a .NET 10 patch
change alters no byte and `verify` stays green across one. The run is reproducible
at this revision: two fresh generations, both from the oracle as this round leaves
it, wrote
`505d3e67605a699c72e0575a8d1d1e6caa5705c2073a67ec95f771c6b0ed1343` into
`store-digest.txt` and reproduced `store.txt` byte for byte, which is also the
SHA-256 of `store.txt` itself — the file already ends in the newline the
convention adds — and `cargo xtask bot-persistence-oracle verify`
re-measured all twenty-four scenarios against the pin after both and matched. The
digests an earlier revision of this paragraph reported are not claims about this
one and are not carried over: `c8f758a3…` was the same sixteen scenarios
before `file-name-split` gained its nine path keys and the six ini scenarios gained
`section_text`, `2a682762…` was the twelve-scenario fixture, and `dae56d43…`
was the sixteen after them. This paragraph was not carried through the moves since
— seventeen scenarios, then twenty-one, then twenty-three at `cde2d062…`, and
this round's twenty-four — so by the time it was read again it described a
fixture the file had outgrown three revisions before. That staleness is what this
revision corrects and nothing about what the run produces changed with it. The one
relation that could in principle be timing-sensitive,
`heartbeat_advances_updated_at`, is byte-identical in both generations above, which
is stronger than holding true.

The database files the run creates are deleted before the next scenario and after
it, and the build output goes to `.scratch`, so no database file is ever left in
the worktree.
