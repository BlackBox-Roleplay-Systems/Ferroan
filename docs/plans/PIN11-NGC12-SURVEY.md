# What changes for Ferroan when the pin moves to NGC 1.2

Survey of the 1.2 release candidate, written for the maintainer's decision of 29 December 2026: the pin moves from Pin10 to NGC 1.2 when 1.2 is final. This survey runs first. It moves no pin, changes no Ferroan code, no fixture and no row of another item, and it decides nothing: every choice that is the maintainer's is in [Open questions](#open-questions) at the end, each with a recommendation.

The form follows [PIN9-AUDIT.md](PIN9-AUDIT.md). The pins are the ones [REFERENCES.md](../REFERENCES.md) records. Pin10 is OpenSim-NGC/OpenSim-Tranquillity `develop` `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (2026-12-03, the merge of PR #566). The candidate is the tag `v1.2-rc`, `165ddc5032a4c83e1762c7461fba08734d19d11f` (2026-12-24, the merge of PR #852).

Both were read from a clone of OpenSim-NGC/OpenSim-Tranquillity made inside this worktree's `.scratch/buildtree` with `--filter=blob:none`. The read-only reference checkout at `~/Git/reference/OpenSim-Tranquillity` was not written, not fetched and not checked out; it was used only to confirm that its HEAD is Pin10. **Every C# line number in this document is at `v1.2-rc`. Every Ferroan line number is on `origin/main`.** Where I did not look, the text says **not checked**. A claim I read rather than ran says "read"; a claim I ran says "measured".

## Range

Measured on 31 December 2026 in that clone.

| Question | Command | Answer |
| --- | --- | --- |
| Is the candidate a descendant of Pin10? | `git merge-base 7dbaf74dd6 v1.2-rc` | `7dbaf74dd6` — yes, Pin10 is the merge base |
| Commits in the range | `git rev-list --count 7dbaf74dd6..v1.2-rc` | 380 |
| …of them not merges | `git rev-list --count --no-merges 7dbaf74dd6..v1.2-rc` | 217 |
| …of them merges | `git rev-list --count --merges 7dbaf74dd6..v1.2-rc` | 163 |
| Tree difference | `git diff --shortstat 7dbaf74dd6 v1.2-rc` | 522 files changed, 31,797 insertions(+), 3,572 deletions(-) |
| Paths touched, by status | `git diff --name-status 7dbaf74dd6 v1.2-rc` | 153 added, 361 modified, 6 renamed, 2 deleted |

### The range is not "1.2 against Pin10"

The brief for this survey describes the range as Pin10 against the 1.2 candidate. That is true of the two revisions and misleading about their history, and the difference changes what the move buys. Measured:

| Question | Command | Answer |
| --- | --- | --- |
| Where do the candidate and `develop` part? | `git merge-base v1.2-rc origin/develop` | `36048f092f` (2026-12-11, "Fix references for CVE in EF Core classes") |
| Commits the candidate has and `develop` does not | `git rev-list --count origin/develop..v1.2-rc` | 44 (26 of them not merges) |
| Commits `develop` has and the candidate does not | `git rev-list --count v1.2-rc..origin/develop` | 203 (127 not merges, 76 merges) |
| Commits `develop` has over Pin10 | `git rev-list --count 7dbaf74dd6..origin/develop` | 539 |

So of the candidate's 380 commits over Pin10, **336 are also on `develop`** and only **44 are the release line's own**. `release/v1.2` was cut on 2026-11-23 (`c533fbe977` "Set version to 1.2 for release", which Pin10 on `develop` does not contain), absorbed `develop` repeatedly — `0068ca96ee` "Reverse merge develop into v1.2 for v1.2-rc1", 2026-12-08 — and was merged back into `develop` on 2026-12-10 and 2026-12-11, which is where the two lines part. `develop`'s tip read here is `d9871a6a26` (2026-12-30), the tip this clone held on 30 December; **not checked** whether `develop` has moved since.

Two consequences the maintainer should see before reading the rest:

1. **Most of the 380 commits are `develop` work the pin has not taken yet**, not 1.2 work. PRs #581 to #654 and #666 (2026-12-06 to 2026-12-07) are on both lines. The release line's own 44 commits are listed in [§7](#7-the-order-of-the-move).
2. **Neither line is a superset of the other.** The candidate carries a security batch `develop` does not: `Source/OpenSim.Framework/MoneyRequestAuth.cs` and `Addons/os-webrtc-janus/WebRtcVoice/VoiceRequestAuth.cs` exist at `v1.2-rc` and are absent from `origin/develop` (measured with `git cat-file -e`). `develop` carries 203 commits the candidate does not, among them the December LSL features (#815, #818, #819, #820, #821), weather presets and skies (#720, #745, #746, #786, #787), the XML-RPC core layer (#755), the JPEG 2000 decoder (#667, #668), the trusted-Hypergrid hardening and signing (#686, #723, #724, #743, #779), and the playsimgrid fixes (#611, #613, #615, #619, #620, #655, #657, #660, #661, #662, #665).

`develop`'s tip already carries every schema version the candidate adds — MySQL `InventoryStore` 9 and `RegionStore` 72, PostgreSQL `InventoryStore` 12, SQLite `RegionStore` 49 (measured by reading the last `:VERSION` line of each migration resource on both revisions) — but not the security batch. [Open question 1](#open-questions) is the maintainer's to answer on that.

### The 163 merges

163 merge commits are in the range. 159 of them are `Merge pull request #N`; their numbers run from **#581 to #854**. The other four are not pull-request merges and are listed with the rest:

| Merge | Date | Subject | Files |
| --- | --- | --- | --- |
| `b40f0ce1` | 2026-12-04 | Merge develop into fix/jolt-flying-no-floor-snap | 76 |
| `0068ca96` | 2026-12-08 | Reverse merge develop into v1.2 for v1.2-rc1 | 1074 |
| `5edf7b3b` | 2026-12-16 | Merge commit from fork — "Phlox llTransferOwnership: the agent is asked, and the object changes hands only on Accept" | 3 |
| `ef374f6e` | 2026-12-23 | Containers: bring existing container fixes into the release | 5 |

`5edf7b3b` is the release line's first commit after the parting with `develop`, and it is a private-fork security merge: `Source/Halcyon.Phlox/Glue/LSLSystemAPI.cs` (+185/−66 across the merge) makes `llTransferOwnership` ask the agent and move the object only on Accept. A script's `llTransferOwnership` that used to transfer at once now waits for an answer. That is a script-observable change and it is in [§1](#1-every-merged-pull-request) and [§5](#5-the-bugs-we-recorded).

### How the table below was built, and how far that reaches

The per-PR file list is `git diff --name-only <merge>^1 <merge>` for each of the 163 merges. The Ferroan column is an index the previous turn of this survey built and I re-read: every `Source/…cs|csproj|migrations|ini|sample|xml` path cited anywhere in the Ferroan tree (`.rs`, `.md`, `.toml`, `.cs`, `.yml`, `.txt`), inverted, then joined to each PR's changed files. **That index finds the Ferroan files that cite a C# path — in a port header, a comment or a document — not necessarily the files that port it.** It is a coarse signal for which crate owns an area, and it is why 45 of the 163 rows name no Ferroan file at all: 32 carry **not checked** as their whole Ferroan cell (the index found nothing to name for that merge) and 13 carry **— nothing we port** (the merge touched only tests, Docker, documents, or a file Ferroan does not port). The 32 are a gap in this survey and not a finding about upstream: those rows have a class decided from the area and the commit subject, and no file behind them.

The classification column is a first pass from the file mapping and upstream's own commit messages. It is not the result of comparing each hunk against Ferroan, and no row below claims `Ferroan has this behaviour already` on the strength of the mapping alone. Rows that need a per-hunk comparison before their class can be trusted are marked **class provisional**.

## 1. Every merged pull request

163 rows, one per merge commit in the range, in merge-date order — the same order the [Range](#range) histogram reads in, so the two can be checked against each other: 1 on 12-04, 30 on 12-06, 37 on 12-07, 1 on 12-08, 27 on 12-09, 20 on 12-10, 29 on 12-11, 1 on 12-16, 9 on 12-22, 2 on 12-23 and 6 on 12-24. The first and last rows are the merge of `b40f0ce1` (2026-12-04) and the merge of PR #852, `165ddc50`, the tag itself.

**What the columns mean, and what they do not.** *What changes* is upstream's own commit subject for the merge, condensed; it is the developer's sentence, not mine, and where a merge carries several commits they are joined with `·`. *Ferroan crate and file* is the citation index described [above](#how-the-table-below-was-built-and-how-far-that-reaches): the crates and the two Rust files that cite a C# path this merge changed. `**not checked**` means the index found no Ferroan file citing any path the merge changed — it does **not** mean Ferroan is unaffected, and 32 rows carry it. `— nothing we port` means the merge changed no file under `Source/` or `Addons/`.

*Class* is one of the brief's five values, and the 163 rows split **85 `recording changes`**, **64 `code changes, no recording`**, **13 `no effect`**, **1 `Ferroan has this behaviour already`** — #589, the one row whose class was reached by reading the merge's own +7/−1 diff against Ferroan's store rather than from the area it touched — and **0 `not ported yet`**. No row's evidence carried that last class. That is a measurement of what I found and not a claim that the range removes nothing Ferroan has yet to port; a zero here would need the 32 **not checked** rows read per hunk, which is item 5's work.

**93 of the 163 rows carry `†`**: the class was decided from the area the merge touched and upstream's commit subject, not from comparing the merge's hunks against Ferroan. Read `†` as *"check the fixture set named here"*, not as *"this recording is known to change"*. All 85 `recording changes` rows are provisional, and so are 8 of the 64 `code changes, no recording` rows. A row without `†` is one of three things: `no effect`, where the merge changed no file under `Source/` or `Addons/` (13 rows — tests, documents, CI, Dockerfiles); `code changes, no recording`, where the merge touched Ferroan ported code in an area with no C#-run fixture and I did not find a recording that could move (56 rows, of which the class itself is still a first pass); or #589.

Where the class names a fixture set, the set is the one a task in this repository makes **by running the C#**: `fixtures/db` from `cargo xtask schema generate` ([`xtask/src/schema.rs:19-24`](../../xtask/src/schema.rs) builds `tools/schema-oracle` against the pin, migrates empty MySQL and PostgreSQL databases with Tranquillity's `Migration.Update`, and writes `fixtures/db/{mysql,postgres}`; SQLite comes from `fixtures/db/sqlite`), `fixtures/script-oracle` from `cargo xtask script-oracle build`, `fixtures/oar-*` and `fixtures/iar*` from `cargo xtask oar-assets` / `oar-objects` / `oar-owners` / `oar-parcels` / `oar-settings` and `cargo xtask iar-save`. Those are the recordings a pin move regenerates. The CAPS, packet, HTTP and service-connector sets named on the `†` rows are candidates: I did not check per PR whether each one's recorded bytes move.

| PR | Date | What a viewer, a script, a database or another server can see | Ferroan crate and file | Class |
| --- | --- | --- | --- | --- |
| `b40f0ce1` | 12-04 | Region stores: a linkset with no stored root loads from its first part; object XML skips unknown content; Jolt develop fixes | **not checked** | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #617 | 12-06 | Docker: bind persistent server data · Docker: separate persistent data from runtime assets | `crates/ferroan-scene`, `crates/ferroan-services` — `crates/ferroan-scene/src/animation.rs`, `crates/ferroan-services/src/asset/fmysql.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #581 | 12-06 | User management: every name request for an unknown id gets a reply | `crates/ferroan-client`, `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-client/src/names.rs`, `crates/ferroan-region/src/names.rs` | code changes, no recording |
| #582 | 12-06 | Agent data: an animations entry that is not a map is skipped | `crates/ferroan-client`, `crates/ferroan-diag`, `crates/ferroan-region` — `crates/ferroan-client/src/cross_attachment.rs`, `crates/ferroan-diag/src/catalog.rs` | code changes, no recording |
| #583 | 12-06 | Object XML: a part without a shape reads with an empty shape | `crates/ferroan-scene` — `crates/ferroan-scene/src/frame/scene_admin_xml.rs`, `crates/ferroan-scene/src/oar/assets.rs` | code changes, no recording |
| #584 | 12-06 | Object updates: every block is sent once as the viewer reads it, or refused alone | `crates/ferroan-client` — `crates/ferroan-client/src/appearance.rs`, `crates/ferroan-client/src/arrival.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #585 | 12-06 | Object flags: a group member sees a deeded prim as group owned | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/config.rs`, `crates/ferroan-region/src/experience_caps.rs` | code changes, no recording |
| #588 | 12-06 | Parcel properties: the estate's access restrictions reach the viewer | `crates/ferroan-scene` — `crates/ferroan-scene/src/environment_caps.rs`, `crates/ferroan-scene/src/frame/physics_sit.rs` | code changes, no recording |
| #589 | 12-06 | MySQL generic table: a fetched timestamp is stored back in any culture. `MySQLGenericTableHandler.Store` put a `DateTime` column into the row's `Data` dictionary with `DateTime.ToString()`, which uses the process culture; MySQL 8.4 refuses the result as an incorrect datetime value, `MySqlFramework` turns that into 0 rows, and `Store` returned false. The handler now writes it as `yyyy-MM-dd HH:mm:ss.FFFFFF` with `CultureInfo.InvariantCulture` (+7/−1) | `crates/ferroan-services/src/inventory/store.rs:997-1005` is Ferroan's equivalent generic writer and builds `REPLACE INTO {table} ({names}) VALUES ({markers})` over a column list, binding typed values through sqlx — there is no `ToString()` on a value anywhere in it, and Rust has no process culture for one to use. The one place Ferroan does stringify a timestamp formats it invariantly, `crates/ferroan-services/src/auth/store.rs:465` and `:706`, `"%Y-%m-%d %H:%M:%S%.6f` | **Ferroan has this behaviour already** — the defect this fixes cannot arise. **Not checked:** every Ferroan MySQL write path, only the generic writer and the two timestamp sites above. This is [TB104](../tranquillity-bugs/tb104-on-mysql-8-4.md)'s fix and §5 names it; the earlier draft of this row classified it `recording changes` against `fixtures/db` and `cargo xtask schema generate`, which cannot be right for a formatting fix that changes no column, and it named `agentprefs/store.rs` and `avatar/mod.rs`, neither of which contains any `DateTime` handling |
| #587 | 12-06 | Parcels: a lone parcel grown to cover the region describes the region | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/land_console.rs`, `crates/ferroan-region/src/parcel_id.rs` | code changes, no recording |
| #590 | 12-06 | PostgreSQL generic table: a fetched timestamp is stored and matched again | `crates/ferroan-services`, `crates/ferroan-scene` — `crates/ferroan-services/src/agentprefs/store.rs`, `crates/ferroan-services/src/avatar/mod.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #591 | 12-06 | Presence service: a login whose session is not stored returns false | `crates/ferroan-services` — `crates/ferroan-services/src/presence/service.rs` | code changes, no recording |
| #592 | 12-06 | Objects: a restored root is sent once for its first full update | `crates/ferroan-scene` — `crates/ferroan-scene/src/inventory_rez.rs`, `crates/ferroan-scene/src/link.rs` | code changes, no recording |
| #593 | 12-06 | Neighbours: a logout during a child agent's creation closes that child | `crates/ferroan-client`, `crates/ferroan-region` — `crates/ferroan-client/src/source_hop.rs`, `crates/ferroan-client/src/teleport.rs` | code changes, no recording |
| #595 | 12-06 | YEngine chat: llShout and debug-channel llRegionSay speak as the object | `crates/ferroan-scene`, `crates/ferroan-scripting` — `crates/ferroan-scene/src/frame/scene_parcel_media_music.rs`, `crates/ferroan-scene/src/linkset_store.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #596 | 12-06 | OSSL config: the example says what leaving out the default include does | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #597 | 12-06 | Inventory archives: a loaded object keeps the script state it carried | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/object_cross.rs`, `crates/ferroan-region/src/owner_name_drive.rs` | code changes, no recording |
| #616 | 12-06 | Groups V2: release the sender thread before looking up notice recipients | **not checked** | code changes, no recording |
| #600 | 12-06 | FSAssets: a damaged spool copy no longer hides or replaces an intact store copy | `crates/ferroan-services` — `crates/ferroan-services/src/asset/fscommands.rs`, `crates/ferroan-services/src/asset/fservice.rs` | code changes, no recording |
| #598 | 12-06 | Jolt: a TestCommands value other than true or false warns and keeps them off | `crates/ferroan-physics` — `crates/ferroan-physics/src/cook_select.rs`, `crates/ferroan-physics/src/jolt_config.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #601 | 12-06 | Tests: the refusal log timer check reads a test clock | — nothing we port | no effect |
| #603 | 12-06 | Tests: the service call timeout test moves the engine clock itself · Tests: the master scheduler stop test runs its threads at Normal priority · Tests: the URL stub drops a script's URLs b | — nothing we port | no effect |
| #605 | 12-06 | Jolt tests: a vehicle fast enough to be cast keeps its ground contacts while it turns · Jolt: a vehicle holds no contact point from a cast hit, and forgets its points when given a pose and | `crates/ferroan-physics` — `crates/ferroan-physics/src/avatar_status.rs`, `crates/ferroan-physics/src/character.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #606 | 12-06 | Tests: the flying-avatar hit by a heavy box is no longer a known failure · Jolt: a flying avatar keeps its height when it flies off a ledge | `crates/ferroan-physics` — `crates/ferroan-physics/src/body_flags.rs`, `crates/ferroan-physics/src/collision.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #602 | 12-06 | Wearables: every layer of a type is kept, as the viewer wears them | `crates/ferroan-client`, `crates/ferroan-region`, `crates/ferroan-services` — `crates/ferroan-client/src/viewer_bakes.rs`, `crates/ferroan-region/src/simulation_client.rs` | code changes, no recording |
| #604 | 12-06 | Phlox: a touch started while the script is stopped is a new touch · Phlox: no touch() after touch_end · Tests: no touch() after touch_end · Phlox: the newest touch_start or touch_end deci | `crates/ferroan-scripting`, `crates/ferroan-scene` — `crates/ferroan-scripting/src/detect.rs`, `crates/ferroan-scene/src/sleeps.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #607 | 12-06 | Jolt tests: the rear-end and angled-wall rows judge the speed out against the motor's target · Jolt vehicles: a vehicle stepped again after a selection or a drag is not taken as hit · Jolt | `crates/ferroan-physics` — `crates/ferroan-physics/src/vehicle_laws.rs`, `crates/ferroan-physics/src/vehicle_params.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #614 | 12-06 | Phlox: mouselook and away come from the viewer's control flags · Tests: Phlox reads mouselook and away from the viewer's control flags | `crates/ferroan-physics`, `crates/ferroan-region` — `crates/ferroan-physics/src/engine_identity.rs`, `crates/ferroan-region/src/landmark_drive.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #608 | 12-06 | Jolt: single-triangle mesh parts keep their collision footprint | `crates/ferroan-physics` — `crates/ferroan-physics/src/analytic.rs`, `crates/ferroan-physics/src/avatar_status.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #594 | 12-06 | Presence: the child update and reprioritization gates hold from arrival | `crates/ferroan-client` — `crates/ferroan-client/src/appearance.rs`, `crates/ferroan-client/src/arrival.rs` | code changes, no recording |
| #609 | 12-06 | Meshing: honor the cache flag on physical mesh requests | `crates/ferroan-physics` — `crates/ferroan-physics/src/mesh.rs`, `crates/ferroan-physics/src/prim_rings.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #610 | 12-07 | Plugins: share the host HTTP request type with discovered region modules | **not checked** | code changes, no recording |
| #599 | 12-07 | Physics: a region's stored Disable Physics survives a restart | `crates/ferroan-physics` — `crates/ferroan-physics/src/analytic.rs`, `crates/ferroan-physics/src/avatar_status.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #621 | 12-07 | Experiences: detach scoped attachments from the wearer crossing parcels | `crates/ferroan-region` — `crates/ferroan-region/src/experience.rs`, `crates/ferroan-region/src/experience_caps.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #623 | 12-07 | OAR load: a control file without whitespace keeps every element | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/owners.rs`, `crates/ferroan-scene/src/frame/oar_objects.rs` | recording changes † — candidate fixture sets `fixtures/oar-*` and `fixtures/iar*`, made by `cargo xtask oar-assets` / `oar-objects` / `oar-owners` / `oar-parcels` / `oar-settings` and `cargo xtask iar-save` |
| #624 | 12-07 | Archives: member paths match their prefix and extension ordinally | `crates/ferroan-scene`, `crates/ferroan-region` — `crates/ferroan-scene/src/iar/load.rs`, `crates/ferroan-scene/src/iar/mod.rs` | recording changes † — candidate fixture sets `fixtures/oar-*` and `fixtures/iar*`, made by `cargo xtask oar-assets` / `oar-objects` / `oar-owners` / `oar-parcels` / `oar-settings` and `cargo xtask iar-save` |
| #639 | 12-07 | Scene: a login over an earlier session's child agent keeps its new circuit | `crates/ferroan-client`, `crates/ferroan-physics` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/circuit_tests.rs` | code changes, no recording |
| #625 | 12-07 | OAR save: terrain at or above 4095 m is written and loads again | `crates/ferroan-scene` — `crates/ferroan-scene/src/oar/save_bodies.rs`, `crates/ferroan-scene/src/raw32.rs` | code changes, no recording |
| #626 | 12-07 | Parcel files: a bad value no longer moves the reader out of its element | `crates/ferroan-scene`, `crates/ferroan-services` — `crates/ferroan-scene/src/iar/items.rs`, `crates/ferroan-scene/src/iar/mod.rs` | code changes, no recording |
| #627 | 12-07 | OAR load: the temporary land object for each parcel is cleared | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/owners.rs`, `crates/ferroan-scene/src/frame/oar_objects.rs` | recording changes † — candidate fixture sets `fixtures/oar-*` and `fixtures/iar*`, made by `cargo xtask oar-assets` / `oar-objects` / `oar-owners` / `oar-parcels` / `oar-settings` and `cargo xtask iar-save` |
| #628 | 12-07 | load oar: an option value that does not parse stops the load | `crates/ferroan-scene`, `tools/oar-save-oracle`, `xtask` — `crates/ferroan-scene/src/oar/console.rs`, `crates/ferroan-scene/src/oar/save.rs` | recording changes † — candidate fixture sets `fixtures/oar-*` and `fixtures/iar*`, made by `cargo xtask oar-assets` / `oar-objects` / `oar-owners` / `oar-parcels` / `oar-settings` and `cargo xtask iar-save` |
| #629 | 12-07 | Scene derez: an object the server no longer has is killed for the requester | `crates/ferroan-region` — `crates/ferroan-region/src/buy_drive.rs`, `crates/ferroan-region/src/fetch_caps.rs` | code changes, no recording |
| #631 | 12-07 | Scene objects: moving a linked prim with its rotation unchanged sends the move | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/object_cross.rs`, `crates/ferroan-region/src/owner_name_drive.rs` | code changes, no recording |
| #632 | 12-07 | Scene objects: the physical prim count follows the parts with a physical actor | `crates/ferroan-physics`, `crates/ferroan-scene` — `crates/ferroan-physics/src/collision.rs`, `crates/ferroan-scene/src/collision_sounds.rs` | code changes, no recording |
| #633 | 12-07 | Script stats: both engines feed the region's script time and events | `crates/ferroan-client`, `crates/ferroan-physics`, `crates/ferroan-region` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/circuit_tests.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #634 | 12-07 | Simulation connector: a border cross reaches the destination as a cross | `crates/ferroan-region`, `crates/ferroan-services` — `crates/ferroan-region/src/simulation_client.rs`, `crates/ferroan-region/src/simulation_client/child.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #635 | 12-07 | Estate settings: a stored ban is kept when the estate denies anonymous users | `crates/ferroan-client`, `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-client/src/handshake.rs`, `crates/ferroan-region/src/estate_access.rs` | code changes, no recording |
| #636 | 12-07 | PostgreSQL region store: a failed terrain or environment store keeps the old row | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/world_map.rs`, `crates/ferroan-scene/src/objects.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #637 | 12-07 | SQLite region store: a prim mask with bit 31 set is stored | `crates/ferroan-scene` — `crates/ferroan-scene/src/objects.rs`, `crates/ferroan-scene/src/parcels.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #638 | 12-07 | Jolt: every rotation reaches Jolt as a unit quaternion | `crates/ferroan-physics` — `crates/ferroan-physics/src/body_flags.rs`, `crates/ferroan-physics/src/collision.rs` | code changes, no recording † — the four `cargo xtask jolt` oracles stay on Pin9 (D157); `fixtures/jolt*` is not regenerated by this move |
| #640 | 12-07 | Presence: a teleport's agent data is not overwritten by a late position update | `crates/ferroan-client` — `crates/ferroan-client/src/appearance.rs`, `crates/ferroan-client/src/arrival.rs` | code changes, no recording |
| #641 | 12-07 | AIS: inventory metadata, recursive fetch and the viewer's other AIS calls | `crates/ferroan-region`, `crates/ferroan-scene`, `crates/ferroan-services` — `crates/ferroan-region/src/fetch_caps.rs`, `crates/ferroan-scene/src/objects.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #630 | 12-07 | Scene derez: attachments are always skipped, also without a client | `crates/ferroan-region` — `crates/ferroan-region/src/buy_drive.rs`, `crates/ferroan-region/src/fetch_caps.rs` | code changes, no recording |
| #642 | 12-07 | llManageEstateAccess: bans follow the estate's ban list and every change is stored | `crates/ferroan-scene`, `crates/ferroan-scripting` — `crates/ferroan-scene/src/frame/scene_parcel_media_music.rs`, `crates/ferroan-scene/src/linkset_store.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #643 | 12-07 | Scene objects: with physical_prim off no part gets a physical actor | `crates/ferroan-region`, `crates/ferroan-scene`, `crates/ferroan-physics` — `crates/ferroan-region/src/experience_caps.rs`, `crates/ferroan-scene/src/arrival.rs` | code changes, no recording |
| #622 | 12-07 | Object permissions: a friend allowed to modify objects may take transferable ones · Object permissions: a friend allowed to modify objects may delete them | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/config.rs`, `crates/ferroan-region/src/group_powers_drive.rs` | code changes, no recording |
| #644 | 12-07 | Script sensors: a sweep answers every one-shot llSensor waiting in that pass | **not checked** | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #645 | 12-07 | JsonStore: an object rezzed by JsonRezAtRoot follows ScriptRezzedObjectsDieAtEdge | **not checked** | code changes, no recording |
| #646 | 12-07 | YEngine: the region's script events count each event handler run | `crates/ferroan-scripting` — `crates/ferroan-scripting/src/state_doc.rs`, `crates/ferroan-scripting/src/xstate.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #648 | 12-07 | Tests: EntityManager's thread test runs on its own | — nothing we port | no effect |
| #649 | 12-07 | FSAssets: an id that is not a UUID answers false in AssetsExist | `crates/ferroan-services` — `crates/ferroan-services/src/asset/fscommands.rs`, `crates/ferroan-services/src/asset/fservice.rs` | code changes, no recording |
| #650 | 12-07 | Agent camera: the stored camera axes are unit vectors | `crates/ferroan-client` — `crates/ferroan-client/src/appearance.rs`, `crates/ferroan-client/src/arrival.rs` | code changes, no recording |
| #651 | 12-07 | Scene: a leaving root avatar's kill goes only to the remaining viewers | `crates/ferroan-client`, `crates/ferroan-physics` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/circuit_tests.rs` | code changes, no recording |
| #652 | 12-07 | Web requests: a failed neighbour connection gives a plain refusal reason | `crates/ferroan-http`, `crates/ferroan-region` — `crates/ferroan-http/src/client.rs`, `crates/ferroan-region/src/admin_fetch.rs` | code changes, no recording |
| #653 | 12-07 | Coalesced objects: a bundle read from a string also reads from its bytes | `crates/ferroan-scene` — `crates/ferroan-scene/src/oar/assets.rs` | code changes, no recording |
| #654 | 12-07 | YEngine: scripts can return objects to their owners | `crates/ferroan-scene`, `crates/ferroan-scripting`, `crates/ferroan-physics` — `crates/ferroan-scene/src/frame/scene_parcel_media_music.rs`, `crates/ferroan-scene/src/linkset_store.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #666 | 12-07 | Warp3D map tiles: WriteJpeg2000Image gives JPEG 2000, not JPEG · Warp3D map tiles: decode textures only as large as drawn, fetch terrain once · Warp3D map tiles: draw a tree in its leaves' | `crates/ferroan-region`, `crates/ferroan-scene`, `crates/ferroan-scripting` — `crates/ferroan-region/src/estate_access.rs`, `crates/ferroan-region/src/object_media.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #647 | 12-07 | Caps: upload and script resource addresses use the caps' SSL host name | `crates/ferroan-region`, `xtask` — `crates/ferroan-region/src/caps_policy.rs`, `crates/ferroan-region/src/fetch_caps.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| `0068ca96` | 12-08 | The whole of develop absorbed into the release line for v1.2-rc1 | **not checked** | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #677 | 12-09 | Groups V2 on MySQL: the groups tables are utf8mb4 | `crates/ferroan-services`, `crates/ferroan-scripting`, `crates/ferroan-scene` — `crates/ferroan-services/src/groups/mysql.rs`, `crates/ferroan-scripting/src/detect.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #675 | 12-09 | Groups V2: the Flotsam import reports groups the store refuses, can catch up groups it copied, and sets active groups V2 lacks | **not checked** | code changes, no recording |
| #679 | 12-09 | SQLite accounts: the store adds an account column a failed migration left out | **not checked** | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #681 | 12-09 | Offline IM: a region restart no longer turns offline messages off | **not checked** | code changes, no recording |
| #683 | 12-09 | Server-side baking: a resident who logs out during the login bake's outfit read is skipped quietly | **not checked** | code changes, no recording |
| #685 | 12-09 | Grid users: a new user's missing row is not kept, so their first position and home are written without an error | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #690 | 12-09 | Warp3D tests: the colour, matrix and texture tests run again | — nothing we port | no effect |
| #688 | 12-09 | Store an IM offline when the recipient's viewer is logging out | `crates/ferroan-region` — `crates/ferroan-region/src/hg_arrival.rs`, `crates/ferroan-region/src/instant_message.rs` | code changes, no recording |
| #692 | 12-09 | Experiences: a database with no Experience store is one warning, not three errors | `crates/ferroan-region`, `crates/ferroan-http`, `crates/ferroan-services` — `crates/ferroan-region/src/experience.rs`, `crates/ferroan-http/src/lib.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #696 | 12-09 | Match the appearance send check to the snapshot of recipient and appearance · Fix NREs when an avatar is set up or closed while another thread uses it | `crates/ferroan-client` — `crates/ferroan-client/src/arrival.rs`, `crates/ferroan-client/src/circuit.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #717 | 12-09 | List the placeholder settings to set before going live | — nothing we port | no effect |
| #713 | 12-09 | Give the config file in the README run commands | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #694 | 12-09 | Migrations: one server at a time migrates a store in a shared database | `crates/ferroan-db`, `crates/ferroan-services` — `crates/ferroan-db/src/expected.rs`, `crates/ferroan-db/src/migrations.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #697 | 12-09 | Teleports: an avatar that teleports back is not closed by the old region's delayed close | `crates/ferroan-client`, `crates/ferroan-region` — `crates/ferroan-client/src/source_hop.rs`, `crates/ferroan-client/src/teleport.rs` | code changes, no recording |
| #698 | 12-09 | A client's packet queue gives its thread back when it is empty | `crates/ferroan-client` — `crates/ferroan-client/src/circuit_profiles.rs`, `crates/ferroan-client/src/names.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #699 | 12-09 | Tests: build and run the four test projects that never did | — nothing we port | no effect |
| #701 | 12-09 | Match the appearance send check to the snapshot of recipient and appearance · Fix more errors from a presence closed while another thread uses it | `crates/ferroan-client`, `crates/ferroan-region` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-region/src/grid.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #702 | 12-09 | Server-side baking: make the same bake once and limit how many run at once | `crates/ferroan-region`, `crates/ferroan-scene`, `crates/ferroan-scripting` — `crates/ferroan-region/src/estate_access.rs`, `crates/ferroan-region/src/object_media.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #703 | 12-09 | SQLite: a statement waits for another connection's lock instead of failing | `crates/ferroan-services`, `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-services/src/asset/sqlite.rs`, `crates/ferroan-services/src/auth/store.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #704 | 12-09 | Teleport within a region: move the avatar before telling the viewer | `crates/ferroan-client`, `crates/ferroan-region` — `crates/ferroan-client/src/source_hop.rs`, `crates/ferroan-client/src/teleport.rs` | code changes, no recording |
| #708 | 12-09 | Remove the stray Welcome argument from the compose region service | — nothing we port | no effect |
| #711 | 12-09 | Ship config-include/osslEnable.ini with every setting commented out | **not checked** | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #712 | 12-09 | Add the groups-scale.sql script the Groups V2 rollout guide uses | — nothing we port | no effect |
| #714 | 12-09 | Fix stale and wrong comments in the shipped ini files | `crates/ferroan-region`, `crates/ferroan-scene`, `crates/ferroan-scripting` — `crates/ferroan-region/src/estate_access.rs`, `crates/ferroan-region/src/object_media.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #710 | 12-09 | Keep compose GridServer and MoneyServer to their own ini files | — nothing we port | no effect |
| #715 | 12-09 | Correct stale statements in BUILDING.md and the testing docs | — nothing we port | no effect |
| #716 | 12-09 | Release notes: point to the placeholder settings to replace before going live · Correct the 1.2 release notes and add upgrade notes | — nothing we port | no effect |
| #742 | 12-10 | Plugins: a Windows path with a drive letter is read as one path | `crates/ferroan-http`, `crates/ferroan-region`, `crates/ferroan-services` — `crates/ferroan-http/src/lib.rs`, `crates/ferroan-http/src/query.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #741 | 12-10 | Mesh upload: clean the mesh_name that names each piece | `crates/ferroan-region` — `crates/ferroan-region/src/caps_policy.rs`, `crates/ferroan-region/src/fetch_caps.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #740 | 12-10 | Land sale: let a member of the authorised buyer group buy the parcel | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/land_console.rs`, `crates/ferroan-region/src/parcel_id.rs` | code changes, no recording |
| #739 | 12-10 | RemoteAdmin: region_id in delete, close and modify replies is a string · XMLRPCModule: give scripts an empty string, never null · OpenSearch: tolerate empty reply fields | `crates/ferroan-region` — `crates/ferroan-region/src/create_region.rs`, `crates/ferroan-region/src/create_user.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #738 | 12-10 | Object edits: a MultipleObjectUpdate block shorter than its type needs is ignored | `crates/ferroan-client` — `crates/ferroan-client/src/appearance.rs`, `crates/ferroan-client/src/arrival.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #737 | 12-10 | UDP throttles: a throttle block shorter than seven floats is ignored | `crates/ferroan-client`, `crates/ferroan-region` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/entity_feed.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #736 | 12-10 | Terrain: a RAW32 terrain larger than the largest region is refused | `crates/ferroan-scene` — `crates/ferroan-scene/src/oar/save_bodies.rs`, `crates/ferroan-scene/src/raw32.rs` | code changes, no recording |
| #735 | 12-10 | Caps: a new upload request removes the path of the upload still waiting | `crates/ferroan-region` — `crates/ferroan-region/src/caps_policy.rs`, `crates/ferroan-region/src/fetch_caps.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #734 | 12-10 | Release notes: name the merged post-RC1 PRs, mark MinWorkerThreads pending | — nothing we port | no effect |
| #700 | 12-10 | Region server: raise the thread pool's minimum so busy regions don't wait seconds for a thread | `crates/ferroan-scene`, `tools/landmark-oracle`, `crates/ferroan-region` — `crates/ferroan-scene/src/landmark_asset.rs`, `crates/ferroan-region/src/estate_access.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #709 | 12-10 | Use compose.yaml service names in compose.mounts.yaml | — nothing we port | no effect |
| #726 | 12-10 | Stop the start when waiting for another server's migration lock fails | `crates/ferroan-db`, `crates/ferroan-services` — `crates/ferroan-db/src/expected.rs`, `crates/ferroan-db/src/migrations.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #725 | 12-10 | Let bake waiters share a new bake when the one they waited on ends | **not checked** | code changes, no recording |
| #727 | 12-10 | Close the client taken under the remove lock, not a re-read one | `crates/ferroan-client`, `crates/ferroan-physics` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/circuit_tests.rs` | code changes, no recording |
| #728 | 12-10 | Read and clear the offline IM region list under its lock | **not checked** | code changes, no recording |
| #729 | 12-10 | Send an IM to the client that was checked, not a re-read one | `crates/ferroan-region` — `crates/ferroan-region/src/hg_arrival.rs`, `crates/ferroan-region/src/instant_message.rs` | code changes, no recording |
| #730 | 12-10 | Correct the region-side Experience service settings | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #731 | 12-10 | MoneyServer: a forced land sale gives the seller the seller's message · Fix the land sale message key in the MoneyServer examples | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #732 | 12-10 | Add the server-side baking settings to GridServer.HG.ini.example | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #733 | 12-10 | Fix stale comments in RegionServer.ini.example and BUILDING.md | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #751 | 12-11 | Quote mixed-case columns in PostgreSQL inventory queries | `crates/ferroan-services` — `crates/ferroan-services/src/inventory/pgsql.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #752 | 12-11 | AIS: route on the request's path and query, so depth, children and tid arrive | **not checked** | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #753 | 12-11 | HTTP server: a var-path handler also answers its own path, so thumbnail uploads reach the cap | `crates/ferroan-client`, `crates/ferroan-http`, `crates/ferroan-region` — `crates/ferroan-client/src/json_rpc_root.rs`, `crates/ferroan-http/src/xmlrpc.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #754 | 12-11 | AIS: refuse renaming a protected system folder with 403 | **not checked** | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #756 | 12-11 | Console: with no terminal, stop reading and stop asking instead of looping | `crates/ferroan-region`, `crates/ferroan-services`, `tools/npc-oracle` — `crates/ferroan-region/src/estate_console.rs`, `crates/ferroan-region/src/land_console.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #757 | 12-11 | PostgreSQL region store: keep a parcel's access and ban lists | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/world_map.rs`, `crates/ferroan-scene/src/objects.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #758 | 12-11 | PostgreSQL groups: the daily clean-up deletes old notices and invitations | `crates/ferroan-services` — `crates/ferroan-services/src/groups/postgres.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #759 | 12-11 | PostgreSQL accounts: upgrading a v1.1.2 database adds the name columns cleanly | **not checked** | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #760 | 12-11 | PostgreSQL stores: a same-named table in another schema no longer stops a store | `crates/ferroan-services` — `crates/ferroan-services/src/agentprefs/store.rs`, `crates/ferroan-services/src/avatar/mod.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #761 | 12-11 | PostgreSQL: a new database starts without "must be fixed by hand" warnings | **not checked** | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #762 | 12-11 | Scene: a late child agent of a logged-out session no longer ends the next login | `crates/ferroan-client`, `crates/ferroan-physics` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/circuit_tests.rs` | code changes, no recording |
| #763 | 12-11 | IAR load: an item whose folder is new lands in that folder | `crates/ferroan-scene` — `crates/ferroan-scene/src/iar/load.rs`, `crates/ferroan-scene/src/iar/mod.rs` | code changes, no recording |
| #764 | 12-11 | IAR merge: a folder name without an id no longer stops the load | `crates/ferroan-scene` — `crates/ferroan-scene/src/iar/load.rs`, `crates/ferroan-scene/src/iar/mod.rs` | code changes, no recording |
| #765 | 12-11 | Tar reader: read pax and ustar long paths, and GNU long names without the NUL | `crates/ferroan-scene`, `tools/iar-save-oracle`, `tools/oar-save-oracle` — `crates/ferroan-scene/src/oar/tar.rs` | code changes, no recording |
| #766 | 12-11 | OAR save: a folder that does not exist is named in the error · OAR save: a save that fails leaves no broken OAR and says it failed | `crates/ferroan-scene`, `tools/oar-save-oracle`, `xtask` — `crates/ferroan-scene/src/oar/save.rs`, `crates/ferroan-scene/src/oar/save_assets.rs` | recording changes † — candidate fixture sets `fixtures/oar-*` and `fixtures/iar*`, made by `cargo xtask oar-assets` / `oar-objects` / `oar-owners` / `oar-parcels` / `oar-settings` and `cargo xtask iar-save` |
| #770 | 12-11 | RemoteAdmin: admin_save_xml and admin_load_xml use the region asked for | `crates/ferroan-region` — `crates/ferroan-region/src/create_region.rs`, `crates/ferroan-region/src/create_user.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #767 | 12-11 | Regions: a deleted region, or one whose creation failed, does not come back at the next start | `crates/ferroan-region`, `crates/ferroan-client` — `crates/ferroan-region/src/create_region.rs`, `crates/ferroan-region/src/create_user.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #768 | 12-11 | RemoteAdmin: methods that failed say so | `crates/ferroan-region` — `crates/ferroan-region/src/create_region.rs`, `crates/ferroan-region/src/create_user.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #769 | 12-11 | RemoteAdmin: a space or an unknown name in enabled_methods no longer stops the start | `crates/ferroan-region` — `crates/ferroan-region/src/create_region.rs`, `crates/ferroan-region/src/create_user.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #771 | 12-11 | Console: a command typed while a region restarts no longer fails | `crates/ferroan-region`, `crates/ferroan-services` — `crates/ferroan-region/src/estate_console.rs`, `crates/ferroan-region/src/land_console.rs` | code changes, no recording |
| #772 | 12-11 | Console: a command that fails on its arguments is one warning line | `crates/ferroan-region`, `crates/ferroan-services` — `crates/ferroan-region/src/estate_console.rs`, `crates/ferroan-region/src/land_console.rs` | code changes, no recording |
| #773 | 12-11 | Find an existing self-signed certificate on Linux | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #774 | 12-11 | llEmail: the SMTP limits are the ones configured, and the daily limit no longer runs dry | `crates/ferroan-diag`, `crates/ferroan-region` — `crates/ferroan-diag/src/catalog.rs`, `crates/ferroan-region/src/email.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #775 | 12-11 | Hypergrid visitors: know the visitor before making their caps | `crates/ferroan-client`, `crates/ferroan-physics` — `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/circuit_tests.rs` | code changes, no recording |
| #776 | 12-11 | Hypergrid friends: ending a friendship tells the friend's grid | **not checked** | code changes, no recording |
| #777 | 12-11 | PostgreSQL friends: a Hypergrid friend's rows are read and deleted by their id | `crates/ferroan-services` — `crates/ferroan-services/src/friends/mod.rs`, `crates/ferroan-services/src/friends/store.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #778 | 12-11 | PostgreSQL FSAssets: an imported row without a create_time no longer stops the import | `crates/ferroan-services` — `crates/ferroan-services/src/asset/fpostgres.rs`, `crates/ferroan-services/src/asset/fsasset.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #782 | 12-11 | AIS: answer 403, not 500, when the inventory service refuses a delete | **not checked** | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |
| #783 | 12-11 | Hypergrid friends: tell an online friend here when the other grid ends the friendship | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| `5edf7b3b` | 12-16 | Phlox llTransferOwnership: the agent is asked, and the object changes hands only on Accept | **not checked** | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #838 | 12-22 | Groups: preserve Hypergrid notice verification · Release: adapt security fixes for 1.2 · Inventory: roll back failed no-copy consumption · Security: protect credentials and authentication | `crates/ferroan-region`, `crates/ferroan-services`, `crates/ferroan-http` — `crates/ferroan-region/src/create_region.rs`, `crates/ferroan-region/src/create_user.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #805 | 12-22 | Server-side baking: after an outfit change the avatar has its worn shape's sliders and height | **not checked** | code changes, no recording |
| #798 | 12-22 | GridServer examples: show ControlPlaneTrustedHosts in [Network] | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #799 | 12-22 | Phlox: llGetObjectDetails answers the flags past OBJECT_CLICK_ACTION as YEngine does | `crates/ferroan-physics`, `crates/ferroan-region` — `crates/ferroan-physics/src/engine_identity.rs`, `crates/ferroan-region/src/landmark_drive.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #800 | 12-22 | Scene backup: an object whose store fails is written again at the next backup | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/world_map.rs`, `crates/ferroan-scene/src/objects.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #801 | 12-22 | Environment: an empty sky track above the ground falls back to the track below it | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/environment_caps.rs`, `crates/ferroan-scene/src/environment.rs` | code changes, no recording |
| #802 | 12-22 | llSetAgentEnvironment: moon brightness, small-wave direction and haze rules take effect | `crates/ferroan-scene`, `crates/ferroan-scripting` — `crates/ferroan-scene/src/frame/scene_parcel_media_music.rs`, `crates/ferroan-scene/src/linkset_store.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #803 | 12-22 | Environment: between the last keyframe and the first, the sky blends across midnight | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/environment_caps.rs`, `crates/ferroan-scene/src/environment.rs` | code changes, no recording |
| #804 | 12-22 | llGetAttachedList (YEngine): "NOT FOUND" and "NOT ON REGION" as SL spells them | `crates/ferroan-scene`, `crates/ferroan-scripting` — `crates/ferroan-scene/src/frame/scene_parcel_media_music.rs`, `crates/ferroan-scene/src/linkset_store.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| `ef374f6e` | 12-23 | Container images and publish script brought into the release | **not checked** | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #854 | 12-23 | Containers: use configured runtime directories · Containers: embed build version metadata | `crates/ferroan-client`, `crates/ferroan-config`, `tools/config-oracle` — `crates/ferroan-client/src/arrival.rs`, `crates/ferroan-client/src/circuit.rs` | recording changes † — candidate HTTP and service fixture sets (`fixtures/http`, `fixtures/xmlrpc`, `fixtures/remote-admin`, `fixtures/auth-edges`, `fixtures/money*`, `fixtures/groups`, `fixtures/inventory`, `fixtures/regionstore`); §3 |
| #847 | 12-24 | Environment: resets and saves need the rights for what they change · Tests: environment resets and saves need the rights for what they change | `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-region/src/environment_caps.rs`, `crates/ferroan-region/src/light_share_push.rs` | code changes, no recording |
| #848 | 12-24 | Phlox: a script changes a parcel environment only where one is set · Phlox: environment scripts change the region only with estate rights | `crates/ferroan-physics`, `crates/ferroan-region`, `crates/ferroan-scene` — `crates/ferroan-physics/src/engine_identity.rs`, `crates/ferroan-region/src/landmark_drive.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #849 | 12-24 | Data: a MySQL region store save runs in one transaction | `crates/ferroan-scene` — `crates/ferroan-scene/src/objects.rs`, `crates/ferroan-scene/src/parcels.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #850 | 12-24 | MySQL: an interrupted advisory lock stops the migration | `crates/ferroan-db`, `crates/ferroan-services` — `crates/ferroan-db/src/expected.rs`, `crates/ferroan-db/src/migrations.rs` | recording changes † — candidate fixture set `fixtures/db`, made by `cargo xtask schema generate` |
| #851 | 12-24 | Dynamic textures: scale an overlay to the background · Dynamic textures: blend viewer-readable JPEG 2000 codestreams | `crates/ferroan-modules`, `crates/ferroan-scene` — `crates/ferroan-modules/src/dynamic_texture/blend.rs`, `crates/ferroan-modules/src/dynamic_texture/recordings.rs` | recording changes † — candidate fixture set `fixtures/script-oracle`, made by `cargo xtask script-oracle build` |
| #852 | 12-24 | Inventory: a folder that is bad for one agent is not refused to its owner | `crates/ferroan-region` — `crates/ferroan-region/src/fetch_caps.rs`, `crates/ferroan-region/src/caps_policy.rs` | recording changes † — candidate CAPS and packet fixture sets (`fixtures/caps`, `fixtures/circuit`, `fixtures/login`, `fixtures/compressed-split`, `fixtures/throttle`, `fixtures/viewer-cache`, `fixtures/xfer-upload`); §3 |

### The rows that carry the move

Most of the 163 are small. These are the ones a reader should not skip, because each changes something a viewer, a script, a database or another server can see and each has work behind it in a later section.

| PR | What it is | Where it is written up |
| --- | --- | --- |
| #617 | `ff29490ceb` "Docker: separate persistent data from runtime assets" moves `Source/OpenSim.Server.RegionServer/AppData/data/avataranimations.xml` to `AppData/wwwroot/avataranimations.xml` (R100, byte-identical) **and** changes the constant the framework loads it from: `Source/OpenSim.Region.Framework/Scenes/Animation/DefaultAvatarAnimations.cs:40` reads `"data/avataranimations.xml"` at Pin10 and `"wwwroot/avataranimations.xml"` at `v1.2-rc`. `AppData/wwwroot/` does not exist at Pin10. | [§6](#6-tools) — 34 files under `tools/` copy the XML as `Link="data/avataranimations.xml"`, and the loader has no existence check |
| `5edf7b3b` | The release line's own llTransferOwnership: `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` asks the agent and moves the object only on Accept (+185/−66). A script that called `llTransferOwnership` and read the new owner back sees the old owner until the agent answers. | [§5](#5-the-bugs-we-recorded) |
| `ef374f6e` | The container batch: three Dockerfiles, `compose.yaml`, `publish.sh`. No C# we port. | [§1](#1-every-merged-pull-request) `no effect` |
| #757, #758, #759, #849, #850 | The PostgreSQL and MySQL store fixes and the schema steps: [§2](#2-the-database) covers every new and changed migration step, who reads and writes the new columns in the C#, and what an older server does with a row Ferroan writes. | [§2](#2-the-database) |
| #838 and the security batch | `1047776d78` "Services: authenticate internal region requests", `36addaea0a` "Security: enforce authoritative ownership checks", `0d3a91a4f5` "Security: protect credentials and authentication state", `429a981f8d` "Inventory: roll back failed no-copy consumption", `8cf866190f` "Release: adapt security fixes for 1.2", `941b7e3701` "Groups: preserve Hypergrid notice verification". These 44 commits are the release line's own and **not on `develop`**. | [§3](#3-the-wire) for the request authentication, [Range](#range) for why they matter to the choice of pin |
| #851, #852 | The dynamic-texture blend and the `FetchInventoryDescendents2` folder listing: two CAPS surfaces with committed Ferroan recordings (`fixtures/dynamic-texture-blend`, `cargo xtask dynamic-texture-blend generate`). | [§3](#3-the-wire) |
| #854 | `16303b8108` (2026-12-23), branch `fix/container-directories-v1.2`, 11 files: the container layout plus `Source/OpenSim.Framework/Util.cs`, which Ferroan ports. The highest number in the range, but not the last merge and not the tag. | [§4](#4-configuration) for the container directories, [§1](#1-every-merged-pull-request) for the row |
| #852 | `165ddc50`, the tag itself: the last merge in the range, 2026-12-24. | [Range](#range) |

## 2. The database

The pin moves from `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10, the revision in
`REFERENCES.md` and the one `crates/ferroan-db/src/lib.rs:39` still names) to `v1.2-rc`
(`165ddc5032a4c83e1762c7461fba08734d19d11f`). Ten migration resources differ between the
two. I confirmed that count myself by diffing all three `Resources` directories rather than
trusting a patch file: exactly those ten differ, and nothing else under
`Source/OpenSim.Data*/Resources/` does.

| Store | Engine | Pin10 max | v1.2-rc max | What the new step adds |
|---|---|---|---|---|
| InventoryStore | MySQL | 8 | 9 | `thumbnailID`, `isFavorite` on `inventoryitems` and `inventoryfolders` |
| InventoryStore | PostgreSQL | 11 | 12 | the same four columns |
| XInventoryStore | SQLite | 3 | 4 | the same four columns |
| RegionStore | MySQL | 71 | 72 | `primitems.thumbnailID` |
| RegionStore | PostgreSQL | 62 | 63 | `primitems."thumbnailID"` |
| RegionStore | SQLite | 48 | 49 | `primitems.thumbnailID` |
| os_groups_Store | MySQL | 5 | 6 | no column: the eight `os_groups_*` tables converted to utf8mb4 |
| AuthStore | PostgreSQL | 3 | 3 | `:VERSION 2` rewritten in place, not appended |
| FriendsStore | PostgreSQL | 3 | 3 | `:VERSION 2` rewritten in place, not appended |
| UserAccount | PostgreSQL | 7 | 7 | `:VERSION 2` rewritten in place; `:VERSION 6` and `:VERSION 7` gain `IF NOT EXISTS` |

The last three rows are the ones the brief singles out, and they are a different kind of
change from the first seven: they edit steps a live database has already run and recorded.

**MSSQL is absent from this table, and that is a measurement and not an omission.** Pin10's
`Source/OpenSim.Server.RegionServer/AppData/config-include/GridCommon.ini.example:26-32` is a
commented MSSQL block — `;StorageProvider = "OpenSim.Data.MSSQL.dll"` over a `SQLEXPRESS`
connection string — and `v1.2-rc` names MSSQL nowhere in any shipped configuration. Neither
revision carries an MSSQL provider project either: `Source/OpenSim.Data.*` holds Model, MySQL,
MySQL.MoneyData, Null, PGSQL and SQLite at both revisions, and `Tranquillity.sln` matches
MSSQL zero times. [§4](#4-configuration) carries the same measurement against the ini files, so
there is no fourth engine's migration steps to inventory and nothing in this section changes for
a provider that does not exist.

The directory diff also proves what did *not* change, which is worth stating because the
release notes list more stores than the table above. `Docs/RELEASE_NOTES_1.2.md:165-177`
names MySQL `GridStore` 11 and `UserAccount` 8, PostgreSQL `GridStore` 10, `MuteListStore` 2
and `os_groups_Store` 5-6, and SQLite `IM_Store` 1 and `os_groups_Store` 1-2. None of those
resources is among the ten that differ, so every one of those numbers is already what
`crates/ferroan-db/src/expected.rs` records for Pin10 — MySQL `GridStore` 11 at `:153-154`
and `UserAccount` 8 at `:193-194`, PostgreSQL `GridStore` 10 at `:245-246`, `MuteListStore` 2
at `:269-270` and `os_groups_Store` 6 at `:297-298`, SQLite `IM_Store` 1 at `:85-86` and
`os_groups_Store` 2 at `:113-114`. The release notes call some of them "new" because they are
new relative to 1.1, not relative to the pin. PostgreSQL `UserAccount` "6-7"
(`:173-174`) is the in-place edit, and SQLite `RegionStore` "47-49" (`:175`) covers step 47,
which is below Pin10's 48 and so is already applied.

### Four properties of the migration framework decide every answer below

These are read in `Source/OpenSim.Data/Migration.cs` at v1.2-rc, and they are the reason the
schema question and the upgrade question are not the same question.

**1. A higher recorded version means an older server does nothing, silently.**
`Migration.cs:216` reads the store's recorded version, `:218` asks for every migration
strictly above it, and `:219-220` returns when that list is empty:

```csharp
int version = FindVersion(_conn, _type);

SortedList<int, string[]> migrations = GetMigrationsAfter(version);
if (migrations.Count < 1)
    return;
```

`GetMigrationsAfter` (`:467-594`) only ever adds a version `nVersion > after` (`:513`). So a
Pin10 server pointed at a database the 1.2 server has migrated to finds nothing to run,
logs a debug line (`:591`), and carries on. There is no "this database is newer than this
server" warning anywhere in the data layer — I grepped for one and found none. The older
server does not refuse, does not downgrade, and does not tell the operator anything.

**2. A failed step is still recorded as done.** `Migration.cs:237-259`:

```csharp
try
{
    ExecuteScript(kvp.Value);
}
catch (Exception e)
{
    m_log.LogWarning("[MIGRATIONS]: {0} version {1} failed and is recorded as done: {2}", ...);
    m_log.LogWarning("[MIGRATIONS]: On a new database this is expected ... On an existing database the change in {0} version {1} was not made and must be fixed by hand. Continuing.", ...);
    ExecuteScript("ROLLBACK;");
}

if (version == 0)
    InsertVersion(_type, newversion);
else
    UpdateVersion(_type, newversion);
```

The version row is written whatever happened. A step that fails is never retried. The
release notes say the same at `Docs/RELEASE_NOTES_1.2.md:178-180`. This is the property that
makes the utf8mb4 conversion and the PostgreSQL in-place edits dangerous rather than merely
untidy: there is no second chance.

**3. One command per version block, semicolons and all.** `GetMigrationsAfter` accumulates
whole lines into a `StringBuilder` (`:557`) and flushes only at a `:VERSION` marker (`:543`)
or a `:GO` (`:532-538`). It does not split on `;`. `MySqlMigration.ExecuteScript`
(`Source/OpenSim.Data.MySQL/MySQLMigrations.cs:55-91`) and `PGSQLMigration.ExecuteScript`
(`Source/OpenSim.Data.PGSQL/PGSQLMigration.cs:75-98`) each send one array element as one
command. So the `BEGIN; ... COMMIT;` of a version block — `BEGIN TRANSACTION; ... COMMIT;` on
PostgreSQL — and the `;` characters inside the new PostgreSQL
`DO $migration$ ... $copy$ ... $migration$;` blocks, arrive at the server intact. I checked
this because the dollar-quoting looks like it would break a naive splitter; it does not,
because there is no splitter.

**4. Only one server migrates a shared database.** `Update()` runs under `LockStore(_type)`
(`Migration.cs:199-203`), which takes a MySQL `GET_LOCK` (`:304`) or a PostgreSQL
`pg_try_advisory_lock` (`:321`) on a key that is the SHA256 of `"OpenSim.migrations." + store`
(`:315`), and waits with no time limit (`:264-267`). The release notes describe it at
`Docs/RELEASE_NOTES_1.2.md:181-184`. This matters for the upgrade question in the last
section: a mixed grid of 1.2 and Pin10 servers sharing one database will serialise on these
locks at every start, and the Pin10 server will hold one it has nothing to do with.

### Inventory: `thumbnailID` and `isFavorite`

#### The columns

All four are `NOT NULL` with a default, on both tables, on all three engines. Nothing is
backfilled beyond the default, so every existing row reads as "no thumbnail, not a
favourite".

| Engine | Table | Column | Type | Null | Default |
|---|---|---|---|---|---|
| MySQL | `inventoryitems` | `thumbnailID` | `char(36)` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` |
| MySQL | `inventoryitems` | `isFavorite` | `integer` | NOT NULL | `0` |
| MySQL | `inventoryfolders` | `thumbnailID` | `char(36)` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` |
| MySQL | `inventoryfolders` | `isFavorite` | `integer` | NOT NULL | `0` |
| PostgreSQL | `"inventoryitems"` | `"thumbnailID"` | `uuid` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` |
| PostgreSQL | `"inventoryitems"` | `"isFavorite"` | `integer` | NOT NULL | `0` |
| PostgreSQL | `"inventoryfolders"` | `"thumbnailID"` | `uuid` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` |
| PostgreSQL | `"inventoryfolders"` | `"isFavorite"` | `integer` | NOT NULL | `0` |
| SQLite | `inventoryitems` | `thumbnailID` | `char(36)` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` |
| SQLite | `inventoryitems` | `isFavorite` | `integer` | NOT NULL | `0` |
| SQLite | `inventoryfolders` | `thumbnailID` | `char(36)` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` |
| SQLite | `inventoryfolders` | `isFavorite` | `integer` | NOT NULL | `0` |

The statements are `Source/OpenSim.Data.MySQL/Resources/InventoryStore.migrations:49-55`
(`:VERSION 9` at `:49`, the four `ALTER TABLE ... ADD COLUMN` at `:51-54`, `COMMIT` at
`:55`), `Source/OpenSim.Data.PGSQL/Resources/InventoryStore.migrations:214-220` (`:VERSION 12`
at `:214`, the four `ALTER` at `:216-219`), and
`Source/OpenSim.Data.SQLite/Resources/XInventoryStore.migrations:56-62` (`:VERSION 4` at
`:56`, the four `ALTER` at `:58-61`). The MySQL and SQLite statements are unquoted and
identical but for the table name; the PostgreSQL ones quote every identifier, which the
`UserAccount.migrations:73` comment explains as necessary because "PostgreSQL folds unquoted
names to lower case" — and `isFavorite` and `thumbnailID` are exactly the kind of name that
folding would destroy.

None of the four `ALTER`s carries `IF NOT EXISTS`. MySQL has no such clause; PostgreSQL and
SQLite do, and the same release used it in `UserAccount.migrations:78-79` and `:91`. So on a
database that already has the column by hand — a backup restore, a manual patch, a grid that
ran a pre-release 1.2 build — the step fails, is recorded as done, and is never retried. That
is the same trap the `UserAccount` comments describe at `:74` and `:87`.

#### Who reads and writes them in C# at v1.2-rc

The write statement is not hand-written. It is built by reflection over the data transfer
object, so adding a field to the DTO changes every write on every table the DTO touches.

`Source/OpenSim.Data/IXInventoryData.cs` declares `XInventoryFolder` at `:32` and
`XInventoryItem` at `:49`. I counted the public instance fields of each in both trees:

| DTO | Pin10 fields | v1.2-rc fields | New at 1.2 |
|---|---|---|---|
| `XInventoryFolder` | 6 | 8 | `thumbnailID` (`:34`), `isFavorite` (`:35`) |
| `XInventoryItem` | 21 | 23 | `thumbnailID` (`:51`), `isFavorite` (`:52`) |

At 1.2 the two new fields are declared **first**, ahead of `folderName` and `assetID`, so
they lead the generated column list. Order is not observable in SQL, which names its columns,
but it is the reason Ferroan's `crates/ferroan-services/src/inventory/model.rs:35-39` note
about field order and table order differing still holds after the pin move.

`Source/OpenSim.Data.MySQL/MySQLGenericTableHandler.cs:84-98` collects
`t.GetFields(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly)` into
`m_Fields`, and `:298-345` builds the write from exactly those fields, ending at `:336`:

```csharp
query = $"replace into {m_Realm} (`" + String.Join("`,`", names.ToArray()) + "`) values (" + String.Join(",", values.ToArray()) + ")";
```

`MySQLXInventoryData.cs:239-247` (item) and `:283-291` (folder) both override `Store` only to
add `IncrementFolderVersion`, and both call `base.Store`, so both go through that statement.
SQLite is the same shape: `Source/OpenSim.Data.SQLite/SQLiteGenericTableHandler.cs:85-99`
collects the fields and `:258-295` builds `"replace into {0} (`" + ...` at `:286`. I diffed
that file between the two revisions: the only changes are a busy timeout on the connection
and a reader lock in `GetAssetPermissions`, so the column-list mechanism is untouched.
PostgreSQL differs: `Source/OpenSim.Data.PGSQL/PGSQLGenericTableHandler.cs:375-482` builds an
`UPDATE {0} SET "c" = :c, ...` over the DTO's fields at `:434-451`, returns true when it
affected a row (`:456-460`), and only then falls through to an
`INSERT INTO {0} ("c","c",...) values (...)` at `:465-470`.

Reads are `select *` on every engine — MySQL at `MySQLGenericTableHandler.cs:123`, `:136`,
`:168`, `:292`; PostgreSQL at `PGSQLGenericTableHandler.cs:196`, `:226`, `:255`, `:345`,
`:362` — but the row decoder walks `m_Fields.Keys`, not the result set's columns
(`MySQLGenericTableHandler.cs:230-259`, `PGSQLGenericTableHandler.cs:287-310`). A column the
DTO does not declare is never read. `CheckColumnNames` (`MySQLGenericTableHandler.cs:101-116`)
does collect the undeclared ones, but only into `m_ColumnNames`, which is used only when the
DTO has a `Data` field (`:261-279`). Neither inventory DTO has one.

Above the store, `Source/OpenSim.Services.InventoryService/XInventoryService.cs` carries the
two values in both directions: `ConvertToOpenSim(XInventoryFolder)` at `:883-896` sets
`ThumbnailID = folder.thumbnailID` (`:887`) and `IsFavorite = folder.isFavorite != 0`
(`:888`); `ConvertFromOpenSim` at `:898-911` writes them back at `:902-903`. The item pair is
at `:913-941` (`:917-918`) and `:943-971` (`:947-948`). `UpdateFolder` at `:566-600` preserves
what is already stored when a request omits it — `:576`
`xFolder.thumbnailID = folder.ThumbnailID ?? check.ThumbnailID ?? UUID.Zero;` and `:577`
`xFolder.isFavorite = (folder.IsFavorite ?? check.IsFavorite ?? false) ? 1 : 0;` — and
`UpdateItem` does the same at `:742-743`. The wire types are nullable precisely for that:
`Source/OpenSim.Framework/InventoryNodeBase.cs:38` `public UUID? ThumbnailID` with the comment
at `:37` "Null means an older writer omitted this field; UUID.Zero explicitly clears it", and
`:41` `public bool? IsFavorite` with `:40` "Null preserves the stored value on update; false
explicitly clears the favorite." The DTO's `isFavorite` is an `int`, so "non-zero means
favourite" is the rule, applied at `:888`, `:903`, `:918` and `:948`.

The two writers that set them are the AIS inventory endpoints.
`Source/OpenSim.Region.ClientStack.LindenCaps/AIS/InventoryThumbnailHandler.cs:128-162`
stores an uploaded image as an asset and then sets `node.ThumbnailID = asset` at `:155` and
saves through `UpdateFolder` or `UpdateItem` at `:156-157`; `:149-152` re-reads the node under
the mutation lock and copies the existing `ThumbnailID` and `IsFavorite` forward so an upload
does not clear a favourite. `AIS/AisMutation.cs:168-186` applies the `thumbnail{asset_id}` and
`favorite{toggled}` fields of a request body, and `:165` shows `favorite` in the list of
fields a body may be refused for.

The same two values also travel the region-to-grid inventory protocol, which is a wire change
rather than a schema one and is named here because it is in the same diff and Ferroan speaks
that protocol too. `Source/OpenSim.Framework/InventoryMetadata.cs:26-32` writes them as the
dictionary keys `ThumbnailID` and `IsFavorite`, and `:34-40` reads them back; `:28` carries
the reason — "Omitting an unknown value lets an older region update an item without erasing
its metadata." `:16-24` writes the viewer-facing XML. Used from
`Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs:747`, `:783`, `:797`,
`:830` and `Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs:358`,
`:374`, `:437`, `:470`, `:745`, `:803`.

**At Pin10 none of this exists.** `Source/OpenSim.Data/IXInventoryData.cs` there declares 6
and 21 fields with no `thumbnailID` and no `isFavorite`. I grepped the whole Pin10 tree for
`thumbnailID|ThumbnailID|isFavorite|IsFavorite` under `Source/**/*.cs` and got **zero**
hits; its seventeen case-insensitive `thumbnail` hits are all AIS documentation saying the
field has no storage and is refused — `AisHandler.cs:580`, `:791-793`, `:1227`,
`AisMutation.cs:157-160`, `AisEnvelope.cs:21`, `:27`. `InventoryNodeBase.cs`,
`XInventoryInConnector.cs` and `XInventoryServicesConnector.cs` have no hits either. So a
Pin10 server cannot be given these columns to read: it has no field to put them in.

#### What Ferroan's store must read, write and leave alone

Ferroan's inventory store is the port of `IXInventoryData` and nothing else —
`crates/ferroan-services/src/inventory/data.rs:4-19` says so, and the legacy
`IInventoryDataPlugin` path (`MySQLInventoryData.cs`, whose hand-written 20-column
`addInventoryItem` REPLACE is at `:441-452`) is not ported. Ferroan holds two
implementations: `InventoryStore` for SQLite and MySQL in `store.rs`, and
`PostgresInventoryStore` for PostgreSQL in `pgsql.rs`.

The column lists are two constants, and they are what every statement is built from:
`crates/ferroan-services/src/inventory/model.rs:45-52` (`FOLDER_COLUMNS`, six names) and
`:56-78` (`ITEM_COLUMNS`, twenty-one names ending `experienceID`). The row structs are
`Folder` at `:82-97` and `Item` at `:101-148`, the latter ending `pub experience_id: Uuid`
at `:147`. **There is no `thumbnail_id` and no `is_favorite` field anywhere in Ferroan.** I
grepped all of `crates/` for `thumbnail|Thumbnail|isFavorite|IsFavorite` and the count is
**zero**, in Rust source, tests and fixtures alike.

What follows from that, per backend:

*Reads.* `store.rs:967-987` builds the projection by naming every column of
`FOLDER_COLUMNS`/`ITEM_COLUMNS`, wrapping the measured ones in a `CASE WHEN (total) <=
MAX_ROW_BYTES` bound, and adding one `ferroan_text_bytes` column. It is deliberately not a
`select *` — the doc at `:957-966` explains that a `select *` would make the driver copy an
oversized cell before the bound could refuse it. `pgsql.rs:66-67` states the same rule for
PostgreSQL — "A read projects every column of the table, quoted, in the `FOLDER_COLUMNS` and
`ITEM_COLUMNS` order" — and `:822` is the `projection()` helper that builds it, used for
example at `:563-565`. On a 1.2 table these projections simply do not name the two new
columns, so **Ferroan reads a 1.2 database correctly and learns nothing about its
thumbnails**. That is not a breakage; it is a gap.

*Writes on SQLite and MySQL.* `store.rs:997-1005` builds
`REPLACE INTO {table} ({names}) VALUES ({markers})` from the same six and twenty-one names,
used at `:458` and `:496`. Ferroan's own module doc already states the consequence at
`crates/ferroan-services/src/inventory/store.rs:46-48`: "A write is a `REPLACE` of every
column of the row, so storing a folder or an item that is already there replaces the whole
row." On a 1.2 schema that sentence is stronger than Ferroan intends it to be. MySQL and
SQLite both implement `REPLACE INTO` as a delete followed by an insert, so a column the
statement does not name comes back at its **default**, not at its previous value. A Ferroan
`StoreItem` against a 1.2 `inventoryitems` table therefore writes
`thumbnailID = '00000000-...'` and `isFavorite = 0` over whatever a C# 1.2 server stored
there. No error, no log line, no bound fires: the row is accepted and the metadata is
silently erased. (The delete-then-insert semantics of `REPLACE INTO` are general engine
behaviour that I did not verify against MySQL's or SQLite's documentation in this pass; the
statement shape is read, and the effect is testable in one query.)

*Writes on PostgreSQL.* `pgsql.rs:667-705` is the port of `PGSQLGenericTableHandler.Store`
and does `UPDATE` then `INSERT`, exactly as the C# does. The `UPDATE` at `:676-686` names
only the cells in `folder_cells` (`:729-741`, six) and `item_cells` (`:746-799`, twenty-one),
so **an existing row's `thumbnailID` and `isFavorite` survive a Ferroan write on
PostgreSQL**. Only a row Ferroan inserts fresh takes the defaults. This is the one backend
where Ferroan-on-1.2 does not destroy the new columns, and the asymmetry is worth knowing
before anyone reasons about "Ferroan writes" as one thing.

*What Ferroan must leave alone.* Nothing in the new columns is a Ferroan obligation while
Ferroan does not implement AIS thumbnails or favourites. It must not, however, keep writing
as if the columns did not exist on MySQL and SQLite, because that is now a destructive act
rather than a neutral one.

*The fixture and the gate.* `fixtures/db/mysql/schema.sql:543-553` declares `inventoryfolders`
with six columns and `:561-586` declares `inventoryitems` with twenty-one, both
`ENGINE=InnoDB DEFAULT CHARSET=utf8mb3`, and `:687` records the version rows the CI database
is loaded with, including `('InventoryStore',8)`. `fixtures/db/postgres/schema.sql:428-435`
and `:442-464` do the same for PostgreSQL with `('InventoryStore', 11)` at `:1485`. Both
fixtures are Pin10-shaped and both would have to grow four columns and a new version row.

#### What an older server does with a row Ferroan wrote

Assume Ferroan has been taught the two columns and writes them, and a Pin10 server shares
the database.

- **Does a column-list-less INSERT/SELECT break?** There is no column-list-less statement.
  Every Pin10 write names the DTO's fields (`MySQLGenericTableHandler.cs:336`,
  `SQLiteGenericTableHandler.cs:286`, `PGSQLGenericTableHandler.cs:466-468`) and every read
  is a `select *` whose decoder walks the DTO's fields (`MySQLGenericTableHandler.cs:230-259`).
  An extra column in the table is invisible to a Pin10 read and absent from a Pin10 write.
  **Nothing breaks.**
- **Does a `SELECT *`-shaped read break?** No, for the reason just given: the decoder never
  asks for a column it does not declare. The one place a Pin10 read *would* break is a
  `select *` into a typed `DataTable`, and the inventory store does not use one.
  (The region store does — see the next subsection.)
- **Does the older server's own migration try to re-add the column and fail?** No.
  `Migration.cs:216-220` reads the recorded version (9), `GetMigrationsAfter(9)` finds
  nothing above it in a resource whose highest `:VERSION` is 8, and `Update` returns. The
  mismatch between the resource's maximum and the recorded version is not an error and is
  not logged above debug (`:591`).
- **What actually happens is worse than a break.** A Pin10 `Store` of an existing row is a
  `REPLACE INTO` naming twenty-one (or six) columns, so the row is deleted and re-inserted
  with `thumbnailID` and `isFavorite` at their defaults. **Pin10 erases a Ferroan-written
  thumbnail on every inventory write**, exactly as Ferroan would erase a C#-written one. On
  PostgreSQL the `UPDATE` path preserves them instead (`PGSQLGenericTableHandler.cs:434-451`),
  so on that engine a mixed grid loses the values only on rows it inserts.
- The AIS endpoints make this reachable from a viewer. A Pin10 server refuses
  `thumbnail{asset_id}` and `favorite{toggled}` for want of storage
  (`AisHandler.cs:580`, `:791-793`, `:1227`; `AisMutation.cs:157-160`), so on a mixed grid a
  viewer that uploads a thumbnail to the Pin10 region gets a refusal and one that reaches the
  1.2 region gets a stored asset — and any Pin10 write to that same item afterwards clears it.

#### Can Ferroan accept both versions here?

Not as the code stands, and not without a decision. `crates/ferroan-db/src/pool.rs:265-274`
demands **exact equality**:

```rust
async fn require_version(&self, store: &str, expected: i32) -> Result<(), DbError> {
    match self.read_version(store).await? {
        Some(found) if found == expected => Ok(()),
        found => Err(DbError::Version { store: store.to_string(), found, expected }),
    }
}
```

called from `require_stores` at `:232-263` (the `migrations` meta row at `:256-257`, the
per-store loop at `:258-261`) from `Pool::open` at `:102-113`. The expected numbers live in
`crates/ferroan-db/src/expected.rs`: `InventoryStore` 8 for MySQL at `:169-170` and 11 for
PostgreSQL at `:261-262`, `XInventoryStore` 3 for SQLite at `:109-110`. A grid whose
InventoryStore is at 9 or 12 makes every Ferroan service that opens a pool fail with
`store InventoryStore is at version 9; this build expects 8`
(`crates/ferroan-db/src/error.rs:74-81`). `crates/ferroan-db/src/lib.rs:4-13` states the
policy: Ferroan "refuses to start when a store's version is not the one Tranquillity at
TRANQUILLITY_REVISION would have migrated to. **This crate does not run migrations.**"

So the honest answer to "can Ferroan accept both during an upgrade" is: **one, and the choice
is binary, because the gate compares equality and the catalog holds one number per store.**
The three options and their costs:

1. **Move the catalog to 1.2 and accept only 1.2.** Seven of the catalog's numbers change:
   MySQL `InventoryStore` (`expected.rs:169-170`, 8 to 9), MySQL `RegionStore` (`:185-186`,
   71 to 72), MySQL `os_groups_Store` (`:209-210`, 5 to 6), PostgreSQL `InventoryStore`
   (`:261-262`, 11 to 12), PostgreSQL `RegionStore` (`:277-278`, 62 to 63), SQLite
   `XInventoryStore` (`:109-110`, 3 to 4) and SQLite `RegionStore` (`:93-94`, 48 to 49).
   PostgreSQL `AuthStore` (`:225-226`), `FriendsStore` (`:241-242`), `UserAccount`
   (`:281-282`) and `os_groups_Store` (`:297-298`) do not move, for the reasons given in the
   two sections above. `TRANQUILLITY_REVISION` changes at `crates/ferroan-db/src/lib.rs:39`,
   and the CI test `expected.rs:334-378`
   (`catalog_matches_the_pinned_checkout_when_it_is_present`, which needs `FERROAN_REF` and
   whose HEAD must equal the pin) re-verifies all of it. Cost: a Ferroan build will not start
   against a grid still on Pin10, so the upgrade has to be one-directional and the rollback
   path is "run the C# server again". Cost also: the store code has to grow the two fields,
   the two column lists, the projections and the cell builders, and the fixtures and the
   cross-read oracles with them.
2. **Widen the gate to a range.** `require_version` would have to accept a set, and
   `expected.rs` would have to carry one. Cost: Ferroan then runs correctly against two
   schemas whose write statements differ — a Ferroan built for 1.2 writing to a Pin10 table
   would fail on an unknown column, and a Ferroan built for Pin10 writing to a 1.2 table
   would silently reset the new columns as described above. A range therefore has to be
   paired with per-version statement building, which is the expensive part, not the gate.
   This is the option that actually buys a mixed grid, and it is much more work than
   changing a constant.
3. **Leave the gate at Pin10 and let the grid upgrade around Ferroan.** Cost: Ferroan cannot
   run on the upgraded grid at all, which for a grid that has already moved to 1.2 means
   Ferroan is out until option 1 or 2 lands.

The version row each store records is the only thing the gate reads
(`crates/ferroan-db/src/pool.rs:276-280`, `SELECT version FROM migrations WHERE name = ?`
with a `$1` form for PostgreSQL), and there is exactly one row per store because
`InsertVersion`/`UpdateVersion` (`Migration.cs:445-455`) keep one. Nothing in Ferroan records
a second version, and nothing in the C# schema does either.

### Task inventory: `primitems.thumbnailID`

#### The columns

One column, on one table, per engine, `NOT NULL` with the zero-uuid default and no
`isFavorite` companion — task inventory has no favourites.

| Engine | Column | Type | Null | Default | Migration |
|---|---|---|---|---|---|
| MySQL | `primitems.thumbnailID` | `char(36)` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` | `Source/OpenSim.Data.MySQL/Resources/RegionStore.migrations:600-603` |
| PostgreSQL | `primitems."thumbnailID"` | `uuid` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` | `Source/OpenSim.Data.PGSQL/Resources/RegionStore.migrations:1338-1341` |
| SQLite | `primitems.thumbnailID` | `char(36)` | NOT NULL | `'00000000-0000-0000-0000-000000000000'` | `Source/OpenSim.Data.SQLite/Resources/RegionStore.migrations:472-475` |

`RegionStore.migrations:600` carries the comment `#----- task inventory thumbnails`, and the
other two carry the same comment. None of the three uses `IF NOT EXISTS`, for the reason
given above.

One step sits below each of these and is *not* new relative to Pin10: MySQL `:VERSION 71` at
`:593-598`, PostgreSQL `:VERSION 62` at `:1331-1336` and SQLite `:VERSION 48` at `:464-470`
all add the `landaccesslist_landuuid` and `land_regionuuid` indexes. They are at Pin10's
maximum (71, 62, 48) and are therefore already in `expected.rs` at `:185-186`, `:277-278`
and `:93-94`. So the only `RegionStore` step Ferroan does not know is the thumbnail one, and
the release notes' "RegionStore 71-72", "62-63" and "47-49"
(`Docs/RELEASE_NOTES_1.2.md:167`, `:173`, `:175`) list ranges whose first number Ferroan
already covers. A side observation from the same three steps: the MySQL `CREATE INDEX` at
`:596-597` has no `IF NOT EXISTS` while the PostgreSQL (`:1334-1335`) and SQLite (`:468-469`)
ones do. It cannot bite, because a recorded version is never re-run, but it is the same
omission as the new steps carry.

#### Who reads and writes it in C# at v1.2-rc

Unlike inventory, `primitems` is not written through the generic handler. Each engine's
simulation data class hand-writes the statement.

- **MySQL.** `Source/OpenSim.Data.MySQL/MySQLSimulationData.cs:2074-2130`
  `StorePrimInventory` deletes at `:2086` and inserts at `:2099-2112`, naming **twenty-one**
  columns and ending `experienceID, thumbnailID` at `:2106`. The parameter is filled by
  `FillItemCommand` at `:1805-1829`, whose `thumbnailID` parameter is at `:1828`. The reader
  is `BuildItem` at `:1326-1365`, which reads `taskItem.ThumbnailID =
  DBGuid.FromDB(row["thumbnailID"]);` at `:1356` inside a `try` whose `catch` logs and
  **rethrows** at `:1360-1364`. The named read is at `:526`. The `RegionStore` migration runs
  at `:97`.
- **PostgreSQL.** `Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs:555` deletes and
  `:568-573` inserts, with `"thumbnailID"` in the column list at `:571` and `:thumbnailID`
  in the values at `:573`; the parameters come from `CreatePrimInventoryParameters` at
  `:1617-1645`, `:1642` being the thumbnail. Reads at `:230`, `:265` and `:1603`.
- **SQLite.** `Source/OpenSim.Data.SQLite/SQLiteSimulationData.cs:51` declares
  `itemsSelect = "select * from primitems"`, opened at `:126-127` into a `SQLiteDataAdapter`,
  and `Commit` at `:1160-1186` calls `itemsDa.Update(ds, "primitems")` at `:1168`. The
  `DataTable`'s shape is declared by `createItemsTable()` at `:1443-1476`, whose
  `createCol(items, "thumbnailID", typeof(String));` is at `:1471`. `fillItemRow` writes
  `row["thumbnailID"] = taskItem.ThumbnailID.GetValueOrDefault().ToString();` at `:2435`. The
  `RegionStore` migration runs at `:151`.

`Source/OpenSim.Framework/TaskInventoryItem.cs:126` declares `public UUID? ThumbnailID`, so
the nullability convention of the inventory nodes carries over: null means the writer omitted
it, and the SQLite path's `GetValueOrDefault()` at `:2435` turns a null into the zero uuid
rather than a SQL null.

#### What Ferroan's store must read, write and leave alone

Ferroan writes `primitems` in three places, one per backend, each a hand-written INSERT
naming the pin's columns in the pin's order:

- `crates/ferroan-scene/src/persist.rs:1347-1386` — `insert_item`, the INSERT at
  `:1353-1358` naming **twenty** columns ending `experienceID` at `:1357`, with the binds at
  `:1362-1381` ending `uuid_text(item.experience_id)` at `:1381`. The deletes are at `:1075`
  and `:1105`.
- `crates/ferroan-scene/src/persist_mysql.rs:125-129` — `MYSQL_INSERT_PRIMITEMS`, the same
  twenty columns, its doc at `:123-124` naming `StorePrimInventory`'s insert as "20 columns,
  the pin's order". The delete is at `:615`.
- `crates/ferroan-scene/src/persist_pgsql.rs:218-222` — `PGSQL_INSERT_PRIMITEMS`, the same
  twenty quoted columns ending `"experienceID"` at `:220`, with `PGSQL_DELETE_PRIMITEMS` at
  `:225-226`.

So Ferroan's task-inventory write is a **plain INSERT after a DELETE**, on all three
backends, not a REPLACE. That is a materially better position than the inventory store's:
because the row is deleted first, there is no pre-existing row whose unlisted columns could
be reset, and because the INSERT names twenty columns the new column simply takes its
default. **A Ferroan write against a 1.2 `primitems` table stores `thumbnailID` as the zero
uuid and does not error.** It does not erase anything, because there is nothing left to
erase. The cost is the same as for inventory: Ferroan cannot carry a thumbnail it did not
write.

Ferroan's `primitems` reader is the other half. `persist.rs` and its two siblings read the
table back into `InventoryItem`; the field list Ferroan reads is the one it writes, so a
1.2 row's `thumbnailID` is ignored on the way in. I did not trace the read side line by line
for this section — **not checked** beyond the INSERT/DELETE statements above.

The fixtures carry the same shape: `fixtures/db/mysql/schema.sql:830-853` declares
`primitems` with twenty columns ending `experienceID` at `:850` and
`ENGINE=InnoDB DEFAULT CHARSET=latin1`, and `fixtures/db/postgres/schema.sql:700-722`
declares it with `"experienceID"` last at `:721`.

#### What an older server does with a row Ferroan wrote

- **MySQL.** Pin10's `StorePrimInventory` inserts twenty columns and its `BuildItem` reads
  the columns it knows. An extra `thumbnailID` column in the table is ignored on read and
  takes its default on write. The delete-then-insert at `:2086` and `:2099-2112` means a
  Pin10 write **replaces** a Ferroan row outright, so a thumbnail Ferroan stored is gone —
  but so is every other column Ferroan did not share, and that is already true today for the
  twenty columns both know. Nothing errors.
- **PostgreSQL.** Same: `PGSQLSimulationData` deletes at `:555` and inserts at `:568-573`.
  Nothing errors.
- **SQLite.** Here the answer differs, and it is the one case in this section where a
  `select *`-shaped read can break. Pin10's `itemsSelect` is `select * from primitems`
  (`SQLiteSimulationData.cs:51`) filled into a `DataTable` whose columns `createItemsTable()`
  declares, and `Commit` pushes that `DataTable` back with `itemsDa.Update` at `:1168`. If
  the physical table has a column the `DataTable` does not declare, the `UPDATE` the adapter
  generates does not name it, so the column keeps its value — but if the physical table
  *lacks* a column the `DataTable` declares, `fillItemRow`'s assignment at `:2435` succeeds
  on the in-memory row and the generated `UPDATE` then names a column the table does not
  have, and the whole `Commit` fails. That is the failure mode of a 1.2 build against a
  RegionStore-48 database whose version 49 step failed and was recorded as done, not of a
  Pin10 build against a 1.2 database. I did not run it — **inferred from the adapter pattern
  and the declared `DataTable`**, not observed.
- **Migration.** As for inventory: a Pin10 server sees recorded version 72, finds nothing
  above it, and does nothing (`Migration.cs:216-220`).

#### Can Ferroan accept both versions here?

Same gate, same answer. `expected.rs:185-186` says MySQL `RegionStore` 71 and `:277-278`
says PostgreSQL 62; SQLite's is at `:93-94`, 48. A 1.2 grid is at 72, 63 and 49. Ferroan
refuses to open a pool. And because Ferroan's write is an INSERT that does not name the new
column, **the compatibility risk here is one-directional and small**: a Ferroan that learned
the column would write it, and a Pin10 that meets it would ignore it on read and default it
on write. The expensive part of accepting 1.2 for `RegionStore` is not the store code, it is
that `RegionStore` is the store every region asset file is gated on
(`crates/ferroan-region/src/objects.rs:312`, `crates/ferroan-region/src/terrain_save.rs:111`,
`crates/ferroan-region/src/light_share_push.rs:578` all call `Pool::open(..., &["RegionStore"])`),
so the catalog move takes every region down at once.

### `os_groups_Store` version 6: the eight tables in utf8mb4

This step adds no column. It rewrites the character set of eight tables, and its whole
effect is on comparison and on index space.

#### The eight tables and what changes

`Source/OpenSim.Data.MySQL/Resources/os_groups_Store.migrations:148-167`: `:VERSION 6` at
`:148`, `BEGIN;` at `:150`, an explanatory comment at `:152-157`, eight
`ALTER TABLE ... ROW_FORMAT=DYNAMIC, CONVERT TO CHARACTER SET utf8mb4 COLLATE
utf8mb4_general_ci;` at `:158-165`, `COMMIT;` at `:167`. The eight are `os_groups_groups`
(`:158`), `os_groups_membership` (`:159`), `os_groups_roles` (`:160`),
`os_groups_rolemembership` (`:161`), `os_groups_invites` (`:162`), `os_groups_notices`
(`:163`), `os_groups_principals` (`:164`) and `os_groups_bans` (`:165`) — the same eight
handlers `Source/OpenSim.Data.MySQL/MySQLGroupsData.cs:41-48` declares and `:52-59`
constructs.

Before the step the tables are inconsistent. `os_groups_groups` (`:5-21`) declares
`Name varchar(255) CHARACTER SET utf8` at `:8` and `Charter text CHARACTER SET utf8` at
`:9` inside a table that is `DEFAULT CHARSET=latin1` at `:21`; `os_groups_roles` (`:37-46`)
has `Name`, `Description` and `Title` all `varchar(255) CHARACTER SET utf8` at `:40-42`;
`os_groups_notices` (`:69-84`) has `Subject varchar(255) CHARACTER SET utf8` at `:74` and
`Message text CHARACTER SET utf8` at `:75`, with `FromName` and `AttachmentOwnerID` left in
the table's latin1; `os_groups_membership` (`:24-34`), `os_groups_rolemembership` (`:49-55`),
`os_groups_invites` (`:58-66`), `os_groups_principals` (`:86-90`) and `os_groups_bans`
(`:139-144`) are all plain latin1. `utf8` in MySQL is utf8mb3: three bytes per character, so
no emoji and no non-BMP character can be stored at all. The comment at `:152-153` says
exactly that — "an emoji anywhere, or a non-Latin sender, attachment or avatar name, could
not be stored."

#### `ROW_FORMAT=DYNAMIC` and the index prefix

The comment at `:156` gives the reason: "ROW_FORMAT=DYNAMIC lets an older table hold the
longer utf8mb4 keys (PrincipalID is varchar(255))." The arithmetic is worth writing out
because it is what makes the step failable. Under utf8mb4 a character takes up to four
bytes, so the indexed `varchar(255)` columns go from 255 bytes to 1020:

| Table | Indexed key | Columns | Bytes at utf8mb4 |
|---|---|---|---|
| `os_groups_groups` | `UNIQUE KEY Name` (`:19`) | `Name` varchar(255) | 1020 |
| `os_groups_groups` | `FULLTEXT KEY Name_2` (`:20`) | `Name` varchar(255) | 1020 |
| `os_groups_membership` | `PRIMARY KEY (GroupID,PrincipalID)` (`:32`) | char(36) + varchar(255) | 144 + 1020 = 1164 |
| `os_groups_membership` | `KEY PrincipalID` (`:33`) | varchar(255) | 1020 |
| `os_groups_rolemembership` | `PRIMARY KEY (GroupID,RoleID,PrincipalID)` (`:53`) | char(36) + char(36) + varchar(255) | 144 + 144 + 1020 = 1308 |
| `os_groups_invites` | `UNIQUE KEY PrincipalGroup` (`:65`) | char(36) + varchar(255) | 1164 |
| `os_groups_principals` | `PRIMARY KEY (PrincipalID)` (`:89`) | varchar(255) | 1020 |
| `os_groups_bans` | `PRIMARY KEY (GroupID,PrincipalID)` (`:143`) | char(36) + varchar(255) | 1164 |

Every one of those exceeds 767 bytes, the InnoDB index-prefix limit for the COMPACT and
REDUNDANT row formats, and all of them sit under 3072, the DYNAMIC limit with large index
prefixes enabled. **The 767 and 3072 figures are background knowledge about InnoDB that I did
not verify against MySQL's documentation in this pass; the byte arithmetic is computed from
the declarations above, which I did read.** A server that cannot give DYNAMIC its 3072-byte
prefix refuses the `ALTER`, the step fails, and by property 2 above it is recorded as done
and never retried.

That is the failure `MySQLGroupsData.cs:65-87` exists to report. Its doc at `:65-69` says it
plainly: "os_groups_Store version 6 converts the groups tables to utf8mb4. A failed
migration step is recorded as done (Migration.Update), so if the conversion failed (for
example on a server without large index prefixes) it is never tried again: say so at start,
with what to run." The constructor runs it once per process, guarded by
`Interlocked.Exchange(ref s_charsetChecked, 1)` at `:61-62` over the static at `:39`;
`WarnIfNotUtf8mb4` at `:70-87` asks `TablesNotUtf8mb4` (`:90-103`, an
`information_schema.COLUMNS ... CHARACTER_SET_NAME <> 'utf8mb4'` query) and warns at `:77-81`
naming the floor — "On MySQL 5.7 or MariaDB 10.2 or later with large index prefixes" — and
the exact `ALTER TABLE <table> ROW_FORMAT=DYNAMIC, CONVERT TO CHARACTER SET utf8mb4 COLLATE
utf8mb4_general_ci;` to run by hand. The whole check is inside a `try` whose `catch` logs at
debug (`:83-86`), so a database the server cannot inspect produces no warning at all.

#### The engine-version floor

`Docs/RELEASE_NOTES_1.2.md:171-172`: "It needs MySQL 5.7 or MariaDB 10.2 or later." That
matches the warning's wording at `MySQLGroupsData.cs:79`. What the floor is *for* is the
prefix question above: 5.7 and MariaDB 10.2 are where DYNAMIC with large index prefixes is
the default. I did not check any MySQL release notes, so this is the two sources agreeing
with each other, not with the vendor.

#### The collation choice

`utf8mb4_general_ci`, chosen over `utf8mb4_unicode_520_ci`, and the comment at `:153-156`
gives the reason in one sentence: "utf8mb4_general_ci compares every name that could be
stored before exactly as utf8_general_ci did, so rebuilding the unique Name key cannot find
two names equal that were not (a collation such as utf8mb4_unicode_520_ci would make
"Strasse" and "Straße" one name)."

That is a decision about the `UNIQUE KEY Name` at `:19`, and it is the right one to notice:
a collation with more equivalences than the old one could make two rows that were both
storable become one, and `CONVERT TO CHARACTER SET` rebuilding a unique index would then
**fail** on the duplicate. Choosing `general_ci` keeps the equivalence classes of the old
`utf8_general_ci`/`utf8mb3_general_ci` and only widens the character range. The consequence
the comment states at `:156` is the one that reaches users: "Names that differ only by an
emoji count as one name." The release notes repeat it at `Docs/RELEASE_NOTES_1.2.md:170-171`.
`general_ci` ignores characters it has no weight for, which is why two names differing only
by an emoji collide; I did not verify the weight table, so **the mechanism is the
comment's, not mine**.

#### What Ferroan does with group names, and what this breaks

Ferroan's group store is `crates/ferroan-services/src/groups/`, and its MySQL half is a
one-for-one port of `MySQLGroupsData` and its eight handlers —
`crates/ferroan-services/src/groups/mysql.rs:37-39` says so, and names the version it was
ported against: "the port of `MySQLGroupsData` and its eight `MySqlGroups*Handler` classes
over `MySQLGenericTableHandler`, on `os_groups_Store` version 5."

Group names reach Ferroan three ways, and none of them compares a name in Rust:

1. **Uniqueness on create.** `crates/ferroan-services/src/groups/service.rs:884-903`
   `create_group` checks `if self.store.retrieve_group_by_name(name).await?.is_some()` at
   `:898` and answers `(Uuid::nil(), "A group with that name already exists")` at `:899-902`.
   That is the port of `Addons/OpenSim.Addons.Groups/Service/GroupsService.cs:192-194`. The
   lookup is a SQL equality: `crates/ferroan-services/src/groups/mysql.rs:356-361`
   `retrieve_group_by_name` calls `self.get(&GROUPS, &["Name"], &[name])`, which builds a
   `SELECT` over `os_groups_groups` with `Name` bound as a parameter and compared with `=`.
   **The comparison is the column's collation, so Ferroan inherits whatever the column says
   and does not decide anything itself.** The same is true of the search: `retrieve_groups` at
   `:368-382` and its `SearchListed` counterpart bind a `LIKE` pattern escaped with `!`
   (`crates/ferroan-services/src/groups/mysql.rs:122` `pub const LIKE_ESCAPE: char = '!';`),
   the port of `MySQLGroupsData.cs:439-447`.
2. **The eight tables' text columns.** `crates/ferroan-services/src/groups/model.rs:102-138`
   declares `GROUPS` with its twelve columns and the eleven the DTO's `Data` carries, and the
   seven further `Table` constants — `MEMBERSHIP` at `:141`, `ROLES` at `:164`,
   `ROLEMEMBERSHIP` at `:181`, `INVITES` at `:192`, `NOTICES` at `:202`, `PRINCIPALS` at
   `:234` and `BANS` at `:244` — cover the other seven tables. Writes are `REPLACE` of the
   declared fields plus the `Data` keys
   (`crates/ferroan-services/src/groups/store.rs:977-1009`,
   `crates/ferroan-services/src/groups/mysql.rs:1037-1066`). Version 6 adds no column, so
   **nothing in Ferroan's groups write path changes**.
3. **Nothing case-folds.** I grepped for `to_lowercase`, `to_uppercase`,
   `eq_ignore_ascii_case` and `to_ascii_lowercase` under a group filter across `crates/` and
   found no Rust-side case folding of a group name. The only case-insensitive comparison in
   the C# counterpart is the Hypergrid import, `Addons/.../FlotsamGroupsImport.cs:123` with
   `StringComparer.OrdinalIgnoreCase`; whether Ferroan ports that import is **not checked**.

So there is no case or emoji assumption in Ferroan's group *logic* that version 6 breaks.
There are six places where Ferroan's group *documentation, tests and fixtures* assume the
Pin10 schema, and all six go stale:

- `crates/ferroan-services/src/groups/mysql.rs:37-39` — "on `os_groups_Store` version 5".
- `crates/ferroan-services/src/groups/mysql.rs:45-51` — the search's insensitivity "comes
  from the `Name` column's `utf8mb3_general_ci` collation, so `CAFÉ` answers `cafe` and
  `OFF` answers `off`". After version 6 the collation is `utf8mb4_general_ci`. The claim
  about case and accent folding probably still holds — `general_ci` to `general_ci` keeps
  the equivalence classes, per the migration comment — but **the named collation is wrong
  and I did not measure the new one**.
- `crates/ferroan-services/src/groups/mysql.rs:350-355` — "`Name` is `varchar(255)` in
  `utf8mb3`, so the `utf8mb3_general_ci` collation compares it case- and
  accent-insensitively: `mixedcase name` answers the row stored as `MixedCase Name`, and
  `cafe` the row stored as `CAFÉ`. The SQLite store compares as BINARY and answers neither."
- `crates/ferroan-services/src/groups/mysql_tests.rs:2730-2750` — **this one inverts.** The
  test stores a group named `"emoji \u{1F98A}"` and asserts that the C# plugin answers
  `false` (`:2739-2742`) and that Ferroan answers `StoreError::Db` (`:2743-2750`), under the
  comment at `:2730-2731` "A four-byte character cannot reach a utf8mb3 column. The plugin
  swallows MySQL's refusal and answers false; this store reports it." Against a utf8mb4
  column the name is storable, the plugin succeeds, and both assertions fail. Same file,
  `:289-290`, `:1361` and `:1816` carry the same utf8mb3 premise in comments.
- `crates/ferroan-services/src/groups/mysql_tests.rs:6-19` documents the gate these tests
  run behind: they need `FERROAN_MYSQL_URL` to name "a database the `os_groups_Store`
  version 5 migration has produced", and `:256-257` enforces it —
  `if let Err(error) = pool.require_stores(&["os_groups_Store"]).await { panic!("the
  database is not at os_groups_Store version 5: {error}") }`. **A 1.2-migrated database
  fails this panic**, because `require_stores` demands equality with `expected.rs:209-210`'s
  5 and the database is at 6. The groups MySQL cross-read cannot run against a 1.2 database
  until the catalog moves.
- `fixtures/db/mysql/schema.sql:705-721` declares `Name varchar(255) CHARACTER SET utf8mb3
  COLLATE utf8mb3_general_ci` at `:708` and `Charter text ... utf8mb3 ...` at `:709` in a
  table that is `DEFAULT CHARSET=latin1` at `:721`, and `:687` records
  `('os_groups_Store',5)`. `crates/ferroan-db/src/expected.rs:209-210` says MySQL
  `os_groups_Store` 5.

One further consequence worth naming, because it is a behaviour change rather than a stale
comment. Under `utf8mb3_general_ci` a name of 255 characters could hold at most 255 BMP
characters; under `utf8mb4_general_ci` the same `varchar(255)` holds 255 characters of any
kind, so **the maximum number of bytes a group name can occupy in the table nearly
quadruples**, and the `UNIQUE KEY Name` index entry with it. Ferroan bounds what it stores
and reports bounds through `ferroan_diag` (`crates/ferroan-services/src/groups/store.rs:139-155`
carries `MAX_STORE_ROWS` and `MAX_STORE_ROW_BYTES`, and `:937` and `:953` report
`GROUPS_STORE_ROWS` and `GROUPS_STORE_ROW_BYTES`). Whether any of those bounds is expressed
in characters where the column is now four bytes per character, and whether the bound's
documentation file under `docs/limits/` would need a new row, is **not checked**.

### The PostgreSQL steps changed in place

Three resources edit steps that live databases have already run. This is the change most
likely to be missed, because the version numbers do not move: a database that says
`AuthStore 3` stays at 3.

#### What the edits are

`Source/OpenSim.Data.PGSQL/Resources/AuthStore.migrations`, `:VERSION 2` at `:21`. At Pin10
the body was a bare `INSERT INTO auth (...) SELECT ... FROM users where exists (Select * from
information_schema.tables where table_name = 'users');`. At 1.2 it is wrapped:

```
DO $migration$
BEGIN
  IF to_regclass('users') IS NOT NULL THEN
    EXECUTE $copy$
INSERT INTO auth (...) SELECT ... FROM users ...
    $copy$;
  END IF;
END
$migration$;
```

(`:28-39`), with the comment at `:23-24` giving the reason: "Copies the rows of the "users"
table of a version before 0.7. A database this store created never had that table: the copy
is skipped, instead of failing and being recorded as done on every new database."

`FriendsStore.migrations` is the same edit over `userfriends`: `:VERSION 2` at `:14`, the
comment at `:16-17`, the `DO $migration$` block at `:21-30` guarding on
`to_regclass('userfriends')` at `:23`.

`UserAccount.migrations` gets the same guard on `users` at `:VERSION 2` (`:14`, comment
`:16-17`, block `:21-36`), **and** two later steps change:

- `:VERSION 6` at `:70`, adding `"DisplayName" varchar(31) NULL` and `"NameChanged" integer
  NULL DEFAULT 0`. Pin10 had `ALTER TABLE UserAccounts ADD "DisplayName" ...;` and
  `... ADD "NameChanged" ...;`. 1.2 has `ADD COLUMN IF NOT EXISTS` at `:78-79`, with the
  comment at `:74`: "IF NOT EXISTS: v1.1.2 did not start on PostgreSQL until both columns
  were added by hand."
- `:VERSION 7` at `:83`, adding `"UserCountry" varchar(100) NOT NULL DEFAULT ''`. Same
  change, comment at `:87`: "IF NOT EXISTS: v1.1.2 already stored UserCountry when an
  account had one, so its database may have the column."

I diffed all three files between the two revisions to confirm these are the only changes;
the diffs are exactly the guards above and nothing else.

The version *numbers* are unchanged, and that is the whole reason this edit is invisible to a
migrated database. They are not the only thing that did not change and the only thing that
did: `UserAccount.migrations`' `:VERSION 2` marker is at line 14 in both trees, but the step
below it grew by eleven lines, so `:VERSION 6` moved from line 59 at Pin10 to line 70 at
v1.2-rc and `:VERSION 7` from 71 to 83. A reader diffing the files by line number will see
movement; a reader diffing them by version number will see none, and the version number is
the only one `Migration.cs` reads.

#### What breaks for a database that already recorded those versions as done

**Nothing, and that is the point.** By property 1, `Migration.cs:216-220` reads the recorded
version, `GetMigrationsAfter` finds nothing strictly above it, and `Update` returns. A
database at `AuthStore 3` never re-runs `:VERSION 2`; a database at `UserAccount 7` never
re-runs `:VERSION 6` or `:VERSION 7`. The edited text is dead on every database that has
already passed those versions.

What the edits fix is the *other* database: one that is **below** the version and has not
yet run the step. Before the edit, a PostgreSQL database created by 1.0-era code — one with
no `users` table, because `AuthStore` and `UserAccount` created `auth` and `UserAccounts`
themselves — would run `:VERSION 2`, fail on `FROM users`, log the warning at
`Migration.cs:247-248`, roll back, and **record version 2 as done anyway**. Every new
PostgreSQL database therefore carried a spurious migration warning at first start, and the
`users` rows of a genuinely old database were copied only if the step happened to run before
someone noticed the warning. The guard makes the step succeed trivially on a new database so
the warning stops, and `IF NOT EXISTS` makes 6 and 7 succeed on a v1.1.2 database whose
columns were added by hand.

So for a grid upgrading: **the in-place edits change nothing for a database that has already
migrated, and remove a false warning for one that has not.** There is no data-migration risk
here. The risk is the opposite one — an operator who read the old warning, concluded the
migration was broken, and hand-added the columns, is now covered by `IF NOT EXISTS` rather
than by a failure. That is the intended outcome.

One thing to be clear about, because it is easy to read the opposite into the diff: these
edits do **not** make a failed step recoverable. Property 2 still holds. If `:VERSION 6`
fails for some other reason on a database at 5, it is recorded as 6 done and
`DisplayName`/`NameChanged` are absent forever, with no retry. `IF NOT EXISTS` only removes
one specific cause of failure.

#### What this means for Ferroan

Ferroan's catalog already matches the post-edit numbers, because the edits moved no version:
`crates/ferroan-db/src/expected.rs:225-226` says PostgreSQL `AuthStore` 3 and 1.2's maximum
is 3; `:241-242` says `FriendsStore` 3 and 1.2's is 3; `:281-282` says `UserAccount` 7 and
1.2's is 7. **These three need no change in the catalog.** `fixtures/db/postgres/schema.sql`
agrees, recording `('AuthStore', 3)` at `:1476`, `('FriendsStore', 3)` at `:1480` and
`('UserAccount', 7)` at `:1490`.

Ferroan's `auth` and `friends` stores are `crates/ferroan-services/src/auth/` and
`crates/ferroan-services/src/friends/`. Whether either reads the `users` or `userfriends`
tables, or carries a copy step of its own, is **not checked** — the migration resources are
the pin's to run and Ferroan does not run migrations (`crates/ferroan-db/src/lib.rs:4-13`),
so the only Ferroan-side question is whether a Ferroan-built schema would ever contain a
`users` table for the guard to find. I did not look for one.

### Can Ferroan accept both schema versions during a grid's upgrade?

The short answer is **no, not with the current design, and the design is deliberate.**
`crates/ferroan-db/src/lib.rs:4-13` states it: Ferroan "refuses to start when a store's
version is not the one Tranquillity at `TRANQUILLITY_REVISION` would have migrated to. **This
crate does not run migrations.**" `crates/ferroan-db/src/pool.rs:265-274` implements that as
equality, `crates/ferroan-db/src/expected.rs:4-13` explains that each number is "the highest
`:VERSION` in that backend's resource" and that the arrays are "what a service checks at
runtime, including on CI, where that checkout is not present", and
`expected.rs:334-378` has a CI test that re-reads the pinned checkout and re-derives every
number, so the catalog cannot drift from the pin silently.

The consequence for an upgrade is that **the version row is a single-valued handshake**. A
grid moving from Pin10 to 1.2 moves every store's row at once, the first 1.2 server to start
takes the store lock (property 4) and runs the steps, and from that moment a Ferroan build
pinned to Pin10 will not open a pool against that database. There is no window in which both
are happy, because there is no version at which both catalogs agree.

| Option | What changes | What it costs | What it buys |
|---|---|---|---|
| A. Move the catalog to 1.2 | Seven numbers in `expected.rs` — `:169-170`, `:185-186`, `:209-210`, `:261-262`, `:277-278`, `:109-110`, `:93-94`; `TRANQUILLITY_REVISION` at `crates/ferroan-db/src/lib.rs:39`; both fixture schemas; the store code for the four inventory columns and `primitems.thumbnailID`; the groups tests and docs listed above | One-directional. A Ferroan at 1.2 will not start on a grid still at Pin10, so rollback means running the C# server. The inventory store's `REPLACE` has to name the two new columns or it keeps erasing them on MySQL and SQLite. The groups MySQL cross-read has to be re-pointed at a 1.2 database or it keeps panicking at `mysql_tests.rs:256-257` | Ferroan runs on the upgraded grid, and the CI test at `expected.rs:334-378` proves the catalog matches the pin |
| B. Widen the gate to a range | `require_version` at `pool.rs:265-274` accepts a set; `expected.rs` carries two numbers per store; every statement builder becomes version-aware | The real cost. A range without version-aware statements is worse than either single version: a 1.2-built Ferroan writing to a Pin10 table fails on an unknown column, and a Pin10-built Ferroan writing to a 1.2 table silently resets `thumbnailID` and `isFavorite` on MySQL and SQLite. Both halves have to be built and both have to be tested against both schemas | A genuinely mixed grid during the upgrade window |
| C. Do nothing until 1.2 is final | nothing | Ferroan cannot run on a grid that has already upgraded. If the maintainer's 29 December decision to move the pin lands before a Ferroan build does, Ferroan is out on that grid | Time, and the certainty of building against a final 1.2 rather than an rc |

A cost that applies to all three options and is easy to miss: **Ferroan's port comments cite
the pin's line numbers, so a pin move stales every one of them at once.** The mechanism is
visible in the groups store. `crates/ferroan-services/src/groups/mysql.rs:47` cites
"`SearchListed` (`MySQLGroupsData.cs` 392-400)", which is exactly where `SearchListed` is at
Pin10 — I checked, it is at `:392-400` there and has moved to `:439-447` at v1.2-rc, because
the charset-check code at `MySQLGroupsData.cs:39-103` was inserted above it. The same is true
of `crates/ferroan-services/src/inventory/model.rs:38`, which cites `IXInventoryData.cs`
65-67 for the order of `avatarID` and `parentFolderID`: at Pin10 those three lines are
`inventoryID` (`:65`), `avatarID` (`:66`) and `parentFolderID` (`:67`), and at v1.2-rc the
same three are `:69-71`, shifted by exactly the two fields the new step's DTO gained. And it
is true of the `MySQLGenericTableHandler.cs` 292-339 and 70-81 citations at
`crates/ferroan-services/src/groups/mysql.rs:1038` and
`crates/ferroan-services/src/inventory/store.rs:58-59`. None of those is wrong today. All of
them are wrong the day `TRANQUILLITY_REVISION` moves, and `AGENTS.md` section 1 requires a
port to name the files and revision it followed, so this is bookkeeping the pin move forces
rather than optional cleanup. It is not a schema question and it is not in the table above,
but it belongs to the same decision.

Two things about option B are worth saying plainly, because they are the parts the brief asks
about and they are not obvious from the gate itself.

**A Ferroan that writes a column the old server's INSERT does not know is not a failure — it
is a silent default.** On MySQL and SQLite the old server's write is a `REPLACE INTO` naming
its own columns (`MySQLGenericTableHandler.cs:336`, `SQLiteGenericTableHandler.cs:286`,
`MySQLSimulationData.cs:2099-2112`, `PGSQLSimulationData.cs:568-573`), so the new column
comes back at its default on every write. On PostgreSQL the `UPDATE`-then-`INSERT` path
(`PGSQLGenericTableHandler.cs:434-451`) preserves it. Nothing logs, nothing errors, and the
loss is only visible when a viewer's thumbnail disappears. A version range that does not
also make Ferroan's statements version-aware converts a startup refusal into data loss, which
is a worse failure mode than the one Ferroan has today.

**The version row is per store, so the three stores move independently.** A grid can be at
`InventoryStore 9` and `RegionStore 71` if only the inventory service has been restarted, and
Ferroan's gate is per store too (`pool.rs:258-261` loops over the stores that service names,
and a region names only `RegionStore` — `crates/ferroan-region/src/objects.rs:312`). So the
catalog move does not have to be atomic across stores, but it does have to be atomic per
service: the moment one Ferroan service is built for 1.2, the stores it names must be at 1.2
or it will not start.

### Open questions

Each carries a recommendation. None of these is decided here.

1. **Does the pin move before or after Ferroan's inventory store learns the two columns?**
   Recommendation: after. The catalog move (option A) is cheap; the store change is not, and
   doing the catalog move first leaves Ferroan writing a `REPLACE` that erases data on
   MySQL and SQLite against a schema it has been told is current. The gate would then be
   lying about what Ferroan can safely do.
2. **Should Ferroan implement AIS thumbnails and favourites at all, or only stop destroying
   them?** These are separable. "Only stop destroying them" means adding the two fields to
   `Folder` and `Item`, the two names to `FOLDER_COLUMNS` and `ITEM_COLUMNS`, and the cells to
   `folder_cells` and `item_cells`, with no service or HTTP work — and it removes the silent
   data loss. Recommendation: do the separable half first, as its own change, and decide the
   AIS half on its own merits.
3. **On PostgreSQL, should Ferroan's `UPDATE`-then-`INSERT` keep preserving the two columns
   it does not know, once it knows them?** It will, automatically, if the fields are added to
   the cell builders. But the asymmetry with MySQL and SQLite — where a `REPLACE` cannot
   preserve what it does not name — should be written down somewhere a future reader of
   `pgsql.rs:660-666` will find it. Recommendation: a doc line in `pgsql.rs` and a matching
   one in `store.rs`, and a cross-read test that writes a thumbnail through the C# oracle and
   reads it back through a Ferroan store on each backend.
4. **What does the groups MySQL cross-read run against after the pin move?**
   `mysql_tests.rs:256-257` panics on any database not at `os_groups_Store` 5, and
   `:2730-2750` asserts that a four-byte name is refused. Both are wrong against 1.2.
   Recommendation: re-point the fixture and the gate at version 6 in the same change that
   moves the catalog, invert the four-byte assertion, and correct the three doc comments at
   `mysql.rs:37-39`, `:45-51` and `:350-355`. Do not leave the inverted test passing by
   weakening it — the emoji case is now the interesting one, because two names differing only
   by an emoji collide under `utf8mb4_general_ci` and `create_group` must refuse the second.
5. **Is there a test that a group name differing only by an emoji is refused on create?**
   I found none; `crates/ferroan-services/tests/groups_fuzz.rs:264` generates emoji-range
   characters but its `seed` helper takes a `&sqlx::sqlite::SqlitePool` at `:298`, so the fuzz
   runs against SQLite only, where `Name` compares as BINARY and two emoji names are two
   names. Recommendation: add a MySQL case, because the behaviour the migration
   comment promises at `os_groups_Store.migrations:156` is a user-visible one and nothing in
   Ferroan currently witnesses it.
6. **Should Ferroan check the groups tables' character set at start, the way
   `MySQLGroupsData.cs:65-87` does?** The C# server warns once per process when the conversion
   did not apply, because a failed step is never retried. Ferroan has no equivalent, so a
   Ferroan-only grid whose `os_groups_Store` 6 failed would have no warning at all — and
   Ferroan's `require_stores` would have already refused to open the pool if the *version*
   were wrong, but the version is right even when the conversion failed. Recommendation: yes,
   and it is cheap, because `TablesNotUtf8mb4`'s query is one statement against
   `information_schema.COLUMNS`.
7. **Does the maintainer want a mixed grid to be a supported configuration at all?** Option B
   in the table above is the only one that allows it, and its cost is version-aware statement
   builders on both sides of every store. Recommendation: no. The C# side has no downgrade
   guard either (property 1), so a mixed grid is already running Pin10 servers against a 1.2
   schema and losing thumbnails silently; supporting it in Ferroan would not make it safe,
   only make Ferroan participate.

### Not checked

Listed so that nothing above is read as covering more than it does.

- The MySQL and SQLite documentation for `REPLACE INTO`'s delete-then-insert semantics. The
  statement shapes are read; the semantics are general engine behaviour I asserted from
  knowledge, and the section says so where it relies on them.
- InnoDB's 767-byte and 3072-byte index-prefix limits, and `innodb_large_prefix`'s default in
  MySQL 5.7, 8.0 and MariaDB 10.2. The byte arithmetic is computed from the declarations I
  read; the limits are not verified here.
- The `utf8mb4_general_ci` weight table, and therefore exactly which pairs of names it calls
  equal. The "emoji names collide" claim is the migration comment's at
  `os_groups_Store.migrations:156` and the release notes' at
  `Docs/RELEASE_NOTES_1.2.md:170-171`, not a measurement.
- MySQL release notes for the 5.7 and MariaDB 10.2 floors.
- Ferroan's `primitems` **read** path in `crates/ferroan-scene/src/persist.rs`,
  `persist_mysql.rs` and `persist_pgsql.rs`. Only the INSERT and DELETE statements are cited.
- Whether Ferroan ports `FlotsamGroupsImport.cs` and its `StringComparer.OrdinalIgnoreCase`
  at `:123`, or the `RetrieveGroup` call at `HGGroupsService.cs:88`.
- Whether any Ferroan groups bound is expressed in characters where a `varchar(255)` column
  now holds four bytes per character, and whether `docs/limits/` needs a new row for it.
- Whether Ferroan's `auth` or `friends` store touches the `users` or `userfriends` tables, or
  whether a Ferroan-built PostgreSQL schema would ever contain a `users` table.
- Whether Ferroan implements the AIS inventory capability at all. I found no AIS handler in
  `crates/`, and `crates/ferroan-services/src/inventory/http.rs:176-180` routes only
  `POST /xinventory`, but I did not enumerate every capability Ferroan registers.
- The OAR and IAR archive format. `InventoryMetadata.cs:26-40` carries `ThumbnailID` and
  `IsFavorite` across the region-to-grid protocol, and
  `OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiveUtils.cs:45` defines
  an `ESCAPE_CHARACTER`, but I did not read the archive writers or compare Ferroan's OAR and
  IAR code against them.
- Whether a 1.2 server against a database whose `RegionStore` 49 / 63 / 72 step failed
  actually fails as described in the SQLite subsection. That is inferred from the
  `SQLiteDataAdapter` and declared-`DataTable` pattern, not observed.
- Any runtime behaviour at all. This section is a reading task: no build, no test, no database
  was started.

## 3. The wire

This section compares what an observer can see across the Pin10 → NGC 1.2 move: viewer UDP packets, CAPS requests and replies, LLSD payloads, XML-RPC and Robust HTTP forms, region-to-region and service-to-service calls, and the OAR/IAR archive and serialisation formats. The two revisions are Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` and `v1.2-rc` = `165ddc5032a4c83e1762c7461fba08734d19d11f`.

Every C# `file:line` below is relative to the C# repository root and was read at `v1.2-rc` in the scratch clone `.scratch/buildtree`. Every Ferroan `file:line` was read on this worktree at `origin/main`. Where a line number came from a diff hunk rather than from reading the file at the new revision, the hunk was read in full. Statements I did not verify are marked **not checked** and collected in §3.10.

One measurement caveat about `TASKS.md`. Every `TASKS.md:<n>` citation here is taken from the committed `origin/main` (`8d3a0ea512`), not from the working tree, because this worktree carries two uncommitted rows added for this survey: `TASKS.md:66` (`Q908`, `IN PROGRESS`) and `WORK_QUEUE.md:1135` (`Q908`). The `TASKS.md` insertion sits at line 66, so it shifts every `TASKS.md` row from there down by exactly one line. A reader who greps the dirty file will find each row one line later than the numbers in this section; the row ids, not the line numbers, are the stable key. No file under `crates/`, `xtask/`, `docs/` or `tools/` is modified in this worktree, so every other citation is the same in both.

Two notes on method, because they change how the tables should be read.

First, the diff is not uniform in kind. Of the wire-visible changes, the large majority are **refusals and bounds that C# added and Ferroan already had** — the update-block length refusals, the inbound `MultipleObjectUpdate` short-block check, the short throttle block, the orphaned-item refusal. A smaller number are **new observer-visible surfaces** that Ferroan has no counterpart for at all: the whole AIS v3 change set, the new `InventoryThumbnailUpload` capability, the `thumbnail` and `favorite` LLSD keys, the signed money XML-RPC requests, the `inventory-metadata/` archive sidecar. A third group is **C#-internal** and changes nothing an observer can see: null guards, a thread-pool linger, a cache bypass.

Second, several of the C# 1.2 changes are fixes to defects Ferroan has already recorded as reference bugs and already decided not to reproduce. Those are the most interesting rows in this section, because they are the ones where a pin move changes the answer to a question Ferroan has already asked: TB85/D69 (the last terse block written but not counted), TB122/D93 (an empty zero-count datagram sent first), TB123/D93 (the conservative zero-encoder room check losing the rest of the callback), TB93 (an oversized binary field wrapping its length prefix). §3.2 and §3.8 say which way each now falls.

### 3.1 What the diff touches on the wire

| Area | Files the diff changes | Observer-visible? |
| --- | --- | --- |
| Viewer UDP | `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` (15 hunks), `LLUDPClient.cs` (2), `LLUDPZeroEncoder.cs`, `UnackedPacketCollection.cs` | Yes, for four of the changes; no for two |
| CAPS | `Source/OpenSim.Region.ClientStack.LindenCaps/AIS/` (11 files, 2 new), `BunchOfCaps/` (3 files, 1 new), `ExperienceModule.cs`, `UploadBakedTextureModule.cs`, `WebFetchInvDescModule.cs`; `Source/OpenSim.Region.ClientStack.LindenCaps/Caps.cs` unchanged | Yes, throughout |
| LLSD to the viewer | `Source/OpenSim.Capabilities.Handlers/FetchInventory/FetchInvDescHandler.cs`, `FetchLibDescHandler.cs`; new `Source/OpenSim.Framework/InventoryMetadata.cs` | Yes |
| XML-RPC and Robust HTTP | `Source/OpenSim.Server.MoneyServer/Controllers/MoneyXmlRpcController.cs`, `MoneyTransactionsXmlRpcController.cs`, `MoneyXmlRpcSettings.cs`; new `Source/OpenSim.Framework/MoneyRequestAuth.cs`; `Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs`, `Experience/ExperienceServerConnector.cs`; `Source/OpenSim.Server.Base/ServerUtils.cs`; `Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs`; `Source/OpenSim.Region.CoreModules/Scripting/XMLRPC/XMLRPCModule.cs` | Yes for the money signing and the new inventory method; no for the XML-RPC null guards |
| Region-to-region and service-to-service | `Source/OpenSim.Services.Connectors/Simulation/SimulationServiceConnector.cs`, `Inventory/XInventoryServicesConnector.cs`, `Friends/FriendsSimConnector.cs`; `Source/OpenSim.Services.Interfaces/IInventoryService.cs`, `IHypergridServices.cs`; `Source/OpenSim.Services.HypergridService/HGFriendsService.cs`, `HGInventoryService.cs`, `HGSuitcaseInventoryService.cs`; `ServiceConnectorsOut/**`; `GridServiceConnectorLoader.cs`; `Avatar/InstantMessage/{HG,}MessageTransferModule.cs`; `Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs` | Yes for `viaTeleport` and `GETORPHANEDITEMS`; the rest are local-delivery gates and null guards |
| Archive and serialisation | `Source/OpenSim.Framework.Serialization/ArchiveConstants.cs`, `External/ExternalRepresentationUtils.cs`, `External/LandDataSerializer.cs`, `External/UserInventoryItemSerializer.cs`, `TarArchiveReader.cs`; `Source/OpenSim.Region.Framework/Scenes/Serialization/{CoalescedSceneObjectsSerializer,SceneObjectSerializer}.cs`; `Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/{InventoryArchiveWriteRequest,InventoryArchiveReadRequest}.cs`; `Source/OpenSim.Region.CoreModules/World/Archiver/{ArchiveWriteRequest,ArchiveReadRequest}.cs` | Yes: a new archive directory, new XML elements, new tar name encodings |

### 3.2 UDP: the viewer's datagrams

The wire format of every packet is unchanged. What changes is *which* packets a viewer is sent and *which* a server accepts.

#### 3.2.1 An update block whose field is too long is refused, not wrapped

At `v1.2-rc` a part whose texture entry, texture animation, particle system or extra parameters is longer than the block's own length prefix is **not sent at all**, and the viewer is told nothing. `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs:7640` changes `CreatePrimUpdateBlock` from `void` to `protected bool`; `:7750-7753` is the four-way refusal; `:7939` is the new `FitsLength`, which logs at Debug (`:7943-7944`) and returns false. The doc comment at `:7634-7638` states the reason: "The viewer would read the wrapped length and misread the rest of the packet."

`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs:8223` makes the same change to `CreateCompressedUpdateBlockZC`, and `:8393-8399` adds a whole-block refusal: when the accumulated `BlockLengh` passes `ushort.MaxValue` the part is not sent, with the comment "the texture entry and animation lengths are written in two bytes too, and are part of this length".

The single-entity path changes with it: `LLClientView.cs:4787-4788` is now `else if (!CreatePrimUpdateBlock(ent as SceneObjectPart, (ScenePresence)SceneAgent, zc)) return;`, so a refused part sends no datagram where Pin10 sent a wrapped one.

**Ferroan.** The full path already refuses exactly these four fields and reports them: `crates/ferroan-scene/src/prim_update.rs:583` (`TextureEntry`, `u16::MAX`), `:584-589` (`TextureAnim`, `u8::MAX`), `:590` (`PSBlock`, `u8::MAX`), `:594` (`ExtraParams`, `u8::MAX`), all through `check_size_reported` at `:526` (over `check_size` at `:522`) into the `object.update-field` limit id (`docs/limits/object.update-field.md`). `StoredPrimUpdate` keeps the refusal beside a compressed payload that may still be sent (`crates/ferroan-scene/src/prim_update.rs:147-158`), which is the counterpart of C#'s two independent `bool` returns.

Classification: **Ferroan has this behaviour already** for the full path (`crates/ferroan-scene/src/prim_update.rs:583-594`). For the compressed path's whole-block refusal at `LLClientView.cs:8393` Ferroan has **no counterpart**: `crates/ferroan-scene/src/compressed_update.rs:261` and `:267` saturate the two length prefixes with `u16::try_from(...).unwrap_or(u16::MAX)` instead of refusing, and `docs/limits/object.update-field.md` records that as the pin's own TB93 behaviour ("Oversized binary fields wrap the prefix or throw (TB93). The 255-byte refusal is the full path only."). So C# 1.2 closes TB93 on the compressed path and Ferroan now diverges from it there. That is a wire divergence a viewer can see, and it is the subject of an open question in §3.9.

#### 3.2.2 The first block stays in its packet, and a packet with no blocks is not sent

Both batching loops in `ProcessEntityUpdates` change shape. The full path is `LLClientView.cs:5375-5394` and the compressed path `:5480-5499`; both now read

```csharp
// the first block stays in this packet when it fits: one with no blocks is not sent
if (added && (count == 0 || zc.Position < LLUDPServer.MAXPAYLOAD - 300))   // full: :5388
if (added && (count == 0 || zc.Position < LLUDPServer.MAXPAYLOAD - 200))   // compressed: :5493
```

with `else if (count == 0) { LogBlockTooLarge(...); }` (`:5389-5391`, `:5494-5496`) and, in the "we need more packets" branch, a second `TryAddUpdateBlock` whose failure sets `count = 0` and logs instead of writing a packet that cannot carry the block (`:5421-5427`, `:5530-5536`). A refused entity is freed and skipped (`:5377-5380`, `:5482-5485`). The new helper is `TryAddUpdateBlock` at `:5841-5866` and the log line at `:5868-5871`.

Two things an observer sees. A first block that is larger than the split threshold is still sent, in a packet of its own, where Pin10 either sent it late or dropped it. And a callback whose every part was refused sends **nothing**, where Pin10 could send a reliable datagram carrying a zero count and no blocks.

The split thresholds themselves are unchanged: `MAXPAYLOAD - 300` = 900 for the full path and `MAXPAYLOAD - 200` = 1000 for the compressed path were already there at Pin10 (the diff's `-` lines carry them).

**Ferroan.** Both rules are already Ferroan's, and they are recorded decisions rather than accidents.

- The split positions match exactly: `crates/ferroan-client/src/task_batch.rs:371` assembles `ObjectUpdate` at 900 and `:376` assembles `ObjectUpdateCompressed` at 1000, with the doc at `:194` reading "The split is `MAXPAYLOAD - 200` (position 1000), not the full update's 900."
- The "first block stays" rule is `if self.count != 0 && (...)` at `crates/ferroan-client/src/task_batch.rs:406-413` (full) and `:489-494` (compressed): with `count == 0` no split happens, so the first block is always kept in the packet it arrived in.
- The "one with no blocks is not sent" rule is the same guard plus the trailing `if !current.is_empty()` in the terse packer at `crates/ferroan-client/src/entity_feed.rs:899`, and the empty-list assertion at `crates/ferroan-client/src/entity_feed.rs:1109`.
- An oversized part is dropped and the callback continues, which is D93 and TB123's fix: `crates/ferroan-client/src/task_batch.rs:417-426` and `:497-506` report `udp.datagram` through `drop_bound` and `return`, leaving the rest of the batch to be queued.

Classification: **Ferroan has this behaviour already** (`crates/ferroan-client/src/task_batch.rs:406-413`, `:417-426`, `:489-494`, `:497-506`; `crates/ferroan-client/src/entity_feed.rs:869-903`), under [D69](../decisions/D69-a-terse-block-past.md), [D93](../decisions/D93-send-each-fitting-full.md), TB85, TB122 and TB123. C# 1.2 converges on Ferroan's rule for the empty-datagram case (TB122) and for the lost-remainder case (TB123). It does **not** converge on D69/TB85: C# 1.2 still writes the last block of a batch at or past the threshold into the packet without counting it, because the new condition is `count == 0 || zc.Position < threshold` and a batch whose first block is small still splits at the threshold on the *next* block — the TB85 row's mechanism, "it stays in the packet but the block count does not include it", is unchanged by this hunk. Ferroan keeps D69. **Not checked:** whether any C# 1.2 code path outside these two loops still exhibits TB85's exact symptom; I read only the hunks the diff touches.

#### 3.2.3 The zero encoder's room check counts the coded bytes, not a guess

`Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPZeroEncoder.cs` gains a public exception type at `:39` (`ZeroEncoderFullException`, `sealed`, derived from `InvalidOperationException`) and rewrites the room check. The variable-length form at `:103-107` is now a two-stage test:

```csharp
if (pos + srclen + (srclen >> 1) + 4 > m_dest.Length && pos + CodedLength(src) + 2 > m_dest.Length)
    ThrowNoRoom(srclen);
```

so the conservative estimate at Pin10 is only a first filter and a write that actually fits is no longer refused. `CodedLength` (`:119-147`) walks the source and returns the bytes the zero coder will really emit, including the run closed before it. A fixed-size form `EnsureRoom(int count)` at `:112-116` is added and called at `:162`, `:264` and `:275` (`EnsureRoom(zerocount != 0 ? 3 : 1)`), so every write now leaves room for the two bytes `Finish` closes a run with. `ThrowNoRoom` at `:149-153` is marked `[DoesNotReturn]`.

What a viewer sees: fewer spurious refusals, and when a refusal does happen the encoder position is restored by the caller (§3.2.2) so the rest of the callback survives.

**Ferroan.** No counterpart is needed, and the reason is structural rather than a decision. `crates/ferroan-protocol/src/packet.rs:183` `zero_encode(src: &[u8], out: &mut Vec<u8>)` writes into a growable vector, so there is no fixed buffer to run past and no exception to throw. Ferroan's bound is on the finished datagram instead: `crates/ferroan-protocol/src/packet.rs:361` keeps the coded form only when `zero_encoded_len(payload) <= payload.len()` — the same "count the coded bytes, do not guess" rule the C# change adopts — and `:232-237` refuses a datagram past `MAX_DATAGRAM` (4096) under the `udp.datagram` limit id. The bounds are recorded at `docs/limits/udp.datagram.md` and `docs/limits/udp.zero-expansion.md`.

Classification: **Ferroan has this behaviour already**, in a different shape (`crates/ferroan-protocol/src/packet.rs:183`, `:328-336`, `:361`, `:232-237`). The C# change is a fix to TB123's first half; Ferroan's D93 already fixed TB123's second half.

#### 3.2.4 Inbound packets the server now bounds

Two inbound checks are new.

**`MultipleObjectUpdate`.** `LLClientView.cs:12749-12757` adds, per block, `int needed = 12 * System.Numerics.BitOperations.PopCount((uint)(block.Type & 0x07));` and skips the block when `block.Data.Length < needed`, logging `[CLIENT]: MultipleObjUpdate type {0} for {1} has {2} bytes of data, ignoring`. The comment at `:12749-12750` names the source: position `0x01`, rotation `0x02` and scale `0x04` each take 12 bytes, in that order, per Firestorm's `LLSelectMgr::packMultipleUpdate`. The `int needed` is at `:12751`, the length test at `:12752`, the log at `:12754-12755` and the `continue` at `:12756`. The `& 0x07` mask covers all fourteen types the handler acts on, because each group type's low three bits mirror the single-prim type it groups.

**Ferroan.** `crates/ferroan-scene/src/object_change.rs:158` `decode` returns `None` for "a block shorter than the vectors it reads", and every vector read is bounded: `vec3_at` at `:601-609` uses `offset.checked_add(12)?` and `data.get(offset..end)?`, and `quat_packed` at `:612-617` goes through it. The module doc at `:69-70` states the Pin10 contrast plainly: "A short block is ignored: C# `Vector3(byte[], int)` reads twelve bytes with no length check."

Classification: **Ferroan has this behaviour already** (`crates/ferroan-scene/src/object_change.rs:158-228`, `:601-617`). Ferroan is marginally stricter in one respect worth recording: C# logs and continues, Ferroan drops the block with no readout, so a malformed edit is invisible in Ferroan's diagnostics where it is a Debug line in C#.

**`AgentThrottle`.** `LLUDPClient.cs:372-379` adds `if (throttleData is null || throttleData.Length < 7 * 4) { m_log.LogDebug("[LLUDPCLIENT]: ignoring a throttle block of {0} bytes from {1}", ...); return; }`, with the comment "The block holds seven floats (Firestorm LLViewerThrottleGroup::sendToSim); keep the current rates when it is shorter." The inbound caller is `LLClientView.cs:9695-9699` `HandleAgentThrottle`, and the child-agent caller is `LLClientView.cs:12963`.

**Ferroan.** The guard is present and the behaviour matches: `crates/ferroan-client/src/throttle.rs:372-375` `set_throttles` returns early on `data.len() < 28` (`:373-374`), with the doc at `:368-371` citing D68, TB83 and TB84. The inbound dispatch is `crates/ferroan-client/src/circuit.rs:6176-6180`, which decodes `AgentThrottle` and calls `set_throttles(&throttle.throttle.throttles, 1.0)` at `:6178-6179`. The service-to-service path shares it: `crates/ferroan-region/src/simulation.rs:2410` `apply_child_throttles` and `:2437` `json_throttle_blob`, whose doc reads "The first 28 byte values of a JSON array. Anything shorter, or a value that is not a byte, is not a throttle blob."

Classification: **Ferroan has this behaviour already** (`crates/ferroan-client/src/throttle.rs:372-375`). One divergence, in the log and not on the wire: C# writes a Debug line naming the byte count and the agent, Ferroan returns silently. Ferroan has no limit id for a short throttle block — **not checked**: whether `docs/limits/` has one under a name I did not grep for.

#### 3.2.5 Close-time races on the outgoing thread

Three changes share one cause: the outgoing thread can be running for a client whose close is taking it apart.

- `Source/OpenSim.Region.ClientStack.LindenUDP/UnackedPacketCollection.cs:68-77` — `Clear()` now re-`new`s the three pending queues as empty `LocklessQueue<>` instead of setting them to `null`. The comment at `:70-71`: "Emptied, not dropped: the client's close clears this while the outgoing thread can still be counting it (DequeueOutgoing) and acks for the client can still come in. Null queues failed both."
- `Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs:714-720` — `BeginFireQueueEmpty` reads the `HasUpdates` delegate once into a local (`:719`) and adds `IsConnected` to the condition (`:720`): `if (!QueueEmptyRunning && IsConnected && hasUpdates is not null && hasUpdates(categories) && OnQueueEmpty is not null)`. The comment at `:716-718` names the race: "the close unhooks HasUpdates and OnQueueEmpty (LLClientView.Close) after the thread checked IsConnected."
- `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs:6077` and `:6093` — `ImageManager?.ProcessImageQueue(m_udpServer.TextureSendLimit)` and `if (ImageManager?.HasUpdates() == true)`, both previously unguarded. `ImageManager` is set to `null` at `LLClientView.cs:666`, inside `Close`.

**Ferroan.** The first two have structural counterparts; the third has none.

- The reliable window is per-circuit and dies with the circuit, so there is no collection to clear out from under a thread: `crates/ferroan-protocol/src/reliability.rs` holds the 256-packet window and `docs/limits/udp.unacked.md` records that the bound is Ferroan's own ("C# keeps unacked packets until the client times out and admits every send it makes … the pin refuses nothing here and the 256 is Ferroan's own"). A message is admitted whole or not at all, which is the property the C# null-queue fix was reaching for.
- The queue-empty pass is `crates/ferroan-client/src/circuit.rs:3884-3895` `take_entity_updates`, whose first statement is `let Some(feed) = self.feed.as_ref() else { return Ok(false); }` and whose condition includes `!feed.updates.has_updates()`. `feed.updates` is an `Arc<dyn EntityUpdates>` (`crates/ferroan-client/src/entity_feed.rs:855`), so it cannot be null; the C# `is not null` test has nothing to correspond to.
- `LLImageManager` has **no counterpart**: `grep -rn 'ImageManager' crates/` returns nothing, and the texture-send surface Ferroan does have is the `AgentCachedTexture` reply (`crates/ferroan-client/src/viewer_bakes.rs:184` `cached_texture_response`, built at `:190-191`, dispatched at `crates/ferroan-client/src/circuit.rs:7389-7390`) and the baked-texture uploader (`crates/ferroan-region/src/viewer_bakes.rs`).

Classification for the first two: **Ferroan has this behaviour already** (`crates/ferroan-client/src/circuit.rs:3884-3895`; `crates/ferroan-protocol/src/reliability.rs`). Classification for `LLClientView.cs:6077`/`:6093`: **Ferroan has no counterpart** — there is no per-client image queue to guard, and the concern (a close racing a per-frame pass) is answered by Ferroan's `Option`-guarded passes generally rather than by anything at a citable line.

#### 3.2.6 The async packet engine no longer lingers

`LLClientView.cs:558` changes `new JobEngine(name, name, 5000)` to `new JobEngine(name, name, 0)` for the per-client `AsyncInUDP-{m_agentId}` engine whose name is built at `:554`. The comment at `:555-557` explains: "Waiting 5 s for another packet parked a thread-pool thread per active client, and with a few dozen avatars the pool ran out: every queued packet (map search, teleport, CompleteAgentMovement) and every timer waited seconds for a thread."

**Ferroan** has no per-client inbound job engine. Inbound packets are handled on the circuit's own tokio task (`crates/ferroan-client/src/circuit.rs`'s decode chain), and the `JobEngine` references in Ferroan are ports of *other* modules' engines — `crates/ferroan-region/src/instant_message_door.rs:129-130` (`ObjectJobEngine`), `crates/ferroan-region/src/script_http_door.rs:18-19` and `:31-32` (`JobEngine.cs`), `crates/ferroan-region/src/region_info_write.rs:186`.

Classification: **no effect**. Nothing an observer sees changes: no packet, no reply, no refusal. It is a latency and thread-pool fix on the C# side, and Ferroan's architecture has no counterpart to size.

### 3.3 CAPS

#### 3.3.1 AIS v3: the whole change set, and Ferroan has none of it

This is the largest single block of wire change between the two revisions, and the cleanest negative finding in the section.

**Ferroan has no AIS v3.** `grep -rn 'InventoryAPIv3\|LibraryAPIv3\|AISv3\|ais-v3\|AisV3\|ais_v3' crates/` returns nothing. The only `AIS` string in Rust is an unrelated inventory-service lock-stripe comment (`crates/ferroan-services/src/inventory/service.rs:854` and `:1018`, the `AIS-COF-1` stripe). The word `thumbnail` has **zero hits** across `crates/`, `docs/`, `fixtures/`, `xtask/` and `tools/` — the single hit in the whole repository is this survey's own plan document. `docs/found/Q852-caps-sent.md:46-47` already records both capabilities as "not granted / no row".

What follows is therefore one classification for the whole of §3.3.1's C# list: **not ported yet**. And there is **no TASKS.md row that will port it**: `grep -ni 'thumbnail' TASKS.md` returns nothing, and `AIS` appears in TASKS.md only inside the Pin2 and Pin5 pin-move rows (`TASKS.md:59`, "`7956242e94` adds AISv3 and baking manifests for already registered modules; no Rust capability changes", and `TASKS.md:62`, "#463 (AIS item asset ids)"). The nearest open rows are on the UDP inventory path, not the CAPS path: Q854 (`TASKS.md:1054`, inventory items — rename, move, copy, link, flags), Q855 (`TASKS.md:1055`, inventory folders — delete and empty trash) and P5.118/Q912 (`TASKS.md:1059`, the viewer's own inventory edits), all of them cited at Pin10 lines and all of them closing on `Scene.Inventory.cs` methods reached from viewer packets.

The C# change set, item by item:

| What an observer sees | C# at `v1.2-rc` | Ferroan | Classification |
| --- | --- | --- | --- |
| A new alias vocabulary: twenty system-folder aliases resolve in a `category` collection, and an unknown alias is refused | `Source/OpenSim.Region.ClientStack.LindenCaps/AIS/AisRouter.cs:111-133` `FolderTypeForAlias` (animatn, bodypart, clothing, current, favorite, gesture, inbox=50, landmark, lsltext, lstndfnd, my_otfts, notecard, object, outbox=51, root, snapshot, sound, texture, trash, else `None`); acceptance widened at `:183`; non-GET alias routes refused except `PUT .../links` on `current` at `:188-190` | none | not ported yet — no TASKS.md row |
| `GET .../links` on the `current` alias answers the current outfit, and on a real folder answers its category links; `GET .../children` with a non-zero count answers a subset | `AisRouter.cs:209-210` (the `current`/real-folder split) and `:207` (`children.Count > 0 ? FetchCategorySubset : FetchCategoryChildren`) | none | not ported yet — no TASKS.md row |
| A mutation with a `tid` query parameter gets a receipt: the same `tid` and the same request replays the first reply, a different body under a known `tid` is 409, an in-flight or over-capacity transaction is 503 | `AIS/AisTransactions.cs` (new, 96 lines): `:19` `MaxReceipts = 128`, `:20` `MaxBytes` 8 MiB, `:21` `Lifetime` 5 minutes, `:27` `Result { Started, Replayed, Conflict, Busy, ResultTooLarge }`, `:38-63` `Begin`, `:69-76` `Abandon`, `:78-95` `Complete`. Wired at `AIS/AisHandler.cs:56`, `:157` (`receipt = !refusedAsReadOnly && IsMutation && route.Tid.IsNotZero()`), `:164` `Begin`, `:262` `Abandon` on 503, `:264` `Complete` otherwise | none | not ported yet — no TASKS.md row |
| Every Item, Link and Category map in an AIS reply carries two new keys, `thumbnail` and `favorite`, immediately after `item_id`/`category_id` | `AIS/AisEnvelope.cs:83-84` (Item), `:114-115` (Link), `:138-139` (Category), each `["thumbnail"] = { ["asset_id"] = <node>.ThumbnailID.GetValueOrDefault() }` and `["favorite"] = { ["toggled"] = <node>.IsFavorite.GetValueOrDefault() }`; `Embedded = "_embedded"` at `:48` | none | not ported yet — no TASKS.md row |
| A mutation body may now carry `thumbnail`, `thumbnail_id` and `favorite`, and a folder body may carry `type`/`type_default` between two unprotected folder types; a protected-folder rename is 403 | `AIS/AisMutation.cs:43` `ItemFields`, `:51` `CategoryFields`, `:153` `AddInvalidMetadata`, `:168` `ApplyMetadata`, called at `:198` and `:274`; `:241` the sale-type strings `"orig" => 1`; `AIS/AisHandler.cs:706-712` the protected rename refusal and `:1283` `!InventoryFolderBase.IsUserFolderType(folder.Type)` replacing the deleted local `UnprotectedFolderTypes`/`EnsembleStart = 26`/`EnsembleEnd = 45` | none | not ported yet — no TASKS.md row |
| A `CreateInventory` body that is not shaped the way the viewer shapes it is answered 400 with a named reason | `AIS/AisHandler.cs:985-1019`: `:985` "inventory collections must be arrays", `:992` "inventory entries must be maps", `:999` "invalid inventory link", `:1005` "invalid folder type", `:1012` "invalid inventory metadata", `:1019` a body `parent_id` that disagrees with the URL; refusal text ends at `:1381` "folder types are unchanged and metadata must use the viewer's LLSD format." | none | not ported yet — no TASKS.md row |
| A refused delete answers 403, not 500 | `AIS/AisHandler.cs:638`, `:669`, `:710`, `:753`, `:893`, `:1238`, `:1249`. The comment at `:753` gives the reason: "the viewer's HTTP layer retries 499-599 (`HttpStatus::isRetryable`, llcorehttp/httpcommon.cpp) but not 403, so a 500 sent the same refused delete again" | none | not ported yet — no TASKS.md row |
| A category fetch honours `?depth=N`, clamped to 50, walking with a visited set and expanding only the selected branches | `AIS/AisHandler.cs:304` and `:362` `Math.Clamp(route.Depth, 0, AisInventory.MaxDepth)`, `:388-390` (FetchCategories), `:398` and `:401-407` `ExpandCategories`; `AIS/AisInventory.cs:87` `MaxDepth = 50`; the route's `Depth` is `-1` when absent (`AIS/AisRouter.cs:92`) | none | not ported yet — no TASKS.md row |
| An orphan fetch reports items as well as links, each with `parent_id` the zero UUID | `AIS/AisInventory.cs:209` (`backend.GetOrphanedItems(agentId)`), `AIS/AisHandler.cs:468` (`map["parent_id"] = OSD.FromUUID(UUID.Zero);`, inside `FetchOrphans` at `:457`), `AIS/IAisInventoryBackend.cs:46` | none | not ported yet — no TASKS.md row |
| A link fetch resolves through the library service and rejects a Link/LinkFolder result | `AISv3Module.cs:351` and `:367` (`ILibraryService m_library`), `:459-472` `GetLinkTargets`, `:485-490` `GetFolderLinkTarget`; `AIS/AisInventory.cs:79` now calls `backend.GetLinkTargets` where it called `GetItems`; `AIS/AisSlam.cs:140`, `:153-154` | none | not ported yet — no TASKS.md row |
| A purge distinguishes "still there and refused" from "still there" | `AIS/AisPurge.cs:20-27` `PurgeOutcome.Refused`, `:90-106` the `refused` set, `:124` `wasRefused = stillThere.Count > 0 && refused.IsSupersetOf(stillThere)` | none | not ported yet — no TASKS.md row |
| A copy carries the source's thumbnail and favourite | `AIS/AisCopy.cs:69-73`, `:104-106` | none | not ported yet — no TASKS.md row |
| The router is fed the request's path *and* query, so `?tid=`, `?depth=` and `?children=` reach it whatever the URL's shape | `AIS/AisHandler.cs:84-88` and `:97` `internal static string PathAndQuery(IOSHttpRequest)` returning `url.PathAndQuery` when absolute, else `RawUrl ?? UriPath`; query parsing at `AisRouter.cs:154` (tid), `:166` (depth), `:168` (children) | none | not ported yet — no TASKS.md row |
| A folder whose link target cannot be resolved answers 404 "no such system folder", and the route's id is rewritten to the resolved folder | `AIS/AisHandler.cs:176-186` | none | not ported yet — no TASKS.md row |

#### 3.3.2 A new capability: `InventoryThumbnailUpload`

`Source/OpenSim.Region.ClientStack.LindenCaps/AIS/InventoryThumbnailHandler.cs` is new (223 lines). It implements the viewer's two-stage thumbnail upload — the doc at `:18-19` names `LLFloaterSimpleSnapshot::post_thumbnail_image_coro` and notes that "Upload tickets live under this agent's capability, so deregistering it revokes every outstanding upload." It is registered per agent at `AIS/AISv3Module.cs:179-193`, with the URL built at `:178` from `caps.CapsHandlers.BaseURL + thumbnailPath` and `varPath: true` at `:193`.

The whole exchange, as an observer sees it:

| Step | C# at `v1.2-rc` |
| --- | --- |
| Only POST is accepted | `:68` → 405 `"POST required"` |
| Stage 1, the bare capability path: read at most 4096 bytes | `:72` `Read(request.InputStream, 4096)`; `:73` → 413 `"Request too large"` |
| Stage 1, a body that is not LLSD or not a map | `:76` → 400 `"Invalid request"`; `:77` → 400 `"Expected a map"` |
| Stage 1, exactly one of `category_id`/`item_id`, optional `task_id`, folder and task together refused | `:98-106`; `:106` → 400 `"Expected one inventory item or folder"` |
| Stage 1, an entry the agent cannot edit, or absent | `:108` → 404 `"Inventory entry not found"`; the task branch consults `m_canEditTask` at `:107` |
| Stage 1, more than sixteen tickets outstanding, or one older than two minutes | `:26` `MaxPendingUploads = 16`, `:27` `UploadLifetime` 2 minutes, `:112-114` the expiry sweep, `:115` → 429 `"Too many pending uploads"` |
| Stage 1 reply | `:119` → 200, `{ "state": "upload", "uploader": <cap url> + "/upload/" + token }` |
| Stage 2, an unknown, expired or already-used token | `:84` → 404 `"Unknown upload"`; `:89` → 404 `"Upload expired or already used"` |
| Stage 2, an image past 1 MiB | `:25` `MaxImageBytes`, `:92` → 413 `"Image too large"` |
| Stage 2, an image that is not a 64-to-256-pixel JPEG2000 thumbnail | `:93-94` → 400 `"Expected a JPEG2000 thumbnail from 64 to 256 pixels"`; the dimension test is `:182-212` `HasThumbnailDimensions`, which walks JP2 boxes for `jp2c` (`:184-202`) and then requires the SOC marker `0xff4fff51` at `:204`, zero origin and 64–256 pixels on both axes and 1–4 components at `:210-211` |
| Stage 2, the task branch: store, then update the task item, then push properties to the viewer | `:128-138`; `:137` → 200 `{ "state": "complete", "new_asset": <uuid> }`. The scene side is `Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs:2417-2423` `CanUpdateTaskInventoryThumbnail` and `:2425-2437` `UpdateTaskInventoryThumbnail`, whose last act is `part.SendPropertiesToClient(client)` — a UDP properties packet the viewer receives |
| Stage 2, the inventory branch: take the agent's folder lock, re-fetch, clone preserving thumbnail and favourite, store, update | `:141-161`; `:143` → 503 `"Inventory busy"` when `AisFolderLocks.TryEnter` fails; `:146` the comment "Fetch again after taking the mutation lock; never overwrite edits made during the upload."; `:148-152` the clone carrying `ThumbnailID` and `IsFavorite`; `:159` → 200 with the same reply shape; `:161` `finally AisFolderLocks.Exit` |
| Every error reply | `:214-215` `{ "state": "error", "message": ... }` |
| Every reply's content type | `:217-222`: `application/llsd+xml`, body from `OSDParser.SerializeLLSDXmlBytes` |
| An exception inside the handler | `:56-64` `ProcessRequest` catches everything, logs `[AIS]: Inventory thumbnail upload failed` and answers 500 `"Unable to complete thumbnail upload"` |

**Ferroan.** No counterpart. The capability is not granted (`docs/found/Q852-caps-sent.md` has no row for it, and `crates/ferroan-region/src/caps_policy.rs:66` `cap_grants` is the whole policy and names no thumbnail capability), the two-stage upload protocol does not exist, and neither `ThumbnailID` nor `IsFavorite` exists on any inventory node.

The *mechanism* this cap needs does exist in Ferroan, which is worth recording because it makes the port smaller than the change set looks. Ferroan's CAPS router is one axum fallback (`crates/ferroan-client/src/caps.rs:609` `CapsRegistry::router()`, dispatcher `registered_caps` at `:755`), per-agent upload paths are allocated at `:378` `register_agent` through `UploaderRoutes` (`:637`, eight per agent, 128 per region, a 120 s timer), and a bare-UUID completion path is already answered (`crates/ferroan-region/src/fetch_caps.rs:532` the empty-name arm → `complete()` at `:1217` → `upload_complete()` at `:1072`). The two-stage shape — a ticket POST that answers an uploader URL, then a POST to that URL — is exactly Ferroan's existing `NewFileAgentInventory` and `UpdateNotecardAgentInventory`/`UpdateScriptAgent` pattern (`fetch_caps.rs:514`, `:526`, `:528`, `save_offer()` at `:1233`, `save_complete()` at `:1416`).

Classification: **not ported yet**, and no TASKS.md row names it. The row that would have to grow is Q854 or Q855 if the maintainer wants the AIS work and the UDP inventory work in one place, or a new row if not — that choice is in §3.9.

#### 3.3.3 Uploader, SRS and baked-texture URLs come from the capability base

Four call sites stop building their own `http://`/`https://` + host + port URL and use `caps.CapsHandlers.BaseURL` instead, so the URL a viewer is handed is the same string the seed advertisement carries:

- `Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs:630` and `:1827` (the uploader and the SRS), replacing `SSLCaps ? "https://" : "http://" + HostName + ":" + Port`.
- `BunchOfCaps/UpdateItemAsset.cs:119` and `:298`.
- `Source/OpenSim.Region.ClientStack.LindenCaps/UploadBakedTextureModule.cs:124` (`string uploaderURL = caps.CapsHandlers.BaseURL + capsBase;`, `capsBase` being `"/" + UUID.Random() + "-BK"`).

`CapsHandlers.BaseURL` itself is unchanged by this diff: `Source/OpenSim.Capabilities/CapsHandlers.cs:49` declares it and `:65`/`:67` build it as `https://{host}:{port}` or `http://{host}:{port}`, and it is already what the seed advertises (`:186`, `:188`, `:203`, `:208`, `:239`, `:241`).

What a viewer sees: the same URL either way when the listener's host and port are what the seed used. The change matters when they are not — a reverse proxy, or a region behind a translated port — because Pin10 handed out a URL the viewer could not always reach.

`BunchOfCaps.cs` also gains a real stop for the waiting uploader: `:131` a new `m_waitingUploader` field, `:461` `m_waitingUploader?.Stop();` replacing the `// todo stop current uploader server` comment, `:468` reset to null, `:645-647` assigned under `lock (m_ModelCost)`, and `:2538` the new `public void Stop()` on the uploader (`m_timeoutTimer.Stop(); httpListener.RemoveStreamHandler("POST", uploaderPath);`).

**Ferroan.** The URL question does not arise in the same way: Ferroan builds cap URLs from `config.server_uri` (`crates/ferroan-region/src/startup.rs:1356-1357`, `CapsRegistry::with_grants(&config.server_uri, ...)` and the per-agent upload paths are allocated by the registry itself (`crates/ferroan-client/src/caps.rs:378`). The waiting-uploader stop has a counterpart in Ferroan's uploader route table and its 120 s timer (`crates/ferroan-client/src/caps.rs:637`), and R17 (`TASKS.md:109`, DONE #229) is the row that owns "A waiting asset uploader stays until it is used or times out, as C# does".

Classification: **Ferroan has this behaviour already** for the URL base (`crates/ferroan-region/src/startup.rs:1356-1357`, `crates/ferroan-client/src/caps.rs:378`, `:637`); **not checked** for whether Ferroan's seed and its handed-out uploader URL can diverge the way Pin10's could, because I did not read the seed-reply builder's URL construction line by line.

#### 3.3.4 Mesh upload piece names

`Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/MeshUploadNames.cs` is new (84 lines). `BunchOfCaps.cs:993` now names each rezzed piece `MeshUploadNames.PieceName(assetName, grp == null, inner_instance_list, i)` instead of the asset name.

- `:24` `MaxNameBytes = 63`, with the doc explaining that `SceneObjectPart.Name` builds the wire name with `osUTF8(value, 63)`, counting bytes and never splitting a character.
- `:37` `PieceName(string assetName, bool isRoot, OSDMap instance, int index)`: uses `instance["mesh_name"]` when it is present, non-null and a String, cleaned and non-empty; otherwise `isRoot ? assetName : assetName + "#" + index`.
- `:57` `CleanName(string text)`: trims, drops control characters and unpaired surrogates via `Rune.DecodeFromUtf16`/`Rune.IsControl`, stops at 63 UTF-8 bytes without splitting a character, re-trims, and keeps zero-width characters.

What a viewer sees: the names of the prims a mesh upload rezzes. With `mesh_name` in the instance map the piece is named by the viewer; without it the root keeps the asset name and each child gets `asset#index`. Both are truncated to 63 bytes on a character boundary, where the wire field would otherwise wrap.

**Ferroan.** No counterpart. `grep -rn 'MeshUploadName' crates/` returns nothing; the only mesh-upload code is the fee decision (`crates/ferroan-region/src/fetch_caps.rs:947` `let mesh_fee = asset_type == "mesh";`) and the refusal (`:1119-1121` `if pending.mesh { return upload_error("mesh upload is not stored"); }`). `MeshUploadEnabled` appears only in a comment at `crates/ferroan-scene/src/features.rs:48`, and the pin's `MeshUploadFlag` cap is recorded as ungranted at `docs/found/Q852-caps-sent.md:66`.

Classification: **not ported yet**, and no TASKS.md row names mesh upload naming. `TASKS.md:109` (R17, DONE #229) is the closest text and it is about the uploader's lifetime, not the names.

#### 3.3.5 Experience: parcel events and attachment detach

`Source/OpenSim.Region.ClientStack.LindenCaps/ExperienceModule.cs` changes in three ways an observer can reach.

- The `m_ScriptModules` field and its assignment are removed (`:31`, `:105`), and `UpdateScriptExperiencePerms` now takes `scene` and `engines` from `avatar.Scene` (`:655`, called at `:679` and `:686`) with `.ToHashSet()` at `:667`. `EndExperienceGrant` becomes `private static` taking `(Scene, IScriptModule[], ...)` at `:701`.
- `Close` gains `scene.EventManager.OnAvatarEnteringNewParcel -= EventManager_OnAvatarEnteringNewParcel;` at `:87`, against the handler at `:77` subscribed at `:74`.
- The attachment detach moves out of `ForEachSOG` into `foreach (var attachment in avatar.GetAttachments())` at `:692-697`, using `scene.AttachmentsModule?.DetachSingleAttachmentToInv(...)`, with the comment "A shared module receives parcel events from every scene in the process. The presence owns the ordered snapshot, including temporary attachments." The revocation trigger is `scene.EventManager.TriggerExperiencePermissionsRevoked(...)` at `:718`.

What a viewer sees: on a parcel boundary an avatar whose experience permissions are revoked is detached from its attachments in the presence's order, and a module shared across scenes no longer detaches another scene's presences. The permission-revoked event and the detach packets themselves are unchanged in shape.

**Ferroan.** The experience caps are a large ported surface — `crates/ferroan-region/src/experience_caps.rs` (5234 lines), fourteen names at `:255-284`, `REGISTERED_CAPS` at `:298-315`, `grant()` at `:388`, `handle()` at `:611`, granted from `crates/ferroan-region/src/caps_policy.rs:190`, with the service-side logic in `crates/ferroan-region/src/experience.rs` (3655 lines). **Not checked:** whether Ferroan's parcel-entry handler and its attachment detach follow the presence's ordered snapshot or the scene's, because I did not read the parcel-entry arm. The open rows for this area are Q643 (`TASKS.md:961`, row P5.51b, experience read caps), Q669 (`:962`, row P5.51c, write caps), Q644 (`:963`, row P5.52, the permission cache) and Q722 (`:966`, row P5.54, region allow lists), all marked TODO although `experience_caps.rs:388` is on main.

Classification: **not checked** — I cannot classify this without reading Ferroan's parcel-entry arm, and I have not.

#### 3.3.6 WebFetchInvDesc: the bad-folder key is per agent

`Source/OpenSim.Capabilities.Handlers/FetchInventory/FetchInvDescHandler.cs` gains a fourth parameter. The old three-argument overload at `:63` now delegates to a new four-argument one at `:75` taking `UUID agentID`, and the three bad-folder keys at `:103`, `:150` and `:258` go through a new `BadKey(agentID, folderID)` at `:315-316`, defined as `agentID.IsZero() ? folderID : UUID.Combine(agentID, folderID)`. Its doc gives the reason: the bad-folder list is shared by every agent in the region, and a folder bad for one agent is not bad for its owner.

The caller passes the cap's own agent id: `Source/OpenSim.Region.ClientStack.LindenCaps/WebFetchInvDescModule.cs:307` `m_webFetchHandler.FetchInventoryDescendentsRequest(requestinfo.request, osresponse, m_module.m_badRequests, Id);`.

What a viewer sees: the `BadFolder` keys in a fetch reply are combined with the requesting agent's id, so two agents asking for the same folder do not poison each other's reply. The key *values* change; the reply's shape does not.

**Ferroan.** No counterpart, and the reason is that Ferroan has no shared bad-folder list to key into: `WebFetchInvDesc` exists in Ferroan only as a porting-source citation (`crates/ferroan-region/src/caps_policy.rs:27`) and as a source attribution in `docs/found/Q852-caps-sent.md:72`; the behaviour is ported under the `FetchInventoryDescendents2` name (`crates/ferroan-region/src/fetch_caps.rs:509` the dispatch arm → `descendents()` at `:537`). **Not checked:** whether Ferroan's `descendents()` keeps any per-region refusal list at all.

Classification: **Ferroan has no counterpart** for the bad-folder list itself; whether that is parity or a gap is **not checked**.

#### 3.3.7 The base HTTP server answers a var-path handler at its own path

`Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs:1118-1125` changes the var-path lookup so that a handler registered with a variable path also answers its own bare path: `if (indx < 0) return m_simpleStreamVarPath.TryGetValue(uripath, out handler);` before the existing `:1126` `return m_simpleStreamVarPath.TryGetValue(uripath[..indx], out handler);`. The comment reads "a capability URL is posted to as it was given, and the more path follows only later." This is what makes the new `InventoryThumbnailUpload` cap reachable at its bare URL (§3.3.2 stage 1).

**Ferroan.** The counterpart is Ferroan's unregistered-path branch, `crates/ferroan-client/src/caps.rs:857` `no_handler()` (doc from `:853`), which switches on the whole `Content-Type` header — the port of `BaseHttpServer`'s no-handler behaviour — and Ferroan's per-agent uploader routes, which already answer both the bare agent path and the completion path (`crates/ferroan-client/src/caps.rs:378`, `:637`, `:1052` `is_uploader_body()`; `crates/ferroan-region/src/fetch_caps.rs:532`).

Classification: **Ferroan has this behaviour already** for the uploader capabilities (`crates/ferroan-client/src/caps.rs:378`, `:637`, `:857`, `:1052`); there is no var-path handler in Ferroan to generalise, because every Ferroan cap path is allocated by the registry rather than registered with a template.

### 3.4 LLSD: fields added, removed, renamed and re-typed

Every LLSD change in this diff is an **addition** or a **re-typing**. Nothing is removed and nothing is renamed.

| Field | Where it appears | Change | C# at `v1.2-rc` | Ferroan |
| --- | --- | --- | --- | --- |
| `thumbnail` (a map with `asset_id`) | every AIS Item, Link and Category map | added | `AIS/AisEnvelope.cs:83`, `:114`, `:138` | none |
| `favorite` (a map with `toggled`) | every AIS Item, Link and Category map | added | `AIS/AisEnvelope.cs:84`, `:115`, `:139` | none |
| `<thumbnail><asset_id>` and `<favorite><toggled>` | the `FetchInventoryDescendents2` and `FetchLibDescendents2` replies, inserted immediately after `category_id` | added | `Source/OpenSim.Framework/InventoryMetadata.cs:16-24` `WriteViewerXml` (via `LLSDxmlEncode2`, `:19` and `:22`), called at `FetchInventory/FetchInvDescHandler.cs:218` and `FetchInventory/FetchLibDescHandler.cs:207` | none |
| `ThumbnailID`, `IsFavorite` | the Robust `xinventory` form dictionary, on EncodeFolder/EncodeItem and on BuildFolder/BuildItem | added, and **omitted when unknown** | `InventoryMetadata.cs:26-32` `Write` (the doc: "Omitting an unknown value lets an older region update an item without erasing its metadata."), `:34-40` `Read`; called at `Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs:747`, `:783`, `:797`, `:830` and `Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs:358`, `:374`, `:437`, `:470`, `:745`, `:803` | none |
| `thumbnail`, `thumbnail_id`, `favorite` | an AIS mutation body | added as accepted fields | `AIS/AisMutation.cs:43` `ItemFields`, `:51` `CategoryFields` (was `{ "name" }`), `:254-256` the no-op cases in the apply switch | none |
| `type`, `type_default` | an AIS folder mutation body | added as accepted, between two unprotected folder types only | `AIS/AisMutation.cs:133-144` `RefusedFolderChanges`, `:270` `ApplyToFolder` with its `type`/`type_default` arm at `:282` | none |
| `sale_info.sale_type` | an AIS item mutation body | **re-typed**: the viewer's strings are now accepted alongside the numbers | `AIS/AisMutation.cs:236-245`, `"orig" => 1` at `:241`, `"copy" => 2`, `"cntn" => 3`, `_ => 0` | none |
| `requestTimestamp`, `requestNonce`, `requestSignature` | a money XML-RPC request's param hashtable | added, and **required** for every non-`Web*` method | `Source/OpenSim.Framework/MoneyRequestAuth.cs:23-34` `Sign`; the gate at `Source/OpenSim.Server.MoneyServer/Controllers/MoneyXmlRpcController.cs:163-174` | none (see §3.5) |
| `viaTeleport` | the `QueryAccess` request body posted to a neighbour region | **re-typed**: `false` is now the JSON string `"false"` instead of an omitted boolean | `Source/OpenSim.Services.Connectors/Simulation/SimulationServiceConnector.cs:318` | Ferroan writes a boolean and omits it when false (§3.6.1) |
| `ITEMS` | the reply to a `GETORPHANEDITEMS` Robust request | added as a new method's reply | `XInventoryInConnector.cs:283-291` | none |

The LLSD *codec* is unchanged by this diff, and Ferroan's is complete against it: `crates/ferroan-llsd/src/lib.rs:326-344` carries all eleven variants (`Undef`, `Boolean`, `Integer`, `Real`, `String`, `Uuid`, `Date` as 100 ns ticks rather than an `f64`, `Uri`, `Binary`, `Array`, `Map`), the XML form is `crates/ferroan-llsd/src/xml_llsd.rs` (`MAX_DEPTH = 256` at `:56`), binary is `crates/ferroan-llsd/src/binary.rs` and notation `crates/ferroan-llsd/src/notation.rs`, and the HTTP layer is `crates/ferroan-http/src/llsd_http.rs:27-28` — `application/llsd+xml`, `application/xml` and `text/xml` accepted, `application/llsd+json` recognised and refused with `HttpError::Unsupported` at `:61` because Ferroan has no JSON LLSD codec. LLSD fixtures are an `oracle` family (`fixtures/oracle/llsd/{xml,xml-formal,binary,binary-raw,notation,notation-header}/`), regenerated by `cargo xtask oracle generate` and checked by `cargo xtask oracle verify` (`xtask/src/main.rs:1275`, `:1276`, fixtures root at `xtask/src/oracle.rs:54-55`); there is no `cargo xtask llsd` subcommand.

One fidelity detail a comparison should not smooth over: Ferroan's CAPS replies use **three** distinct content types on purpose. `fetch_caps.rs:2369` `llsd_ok()` answers `application/llsd+xml`; `fetch_caps.rs:1987` `save_llsd()` answers an LLSD-XML body as `text/html;charset=UTF-8` (`:199`, documented at `:2007-2019`) because the pin's `HttpResponse.DefaultContentType` wins on the wire; `experience_caps.rs:370` (`const CONTENT_TYPE: &str = "text/html;charset=UTF-8"`, used at `:1948`) and `environment_caps.rs:144` (`DEFAULT_MIME`, used at `:1232`) likewise answer `text/html;charset=UTF-8`. The new `InventoryThumbnailUpload` cap answers `application/llsd+xml` on both stages (`InventoryThumbnailHandler.cs:217-222`), which is the first of the three.

### 3.5 XML-RPC and Robust HTTP

#### 3.5.1 Money XML-RPC requests must now be signed

This is the largest Robust-side change and the one a third-party script or viewer plugin can see immediately.

`Source/OpenSim.Framework/MoneyRequestAuth.cs` is new (99 lines). `:20` `MaximumAgeSeconds = 60`, `:21` a static `ConcurrentDictionary<string, long> s_usedNonces`. `Sign` (`:23-34`) adds `requestTimestamp`, `requestNonce` and `requestSignature` to the request's param hashtable and refuses a secret shorter than 32 characters. `Validate` (`:36-57`) checks the age at `:41`, the nonce's presence, a `CryptographicOperations.FixedTimeEquals` comparison at `:47`, and replay through `s_usedNonces.TryAdd` at `:56`. `ComputeSignature` (`:59-74`) sorts the keys ordinally, excludes `requestSignature`, emits `"{key.Length}:{key}{text.Length}:{text}"` per entry, prefixes `"{method.Length}:{method}"`, HMACSHA256s it and returns lower hex. A nonce sweep at `:92-93` drops entries older than the window.

The server side collapses every non-web method onto one dispatcher. `Source/OpenSim.Server.MoneyServer/Controllers/MoneyXmlRpcController.cs:52`/`:71` add a `_settings` field, and `:96-119` registers ClientLogin, ClientLogout, GetBalance, GetTransaction, CancelTransfer, TransferMoney, ForceTransferMoney, PayMoneyCharge, AddBankerMoney, SendMoney, MoveMoney, preflightBuyLandPrep, buyLandPrep, getCurrencyQuote and buyCurrency all against a single `Dispatch` at `:161`; the four `Web*` handlers keep their own. The gate is `:163-174`, and a failure answers `:170` `{ ["success"] = false, ["message"] = "Request authentication failed" }` — not an XML-RPC fault — when the method is not `Web*`-prefixed, the params are not exactly one `Hashtable`, `RegionAccessKey.Length < 32`, or `MoneyRequestAuth.Validate` fails.

The client side signs: `MoneyTransactionsXmlRpcController.cs:745-746` `genericCurrencyXMLRPCRequest` calls `MoneyRequestAuth.Sign(reqParams, method, _settings.RegionAccessKey)` and returns null when it fails. The key is plumbed through `MoneyXmlRpcSettings.cs:10` and read from `[MoneyServer] MoneyServerAccessKey` at `:40`, `:65`, `:93`, `:125`, `:159`; the configuration examples are `Source/OpenSim.Server.MoneyServer/AppData/MoneyServer.ini.example:45-46`, saying "(at least 32 characters)", and `Source/OpenSim.Server.MoneyServer/AppData/RegionServer.ini.sample:7-8`, saying "Must match [MoneyServer] MoneyServerAccessKey on the money server; at least 32 characters."

Two further money changes are visible without signing. `MoneyTransactionsXmlRpcController.cs:281` fixes a copy-paste bug — `rcvMessage = _settings.BalanceMessageRcvLandSale;` where Pin10 wrote `sndMessage = …` — so the message a land-sale balance reply carries is now the receive message. And `:469-472` rewrites the `AddBankerMoney` guard to refuse a blank or zero banker avatar and to compare case-insensitively, so a request that Pin10 accepted against a differently-cased avatar name is now refused.

**Ferroan.** No counterpart. `crates/ferroan-money/` is the store only — its doc at `crates/ferroan-money/src/lib.rs:4-13` reads "The money server's store: Tranquillity's four MySQL tables…" — and the crate has no axum router, no `route(` and no XML-RPC controller. `MoneyXmlRpcController` and `MoneyXmlRpcSettings` appear nowhere in `crates/`. What Ferroan does have is the *region-side* currency endpoints, `crates/ferroan-region/src/currency.rs:40-52` (`POST /currency.php` and `POST /landtool.php`, from `SampleMoneyModule.AddRegion` 149-150 and `processPHP` 192-195) and the decision core at `crates/ferroan-scene/src/money.rs:811` `currency_dispatch` over the four method names at `:714-717`; those are the `Web*` family and are exactly the methods C# 1.2 leaves **unsigned**.

Classification: **not ported yet**. The rows are P1.15c (`TASKS.md:1176`, the server process, its ini and its session store), P1.15d (`:1177`, the client calls), P1.15e (`:1178`, the transaction calls) and P1.15f (`:1179`, the web calls and the land and currency four), all TODO under P1.15 (`:1173`, "TODO (split into P1.15a to P1.15h)"). No row names request signing, the access key or the 32-character minimum.

#### 3.5.2 A new Robust inventory method: `GETORPHANEDITEMS`

`Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs` gains the method at `:134-135` (dispatch) and `:190` (the authenticated-method list), handled at `:283-291`: a non-zero `PRINCIPAL` is required, and the reply is `ServerUtils.BuildXmlResponse` over `{ ["ITEMS"] = items }`.

The connector side is `Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs:180-190`, posting `METHOD=GETORPHANEDITEMS&PRINCIPAL={userId}` at `:182`, reading `ITEMS` and keeping only rows whose `Owner == userId`. The interface default is `Source/OpenSim.Services.Interfaces/IInventoryService.cs:55-56` `GetOrphanedItems(UUID userId) => []`, with the doc "Owned items whose parent folder is absent. Restricted inventory views must not expose items outside their view." The Hypergrid overrides answer empty: `Source/OpenSim.Services.HypergridService/HGInventoryService.cs:100-101` and `HGSuitcaseInventoryService.cs:113-114`, both `public override List<InventoryItemBase> GetOrphanedItems(UUID userId) => [];` with the comment "A missing parent cannot establish membership in the exported suitcase. Recover it at home." The broker and the local and remote connectors plumb it through at `ServiceConnectorsOut/Inventory/HGInventoryBroker.cs:291-297`, `LocalInventoryServiceConnector.cs:156-157` and `RemoteXInventoryServiceConnector.cs:177-178`.

What another server sees: a new method name on the `xinventory` route, a new reply element, and the AIS orphan fetch (§3.3.1) working end to end only when the store implements it.

**Ferroan.** No counterpart. `grep -rn 'GETORPHANEDITEMS\|GetOrphanedItems\|orphaned' crates/` returns only unrelated hits (bot-persistence orphan rows at `crates/ferroan-scene/src/bot_persistence.rs:1355` and following, and a notecard comment). The server side is `crates/ferroan-services/src/inventory/http.rs:178` (`.route("/xinventory", post(post_xinventory))`) and the region-side client is `crates/ferroan-region/src/inventory.rs:35` ("Robust `xinventory` client. The region keeps no inventory store of its own"), `:47` (an 8 MiB reply cap) and `:148-578` (the per-method calls).

Classification: **not ported yet**, and no TASKS.md row names it (`grep -ni 'orphan' TASKS.md` finds only orphan spawn points at `:115`/`:233`, orphan bots at `:125` and orphan adoption at `:1211`).

#### 3.5.3 The experience connector refuses when the store has no Experience plugin

`Source/OpenSim.Server.Handlers/Experience/ExperienceServerConnector.cs:32-41` adds a guard built on two new `ServerUtils` helpers, warning `"[EXPERIENCE SERVICE]: Experiences are not available: {Store} has no Experience store (only MySQL has one); experience requests are not served"` at `:37` when `ServerUtils.HasPlugin<IExperienceData>(store) == false` at `:35`. `Source/OpenSim.Server.Base/ServerUtils.cs` gains `SplitPluginName(ref string, out string)` — with an `onlyDriveColon` test so a Windows path with no class name is not mis-split — `HasPlugin<T>(string) : bool?` and `GetStorageProvider(IConfigSource, string)`. `Source/OpenSim.Server.GridServer/GridServiceConnectorLoader.cs:94-98` switches to `SplitPluginName`, and its `friendlyName` becomes the class name when given, else the whole name. The local connector carries the same guard: `Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Experience/LocalExperienceServiceConnector.cs:64-73`, "[EXPERIENCE LOCALCONNECTOR]: … experience features are off".

What another server sees: on a PostgreSQL or SQLite grid, experience requests are answered with a refusal and a warning instead of an exception, and a `[ServiceList]` entry written as `Module:Class` is parsed the same way in the grid-server loader as in the region.

**Ferroan.** The MySQL-only rule is present but enforced at a different moment. `crates/ferroan-services/src/experience/open.rs:38` reads "Experience store for MySQL only, so any other provider refuses to start", with the error at `:129` ("the pin has an Experience store for MySQL only") and `crates/ferroan-services/src/experience/store.rs:85` (`.ok_or(StoreError::Value("the Experience store is MySQL only"))`). The region's connector records the same rule at `crates/ferroan-region/src/experience.rs:57-58`. The HTTP surface is `crates/ferroan-services/src/experience/http.rs:106-108` (`/experience`, `/experience/`, `/experience/{*rest}`, all POST), and the three files cite `ExperienceServerConnector.cs` at `experience/mod.rs:27`, `experience/http.rs:28` and `experience/open.rs:27`.

The divergence is observable: C# 1.2 starts and answers a refusal per request; Ferroan refuses the connector at start. **Not checked:** what `crates/ferroan-robust/src/main.rs:580-890` does when the Experience section names a non-MySQL store — whether it mounts a listener that then fails, or skips the mount. The row that owns the region's experience connector is Q641 (`TASKS.md:960`, row P5.51a, TODO).

Classification: **not ported yet** for the per-request refusal; **Ferroan has the rule already** for the MySQL-only constraint, at a startup refusal instead (`crates/ferroan-services/src/experience/open.rs:129`). These are two statements about one change, and the maintainer should pick one — see §3.9.

#### 3.5.4 `XMLRPCModule.cs`: five null guards, no wire change

`Source/OpenSim.Region.CoreModules/Scripting/XMLRPC/XMLRPCModule.cs` changes in five places, all of the form `x ?? string.Empty`: `:299` `rpcInfo.SetStrRetval(sdata ?? string.Empty);`, `:471` `string strVal = (string) requestData["StringValue"] ?? string.Empty;`, `:681` `this.Sdata = sdata ?? string.Empty;`, `:766` `Sdata = (string) respParms["StringValue"] ?? string.Empty;`, `:774` `Sdata = (string) respParms["faultString"] ?? string.Empty;`. No method name, no request shape and no reply shape changes.

**Ferroan.** The `llRemoteData` surface is `crates/ferroan-region/src/xmlrpc.rs` (header at `:27` citing `XMLRPCModule.cs`, doc at `:34`), with the one exposed method name at `:814`/`:817` and the transport injected rather than bound (`:46-55`: "Nothing is bound here"; `crates/ferroan-region/src/startup.rs:5038-5043` records that no listener binds `XmlRpcPort` and that the side-by-side against the pin stays pending). Ferroan's readers are total by construction, so a missing `StringValue` is not a null.

Classification: **no effect**. A C# null-dereference fix on values the wire already carried; nothing an observer can see.

#### 3.5.5 Groups: a cache bypass and two null guards

`Addons/OpenSim.Addons.Groups/Remote/GroupsServiceRemoteConnectorModule.cs:392-402` — `GetGroupNotice` and `GetGroupNotices` now call `m_GroupsService` directly, dropping the `m_CacheWrapper` layer. What another server sees: group notices are fetched live instead of from a cache, so a notice that arrived after the cache was filled is visible on the next call.

`Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/GroupsModule.cs:263-266` hoists `IClientAPI client = sp.ControllingClient; if (client is null) return;` and subscribes and uses that local; `:1595-1597` adds `ISceneAgent agent = remoteClient.SceneAgent; if (agent is null || agent.PresenceType == PresenceType.Npc) return;`. `Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs:445-449` hoists a null-checked `IClientAPI`. `Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Presence/PresenceDetector.cs:69-72` hoists and null-checks one. `Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/GridUser/RemoteGridUserServiceConnector.cs:169`, `:184` and `:198` null-test `info`, and `:202-205` stops caching a null `GridUserInfo`, with the comment at `:202-203` "a user with no row yet (one who has never logged in) gets none: that is not kept, since their first position or home written makes the row, and the next call must see it."

The last of these is the only one with an observable effect beyond latency: a grid-user lookup for an avatar with no row is no longer cached as a miss, so the first position or home write is seen by the next call.

**Ferroan.** The group surface is `crates/ferroan-region/src/group_chat.rs` (header at `:27` citing `GroupsMessagingModule.cs`, the module's identity and start condition at `:71-79`), `crates/ferroan-region/src/group_bridge.rs:53`/`:134`/`:168`/`:227` (the four group requests the circuit posts) and `crates/ferroan-region/src/circuit_dispatch.rs:145-171` (the module gates) with the session post at `:385`. The open rows are Q769 (`TASKS.md:925`, row P5.31a, remote connector forms), Q753/Q754/Q755 (`:907-909`, rows P5.23c/P5.23g/P5.23h, group chat) and P5.26b/P5.27c/P5.28b (`:919`, `:921`, `:923`, all TODO). **Not checked:** whether Ferroan caches a grid-user miss anywhere, and whether Ferroan's group-notice path has a cache layer to bypass.

Classification: **not ported yet** for the cache bypass and the null-grid-user caching (rows Q769, P5.26b, P5.27c, P5.28b); **no effect** for the four hoisted null guards, which are C#-specific.

### 3.6 Region-to-region and service-to-service calls

#### 3.6.1 `viaTeleport`: a border cross is no longer checked as a teleport

This is the one genuine region-to-region wire change in the diff, and it is a single line.

At Pin10, `Source/OpenSim.Services.Connectors/Simulation/SimulationServiceConnector.cs` wrote `request.Add("viaTeleport", OSD.FromBoolean(viaTeleport));`. At `v1.2-rc`, `:318` reads

```csharp
request.Add("viaTeleport", viaTeleport ? OSD.FromBoolean(true) : OSD.FromString("false"));
```

with the comment at `:315-317`: "The JSON writer leaves out a false boolean, and a destination reads a missing viaTeleport as true, so a border cross would be checked as a teleport. A string survives the writer, and AsBoolean reads "false" as false on every receiver, older ones included."

Both halves of that premise are checkable and both hold. The writer: `Source/OpenSim.Framework/WebUtil.cs:584` `ServiceOSDRequest` serialises with `OSDParser.SerializeJsonToBytes(data)` at `:618` and sets `Content-Type: application/json` at `:636-637` (or `application/json-rpc` when `rpc` is true), adding `X-Content-Encoding: gzip` at `:631` when compressed. The reader: `Source/OpenSim.Server.Handlers/Simulation/AgentHandlers.cs` is **unchanged** by this diff, and its `DoQueryAccess` at `:315` defaults `bool viaTeleport = true;` at `:317` and reads the field only when present (`:319-320`). The destination's decision is `Source/OpenSim.Region.Framework/Scenes/Scene.cs:6641` `QueryAccess(...)` with `:6648` `if (!AllowAvatarCrossing && !viaTeleport)` and `:6677-6678` ("if crossing (viaTeleport false) check only the specified parcel") passing `viaTeleport` to `CheckLandPositionAccess`; `Scene.cs` gains 135 lines in this diff but none of them touch `QueryAccess`.

So what another region sees: a walking border cross now arrives with `"viaTeleport": "false"` in the JSON body instead of the key being absent, and an older destination that defaults to true still reads it as a cross. A teleport still arrives as a JSON boolean `true`.

**Ferroan.** The wire format matches — JSON, not LLSD: `crates/ferroan-region/src/simulation_client.rs:712` sets `CONTENT_TYPE: "application/json"`, `:706` signals compression with a non-standard `X-Content-Encoding: gzip` header, `:449` is `SimulationClient` and `:470`/`:500`/`:571`/`:618`/`:671` are the five calls, with the module header at `:27-42` citing `SimulationServiceConnector.cs`, `WebUtil.cs (ServiceOSDRequest)` and `OpenMetaverse.StructuredData/JSON/OSDJson.cs @ a3596616…`. Ferroan's outbound filter is `omit_value` at `crates/ferroan-region/src/simulation_client.rs:1568-1578`, documented at `:1426` as "`OSDParser.SerializeJsonToBytes`: default scalars are left out and strings …", and `:1570` is `Osd::Bool(false) | Osd::Int(0) => None`.

The query is packed at `:1040-1042`: `("viaTeleport", Osd::Bool(query.via_teleport))`. **So Ferroan reproduces the Pin10 defect exactly**: a `false` `viaTeleport` is omitted from the JSON body, and a C# 1.2 destination reading it with `AgentHandlers.cs:319` would default it to `true` and check the cross as a teleport.

Two things keep this from biting today, and both are worth stating because they are the reason the fix is not urgent rather than the reason it is unnecessary.

- Ferroan never sends `false`. Every production construction sets `via_teleport: true`: `crates/ferroan-region/src/source_hop.rs:915` (`access_query`, used at `:630`) and `crates/ferroan-services/src/login/launch.rs:1520` (whose own packer at `:1095` has the same `Osd::Bool` and the same omission rule at `:572-578`). The only `false` in the tree is a fuzz input, `crates/ferroan-region/tests/region_inbound_fuzz.rs:2248`.
- Ferroan refuses crossings on the inbound side anyway: `crates/ferroan-region/src/simulation.rs:2880-2885` answers `"Region crossings are not implemented"` (`:2885`) when `viaTeleport` is present and false, with the comment at `:2884` "Explicit Ferroan capability limit, not a C# refusal condition."

Ferroan's inbound reader is already ready for the string form, which is the half that would need no change: `crates/ferroan-region/src/simulation_client.rs:1025-1034` `osd_bool` reads `Some(Value::String(text)) => !text.is_empty() && text != "0" && !text.eq_ignore_ascii_case("false")` at `:1029-1031`, and the scene's own reader is `crates/ferroan-region/src/simulation.rs:2906` `osd_boolean`.

Classification: **not ported yet**. The row that owns this connector is P2.0i (`TASKS.md:211`, DONE, "Teleport to the C# neighbour and back, in grid mode … `EntityTransferModule.cs` and `SimulationServiceConnector.cs`") with R26 (`:118`, DONE #264) and P2.10b (`:287`, DONE #568, object crossing) behind it; no row names `viaTeleport` or the JSON default-omission rule. The fix is one line at `crates/ferroan-region/src/simulation_client.rs:1042` and one at `crates/ferroan-services/src/login/launch.rs:1095`, and it is in §3.9 as an open question because it changes what Ferroan puts on the wire before Ferroan implements crossings.

#### 3.6.2 Instant message transfer: a presence that is leaving is not "here"

`Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs` adds a delivery gate. `:154` `bool rootLeaving = false;`; `:165-166` the loop now calls `CanReceiveMessages(sp, out IClientAPI client)` and sets `rootLeaving |= !sp.IsChildAgent`; `:179` the child branch becomes `if (!ToRootOnly && childClient != null && !rootLeaving)`; `:200` and `:209` are the two new `internal static bool CanReceiveMessages` overloads (the first delegating at `:202`), whose doc at `:206-208` reads "As `CanReceiveMessages(ScenePresence)`, and gives the client that was checked. Send to that client, …". `:441` applies the same gate on the grid-incoming path (`if (sp != null && !sp.IsChildAgent && CanReceiveMessages(sp))`). `Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/HGMessageTransferModule.cs:139`, `:151-152`, `:164`, `:214`, `:220-221` and `:232` carry the same shape in `SendIMToScene`, calling `MessageTransferModule.CanReceiveMessages`.

What a sender sees: an instant message addressed to an avatar whose client is closing is no longer counted as delivered to that region. It goes to the grid lookup and, failing that, to the offline store — so it arrives, or it is stored, instead of vanishing.

`Source/OpenSim.Services.Connectors/Friends/FriendsSimConnector.cs:99` makes `FriendshipTerminated` `virtual`, and `Source/OpenSim.Services.Interfaces/IHypergridServices.cs:123` adds `bool LocalFriendshipTerminated(UUID userID, UUID exfriendID);` to `IFriendsSimConnector`. `Source/OpenSim.Services.HypergridService/HGFriendsService.cs:183` forwards it — `ForwardToSim("FriendshipTerminated", requestedFriendID, "", "", friend.PrincipalID, "");` — and `:391-395` adds the dispatch case to local or grid.

**Ferroan.** The transfer module is `crates/ferroan-region/src/instant_message.rs` (doc at `:36-43`: "`SendInstantMessage` delivers to a local root, then to a remembered child unless `ToRootOnly` is set, then to another region. The grid send is the `grid_instant_message` decision: a caller-supplied transport stands in for the XML-RPC client"), with `send` at `:400`, `xmlrpc_fields` at `:642` (it builds the 18-field `XmlFields`), `XmlFields` at `:125-126`, `GridInstantMessage` at `:86-87`, `SendReport` at `:169-170` and `InboundFields` at `:328-332`. The door is `crates/ferroan-region/src/instant_message_door.rs`, whose header at `:4-13` records that Q369 had shipped `llInstantMessage` with the pin's null-module return and that this module replaces it, and whose `:22-30` installs the pin's **first** arm — "A recipient holding a presence here" (`MessageTransferModule.cs` 152-168) — as a `TerrainFrame::seated` lookup plus a `TerrainFrame::send_instant_message` post. The scene-side trait is `crates/ferroan-scene/src/instant_message.rs:4-17`; the Hypergrid arrival is `crates/ferroan-region/src/hg_arrival.rs` (header at `:42` citing `MessageTransferModule.cs`, the transfer-module gate documented at `:90-92` and read at `:160`, `HgArrival` at `:417`); the config gate both C# modules share is `crates/ferroan-region/src/config.rs:3778` `TRANSFER_MODULES = ["MessageTransferModule", "HGMessageTransferModule"]`. Offline IM is `crates/ferroan-services/src/offlineim/mod.rs:36-46`, whose doc is explicit that "The region connector, the remote XML-RPC connector and the viewer packet are not here."

**Not checked:** whether Ferroan's presence gate tests `IsActive`/`IsLoggingOut` equivalents, i.e. whether a closing presence is treated as not here. I read the door's first arm's location but not its body. The open rows are P4.30 (`TASKS.md:597`, DONE #430, the decision core and its oracle), Q369 (`:641`, TODO) and Q847 (`:642`, TODO) — the rows are keyed `P4.F3.5` and `P4.F3.5a`.

Classification for the `CanReceiveMessages` gate: **not checked**. Classification for `FriendshipTerminated`/`LocalFriendshipTerminated` and the HG friends forward: **Ferroan has no counterpart** — `grep -rn 'FriendsSimConnector' crates/` returns nothing, and friends exist only server-side (`crates/ferroan-services/src/friends/`, `:33` `POST /friends`) with no outbound region-to-friends-service client.

A clean negative worth recording: the region-to-region grid IM send has **no concrete HTTP/XML-RPC transport** in this worktree. `crates/ferroan-region/src/instant_message.rs:40-41` says the grid send is "a caller-supplied transport stands in for the XML-RPC client", and `crates/ferroan-services/src/offlineim/mod.rs:46` says the region connector and the remote XML-RPC connector are not here. Rows P4.F3.5 (`TASKS.md:641`) and P4.F3.5a (`:642`) are open.

#### 3.6.3 Everything else in the connector tree

The remaining `Source/OpenSim.Services.Connectors/**` and `ServiceConnectorsOut/**` changes are local-delivery gates, null guards and the orphaned-items plumbing already covered in §3.5.2 and §3.6.2. Two are worth naming because they are not null guards:

- `XInventoryServicesConnector.cs:374` moves `UpdateFolder` from an interpolated query string to a dictionary passed to `InventoryMetadata.Write`. The form a Robust receives is unchanged in its fields; only the construction changes.
- `Source/OpenSim.Server.Handlers/Experience/ExperienceServerConnector.cs:32-41` and `ServerUtils.cs`'s three new helpers are covered in §3.5.3.

`crates/ferroan-outbound/` is a false friend for this section and should not be cited as a counterpart: its header at `crates/ferroan-outbound/src/lib.rs:27` cites `Source/OpenSim.Framework/OutboundUrlFilter.cs`, and `:48-56` describes it as "the host list a `[Network]` key carries, the address test over it, the `Uri` authority the test judges, and the `[Startup]` proxy route Q843 reads" — LSL and script HTTP egress filtering, not inter-region transport.

### 3.7 Archive and serialisation formats

#### 3.7.1 A new optional archive directory: `inventory-metadata/`

`Source/OpenSim.Framework.Serialization/ArchiveConstants.cs:51-52` adds `INVENTORY_METADATA_PATH = "inventory-metadata/"`, with the doc "Optional sidecars: older IAR readers ignore this directory and still load the inventory." `:199-203` records that a folder name with no `__<id>` suffix is already plain.

The writer is `Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiveWriteRequest.cs:314-317`, which writes an `inventory-metadata/<path>/folder.xml` LLSD-XML sidecar (`OSDParser.SerializeLLSDXmlString(metadata)` at `:315`) and gathers the thumbnail asset when `SaveAssets` is set (`:316-317`); the item-side thumbnail gather is at `:206-207`.

The reader is `InventoryArchiveReadRequest.cs`: `:222-224` the new ordinal `StartsWith(INVENTORY_METADATA_PATH)` branch calling `LoadFolderMetadata`; `:293` and `:393` `CreateFoldersForPath`, which now returns the folder and records a no-`__<id>` component with a warning; `:659-676` the new `LoadFolderMetadata`, which refuses a body past 4096 bytes, a path that is not `/folder.xml`, a folder path this archive did not declare ("Only folders already declared by this archive can receive metadata. Never address a user's folder by UUID." at `:664`) and a bad `thumbnail_id` or `favorite`, and changes `Type` only between unprotected types.

What an IAR author or reader sees: a new directory in the archive, optional, ignored by an older reader; and a folder's `type` can now travel with the archive between two unprotected types.

**Ferroan.** No counterpart, and no room for one yet: Ferroan has no thumbnail or favourite to write. The archive constants are `crates/ferroan-scene/src/oar/save.rs:93-105` (`CONTROL_FILE_PATH = "archive.xml"`, `ASSETS_PATH = "assets/"`, `REGIONS_PATH = "regions/"`, `OBJECTS_PATH = "objects/"`, `TERRAINS_PATH = "terrains/"`, `SETTINGS_PATH = "settings/"`, `LANDDATA_PATH = "landdata/"`) and the IAR naming is `crates/ferroan-scene/src/iar/path.rs:62-66` (`ESCAPE_CHARACTER '\\'`, `PATH_DELIMITER '/'`, `SEPARATOR "__"`) with `create_archive_folder_name`/`create_archive_item_name` at `:239`/`:245`. There is no `inventory-metadata` constant.

Classification: **not ported yet**, and no TASKS.md row names it (`grep -ni 'inventory-metadata\|InventoryMetadata' TASKS.md` returns nothing). The rows that own IAR saving are P5.68 (`TASKS.md:990`, "Save IAR folders and the control file", TODO — though `crates/ferroan-scene/src/iar/save.rs:401` `save_iar` and `:736` `save_iar_to_file` already implement the save and `iar/save_console.rs:203` `parse_save_iar` already parses the console line, so that row's status looks stale) and P5.68a (`:991`, save IAR filters and assets, TODO).

#### 3.7.2 Inventory item serialisation gains two elements

`Source/OpenSim.Framework.Serialization/External/UserInventoryItemSerializer.cs:49-50` adds the `ThumbnailID` and `IsFavorite` readers and `:282-285` the conditional writers — conditional in the same sense as `InventoryMetadata.Write`: an element is written only when the nullable has a value. `Source/OpenSim.Region.Framework/Scenes/Serialization/SceneObjectSerializer.cs:572` adds the `ThumbnailID` reader for a TaskInventoryItem and `:1950-1951` the conditional writer, and `:2071-2073` adds `obj.Shape ??= new PrimitiveBaseShape();`.

What an IAR or OAR reader sees: two new optional elements on an `InventoryItem` and on a task inventory item. An older reader ignores them; a newer reader reads them.

**Ferroan.** No counterpart. Ferroan's `UserInventoryItemSerializer` port is `crates/ferroan-scene/src/iar/items.rs` (header at `:27`, doc at `:37-44`, `ROOT_ELEMENT = "InventoryItem"` at `:77`, `deserialize` at `:88`) and its write side is `crates/ferroan-scene/src/iar/save.rs:41` (citing the same C# file) with `:1392` documenting "`Serialize` 217–302, the eighteen fixed elements". The `SceneObjectSerializer` port is `crates/ferroan-scene/src/xml.rs:88-107` (`to_xml2`, `to_original_xml`, `from_xml2`, `from_original_xml`), with `ExternalRepresentationUtils` at `:62`, `:250` and `:2947` and the read side at `crates/ferroan-scene/src/xml_read.rs:28`.

Classification: **not ported yet**, no TASKS.md row. Note that "the eighteen fixed elements" at `iar/save.rs:1392` is a count Ferroan's own documentation asserts; if the two new elements are ported, that sentence and the `UserInventoryItemSerializer` port both move.

#### 3.7.3 The tar reader accepts three long-name encodings

`Source/OpenSim.Framework.Serialization/TarArchiveReader.cs` rewrites `ReadHeader()`. Pin10 handled one case: `header[156] == (byte)'L'` (the GNU long-name tail), reading the long name and pulling up the next header. At `v1.2-rc` the remarks at `:100-104` say a long name comes three ways — "a GNU 'L' entry before the header (as OpenSim writes them), a pax 'x' extended header with a \"path\" record before it (bsdtar, Python, Go and .NET write these), or the ustar prefix field in the header itself" — and that "Pax global headers ('g') hold no entry and are skipped." The loop is `:106-161`, the GNU `L` test at `:125`, the pax path at `:136`, the ustar prefix join at `:155-161`, and a new `public static string ReadPaxPath(byte[] records)` at `:206`.

What an archive author sees: an IAR or OAR written by a tool that uses pax extended headers or the ustar prefix field now loads, where Pin10 read a truncated or wrong name.

**Ferroan.** Half a counterpart. Ferroan reads the GNU `L` tail: `crates/ferroan-scene/src/oar/tar.rs:27` (header citing `TarArchiveReader.cs`, `ReadEntry`, `ReadHeader`, `ReadData` and `ConvertOctalBytesToDecimal`, at `c401bceecd`), `next_member` at `:164`, `read_body` at `:183`, the long-name read at `:211` calling `read_long_name` at `:231`, and tests at `:527` (an empty header after a GNU long name throws), `:536` (a zero header after one is an entry) and `:589` (a long name past the path cap is refused before the body). The module doc at `:33-42` records what is *not* covered: "The checksum is not read. A GNU long-name header's following header is not tested for a zero block or an empty read." The writer emits it: `crates/ferroan-scene/src/oar/tar_writer.rs:39-40` ("A path whose UTF-16 length is over 100 units gets a `././@LongLink` member ahead of it"), the constant at `:69`, `write_file` at `:97`, `write_dir` at `:115` and `close` at `:125`.

No pax (`x`, `g`) handling and no ustar prefix join appear anywhere in `crates/ferroan-scene/src/oar/`.

Classification: **Ferroan has this behaviour already** for the GNU `L` case (`crates/ferroan-scene/src/oar/tar.rs:211`, `:231`, `:527`, `:536`, `:589`; `crates/ferroan-scene/src/oar/tar_writer.rs:69`, `:97`); **not ported yet** for pax `x`/`g` and the ustar prefix, and no TASKS.md row names them (`grep -ni 'pax\|ustar\|long name\|LongLink' TASKS.md` returns nothing).

#### 3.7.4 A failed save no longer leaves a truncated archive

`Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveWriteRequest.cs` gains `m_savePath` at `:85` and `m_partPath` at `:91`; `:104-111` sets both (`m_partPath = savePath + ".part"` at `:105`), throws `DirectoryNotFoundException` when the folder is missing (`:108`) and opens the `GZipStream` over the part file (`:111`); `:188` refuses a `ShuttingDown` scene; `:634-637` throws `InvalidOperationException` for a null terrain module; and `:704-725` moves the part file only on success (`File.Move` at `:709`, `File.Delete` at `:711`), logging `"[ARCHIVER]: Saving the OAR for {0} failed: {1}{2}"` with `"; {m_savePath} is unchanged"` at `:725`.

What an operator sees: a failed `save oar` leaves the previous archive intact instead of a truncated file, and a save during shutdown is refused rather than half-written.

`Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveReadRequest.cs` changes on the read side: `:475-508` an ordinal `StartsWith`; `:922-923` the comment and `:951-954` the `finally { landObject.Clear(); }`, because the `LandObject` subscribes to `OnFrame` in its constructor and would otherwise run the dwell update twice for the region's life; `:1326-1351` an `atNextNode` flag (`:1326` declared, the loop at `:1328`, set at `:1351`) so `ReadElementContentAsString` is called at the right node.

`Source/OpenSim.Framework.Serialization/External/ExternalRepresentationUtils.cs:93-98` adds an EOF abort, `:100` records `int depth = xtr.Depth;` and `:130-135` adds the processor-failure recovery loop (`while (!xtr.EOF && xtr.Depth > depth) xtr.Read();` then `if (xtr.NodeType == XmlNodeType.EndElement && xtr.Depth == depth) xtr.Read();`). `External/LandDataSerializer.cs:124-138` rewrites the `ParcelAccessEntry` loop to `xtr.Skip()` past anything that is not a `ParcelAccessEntry` at `depth + 1`. `Source/OpenSim.Region.Framework/Scenes/Serialization/CoalescedSceneObjectsSerializer.cs:201-202` adds `leaveOpen: true`.

**Ferroan.** The OAR write **diverges**, and Ferroan's own documentation says so — in a sentence that is now about the wrong revision. `crates/ferroan-scene/src/oar/save.rs:963-976` is `save_oar_to_file`; it opens with `File::create(Path::new(path))?` at `:974` and writes in place, and its doc at `:961-962` reads: "The pin opens `FileMode.Create` and wraps it in a `GZipStream`, so a failed save leaves the truncated file behind." That was true at Pin10. It is no longer true at `v1.2-rc`. There is no `.part` path and no rename anywhere in `crates/ferroan-scene/src/oar/save.rs`.

The read-side changes have no counterpart I can cite: `crates/ferroan-scene/src/parcels/oar.rs:34-45` is Ferroan's `LoadParcels` port and `:218` of `crates/ferroan-scene/src/oar/mod.rs` is `load_oar`; **not checked** whether either has a `finally`-shaped clear of a partially built land object or an `atNextNode` equivalent. `ExternalRepresentationUtils`' counterpart is `crates/ferroan-scene/src/xml.rs:62`/`:250`/`:2947` with the read side at `crates/ferroan-scene/src/xml_read.rs:28`; **not checked** for the depth-recovery loop. `LandDataSerializer`' counterpart is `crates/ferroan-scene/src/parcels/oar/land_xml.rs` (header at `:51`, doc at `:61`, `deserialize` at `:105`) — and note that Ferroan has **no land-data write side at all**: `land_xml.rs` exposes only `deserialize`, and `crates/ferroan-scene/src/oar/save_bodies.rs:544-549` states that the save answers `None` for `settings/` and `landdata/` bodies because P5.66 owns them (`TASKS.md:987`, TODO). `CoalescedSceneObjectsSerializer`' counterpart is `crates/ferroan-scene/src/coalesced.rs` (header at `:51`, `to_coalesced_xml` at `:70`, `from_coalesced_xml` at `:225`).

Classification: **not ported yet** for the `.part` atomic write (no TASKS.md row names it; `grep -ni '\.part\b\|part file\|truncated' TASKS.md` finds nothing relevant), and the doc comment at `crates/ferroan-scene/src/oar/save.rs:961-962` needs correcting whichever way the maintainer decides. **Not checked** for the four read-side changes.

#### 3.7.5 A negative: `crates/ferroan-format/` is not an archive crate

`crates/ferroan-format/src/lib.rs:18` is .NET `string.Format` composite-format parsing and rendering (`custom.rs`, `number.rs`, `parse.rs`). It contains no archive, tar, OAR or IAR code and is not a counterpart to `OpenSim.Framework.Serialization`. Worth stating because the crate name invites the assumption.

### 3.8 What a recording would have to change

The brief asks each change to name the fixture set and the xtask that makes it. Here is what exists and what each row of this section would move.

| Fixture set | Produced and checked by | What this section changes about it |
| --- | --- | --- |
| `fixtures/prim-updates/` (eight `part-*.bin`, `map.json`, `scene.db`) | `cargo xtask live run prim-capture grid --physics basicphysics` under the shared live lock; the seed comes from `cargo xtask regionstore prim-seed`; checked offline by `cargo test -p xtask prim_capture` (`fixtures/prim-updates/README.md:28-35`, `xtask/src/prim_capture.rs:139`, `:199`) | **Nothing, in bytes.** The eight recorded blocks are ordinary prims whose fields fit their prefixes, so §3.2.1's refusals do not fire on them. The recording does not witness the new refusal, and a part planted to overflow `TextureEntry` past 65,535 bytes would be needed for that. It is captured at Pin8 `c401bceecd…` and its sender is `CreatePrimUpdateBlock` at 7572–7862 of that revision |
| `fixtures/compressed-split/` (`packet-0.bin`, `packet-1.bin`, `blocks.bin`, `split.txt`, `meta.json`) | `cargo xtask compressed-split generate` / `verify` (`xtask/src/main.rs:1375`, `:1381`, oracle `tools/compressed-split-oracle/`); compared by `cargo test -p ferroan-client pin9_compressed_threshold_keeps_both_packets_and_the_pending_zeros` (`fixtures/compressed-split/README.md:22-25`) | **Nothing, in bytes.** Fifteen 119-byte boxes crossing position 1000; the split at `count == 14` is unchanged by `added && (count == 0 \|\| …)` because `count` is not zero there. The recording pins the 900/1000 thresholds and the carried zero run, all of which §3.2.2 leaves alone. It does not witness a refusal, and an oversized part planted in one of the fifteen boxes would be needed for that, as in the row above |
| `fixtures/circuit/` (`region-handshake.bin`, `packet-ack.bin`, `logout-reply.bin`, `sequence.cap`, …) | `cargo xtask live run login grid` (`fixtures/circuit/README.md`) | **Nothing.** The login capture holds one `ObjectUpdate` for the avatar, so no batching or refusal path is exercised |
| `fixtures/caps/` (24 files: `seed.*`, six `seed-binary-*` pairs, `events.*`, `empty-poll.*`, `manifest.json`) | `cargo xtask live caps-fixtures <capture-dir>` (`xtask/src/main.rs:891` dispatches `live`, `xtask/src/live_args.rs:1448` names the fixture, `:797` calls the generator, `xtask/src/caps_fixtures.rs:20` `generate` and `:47` `read_records`); the capture comes from `cargo xtask live run caps grid [--region ferroan]` (`xtask/src/live_args.rs:2752` lists the `caps` scenario, parsed and asserted at `:2441`) | **A new set would be needed.** None of the AIS capabilities is granted by Ferroan (`crates/ferroan-region/src/caps_policy.rs:66`), so no AIS request or reply can be captured from Ferroan at all, and the C# side's AIS replies are not in the existing capture |
| `fixtures/oracle/llsd/{xml,xml-formal,binary,binary-raw,notation,notation-header}/` | `cargo xtask oracle generate` / `oracle verify` (`xtask/src/main.rs:1275`, `:1276`, fixtures root `xtask/src/oracle.rs:54-55`); replayed by `crates/ferroan-llsd/tests/oracle_fixtures.rs:21`, fuzzed by `crates/ferroan-llsd/tests/llsd_fuzz.rs:778` | **Nothing.** The LLSD codec is unchanged by this diff (§3.4); only the payloads built from it change |
| `fixtures/experience/` (`caps.json`, `preferences.json`, `write.json`, `replies.json`, `replies-kv.json`, `connector.json`, `connector-kv.json`, `service-mysql.json`, `whitespace.json`) | `cargo xtask experience caps-generate` / `caps-verify` (`xtask/src/main.rs:1537`, `:1543`, via `xtask/src/access_oracle.rs:17` `run_into`), `experience preferences-generate\|verify` (`xtask/src/main.rs:1549`, `:1556`), `experience write-generate\|verify` (`:1563`, `:1570`); the connector, reply and reply-kv pairs sit at `:1529-1536` | **Not checked.** §3.3.5 could not be classified, so I cannot say whether the connector fixture witnesses the new store guard. Note the tool is `experience-caps` while the fixture directory is `experience` |
| `fixtures/bakes/bakes.json` | `cargo xtask viewer-bakes generate` / `verify` (`xtask/src/main.rs:1423`, `:1429`) | **Not checked** for §3.3.3's URL-base change; `docs/LIVE.md:288` describes the scenario in detail and it compares the C# fixture field by field |
| `fixtures/world-map/`, `fixtures/maptile/`, `fixtures/mapimage/`, `fixtures/map-upload/` | `cargo xtask world-map generate\|verify` (`xtask/src/main.rs:1503`, `:1506`), `maptile` (`:1679`, `:1680`), `mapimage` (`:1681`, `:1684`) | **Nothing.** No map change is in this diff's wire scope |
| `fixtures/give/cases.json` (`moves`, `removals`, `updates`, `copies`, `links` arrays) | `tools/give-oracle`, per Q855 (`TASKS.md:1055`, row `Q855`) and P5.118/Q912 (`:1059`) | **Not checked.** These are the UDP inventory-edit recordings; §3.3.1's AIS operations have no Ferroan counterpart to record against |
| OAR/IAR round trips | `cargo xtask` rows P5.63–P5.68a (`TASKS.md:982-991`); `crates/ferroan-scene/src/oar/` and `iar/` | **Two new sets would be needed** for §3.7: one archive carrying an `inventory-metadata/` sidecar, and one carrying a pax `x` or ustar-prefix member name. Neither exists |

The general shape: **the UDP recordings do not move, and that is the finding.** Ferroan's two prim-update recordings were captured at Pin8 and Pin9 and pin thresholds and block layouts that C# 1.2 leaves alone. What C# 1.2 adds is a *refusal* path, and no existing recording contains a part that would be refused. A recording that witnesses §3.2.1 or §3.2.2's new behaviour has to be planted, not captured.

### 3.9 Open questions

Each is a choice the maintainer owns. Each carries a recommendation.

1. **The compressed update block's length refusal.** C# 1.2 refuses a part whose compressed block passes `ushort.MaxValue` (`LLClientView.cs:8393-8399`). Ferroan saturates the two length prefixes instead (`crates/ferroan-scene/src/compressed_update.rs:261`, `:267`), which is the pin's TB93 behaviour and is recorded as such in `docs/limits/object.update-field.md`. Options: (a) adopt the refusal, close the divergence and update the limit row and TB93; (b) keep the saturation and record the divergence in a new `docs/found/Q*.md`; (c) keep it and say nothing. **Recommendation: (a).** The full path already refuses, so the two paths would agree, and a viewer that reads a saturated u16 length misreads the rest of the block exactly as C#'s own comment says. The cost is a limit-row edit and a TB93 note, not new code.

2. **`viaTeleport` and the JSON default-omission rule.** Ferroan omits a `false` boolean from every JSON body it posts (`crates/ferroan-region/src/simulation_client.rs:1570`, `crates/ferroan-services/src/login/launch.rs:574`), which is the defect C# 1.2 fixes at `SimulationServiceConnector.cs:318`. No Ferroan path sends `false` today. Options: (a) fix both packers now, one line each, and add a test that a false boolean survives the writer; (b) wait for the crossing work (P2.10b's successors) and fix it there; (c) leave it and record the divergence. **Recommendation: (a).** It is two lines, the inbound reader already handles the string form (`crates/ferroan-region/src/simulation_client.rs:1024-1033`, `crates/ferroan-region/src/simulation.rs:2906`), and fixing it now means the crossing work inherits a correct sender instead of rediscovering the omission. The omission rule itself must stay for every other field — it is libopenmetaverse's — so the fix is per-field, not a change to `omit_value`.

3. **Where the AIS work goes.** The whole of §3.3.1 and §3.3.2 is unported and no TASKS.md row names it. Options: (a) a new row under P5.101 beside Q854/Q855, scoped to the AIS capabilities alone; (b) fold it into Q854 or Q855, which are already IN PROGRESS on branches; (c) leave it unrowed until a viewer needs it. **Recommendation: (a), and do not fold it into Q854 or Q855.** Both are mid-flight on `feat/q854-inventory-items` and `feat/q855-inventory-folders-remove`, both are scoped at "about a day", and AIS v3 is a separate transport (CAPS over HTTP, LLSD bodies, `tid` receipts) from the UDP inventory packets they close on. A row that names `InventoryAPIv3` and `LibraryAPIv3` also gives `docs/found/Q852-caps-sent.md:46-47`'s "no row" something to point at.

4. **The `OAR` atomic write.** C# 1.2 writes `<path>.part` and moves it on success; Ferroan writes in place and its doc comment says the pin leaves a truncated file behind (`crates/ferroan-scene/src/oar/save.rs:961-962`). Options: (a) adopt the part-file write and correct the comment; (b) keep the in-place write and correct only the comment; (c) keep both as they are. **Recommendation: (a), but only with a row.** It is an operator-visible property — a failed `save oar` on a full disk currently destroys the previous archive — and it is cheap. Whichever is chosen, the sentence at `:961-962` must change, because it now describes a revision Ferroan has moved past.

5. **The experience store guard's shape.** C# 1.2 warns and answers a per-request refusal when the store has no Experience plugin (`ExperienceServerConnector.cs:35-37`); Ferroan refuses the connector at start (`crates/ferroan-services/src/experience/open.rs:129`). Options: (a) keep Ferroan's startup refusal and record why; (b) add the per-request refusal so a PostgreSQL grid starts and answers; (c) do both. **Recommendation: (b) only if a non-MySQL grid is a supported deployment; otherwise (a) with a recorded reason.** Ferroan's `crates/ferroan-robust/src/main.rs:4-15` already serves only the sections whose ini is present, so a grid without MySQL may simply not name the Experience section, in which case the startup refusal never fires and the question is moot. **Not checked:** which of those two is true.

6. **The short-throttle-block readout.** C# 1.2 logs a Debug line naming the byte count and the agent when it ignores a short throttle block (`LLUDPClient.cs:374` tests `throttleData.Length < 7 * 4`, `:376` logs); Ferroan returns silently (`crates/ferroan-client/src/throttle.rs:373-375`). AGENTS.md §6 asks that every bound from outside report through a stable limit id with its own file under `docs/limits/`. Options: (a) add a limit id; (b) leave it silent and record why a two-byte-short inbound packet is not a bound worth a readout. **Recommendation: (b), with the reason recorded.** The rates are kept unchanged, nothing is lost, and the packet is well-formed enough to have decoded — this is a tolerance, not a refusal. But the decision should be written down, because §6's rule reads as covering it.

### 3.10 What this section did not read

Stated plainly, because a gap that is not named is a gap that gets trusted.

- **`Source/OpenSim.Region.Framework/Scenes/Scene.cs`** — 135 added lines across 13 hunks. I checked that none of them touch `QueryAccess`, `Thumbnail`, `IsFavorite` or `GetOrphanedItems`, and I read `:6641-6681` for the crossing decision, but I did not read the other twelve hunks. They may carry wire-visible changes this section misses.
- **`ExperienceModule.cs`'s Ferroan counterpart** — §3.3.5 is marked **not checked** because I did not read Ferroan's parcel-entry arm or its attachment-detach order.
- **`fixtures/experience/`, `fixtures/bakes/`, `fixtures/give/`** — marked **not checked** in §3.8 for the three rows I could not tie to a classified change.
- **The OAR/IAR read side** — §3.7.4's `ArchiveReadRequest.cs:922-950` (`finally { landObject.Clear(); }`) and `:1324-1378` (`atNextNode`), and `ExternalRepresentationUtils.cs:130-135`'s depth-recovery loop, are marked **not checked** against `crates/ferroan-scene/src/parcels/oar.rs`, `oar/mod.rs:218`, `xml.rs` and `xml_read.rs`.
- **`crates/ferroan-robust/src/main.rs:580-890`** — whether a non-MySQL Experience section mounts a failing listener or is skipped (open question 5).
- **Whether Ferroan's seed and its handed-out uploader URL can diverge** (§3.3.3) — I did not read the seed-reply builder's URL construction line by line.
- **Whether Ferroan keeps a per-region bad-folder list** (§3.3.6) — the `BadKey` change has no obvious counterpart, but I did not confirm the absence by reading `fetch_caps.rs:506`'s `descendents()` in full.
- **`docs/limits/` for a short-throttle-block id** (open question 6) — I listed the UDP limit files and found none, but I did not grep every limit file for the word "throttle".
- **The C# test tree.** `name-status.txt` carries many `Tests/…` additions in these areas. I read none of them; every statement above rests on `Source/` only.
- **`Docs/RELEASE_NOTES_1.2.md` and `Docs/feature/ais-v3/VIEWER-PARITY.md`**, both new at `v1.2-rc`. They are the reference's own account of the AIS work and would be the fastest cross-check on §3.3.1; I did not read them.
- **Every LLSD field the AIS router parses but does not change.** §3.4 lists the fields this diff adds, re-types or removes. It does not claim to be a complete inventory of the AIS request and reply vocabulary, and the `tid`, `depth` and `children` query parameters (`AisRouter.cs:154`, `:166`, `:168`) are pre-existing rather than new.

## 4. Configuration

Sixteen ini-shaped paths changed in the range; fifteen of them are shipped configuration and one is a test resource ([`name-status.txt`](../../.scratch/q908-data/name-status.txt) is the previous turn's artifact, not a committed file, so the paths are named here): `Addons/os-webrtc-janus/os-webrtc-janus.ini` and its `.example`, `Source/OpenSim.Region.OptionalModules/World/Currency/config/MoneyServer.ini.example` and `OpenSim.ini.sample`, `Source/OpenSim.Server.GridServer/AppData/GridServer.ini.example` and `GridServer.HG.ini.example`, `Source/OpenSim.Server.MoneyServer/AppData/MoneyServer.ini.example` and `RegionServer.ini.sample`, `Source/OpenSim.Server.RegionServer/AppData/RegionServer.ini.example` and `RegionServerDefaults.ini`, `config-include/GridCommon.ini.example`, `config-include/Standalone.ini`, `config-include/StandaloneCommon.ini.example`, **`config-include/osslEnable.ini` (new)**, `config-include/storage/SQLiteStandalone.ini`, and `Tests/OpenSim.Data.Tests/Resources/TestDataConnections.ini`.

The single largest change is not a key. **The shipped samples were rewritten around a new file layout.** `RegionServer.ini.example` replaces its own opening paragraphs: "This is the main configuration file for the region server. Copy RegionServer.ini.example to RegionServer.ini … Without --inifile the region server reads OpenSim.ini instead." Every reference to `OpenSim.ini` in the samples becomes `RegionServer.ini`, every `Robust.exe` becomes `GridServer`, and every path relative to `bin/` becomes relative to "the server's working directory" (`PIDFile = "/tmp/OpenSim.exe.pid"` → `"/tmp/RegionServer.pid"`, `bin\SSL\ssl` → `SSL/ssl`, `bin/Regions` → `Regions`). Those are documents, not keys, and a grid's existing ini keeps working; but a Ferroan operator's runbook and every Ferroan sample that quotes them are now quoting the old layout. **Not checked** whether Ferroan ships its own copies of these samples.

### New keys, and whether their C# code is new

Measured by `git grep -c <key> <revision> -- '*.cs'` in the clone: a key whose code is unchanged between Pin10 and `v1.2-rc` is a sample catching up to the code, and one whose count goes from 0 is genuinely new.

| Key | C# files at Pin10 → v1.2-rc | Read at (v1.2-rc) | What it does | Ferroan |
| --- | --- | --- | --- | --- |
| `MoneyServerAccessKey` | 0 → 3 | `Source/OpenSim.Region.OptionalModules/World/Currency/DTLNSLMoneyModule.cs:324`, `Source/OpenSim.Server.MoneyServer/Controllers/MoneyXmlRpcSettings.cs:125` | A shared secret of at least 32 characters between a region server and the money server. The region logs an error and the money server reads it for its own side. | **Not read by Ferroan** (0 references in the tree). The money XML-RPC endpoint gains an authentication requirement, so `cargo xtask money cross` — which compares against the C# money server — has a new precondition. [§3](#3-the-wire) |
| `GridServiceAccessKey` | 0 → 2 | `Addons/os-webrtc-janus/WebRtcVoice/WebRtcVoiceServerConnector.cs:68`, `…/WebRtcVoiceServiceConnector.cs:76` | The same shape of secret for the legacy region-to-grid WebRTC JSON-RPC connector. The shipped comment says **"Without it, the legacy connector is disabled."** | **Not read by Ferroan**; Ferroan ports no WebRTC connector (**not checked** beyond the citation index) |
| `MaxConcurrentBakes` | 0 → 1 | `Source/OpenSim.Region.OptionalModules/Avatar/ServerSideBaking/ServerSideBakingModule.cs:79`, read at `:92`, floored at 1 at `:94` | Caps concurrent server-side bakes; the default is "a quarter of the cores, at least 1". The comment says baking every arriving avatar at once "used every core and GBs of memory, and the region stalled", and that the same bake is now made once and shared. | **Not read by Ferroan.** Ferroan has bake recordings (`fixtures/bakes`, `cargo xtask avatar bakes-generate`); a concurrency cap changes scheduling, not a recorded byte, so **not checked** whether any recording moves |
| `DrawPlantsOnMapTile` | 0 → 2 | `Source/OpenSim.Region.CoreModules/World/Warp3DMap/Warp3DImageModule.cs:117` | Draws Linden trees and grass on Warp3D map tiles, in their species' leaf colours. | **D253**: Ferroan ports none of `Warp3DImageModule.cs`; "the Warp3D keys stay in the config reader". So this reaches Ferroan only as a key its config reader must tolerate |
| `MapTileSupersample` | 0 → 1 | `Warp3DImageModule.cs:119`, clamped to 1…4 | Renders the tile this many times larger and reduces it. 1 turns it off. | As above |
| `MapTileHillShade` | 0 → 1 | `Warp3DImageModule.cs:121`, clamped to 0…1.5 | Terrain slope shading, lit from the north-west. 0 turns it off. | As above |
| `ControlPlaneTrustedHosts` | 5 → 5 | `Source/OpenSim.Server.Handlers/Base/ControlPlaneAccess.cs` ( Ferroan ports it at `crates/ferroan-http/src/control_plane.rs:73`, which reads this key **and** the older `TrustedControlPlaneHosts`) | **Unchanged in code.** PR #798 (2026-12-22) only adds the key to the two GridServer examples. The example's own comment is the finding: a region server whose address is not listed "cannot save them: the save fails in the viewer, and the GridServer answers as if the method did not exist, **without a log line**." | **Ferroan has this behaviour already** — `crates/ferroan-http/src/control_plane.rs:73` and `crates/ferroan-http/src/control_plane_tests.rs:115,169,181,190,237,282` |
| `MinWorkerThreads` | 4 → 5 | `Source/OpenSim.Server.Base/Hosting/ProcessSetupOptions.cs:29` (code default 500), raised at `ProcessSetupService.cs:47`, `OpenSim.cs:57` | The code default is unchanged; `RegionServerDefaults.ini` gains `MinWorkerThreads = 128` with a comment explaining that a teleport waits on the destination and the runtime adds only a few threads a second past the minimum. | Not read by Ferroan; a thread-pool size is not observable in a recording |

### Renamed keys

Three renames break an existing ini. Upstream's own AGENTS.md rule — "Existing grids upgrade in place. New configuration options default to the current behaviour unless the change is a fix" — is what these three test.

| Old | New | Where | Effect on an existing ini |
| --- | --- | --- | --- |
| `BalanceMessageScvLandSale` | `BalanceMessageRcvLandSale` | `MoneyServer.ini.example`, `World/Currency/config/MoneyServer.ini.example`; the message changes from "Paid the Money L${0} for Land." to "Received L${0} for Land." | A grid that set the old key keeps its old value only if the C# still reads it — **not checked**; Ferroan cites both spellings (4 files each), so a port that follows the rename must say which one the pin reads |
| `[Startup]emailmodule`'s `enabled` (three separate spec lines, all named `enabled`) | `enableEmailToExternalObjects`, `enableEmailToSMTP`, and four count keys | `RegionServer.ini.example`'s `;#` spec lines | **The C# already read the new names at Pin10**: `enableEmailToSMTP` is in 1 C# file at Pin10 and 2 at `v1.2-rc`, `MailsToSMTPAddressPerHour` likewise. The spec lines were stale documentation of a key the code already used. Ferroan already follows the code, not the sample: `crates/ferroan-region/src/config.rs:2347` reads `enableEmailToExternalObjects`, `:2354` `enableEmailToSMTP`, `:2361` `MailsToPrimAddressPerHour`, `:2368` `MailsFromOwnerPerHour`, `:2395` `MailsToSMTPAddressPerHour` (defaulting to the prim-address value, as the new sample's comment says). **No effect on Ferroan** |
| `MailsToAddressPerHour` | removed; `MailsToSMTPAddressPerHour` takes its place with a default of 50 and the comment "When not set, the MailsToPrimAddressPerHour value is used." | `RegionServer.ini.example` | Ferroan has **0** references to `MailsToAddressPerHour`, so nothing to remove |

### Changed defaults

Each of these changes what a grid does with no edit to its ini, which is the category the maintainer cares about most.

| Key | Pin10 → v1.2-rc | Where the sample says so |
| --- | --- | --- |
| `[Startup] SaveCommandHistory` | `false` → `true` | `RegionServer.ini.example` |
| `[Startup] CertRenewOnStartup` | `true` → `false` | `RegionServer.ini.example` |
| `[Startup] allow_grid_gods` | `false` → `true` | `RegionServer.ini.example` — a permission default moving to allow |
| `[Startup] DrawPrimOnMapTile` | `false` → `true` | `RegionServer.ini.example` |
| `[Startup] physics` engine list | `{OpenDynamicsEngine BulletSim basicphysics POS Jolt}` → `{ubODE BulletSim basicphysics POS Jolt}` | `RegionServer.ini.example`; `RegionServerDefaults.ini` loses its `; physics = modified_BulletX` line. OpenDynamicsEngine leaves the shipped list |
| `[SMTP] MailsToPrimAddressPerHour` | `20` → `50` | `RegionServer.ini.example` |
| `[Experience] ExperienceServerURI` | `${Const|BaseURL}:${Const|PrivatePort}` → `${Const|PrivURL}:${Const|PrivatePort}` | `config-include/GridCommon.ini.example`, which also **loses** `LocalServiceModule = "OpenSim.Services.Connectors.dll:RemoteExperienceServicesConnector"`. Ferroan cites `ExperienceServerURI` in 13 files, so this is a live key for it |
| `[DatabaseService]` MSSQL block | removed from `GridCommon.ini.example` and `StandaloneCommon.ini.example`; `SQLiteStandalone.ini`'s comment now reads "MySQL/PostgreSQL" | MSSQL leaves the shipped samples, and the range retires a stale example rather than dropping support. Measured: `GridCommon.ini.example:26-32` at Pin10 is the whole block — `;StorageProvider = "OpenSim.Data.MSSQL.dll"` and its `SQLEXPRESS` connection string — and at `v1.2-rc` that file names MSSQL **nowhere**. There is no MSSQL provider project at either revision (`Source/OpenSim.Data.*` is Model, MySQL, MySQL.MoneyData, Null, PGSQL and SQLite in both; `Tranquillity.sln` has 0 MSSQL matches), and Ferroan has none either: the 16 `mssql`/`sql server`/`tds` hits in `crates/` and `xtask/` are all that substring inside "MySQL server" and "DTDs". So [PHASE7-MIGRATION.md](PHASE7-MIGRATION.md)'s finding at `:165` and `:308` — the example "names `OpenSim.Data.MSSQL.dll`", "the tree has no MSSQL provider" — is closed by the range, and nothing in Ferroan has to change |
| `config-include/Standalone.ini` | gains `UserAccountService = "OpenSim.Services.UserAccountService.dll:UserAccountService"` | A standalone region now names the account service explicitly |
| `Tests/OpenSim.Data.Tests/Resources/TestDataConnections.ini` | the MySQL and SQL Server connection strings are replaced by `OPENSIM_TEST_MYSQL` and an empty SQLite path | "The steps build on each other from an empty store (T001_LoadEmpty), so a file kept between runs would make the second run fail." That is the same discipline [§2](#2-the-database)'s regenerated `fixtures/db` needs |

### The new `config-include/osslEnable.ini`

82 lines, added, and **ships with every setting commented out** — its own header says "It ships with every setting commented out, so as shipped it changes nothing." It is the region-local override file included from `osslDefaultEnable.ini`, which exists at both revisions. It carries `[OSSL]` with `AllowOSFunctions`, `AllowMODFunctions`, `AllowLightShareFunctions`, `PermissionErrorToOwner`, `OSFunctionThreatLevel`, the `osslParcelO` / `osslParcelOG` / `osslNPC` macros, the `Allow_<FunctionName> = parameters` form and the `GRID_GOD` / `GOD` / `ACTIVE_GOD` / `ESTATE_MANAGER` / `ESTATE_OWNER` / `PARCEL_OWNER` / `PARCEL_GROUP_MEMBER` / uuid list.

Ferroan reads `AllowOSFunctions` (106 files) and `OSFunctionThreatLevel` (57 files) and `osslDefaultEnable` (64 files), and reads **`AllowMODFunctions` in none**. So the new file reaches Ferroan as one more include in the chain it already walks, and the MOD-function gate is a key Ferroan does not implement. **Not checked** whether Ferroan's include chain would pick up a file named `osslEnable.ini` in `config-include/` without being told to; that is a one-line check against the config reader and it belongs to whoever writes the row.

### What §4 asks of the move

Nothing in this section changes a Ferroan recording by itself. Three things need work, in this order: the money server's new shared secret, because it is an authentication requirement on an endpoint Ferroan's `cargo xtask money cross` compares against; the `ExperienceServerURI` constant change and the loss of `RemoteExperienceServicesConnector` from `GridCommon.ini.example`, because Ferroan cites that key in 13 files; and the three renamed or removed email and balance keys, where Ferroan already follows the C# and the samples were behind — so the work is re-reading the samples, not the code.

## 5. The bugs we recorded

`docs/tranquillity-bugs/` holds **364** entries at `origin/main` `8d3a0ea512` — 364 `.md` files and nothing else in the folder, counted three ways (`ls`, a glob, and `git ls-tree origin/main`). Each is its own file with one table row, but **the rows do not share a layout**, and that decides what a column scan can see:

| Layout | Columns | Entries |
| --- | --- | --- |
| Current | `# · Found · C# file (revision) · What goes wrong · Who depends on it · Ferroan does · Upstream` | **300** |
| Older | `# · Found · C# file · What went wrong · Fixed in · Pin that brought it in · Regenerated` | **57** |
| Unparseable | no header row matching the above | 7 |

Only the 57 older-layout entries have a `Fixed in` column, so a scan of that column reads **57 of 364**. The 300 current-layout entries carry `Upstream` instead, and a scan of *that* column cannot answer this section's question either: 215 of the 300 read "Not filed.", "Not filed yet", "Not filed" or "Not reported yet", and exactly **one** PR number appears anywhere in the column (#489), none of them in #581–#854. `Upstream` records whether a bug was *reported*, not whether it was *fixed*, so an entry whose bug was fixed upstream without ever being filed has no cell that can show it. The next subsection names one that is.

### What the 1.2 range fixes: one entry, and the column scan cannot see it

Measured over the `Fixed in` column of the **57 entries that have one**:

| Reading | Count |
| --- | --- |
| Entries whose `Fixed in` names a pull request | 56 |
| Entries whose `Fixed in` names none | 1 |
| Distinct pull requests named there | 46 |
| The lowest and highest named | **#411 and #580** |
| …of those, in the range's #581–#854 | **0** |
| Entries with no parseable table row | 7 (`tb4-was-removed-on.md`, `tb61-24-november-2026.md`, `tb69-24-november-2026.md`, `tb328-11-december-2026.md`, `avatar-collision-sound-type-one-zero-volume.md`, `pgsqlgenerictablehandler-store-9-december.md`, `raise-collision-script-events-empty-catch.md`) |

**Every upstream fix those 57 name landed at #580 or earlier, so Pin10 already carries all of them and the range adds none.** That is the whole of what the column can prove. It is not a statement about the other 300 entries, and the earlier draft of this section drew exactly that wrong inference from it.

**[TB104](../tranquillity-bugs/tb104-on-mysql-8-4.md) is fixed in this range, and nothing in the folder says so.** Its row reads: on MySQL 8.4, re-storing a fetched session after `ReportAgent` returns false, with Robust's en-US culture and the oracle's invariant culture; the same operation succeeds with sv-SE; removing just the fetched `LastSeen` field lets the write succeed. Cited files `Source/OpenSim.Data.MySQL/MySQLPresenceData.cs` and `MySQLGenericTableHandler.cs`, found 25 November 2026 by Q26c against Pin8 `c401bceecd`. Its `Upstream` cell reads **"Not filed yet"**.

The fix is `f4146cbc590efe463d62b0e0ddaec24f4a583c00` (2026-12-03), "MySQL generic table: a fetched timestamp is stored back in any culture", merged as **PR #589** (`7d8d18489e`, 2026-12-06, "Merge pull request #589 from KanikaBreed/fix/mysql-presence-culture"). It changes `Source/OpenSim.Data.MySQL/MySQLGenericTableHandler.cs` **+7/−1**, and its own commit message is TB104's text restated: `DateTime.ToString()` under the process culture gives a value "which MySQL 8.4 refuses as an incorrect datetime value", `MySqlFramework` turns the error into 0 rows so `Store` returned false, "a Presence session read after `ReportAgent` set `LastSeen` could not be stored again; under sv-SE it happened to work". The handler now writes the column as `dt.ToString("yyyy-MM-dd HH:mm:ss.FFFFFF", CultureInfo.InvariantCulture)` beside a new `using System.Globalization;`. `MySQLPresenceData.cs`, the entry's other cited file, did **not** change in the range.

So the range fixes at least one recorded bug, and the reason no column showed it is that **`Upstream` records reporting, not fixing**: 283 of the 300 current-layout entries read "Not filed", "Not filed yet" or "Not reported yet", and the one PR number anywhere in the column is #489. TB104 was written before #589 merged and has had no reason to change since. **Whether TB104 is the only one is not checked** — answering it means reading 300 entries against 380 commits, which is item 8's work and not this survey's.

Two corrections to the earlier draft, both from the same mistake of treating one layout as the folder's:

- The dependency judgement is **not** in `Fixed in`. It is the current layout's `Who depends on it` column, and **80** of the 300 carry one of the forms the draft quoted — "No known viewer or server relies on this refusal", "No dependency identified". That is the record [AGENTS.md](../../AGENTS.md) section 1 asks for: "If Tranquillity has a bug, reproduce its observable behavior only where viewers or other servers depend on it, and record the decision." Those 80 are the entries where Ferroan's behaviour is a decision rather than a port, and they are the ones a pin move can turn into a difference without any code of Ferroan's being wrong.
- The entry count is **364**, not 356.

**TB104 is also the one place in this section where the move makes Ferroan's position easier rather than harder.** Its `Ferroan does` cell reads "Q26c2 stores the fetched timestamp unchanged. The MySQL two-way cross-read checks both results (D84)" — Ferroan never reproduced the refusal, because Rust has no process culture to format with. What the move does change is the C# side of that two-way cross-read: the fixture now compares a Ferroan store against a server that formats timestamps invariantly, which is the behaviour Ferroan already had. **Not checked:** which fixture set the D84 cross-read records, and whether it asserts the refusal.

A second entry shows the same citation staleness from the other side. [`pgsqlgenerictablehandler-store-9-december.md`](../tranquillity-bugs/pgsqlgenerictablehandler-store-9-december.md) — one of the 7 unparseable, prose rather than a table — cites `Source/OpenSim.Data.PGSQL/PGSQLGenericTableHandler.cs` **411** for `constraints.Add(new KeyValuePair<string, string>(kvp.Key, kvp.Key))`. That file changed **+19/−9** in the range and the defect is **still there, at `:421`**. So this entry's bug is not fixed and its line number is: the five hunks above it (`@@ -26`, `-100`, `-113`, `-159`, `-311`) shifted the site by ten lines.

### Which entries the range touches, and how far that reaches

A TB entry cites the C# it rests on. The earlier draft of this section reported 200 distinct `Source/…` paths cited across the entries, 69 of them changed in the range, and 165 entries citing at least one. **Those three figures are not re-derived here and should not be relied on**: the draft counted 356 entries where the folder holds 364, and my own extraction over all 364 gives 196 distinct paths, 68 changed and 169 entries, from a regex that matches only a fully-qualified `Source/…` path. The two extractions are different and neither confirms the other.

What both share is a **blind spot of exactly the kind that hid TB104**. TB104 names its second file bare — "`MySQLPresenceData.cs` and `MySQLGenericTableHandler.cs`" — so a path-shaped extraction sees only the first, and that one did not change in the range. TB104 is therefore **not** on the reading list, while the bug it records **is** fixed by the range. A reading list built from cited paths cannot find an entry whose fix arrived in a file the entry named without a path, and TB104 is one proven case. It is still a reading list and not a verdict — a changed file is not a fixed bug — but it is no longer "the only mechanical answer", and 165 of 364 was always too many to dismiss.

### The three known-difference tests still pass, and here is the measurement

[TASKS.md](../../TASKS.md) line 80 records row `P0.10n4`: "Known-difference tests, part (4) of P0.10n, for TB1, TB10 and TB11: each asserts the C# fixture or oracle still shows the bug, so a pin move that fixes it fails." [WORK_QUEUE.md](../../WORK_QUEUE.md) line 1250 says the same and adds that the message names what to change. Each test is therefore a tripwire on this move, and each of the three sites can be checked directly:

| Test | Asserts at | The C# site | Changed in the range? |
| --- | --- | --- | --- |
| TB1 — `XmlSerializer` threw when flags held a bit with no name | `crates/ferroan-services/tests/oracle_fixtures.rs:127` and `:163` — "TB1: flags_text still emits unnamed bits. Change `crates/ferroan-services/src/asset/xml.rs` flags_text." | `StoredAssetFlags.FromStored`, `Source/OpenSim.Framework/AssetBase.cs:59` | **No** — `git diff --shortstat 7dbaf74dd6 v1.2-rc -- Source/OpenSim.Framework/AssetBase.cs` is empty |
| TB10 — grid register and deregister accepted HTTP 302 and 500 | `crates/ferroan-region/src/grid.rs:3786` — "TB10: {path} still accepts a non-2xx status. Change `crates/ferroan-region/src/grid.rs` grid_form and FormStatusPolicy::Checked." | `WebUtil.MakePostRequest`, `Source/OpenSim.Framework/WebUtil.cs:1329` | The file changed (+9/−1) but **not at that site**: the three hunks are at `@@ -589`, `@@ -667` and `@@ -692` |
| TB11 — a pre-root reconnect from another UDP endpoint dropped the watcher, the Presence session and the online flag | `crates/ferroan-region/src/main.rs:21595` and `:21609` — "TB11: fixtures/pin3/lifecycle.json pre_root_endpoint_reconnect.after does not keep the circuit…" | `Scene.ReplaceChildConnection`, `Source/OpenSim.Region.Framework/Scenes/Scene.cs:5112`, called from `Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs:1799` | `Scene.cs` changed (+135/−10) but **neither `ReplaceChildConnection` nor `LoginPresenceRemoved` appears anywhere in that diff** |

So the prediction this survey makes is that **all three tests still pass at `v1.2-rc`**, and that a move which fails one of them has found something this survey did not. The three entries record their fixes at #440, #438 and #437, each brought in at Pin6 `1d7abb8337`, so Pin10 and the candidate both carry them.

### Where Ferroan follows the old behaviour on purpose

[AGENTS.md](../../AGENTS.md) section 1 gives the rule the move reads under: "When its upstream fix arrives through a pin move, regenerate the fixtures that touch it against the fixed behavior." [D21](../DECISIONS.md) is the pin-while rule that lets the maintainer's carried fixes sit in the pin ahead of upstream review. Thirteen sites in Rust and xtask say, in as many words, that Ferroan keeps a C# behaviour it would not choose:

| Entry | Ferroan site | What it keeps | Cited path changed in the range? |
| --- | --- | --- | --- |
| TB58 | `xtask/src/xasset_live.rs:149` and `:787` | a known difference in the xasset live run | no |
| TB70 | `crates/ferroan-scene/src/settings.rs:60` | "keeps the fresh default and the region still loads" | **yes** — `Source/OpenSim.Data.SQLite/SQLiteSimulationData.cs`, `Source/OpenSim.Region.Framework/Scenes/Scene.cs` |
| TB79 | `crates/ferroan-region/src/source_hop.rs:957` | "keeps the up axis `CopyTo` already stored" | **yes** — `Source/OpenSim.Framework/ChildAgentDataUpdate.cs` |
| TB84 | `crates/ferroan-client/src/throttle.rs:941` | "keeps the rates (D68, TB83, TB84)" | **yes** — `Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs` |
| TB87 | `xtask/src/avatars_capture.rs:885` and `xtask/src/parcel_hide_capture.rs:607` | "C# can also send the kill to the leaving viewer after its LogoutReply" | **yes** — `Source/OpenSim.Region.Framework/Scenes/Scene.cs` |
| TB89 | `xtask/src/avatars_capture.rs:1215` | "keeps C#'s placeholder for an unknown id" | **yes** — `Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs` |
| TB91 | `crates/ferroan-services/src/asset/fsfiles_tests.rs:585` | "known difference" in the FSAssets file store | **yes** — `Source/OpenSim.Services.FSAssetService/FSAssetService.cs` |
| TB270 | `crates/ferroan-services/src/regions/pgsql_tests.rs:454` | "keeps the name it was inserted with" | no |
| TB334 | `crates/ferroan-services/src/offlineim/store.rs:56` | "divergence is TB334" | no |
| TB336 | `crates/ferroan-scene/src/media_write.rs:961` | "keeps no media bit it wrote" | no |
| TB385 | `crates/ferroan-scene/src/iar/save_console.rs:150` | "divergence is TB385" | no |
| TB391 | `crates/ferroan-scene/src/terrain_image.rs:531` | "divergence" in the terrain image walk | **yes** — `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` |
| TB401 | `crates/ferroan-scene/src/frame/scene_ban_enforcement.rs:657` | "divergence" in ban enforcement's teleport-home leg | **yes** — `Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`, `Source/OpenSim.Region.Framework/Scenes/Scene.cs` |

Eight of the thirteen name a cited path the range changes. Each is one entry to read against the range's diff for that path, and each has a fixture behind it: TB70 and TB87 and TB401 touch region-store and capture recordings, TB84 touches `fixtures/throttle` (`cargo xtask throttle generate`), TB89 and TB91 touch asset recordings, TB391 touches the terrain walk. **Whether any of the thirteen is actually fixed by the range is not checked here** — that is the work of the row the move gets, not of this survey.

### Two behaviour changes in the range that no entry records

1. **`5edf7b3b` (2026-12-16), `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`**: `llTransferOwnership` now asks the agent, and the object changes hands only on Accept (+185/−66 across the merge). A script that transferred and read the new owner back in the same frame sees the old owner. No TB entry covers it, because it is a new fix and not a recorded bug. It is a script-oracle change: `fixtures/script-oracle`, `cargo xtask script-oracle build`.
2. **`Source/OpenSim.Framework/WebUtil.cs` hunks at 589, 671 and 698**: a neighbour's failure now reaches the caller as the fixed text `connection failed` (a new `ConnectionFailedMessage` constant) instead of the exception's own message, with the comment "A neighbour's failure can end up in a viewer's teleport refusal, so a failure without an HTTP status is reported as a fixed text; the exception's own message, which can name an internal host and port or the client's timeout, is only logged." That is a **viewer-visible string on a teleport refusal**, it is a security fix, and it is the kind of change a committed capture records. Ferroan's `fixtures/telehub` and its neighbour-teleport and local-teleport sets are where a teleport refusal is recorded; **not checked** whether any of them captures the failure text.

### What §5 obliges

The move obliges one thing by the rule as written: regenerate the fixtures that a fixed bug touches. **That obligation is not empty.** TB104 is fixed by PR #589 in this range, and the earlier draft of this section said it was empty because it read one column of one of the folder's two layouts. What is true is narrower: of the 57 entries that carry a `Fixed in` column, none names a fix in #581–#854, and whether the other 300 hold a second TB104 is **not checked**.

So item 8 carries a first task this survey can name and no longer can bound — read the 300 current-layout entries against the range's 380 commits, looking for bugs fixed in a file the entry named bare, which is the shape TB104 has and which no path-shaped scan finds. The thirteen deliberate-follow sites above are the places where a difference would show up as a failing known-difference test rather than as a stale fixture. Three of those tests are predicted to pass and are named so that a move which fails one is a finding.

## 6. Tools

Everything in this section was run on this host on 31 December 2026 against a clone of OpenSim-NGC/OpenSim-Tranquillity inside this worktree's `.scratch/`, checked out at `v1.2-rc`. Nothing was committed, no fixture was regenerated and no file under `tools/` was changed: the one fix that was tried was tried on a copy under `.scratch/q908-build/`. Where a claim rests on reading rather than running, it says so.

### 6.1 The .NET SDK, and the barrier measured

`global.json` at `v1.2-rc` asks for `"rollForward": "latestFeature", "version": "10.0.400"`. Pin10's asks for `"rollForward": "latestMajor", "version": "10.0.113"`. The only commit in the range that touches the file is `ff29490ceb` (2026-12-05), which is PR #617's container work; the change is not a physics or wire change and §1's row for it says so.

This host has one SDK. Measured, `dotnet --list-sdks` — **two paths in the captures below are elided**, the SDK root written as `~` and the clone as `<worktree>`, because `cargo xtask check --docs-only` refuses an absolute home or mount path in a tracked file and this document is one. The versions, the exit code and the message text are verbatim:

```text
10.0.114 [~/.dotnet/sdk]
```

Building inside the clone with the tag's own `global.json` in place fails before a single project compiles. Measured, `dotnet build Source/OpenSim.Region.PhysicsModules.Jolt/OpenSim.Region.PhysicsModules.Jolt.csproj -c Release` from the clone's root:

```text
  * You intended to execute a .NET SDK command:
    A compatible .NET SDK was not found.

  Requested SDK version: 10.0.400
  global.json file: <worktree>/.scratch/buildtree/global.json

  Installed SDKs:

  Install the [10.0.400] .NET SDK or update [.../global.json] to match an installed SDK.
  10.0.114 [~/.dotnet/sdk]
```

The process exits **155**. The same exit code was measured twice more in a scratch directory holding only that stanza, for both `dotnet --version` and `dotnet build`, so it is the SDK resolver's and not the build's.

**[D-Q37a1c](../decisions/D-Q37a1c-ngc12-sdk-override.md) records 128 for the same failure.** The mechanism it describes is exactly right — `latestFeature` does not roll backwards, and a host in the 1xx feature band cannot satisfy a 4xx request — but the number in the decision is not the number this host produces. That is an open question at the end of this document, not something to fix here: the decision belongs to another item.

Writing Pin10's stanza over the clone's — the override the live harness performs, and the one [D-Q37a1c](../decisions/D-Q37a1c-ngc12-sdk-override.md) bounds — makes the same build succeed. Measured: 15 projects, 0 errors, 0 warnings, 20.16 s, `OpenSim.Region.PhysicsModules.Jolt.dll` in the output.

Where the override lives matters more than the override itself. It is in the live harness alone: `xtask/src/live.rs` writes Pin10's stanza over `.scratch/live/src-ngc12`'s, and `assert_single_stanza_diff` requires the diff to be exactly that one file. `xtask/src/oracle_reference.rs`, the 670-line module that prepares the oracle reference trees, contains no `global.json` handling at all — measured by searching the file for `global.json`, `dotnet` invocation sites and `current_dir`: it clones, it checks for edits, it hands back a path, and it does not touch the SDK stanza. So the barrier is today a live-harness problem and tomorrow an oracle problem: **when the pin becomes 1.2, every one of the 173 projects under `tools/` meets it**, and the decision's own exit clause — "when the build host's SDK reaches the 4xx feature band" — becomes the only route that needs no harness change.

### 6.2 What the 173 projects under `tools/` need

There are **173 `.csproj` files under `tools/`** on this worktree's tip `8d3a0ea512`, in 170 `*-oracle` folders. Three folders hold two projects: `tools/jolt-oracle` (`JoltOracle.csproj`, `JoltMatchedOracle.csproj`), `tools/jolt-config-oracle` (`JoltConfigOracle.csproj`, `JoltRecordOracle.csproj`) and `tools/parcel-divide-oracle`, whose second is `probe/round.csproj` — `DivideRoundingProbe`, "the fifteen float inputs the divide packet's four bounds can carry, and what .NET's two rounding overloads answer for each", and not an oracle. So 172 oracle projects and one probe. `.scratch/q908-data/analyze_oracles.py` grades all 173 against the range: **41 grade `a`** (nothing in their dependency closure changed), **109 grade `b`** (a direct or closure change), **23 grade `c`** (a file missing at 1.2, a referenced project missing, or a changed file that was renamed or deleted). The run is deterministic — two runs, one md5 — and reads only `tools/` and the range's `name-status.txt`.

Two of the 23 `c` reports were the analyzer's fault and are not findings about the tree. `tools/script-oracle/ScriptOracle.csproj` doubled a path prefix and reported `Tests/InWorldz.Phlox.TestsTests/InWorldz.Phlox.Tests/{SchedulerHarness,TestWait,YEngineProcessState,PhloxCompiler}.cs` as missing; `tools/avatar-oracle/AvatarOracle.csproj` left a glob unresolved and reported `Source/OpenSim.Server.Handlers/BakedTextures/*.cs` as missing. All four Phlox harness files and both `BakedTextures` files (`XBakes.cs`, `XBakesHandler.cs`) exist at `v1.2-rc` — measured by listing them in the clone. A survey that repeated those two reports would be reporting its own tool.

That leaves **21 `c` reports, and they are one finding, not twenty-one.**

### 6.3 The animation XML moved, and 21 oracles still copy the old path

`Source/OpenSim.Server.RegionServer/AppData/data/avataranimations.xml` became `Source/OpenSim.Server.RegionServer/AppData/wwwroot/avataranimations.xml`. The rename is `R100` in the range's name-status (line 237 of `.scratch/q908-data/name-status.txt`), so the file's content is unchanged; `AppData/wwwroot/` does not exist at Pin10 and holds six files at `v1.2-rc`.

The reader moved with the file. `Source/OpenSim.Region.Framework/Scenes/Animation/DefaultAvatarAnimations.cs:40` at `v1.2-rc`:

```csharp
public static readonly string DefaultAnimationsPath = "wwwroot/avataranimations.xml";
```

At Pin10 the same line reads `"data/avataranimations.xml"`. The static constructor calls `LoadAnimations(DefaultAnimationsPath)` at `:48`, `LoadAnimations` is at `:55`, and `:59` opens `new XmlTextReader(path)` with **no existence check and no `try`**. A missing file therefore throws out of a static constructor and surfaces as a `TypeInitializationException` — not as an empty animation table, and not as a test failure with a readable message.

The pin's own test helper moved too. `Tests/OpenSim.Tests.Common/OpenSim.Tests.Common.csproj:39-40` at `v1.2-rc` copies the whole directory:

```xml
<None Include="..\..\Source\OpenSim.Server.RegionServer\AppData\wwwroot\**\*"
      Link="wwwroot\%(RecursiveDir)%(Filename)%(Extension)">
```

At Pin10, `:38-40` copied the single file with `Link="data\avataranimations.xml"`.

**21 of the 173 projects carry their own copy of the old path.** Measured: `grep -rlE '<(Content|None) Include="[^"]*AppData/data/avataranimations\.xml"' tools/` returns 21 files in 21 folders, and all 21 pair it with `Link="data/avataranimations.xml"`. They are `access-list`, `autoreturn`, `give`, `god-land`, `instant-message`, `land-buy`, `parcel-divide`, `parcel-join`, `parcel-ownership`, `parcel-props`, `parcel-select`, `permissions`, `persist`, `prim-flags`, `return`, `rez`, `set-home`, `take`, `telehub`, `temp` and `terrain-brush`.

**The count is growing, and the growth is not from the pin.** An earlier pass of this survey measured 20, and the 21st arrived on 31 December: `96ec664798` (Q868, "an instant message that arrives from another region reaches a viewer") added the `Content` item to `tools/instant-message-oracle/InstantMessageOracle.csproj` under the comment "Seating a presence reaches `ScenePresenceAnimator`, whose static constructor reads this path from the working directory", and the item hard-codes the pre-1.2 path. Measured: that file names `avataranimations` zero times at this worktree's branch point `8443323d43` and once at its tip. The same commit is what moved `instant-message-oracle` from grade `a` to grade `c` in §6.2, and it is why a reader comparing this section with an earlier draft sees 41/109/23 rather than 42/108/22. **Every new oracle that seats a presence will copy the stale path**, because the 21 before it do. The repoint is therefore not a one-time repair: it has to land before the next presence oracle does, or the row keeps needing repair.

For one of them the consequence is a build failure, and it was measured rather than predicted. `tools/access-list-oracle` against the clone: exit 1, three warnings, one error, 27.93 s.

```text
error MSB3030: Could not copy the file ".../OpenSim-Tranquillity/Source/OpenSim.Server.RegionServer/AppData/data/avataranimations.xml" because it was not found.
```

The fix is one line, and it was tried on a copy under `.scratch/q908-build/` with the source path repointed at `AppData/wwwroot/avataranimations.xml` and the `Link` at `wwwroot/avataranimations.xml`. Measured: exit 0, 0 errors, 9 warnings, 25.05 s, and `wwwroot/avataranimations.xml` in the output directory beside the other five files of that directory.

**The item cannot simply be deleted.** Only 2 of the 21 reference `OpenSim.Tests.Common` — `access-list-oracle` and `land-buy-oracle` — so for the other 19 nothing else puts the file in their output, and deleting the `Content` item would trade a build error for a run-time `TypeInitializationException`. Repointing it is the change; deleting it is the change for the two that reference the helper.

**Fifteen further files under `tools/` name the old path and are not copy items.** Measured: `grep -rn 'avataranimations' tools/` returns 36 files — the 21 `.csproj` items above and 15 others. Ten are `Program.cs` comments that explain why the rig calls `Directory.SetCurrentDirectory(AppContext.BaseDirectory)`: `temp:167`, `autoreturn:179`, `return:336`, `parcel-ownership:634`, `give:1330`, `permissions:728`, `rez:170`, `take:157`, `land-buy:1584` and `instant-message:76`. Five more are `iar-oracle/Program.cs:538`, the two recording-set comments `script-oracle/Sets/Animation.cs:425` and `Sets/ObjectAnimation.cs:39`, and the two READMEs `give-oracle/README.md:12` and `land-buy-oracle/README.md:15`. None of the fifteen breaks a build and all fifteen will be wrong after the move: the `SetCurrentDirectory` calls stay necessary, because the loader still reads relative to the working directory, but the path they cite stops existing. `land-buy-oracle/Program.cs:1584-1588` cites the pin itself — the animations "load from `\"data/avataranimations.xml\"` (DefaultAvatarAnimations.cs 40, 46-48)" — and at `v1.2-rc` those line numbers still land on the constant at `:40` and its call at `:48`, so only the quoted string is stale. A comment that names a path a reader will grep for is worse than no comment: the next person to "fix" it deletes the `SetCurrentDirectory` it explains, and the run dies in a static constructor.

Not checked: whether the other 20 fail on this item alone, and what each needs after the line is fixed. The one oracle tried had exactly one error, which is evidence but not a census. Whether the fifteen comments are corrected in the same change as the 21 items was not checked.

One document in this repository will go stale with the move and is not edited here: [notice/q476-animation-row-extends.md](../../notice/q476-animation-row-extends.md) records that the XML file is not copied. Whether that sentence is still true of Ferroan's own recording after the pin moves was not checked.

### 6.4 The three builds, tried for real

All four runs used the same clone at `v1.2-rc`, the same `-p:FerroanRef=` pointing at `.scratch/ferroanref`, and the SDK override of §6.1. Output went to `.scratch/` or to the gitignored `tools/*/bin/`; nothing is committed.

| Trial | Result | Exit | Errors | Warnings | Time | Log |
| --- | --- | --- | --- | --- | --- | --- |
| Script oracle, `tools/script-oracle/ScriptOracle.csproj` | **builds** | 0 | 0 | 89 | 37.46 s | `.scratch/q908-data/build-script-oracle-retry.log` |
| HTTP oracle, `tools/http-oracle/HttpOracle.csproj` | **fails** | 1 | 2 | 0 | 13.07 s | `.scratch/q908-data/build-http-oracle.log` |
| Database fixture, `tools/schema-oracle/SchemaOracle.csproj` | **builds** | 0 | 0 | 0 | 14.90 s | `.scratch/q908-data/build-schema-oracle.log` |
| Animation-path oracle, `tools/access-list-oracle` as shipped | **fails** | 1 | 1 | 3 | 27.93 s | `.scratch/q908-data/build-access-list-oracle.log` |
| The same oracle with the one-line repoint, on a copy | **builds** | 0 | 0 | 9 | 25.05 s | `.scratch/q908-data/build-access-list-fixed.log` |

The script oracle produced `tools/script-oracle/bin/Release/net10.0/InWorldz.Phlox.Tests.dll` — the assembly name its project sets, because `Phlox.ScriptEngine` opens its internals to that name. The schema oracle produced `SchemaOracle.dll` and referenced `OpenSim.Data.SQLite`, `OpenSim.Data.MySQL` and `OpenSim.Data.PGSQL`, the three providers §2 is about. Neither was *run*: building is what this section was asked to try, and running the schema oracle needs the `ferroan-q20-mysql` and `ferroan-q20-postgres` containers, which were up on this host but were not pointed at.

Two failures of my own harness are recorded here so that nobody reads them as findings about 1.2.

**A symlinked `FerroanRef` produces errors that look like a broken tree and are not.** The first two attempts pointed `FerroanRef` at a folder whose `OpenSim-Tranquillity` entry was a symlink to the clone. The same project then had two identities inside one build — the symlink path in the project reference, the real path in the compile items — and four projects failed with 60 `CS0246`/`CS0234` "type or namespace not found" errors: `OpenSim.Region.PhysicsModules.Jolt`, `Phlox.ScriptEngine`, `OpenSim.Region.ScriptEngine.YEngine` and `OpenSim.Tests.Common`. The missing names included `Microsoft.Extensions` and `ILogger`, which the same tree compiles without complaint when the project is given by its real path, and `LLUDPClient`, `LLUDPServer` and `UnackedPacketMethod`, which are in the same assembly as code that did compile. Replacing the symlink with a real copy removed all 60 and left the two genuine errors of §6.5. The lesson for the move is operational, not technical: whatever harness builds the oracles against 1.2 must hand it a real directory.

**One build hit a transient file lock and the retry did not.** An attempt built 55 of 56 projects and then failed with `MSB4018 … "GenerateDepsFile" … System.IO.IOException: The process cannot access the file '.../OpenSim.Capabilities/bin/Release/net10.0/OpenSim.Capabilities.deps.json'`. Minutes later the same graph built clean in 37.46 s. Another lane was building in a neighbouring worktree at the time; whether that is the cause was not checked.

### 6.5 The HTTP oracle does not compile, and the reason is a real API change

Both errors are `CS0535` at `tools/http-oracle/AuthCases.cs:58`, the line that declares `sealed class MemoryStore : IAuthenticationData`:

```text
error CS0535: 'AuthCases.MemoryStore' does not implement interface member 'IAuthenticationData.SetPassword(UUID, string, string)'
error CS0535: 'AuthCases.MemoryStore' does not implement interface member 'IAuthenticationData.ConsumeWebLoginKey(UUID, string)'
```

Both members are new in the range. `Source/OpenSim.Data/IAuthenticationData.cs:49` and `:51` at `v1.2-rc`:

```csharp
bool SetPassword(UUID principalID, string passwordHash, string passwordSalt);

bool ConsumeWebLoginKey(UUID principalID, string key);
```

The file's whole diff over the range is +4/−0 — two declarations and two blank lines, inserted between `SetDataItem` and `SetToken` — and neither member exists at Pin10. The commit is `0d3a91a4f5` (2026-12-20), "Security: protect credentials and authentication state", merged as **PR #838** (`34dcd270e2`, "Merge pull request #838 from OpenSim-NGC/fix/security-fixes-v1.2"). §1's curated rows name that batch.

Two things follow, and they are the section's point.

The oracle's fake store is not the only thing with that shape. Ferroan carries its own authentication store at `crates/ferroan-services/src/auth/store.rs`, with the service beside it in `crates/ferroan-services/src/auth/service.rs` and `model.rs`. Measured over `crates/` and `xtask/`: `ConsumeWebLoginKey` and `consume_web_login_key` return **no hits at all**, while `web_login_key` returns 48 (18 in `crates/ferroan-services/src/auth/tests.rs`, 8 in `auth/store.rs`, 7 in `login/handlers.rs`, 6 in `crates/ferroan-services/tests/login_wire.rs`, 4 in `auth/service.rs`, 3 in `auth/model.rs`) and `set_password` returns 46. So Ferroan knows the field and knows `SetPassword`; it has never heard of `ConsumeWebLoginKey`. What the method does to a row, and whether Ferroan's store must grow it, is a §2 and §3 question and was not answered here.

And the batch is on one line only. `MoneyRequestAuth.cs` and `VoiceRequestAuth.cs` exist at `v1.2-rc` and not on `develop`, and #838 is part of the security batch that §1's [Range](#range) section finds on the release line rather than on `develop`. An oracle that breaks on it is evidence that the security batch is not optional reading for the tools: it changes an interface the tools implement by hand.

### 6.6 Jolt: the package did not move, the backend did

The brief asks to confirm that the Jolt package is unchanged. It is, and the confirmation is two lines of one file. `Source/OpenSim.Region.PhysicsModules.Jolt.Backend/OpenSim.Region.PhysicsModules.Jolt.Backend.csproj`:

| | `:33` | `:38` |
| --- | --- | --- |
| Pin10 `7dbaf74dd6` | `JoltPhysicsSharp` 2.26.0 | `JoltPhysics.Native` 1.3.0 |
| `v1.2-rc` `165ddc50` | `JoltPhysicsSharp` 2.26.0 | `JoltPhysics.Native` 1.3.0 |
| `origin/develop` tip `d9871a6a` | `JoltPhysicsSharp` **2.30.0** | `JoltPhysics.Native` **1.4.0** |

Measured by `git show` of the file at each of the three revisions. The file's own comment at `:32` says that changing the version means checking the native's record again (`JoltNativePackageTests`), which is the pin's own guard.

The backend's code did move. The range's diff over `Source/OpenSim.Region.PhysicsModules.Jolt.Backend/` is three files, +612/−17:

| File | Changed |
| --- | --- |
| `IPhysicsBackend.cs` | +6/−0 |
| `JoltPhysicsBackend.StepProviders.cs` | +46/−4 |
| `JoltPhysicsBackend.cs` | **+577** |

The brief's 577 changed lines are `JoltPhysicsBackend.cs` alone, and the figure is confirmed. They are not read here — §6 does not claim to know what they do — but they are not anonymous either: four commits in the range touch that file, and they arrive through **PR #638** (`0ec6554c2e`, "Jolt: every rotation reaches Jolt as a unit quaternion"), **PR #605** (`0e97d68b13`, the vehicle turn and the held contact points, two commits), and the unnumbered merge `b40f0ce166` ("Merge develop into fix/jolt-flying-no-floor-snap"), with `9262bbf414` "Jolt: a flying avatar keeps its height when it flies off a ledge" among them. §1's rows for #638 and #605 are physics rows.

What this means for the split pin is the part worth carrying into §7. [D157](../decisions/) splits the pin so that the four `cargo xtask jolt` oracles build against a revision whose Jolt is stock and non-deterministic, while `oxijolt-sys` 1.6.0 vendors Jolt 5.6.0 deterministically. **Moving to the 1.2 tag does not disturb that split at all**: the C# side stays on `JoltPhysicsSharp` 2.26.0 and `JoltPhysics.Native` 1.3.0, the same two versions it binds today, so the four Jolt oracles keep their baselines and the physics rows of §1 stay `code changes, no recording`. **A pin that follows `develop` instead would** move the C# side to 2.30.0 and 1.4.0, and the four Jolt oracles would then have to be re-baselined against a native library Ferroan does not vendor and cannot make deterministic. That is the sharpest single argument in this survey for the open question at the end about which line the pin follows, and it is a cost that appears in no other section.

### 6.7 What §6 obliges

Four things the move has to pay for, none of them a decision this document makes:

1. The SDK barrier stops being a live-harness problem and becomes an oracle problem for all 173 projects under `tools/` (§6.1). Either the harness grows the override the live harness already has, or the build host's SDK reaches the 4xx band, which is [D-Q37a1c](../decisions/D-Q37a1c-ngc12-sdk-override.md)'s own exit clause.
2. Twenty oracle project files need one line each repointed (§6.3), and the fix is a change to `tools/`, which this survey does not make.
3. The HTTP oracle needs two methods added to its fake store, and Ferroan's authentication store has the same question open (§6.5).
4. The Jolt split survives a move to the tag and does not survive a move to `develop` (§6.6).
## 7. The order of the move

**Eleven items, each about a day, in the order they can be done.** No dates: the brief asks for a number, and a date would need the maintainer's answer to open question 1 first. "Side by side" means the two items read different files and neither writes a fixture the other reads.

The order is the one the brief asks for — the database first — and it is also the order the evidence forces. §2 answers the question the brief puts to it: a grid **cannot** carry both schema versions during the upgrade, because `crates/ferroan-db/src/pool.rs:265-274` demands exact equality against one number per store and the move changes seven of them, so every Ferroan service refuses to open a pool until its catalog moves. That makes item 4 a cutover and not an additive regeneration, and nothing below item 1 can be *finished* before item 1 has taken the route §2's three options lay out. Items 2 and 3 are the exception and run beside it, because they touch the tools and no schema.

| # | Item | About | Needs | Side by side with | What it produces |
| --- | --- | --- | --- | --- | --- |
| 1 | **The database: take the route §2's answer forces, then the store work** | a day, and the one item that may not fit | §2 | 2, 3 | §2 has already produced the per-column inventory, what the three engines' stores read, write and leave alone, what an older C# server does with a Ferroan row, and the answer to the brief's question — no, not both. What is left is the route among §2's three that the maintainer picks, the `expected.rs` catalog it moves, the four inventory columns and `primitems.thumbnailID` in `crates/ferroan-services`, the utf8mb4 group-name consequence, and the port comments §2 proves stale. If route B is chosen, this item grows the version-aware statement builders that keep it from trading a startup refusal for silent data loss |
| 2 | **The SDK route for the oracles** | a day | §6.1 | 1 | A decision, bounded by its own exit clause, on how the 173 projects under `tools/` get past a `global.json` that asks for a feature band this host does not have. Either the harness grows the override the live harness already carries, or the move waits for a 4xx SDK |
| 3 | **The twenty-one oracle project files, and the HTTP oracle's two methods** | a day | 2 | 1 | §6.3's one-line repoint in 21 `.csproj` files and the 15 comments and READMEs that name the same path, and `AuthCases.MemoryStore` grown `SetPassword` and `ConsumeWebLoginKey` (§6.5). Measured on a copy: the repoint alone turns a failing build into a clean one. Item 3 also has to land before the next presence oracle does, because that oracle will copy the stale path (§6.3) |
| 4 | **Regenerate the database fixtures** | a day | 1 | 5, 6 | `cargo xtask schema generate` against `ferroan-q20-mysql` and `ferroan-q20-postgres` (both containers were up on this host, measured), the `fixtures/db/*` diff, and the SQLite fixtures. This is the item that turns §2's answer into files |
| 5 | **The recording fixture sets §1 names** | a day | 3 | 4, 6 | The sets behind §1's 85 `recording changes` rows. Started from the rows, not from the whole set: a row whose class is provisional (`†`, 93 of them) is read per hunk before its fixture is touched |
| 6 | **The configuration rewrite** | a day | — | 4, 5, 7 | §4's 16 ini paths, the `OpenSim.ini` → `RegionServer.ini` and `Robust.exe` → `GridServer` rewrite, the renamed and changed defaults, and the new `config-include/osslEnable.ini`. No dependency on the database: the ini files and the schema do not share a file |
| 7 | **The wire** | a day | — | 6, 8 | §3's UDP, CAPS, LLSD, XML-RPC and region-to-region changes, with both sides cited. The two behaviour changes §5 names — the update block that is refused rather than wrapped, and the teleport border cross that is no longer checked as a teleport — are in this item and not in 8 |
| 8 | **The bug entries, the 300 the column scan cannot see, and the thirteen deliberate follows** | a day, and the second item that may not fit | 5, 7 | 9 | Three tasks. **(a)** Take TB104 through: §5 names PR #589 as fixing it, Ferroan never had the bug, and the D84 two-way cross-read now compares against a server that formats timestamps invariantly — which fixture set records that, and whether it asserts the refusal, is not checked. **(b)** Read the 300 current-layout entries against the range's 380 commits for a second TB104, looking for a bug fixed in a file the entry named *bare*, which is the shape no path-shaped scan finds. **(c)** §5's thirteen entries whose old behaviour Ferroan follows on purpose, of which eight cite a path the range changed, and the regeneration of the fixtures that touch them. The three known-difference tests are re-run here, with §5's prediction that all three still pass at `v1.2-rc` as the thing being tested |
| 9 | **The physics rows, and the split pin** | a day | 1 (for the Jolt baselines) | 8, 10 | §1's physics merges and §6.6's confirmation. If the pin follows the tag, this item is a reading and a confirmation: `JoltPhysicsSharp` 2.26.0 and `JoltPhysics.Native` 1.3.0 are the same two lines at both revisions, so the four `cargo xtask jolt` oracles keep their baselines. If it follows `develop`, this item becomes a re-baseline against a native Ferroan does not vendor |
| 10 | **The row that already names 1.2** | a day | 1, 6 | 9 | `TASKS.md:1154`, `P1.14a1c`, "The second-version leg of the baselines … Run Tranquillity NGC 1.2 to Pin10, in both directions". Its second side is the revision this survey is about, so it is written once the pin is chosen and not before |
| 11 | **The pin move itself** | a day | 1-10 | — | `docs/REFERENCES.md`, a decision record in the form [D-Q37a1c](../decisions/D-Q37a1c-ngc12-sdk-override.md) takes, and this document's own follow-up: which of §1's provisional classes were firmed up, and which rows of §5 changed. Last, because a pin that moves before its fixtures do leaves the repository claiming a reference it does not have |

### 7.1 Which open rows wait, and which go ahead

[TASKS.md](../../TASKS.md) holds 600 `TODO` rows on this worktree's tip `8d3a0ea512`. Triaging all of them is not this survey's work and was not done; what follows names the areas the range touches, counted over the `TODO` rows, and says for each whether the move should wait for it. The counts are `grep -c` over the status column and the row text, so they are a coarse signal and not a census, and two rows can match two areas.

| Area | `TODO` rows | Verdict |
| --- | --- | --- |
| Database: `schema`, `migrat`, `InventoryStore`, `RegionStore` | 18 | **Wait for item 1.** These are the rows that write a column, and §2 is the only section that says which columns exist on which side of the upgrade |
| Oracles | 201 | **Split.** §6.2's 41 grade-`a` projects — nothing in their dependency closure changed — go ahead. The 21 of §6.3 and the HTTP oracle of §6.5 wait for item 3; the two analyzer faults of §6.2 wait for nothing. The 109 grade-`b` projects are not separated here, and the mapping from these 201 rows to those grades was not built: they are two different units and this survey does not pretend they partition |
| Physics, Jolt | 71 | **Go ahead on the tag, wait on `develop`.** §6.6: the two package lines do not move with the tag |
| Configuration, `.ini` | 54 | **Wait for item 6.** §4 shows 16 ini paths changed, three keys renamed and ten defaults changed; a row that templates from an ini file written against Pin10 will be wrong twice |
| Wire: CAPS, LLSD, packet | 90 | **Wait for item 7.** §3 is the section that says which of them changed |
| Hypergrid | 31 | **Wait for items 6 and 10.** `P1.14a1a` templates a second grid from the pin's own configuration, and `P1.14a1c`'s second side *is* 1.2 |

Three rows are worth naming individually because they are open today and the move changes their text rather than their schedule:

- **`TASKS.md:1152`, `P1.14a1a`** — "The harness's second grid … templated from `Source`". Its template is ini files, and §4 is sixteen changed paths and a rewrite of the file names themselves. It waits for item 6.
- **`TASKS.md:1153`, `P1.14a1b`** — "The Pin10-to-Pin10 baselines … Run Pin10 to Pin10 before Ferroan is involved". This one **go ahead**: its first side stays Pin10 whatever the pin becomes, and the item is explicitly the pre-Ferroan baseline. Only its wording would change, to say which Pin10.
- **`TASKS.md:1154`, `P1.14a1c`** — the second-version leg, already named for NGC 1.2. It is item 10, and it cannot start before the pin is chosen.

### 7.2 What the order is for

The brief asks for the order, and the order is not the interesting part; the two facts that set it are.

The first is in [§Range](#range): of the 380 commits between Pin10 and `v1.2-rc`, **336 are `develop` work the pin has not taken and only 44 are the release line's own**, and neither line is a superset of the other. A move that follows the tag takes 44 commits and leaves 203 on `develop` behind, including the December LSL features, the weather presets, the XML-RPC core layer and the J2K codec. A move that follows `develop` takes 539 and leaves the security batch behind. Item 11 is therefore not the last item by convenience; it is last because the choice it records decides items 5, 9 and 10.

The second is in §6.4: the tools do not compile against 1.2 as they stand. Two of the failures are one line each and one is a genuine API change, and all of them are found by *building*, which is why item 3 sits third and why no fixture item before it can be trusted to record anything.

## Open questions

Each is the maintainer's to answer. Each carries what I would do, and nothing here is decided.

**1. Which line does the pin follow: the `v1.2-rc` tag, or `develop`?**
The maintainer's condition on 29 December was that the pin moves to NGC 1.2 "when 1.2 is final", and this survey runs against the candidate. The two lines have parted: `git merge-base v1.2-rc origin/develop` is `36048f092f` (2026-12-11), `origin/develop..v1.2-rc` is 44 commits and `v1.2-rc..origin/develop` is 203. The security batch — #838, with `MoneyRequestAuth.cs`, `VoiceRequestAuth.cs` and `ControlPlaneTrustedHosts` in the code — is on the release line and not on `develop`. `develop`'s tip has moved its Jolt packages to 2.30.0 and 1.4.0, which §6.6 shows would force a re-baseline of the four Jolt oracles against a native Ferroan does not vendor.
**Recommendation:** plan the move on the tag, and re-read §6.6's two lines when 1.2 is final rather than now. Treat this document as the survey it is and not as the move: item 11 does not start until the candidate is a release, and §1's provisional classes are read per hunk before any fixture is regenerated.

**2. How do the oracles get past the SDK barrier?**
`global.json` at `v1.2-rc` asks for feature band 4xx; this host has 10.0.114; the build exits before compiling (§6.1). [D-Q37a1c](../decisions/D-Q37a1c-ngc12-sdk-override.md) already carries the override for the live harness and already bounds it with an exit clause, but the override is in `xtask/src/live.rs` alone and `xtask/src/oracle_reference.rs` has no `global.json` handling.
**Recommendation:** item 2 extends the same shape to the oracle path, bounded by the same exit clause, rather than waiting for a host SDK change nobody has scheduled. Installing a second SDK beside the 1xx one changes a shared host and is not mine to propose.

**3. [D-Q37a1c](../decisions/D-Q37a1c-ngc12-sdk-override.md) records the barrier's exit code as 128. This host produces 155.**
Measured three ways: building inside the clone with the tag's stanza, and `dotnet --version` and `dotnet build` in a scratch directory holding only that stanza. All three exit 155 with the same message the decision quotes. The decision's mechanism is right and its number is not.
**Recommendation:** correct the number in the decision's own item, not in a survey that cites it. Flagged here so the two do not stay out of step.

**4. §2 answers the brief's database question — no, not both. So which route, and in what order?**
A grid cannot carry the Pin10 and the 1.2 schema at once. Ferroan's own crate says so: `crates/ferroan-db/src/lib.rs:4-13` states that Ferroan "does not run migrations", `crates/ferroan-db/src/pool.rs:265-274` implements that as exact equality against one number per store in `crates/ferroan-db/src/expected.rs`, and the move changes seven of those numbers — so the first 1.2 server to take the store lock closes the window, and there is no version at which both catalogs agree. §2 lays out three routes with their costs: **A**, move the catalog and cut over; **B**, widen the gate to a range, which without version-aware statement builders converts a startup refusal into silent data loss; **C**, wait for 1.2 to be final. What is left for the maintainer is the route, and the sequencing: whether the pin moves before or after Ferroan's inventory store learns `thumbnailID` and `isFavorite`.
**Recommendation:** A, sequenced after the store change, which is where §2's own questions 1 and 7 land. B is the expensive route and buys a mixed grid that is already unsafe on the C# side, which has no downgrade guard either. C is not available if the 29 December decision lands before a Ferroan build does.

**5. Does Ferroan's authentication store need `ConsumeWebLoginKey`?**
The HTTP oracle fails because its fake store lacks two methods the range added to `IAuthenticationData` (§6.5). `ConsumeWebLoginKey` has no hit anywhere in `crates/` or `xtask/`, while `web_login_key` has 48 and `set_password` has 46. Ferroan's store is at `crates/ferroan-services/src/auth/store.rs`.
**Recommendation:** treat it as part of item 1, not item 3. Item 3 makes the oracle compile; whether the method changes a row is a database question, and answering it in the tools item would put a schema decision in a `.cs` file.

**6. Ninety-three of §1's 163 classes are provisional.**
The class column was decided from the area a merge touched and upstream's own commit subject, not from comparing the merge's hunks against Ferroan. Eighty-five rows say `recording changes` and name a fixture set, and eight more say `code changes, no recording`; every one of those names is a day of work that has not been verified to be needed.
**Recommendation:** item 5 reads the 85 first and the other 8 with them. The 56 plain `code changes, no recording` rows are read only if item 5 finds room, and the 13 `no effect` rows are not read at all. A fixture regenerated for a merge that turns out not to touch Ferroan is a fixture that has to be explained later.

**7. Thirty-two rows of §1 name no Ferroan file.**
The citation index behind the Ferroan column found nothing for 32 of the 163 merges, and 13 more touch nothing Ferroan ports. The 32 are a gap in this survey and not a finding about upstream.
**Recommendation:** leave them. Closing the gap means reading 32 merges per hunk, which is item 5's work at a different priority, and no row in §7 depends on it.

**8. Four of this survey's findings are one failure. Does the move get a check against it, or four repairs?**
Each of these is a citation or a count that went stale without anything failing:

- §5 concluded "no entry records a fix in this range" from a scan of the `Fixed in` column, which **57 of 364** entries have. TB104 is fixed by #589 and says "Not filed yet".
- §5's reading list matches fully-qualified `Source/…` paths, so it cannot see an entry that names its file bare — which is exactly TB104's shape, and TB104 is not on the list.
- §6.3's 21 oracle project files copy an animation path the range renamed, and a **22nd** was added on 31 December by unrelated work (`96ec664798`, Q868), so the count was growing while the survey ran.
- §2 proves that Ferroan's port comments cite the pin's line numbers and every one goes stale at the move: `crates/ferroan-services/src/groups/mysql.rs:47` cites `MySQLGroupsData.cs` 392-400, now `:439-447`; `crates/ferroan-services/src/inventory/model.rs:38` cites `IXInventoryData.cs` 65-67, now `:69-71`. Four sites proved, no census taken.

**Recommendation:** give the move one check rather than four repairs, in the shape `crates/ferroan-db/src/expected.rs:334-378` already uses — a CI test that re-reads the pinned checkout, so a stale citation fails a build instead of being discovered by a reader. The sites to cover are the `Source/…cs:<n>` references in `crates/` and `xtask/`, the file-and-line citations in `docs/tranquillity-bugs/`, and the `Content Include=` paths in `tools/*-oracle/*.csproj`. Item 11 is the natural home, and the cost is one test rather than four one-time edits that go stale at the next pin move. **Not checked:** whether such a test already exists somewhere in `xtask/` under a name this survey did not grep for.
