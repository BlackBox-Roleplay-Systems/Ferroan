## The object-permission facts (P5.116, Q876)

`src/frame/scene_permission_facts.rs` is the one place the frame gathers the
facts an object-permission check reads, and the twelve handlers that gathered
them by hand now read them from there. The file is a feature file and not a
split of a banner. Its `impl Scene` block holds the six the frame calls and the
one the tests alone call: `note_group_powers` (269), the stamp every refresh
rides, `note_group_powers_failed` (350), the pin's `finally` for a fetch that
answered nothing, `ask_group_powers` (427), the revalidation a stale read
raises, `group_powers_copy` (465), the reader the service slot takes,
`permission_facts` (508), the door, `permission_facts_carrying` (542), the door
for an answer fetched off the frame thread and carried back, and
`age_group_powers` (752), which only a test calls. Its `PermissionFacts` block
holds the four accessors a handler reaches for — `mode` (587), `bypass_value`
(594), `group_powers` (602) and `actor` (656) — and `actor` is the one that
builds the pin's `ActionPermissions` and runs a handler's body over it. The
struct carries four fields, and the fourth is new with the review round's second
finding: `service`, the viewer's own copy, and `carried`, an answer read for
this very agent off the frame thread, which wins over `service` and is read
instead of it rather than after it. `src/frame.rs` carries the `mod` declaration
(552), the test module's own `mod` line (42299), the attach stamp (13248), the
`Request::GroupPowersUpdated` arm (14020) and the one call inside it (14028),
the `Request::GroupPowersRevalidated` arm (13990) whose `None` half is the
failure note (14012), the departure removal (14823), `with_target`'s
`IsAttachment` read (41138), `object_media_write`'s own `ActionTarget`
(38457–38468), `apply_permission_packet` (38553), `can_rez_at_with` (25306) and
the twelve gates' bodies; `src/frame/scene_state.rs` (652) carries the
`group_powers` field and (1230, 1233) the queue's sender and its held receiver,
`src/frame/scene_open.rs` (382–383, 508, 611–612, 712) builds the channel and
the three initialisers it feeds and (878–881) hands the receiver to the region,
and `src/frame/inbound.rs` (1443, 1449) carries the second stamp, on the
`Inbound::DeleteRights` arm. The queue is `src/group_powers.rs` and its worker
is `ferroan-region`'s `src/group_powers_drive.rs`, which carries four cases of
its own: the two shapes the read maps, one that drives the drain loop over a
frame with a viewer attached and reads the copy back through
`group_powers_seen` below, and one that hands the loop a job naming a generation
the copy has moved past. This crate's tests are
`src/frame/tests/permission_facts.rs`.

`src/frame.rs` carries one more pair the second review's second finding added:
the `Request::GroupPowersSeen` variant and its arm, and the `#[doc(hidden)] pub`
`TerrainFrame::group_powers_seen` that posts it. It is a read and not a post —
the copy is the scene's own, the permission gates that read it are private and
no production answer carries it — and it exists because the region's (386)
handler tests run against a frame that holds no viewer, so
`Scene::note_group_powers`' viewer guard drops their post and deleting the post
left all four green. `Scene::group_powers_memberships` is the feature file's
half of the same door, `pub(super)` because its caller is the frame's `answer`
and not this file.

The bare line numbers in the paragraph above are measured at `0da6d29ad7`, the
merge this branch's documents and comments were re-pointed against, and every
line any of them cites is identical in that tree and in this one. Two of the
files they name moved between the two and neither moved a cited line: `frame.rs`
carries one same-line substitution at 2908, which no number here names, and its
other hunks are inside its test module below the last number; and
`scene_permission_facts.rs` took four same-line substitutions, none of them on a
number. Each was resolved by the symbol its own sentence names —
`note_group_powers` at 269, the `mod` declaration at 552, the attach stamp at
13248, the departure removal at 14823 — and read back at the line it lands on
before it was written. The note this paragraph used to carry measured them at
`847fa1debd` and left them alone, on the ground that "a bare number carries no
path and no symbol, so resolving one is a hand job and not a check".
That holds for a number whose sentence names no symbol; it does not hold for the
numbers in this paragraph, because the sentence holding the number is what
supplies the path. Two of them also changed what they said rather than where
they pointed: the `Request::GroupPowersUpdated` arm now carries one call and not
two, the `None` half having moved to `Request::GroupPowersRevalidated` when the
push stopped carrying an `Option`, and `with_target` no longer builds an
`ActionTarget` of its own but reads `is_attachment` through its delegation.

The twelve are `can_rez_at`, `allows_edit`, `allows_move`, `allows_sell`,
`lsl_can_edit`, `object_media_write`, `allows_by_id`, `allows_duplicate`,
`allows_permission_change`, `may_select`, `can_delete` and `can_take`, and
[docs/found/Q876.md](../../../docs/found/Q876.md) tables each against the pin's
predicate at Pin10 `7dbaf74dd6` — which of the two `GetObjectPermissions`
overloads it reaches
(`PermissionsModule.cs` 933–985 for the UUID form and 988–1040 for the presence
form), where it reads the group's powers (the service at 973 over
`GroupsModule.GetMembershipData` 552, or the client's cache at 1028 over
`client.IsGroupMember` 569 and `client.GetGroupPowers` 572), where it asks the
friends module (969, 1022, 1050 and 1076, the grant itself read at 670) and
where it refuses a worn object (961–962, 1014–1015). Two differ on purpose and
keep their own read: `allows_permission_change`, whose predicate
`CanEditObjectPerms` (1362–1388) never reaches `GetObjectPermissions` and so
carries neither the attachment refusal nor the friends' grant, and which is the
only reader of the `mode` and `group_powers` accessors; and
`object_media_write`, whose part outlives the check and which resolves its own
target for the same reason. A third was, until the review's sixth finding
removed it: the attach request's pre-check, ahead of `can_take`, on the
reasoning that `CanTakeObject`'s `sog.IsAttachment` refusal at 1974 was the one
the pin announces. The reasoning missed the line ahead of it — 1479 asks the
*installed* module, `CanTakeObject` returns `m_bypassPermissionsValue` at 1967
before reading the flag, and the facade with no handler registered answers true
(`Scene.Permissions.cs` 339) — so a bypassing region and a handlerless one took
a worn group silently in the pin and alerted in Ferroan. What is left of the
pre-check does not differ from the door; it *is* the door's `can_take`
(`src/frame/scene_attachments.rs` 574), with the viewer guard the pin's 1479
needs ahead of it (554), and the new case walks all three modes and reads the
alert, the worn count and the armed appearance save. A fourth read is neither a
gate nor served here: the return path builds `parcels::returning::ReturnContext`
rather than an `ActionPermissions`, and the pin's `CanReturnObjects` asks
`client.GetGroupPowers(ldata.GroupID)` (1743) — the client-cache source
`DeleteRights.groups` already is — so that path reads the right slot and belongs
to Q657's family.

The group slots stay two, and since the review round they no longer agree.
`ActionPermissions` carries `membership`, the client's cache, and
`service_group_powers`, the service's answer, and `ActionPermissions::allows`
picks between them from the action's own by-id shape, so a handler names its
action and the slots follow. What the handlers gathered before this row made the
two the same map — nine wired the service slot to a closure over the login
membership map and two wired it to a closure answering `None` — which is why the
by-id handlers answered from the client's cache where the pin asks the service.
They were also equal in production, and the entry used to say so plainly: the
region fetched `config.groups.memberships(agent)` once per arrival and put the
same map in `DeleteRights.groups` (`ferroan-region`'s `circuit_dispatch.rs`
743–753, 871–874), the attach stamped the copy from that map, and nothing moved
either one afterwards. The review round's first finding gave the region fetches
of its own — the (386) read and the revalidation — and those move the copy and
not `DeleteRights.groups`, so the presence-form gates now read a login snapshot
while the by-id gates read a revalidated copy. Which slot the presence form
should read once a revalidation has answered is an open question, recorded in
[docs/found/Q876.md](../../../docs/found/Q876.md) rather than closed here,
because closing it puts a second writer on the field Q770's notifier owns. The
door keeps the slots apart so that question costs nothing: a third source
arrives as a third slot, which is what the carried answer is, and `can_rez_at`
keeps the viewer path while `can_rez_at_with` (24777) takes the map the region's
script-rez worker fetched for the parcel's owner — the pin asks the service by
UUID at check time with no presence in the question (`Scene.Inventory.cs` 3498,
`PermissionsModule.cs` 1814 over 552), so an offline owner's parcel group still
rez'd there. The carried map is not a fallback behind the viewer's copy, because
a copy a role change has not reached is still a copy.

The copy is bounded and the bound is the pin's own. The frame does no I/O (D39),
so no check may wait on `GroupsModule.GetMembershipData`; `note_group_powers`
keeps a `GroupPowersCopy` per viewer and `GROUP_POWERS_MAX_AGE` (93) bounds how
long one answer stands in for a check-time read. Sixty seconds is not Ferroan's
number: `RemoteConnectorCacheWrapper`, the addon that serves the group service,
writes every `GroupMembershipData` with `GROUPS_CACHE_TIMEOUT = 1 * 60`
(`RemoteConnectorCacheWrapper.cs` 49, written at 83), which
`ExpiringCacheOS.AddOrUpdate(key, value, expireSeconds)` turns into 60000 ms at
168–170 and clamps upward to that cache's own 30000 ms purge interval at 184
(`ExpiringCacheOS.cs` 61 is the constructor's own floor of 500 ms on that
interval, not the floor an entry is clamped to) — so at the pin a membership
answer is already up to sixty seconds old between reads of the service. A copy
past its age still answers and reports
[`region.group-powers-age`](../../../docs/limits/region.group-powers-age.md)
once per entry through `ferroan_diag::refuse` at `Kind::Soft`, because dropping
it would refuse every group right in the region sixty seconds after each login:
the drop is what the pin does when `GroupsModule` is null (549–550), and the pin
never has to choose because its read blocks until its own fetch answers. It stops
answering once the revalidation for it has failed, which is the pin's own answer
and not a Ferroan harshness: the purge takes the entry (`ExpiringCacheOS.cs`
129–130), the read that finds it gone runs the fetch
(`RemoteConnectorCacheWrapper.cs` 378, the delegate at 396 and the `Put` after it
at 397), a delegate that throws leaves nothing `Put`, and the `finally` at
400–405 releases the in-flight key and lets the throw out, so a purged entry
whose fetch failed stands purged and the check answers no membership. Ferroan's
read cannot fetch, so the copy stands in for the entry and the mark answers the
gates: `group_powers_copy` returns `None` for a copy a failure marked
(`src/frame/scene_permission_facts.rs` 493–495), the refusal `object_mask`'s
`None` arm makes. An outage then costs the group rights the service has not
renewed since it began, and not the grant it handed out before. It also asks,
which is the fourth of the four refresh triggers and the only one that is not a
push. The first is the arrival at `Request::Attach` (13248), carrying the region's
fetch; the second is the `Inbound::DeleteRights` arm
(`src/frame/inbound.rs` 1443, 1449), the door a role change reaches; the third is
the (386) `AgentDataUpdateRequest`'s own read, which posts the agent's whole
membership list through `TerrainFrame::group_powers_updated` because the lookup
`SendDataUpdate` makes fills the pin's own cache entry as a side effect
(`RemoteConnectorCacheWrapper.cs` 397) and Ferroan's frame holds its own copy of
that entry. The fourth is `ask_group_powers` (427): the read posts one
`GroupPowersJob` onto a queue bounded at sixteen
([`region.group-powers-jobs`](../../../docs/limits/region.group-powers-jobs.md),
`src/group_powers.rs` 82), one long-lived task in `ferroan-region`'s
`group_powers_drive.rs` drains it serially — one fetch at a time, as D6 allows
and a task per stale viewer does not — reads `GroupsClient::memberships`
(`ferroan-region`'s `groups.rs` 382), the pin's own delegate over
`GetMembershipData`, and posts the answer back through the same door. The mark
holding it to one job per agent per cache life is the pin's `m_ActiveRequests`
(52, held at 385, released in the `finally` at 400–405), and a failed fetch posts
`None`, which is that `finally`: the copy stays, the mark goes, the entry is
marked, and the next read past the age asks again and then answers nothing until
a fetch does. A full and a closed queue are Ferroan's own
shapes with no pin counterpart, because the pin's read blocks and so has neither
an overrun nor a missing worker: both leave the copy answering, a full queue
releases the mark so the next read asks again, and a closed one leaves it set so
a region that never started the worker does not post on every read. The entry
dies with its viewer, the departure path removing it beside the presence as
[D203](../../../docs/decisions/D203-the-sit-claims-map.md) does the sit claims.
What the fourth trigger does not close is the window between the ask and the
answer, which the copy covers by answering its own age; a notifier that closed
it outright is P5.31b (Q770), and the `ForgetAgent` the pin runs on every group
and role change (`RemoteConnectorCacheWrapper.cs` 137) still has no path.

The friends' grant keeps the narrowing `DeleteRights.friend_roots` already
carried. The pin's `IsFriendWithPerms(user, objectOwner)` (662–672, the grant
read at 670) filters on the object's owner and the set carries a grantee UUID
alone, so a grant recorded for one owner would answer for another's object. It
is empty in production — the region's attach builds `DeleteRights::default()`
beside the membership map it does carry, and no friends module is wired — and
Q862's packets carry the owner with the grantee; the door stays
`TerrainFrame::set_delete_rights` and widening it is Q862's. The hand-rolled
closures this replaced compared the grantee against the root's own UUID and the
owner against the root's own owner, which are always the two arguments TB96's
presence arm passes (1275, 1986), so neither comparison ever decided anything.

The evidence is `src/frame/tests/permission_facts.rs`, twenty-two cases over
hand built scenes — `ParcelMap::test_cover`, `StoredScene::admit` and the
`Request::Attach` post, with no frame thread running, so one post is one gate
call — plus one that lives beside the code, `the_group_powers_age_is_the_pins_own_cache_life`
at `scene_permission_facts.rs` 771, pinning the constant to sixty seconds so the
two drift apart nowhere. Twenty-one of the twenty-two name a fact a mutation
reverts: the region's mode switching the object gates off and the twelfth gate
reading that same mode, the service copy answering the rez gate and not the
login map, the copy's revalidation asking once per cache life and its answer
replacing the copy, its failure stopping the expired copy answering rather than
leaving it, a failure for a copy a push replaced marking nothing, a late refresh
not undoing a newer revocation, its departure dropping the answer, a fetch in
flight across a relog not landing on the viewer that came back, the queue's
bound reporting and asking again when room frees, the queue's closed shape not
reporting a bound, a deeded group's manipulate in the copy opening the twelfth
gate, the copy dying with its viewer,
a copy past its age still answering and reporting once, the carried rez answer
for an owner who is not in the region, the friends' grant on the addressed part
answering the by-id delete, a worn object refusing a stranger before the group
rights, the addressed part's own group answering selection, the client's
membership cache answering the duplicate gate where the group service's copy does
not, the presence checks reading the viewer's own controller flag rather than a
pushed mark nothing sets, and a live god toggle reaching those gates. The one
that does not is the matrix: it replays eleven cases
of [fixtures/permissions/objects.json](../../../fixtures/permissions/objects.json)
— the table [P2.7a](../../../TASKS.md) opened and the
[permissions oracle](../../../tools/permissions-oracle/README.md) has kept,
whose `revision` field the case asserts is this pin — through the handlers rather
than through `ActionPermissions`, driving eight decisions per case (`allows_edit`,
`allows_by_id(EditById)`, `can_delete`, `allows_by_id(DeleteById)`,
`allows_by_id(Link)`, `allows_by_id(Delink)`, `allows_move` and `can_take`) and
comparing each against the pin's recorded answer, with the case count asserted so
a case the fixture drops cannot pass silently. `group-shared-client-only`,
`group-shared-service-only` and `group-shared-member` are the three that hold
the two slots apart, and `the_group_powers_copy_dies_with_its_viewer` is the
regression the copy's own guard exists for: without the attach stamp every
production check would read no service answer at all.

Two batteries ran, a third replayed the first at the tip, and a fourth of two
ran the witnesses the review round's last two findings asked for, and
[docs/found/Q876.md](../../../docs/found/Q876.md) records the site and the
verdict of every mutation in all four. The first was the row's own, fifteen
mutations: seven on the facts the door gathers, two on its accessors, one on the
stamp that puts the group powers into the copy, and five on the age bound's gate,
its once-latch and its readout, each driven red against the tree as it stood then
and none surviving. The review's fixes then took the door file from 347 lines to
538 and the case list from nine to eighteen, which staled every site in that first
table and left nine of the fifteen patches addressing text that had moved, so a
third run re-pointed all fifteen and re-ran them against all eighteen; its sites
and its verdicts are the record's first table, and again none survived. The
second is the review round's, sixteen mutations over sixteen witnesses in five
files: one or two for each of the six findings — finding four is two hunks with
two witnesses between them, so it runs as four — and seven on the machinery
finding one's fix added, the mark, the full queue, the closed queue, the failed
fetch and the answer door. The second round's harness refuses to read green where
it has not looked: every
witness is resolved to its full path from `-- --list` and required to match
exactly one test, because a libtest filter that selects nothing exits 0 and a
battery whose filter misses would call every mutation a survivor; a crate that
does not build is refused as a verdict rather than read as one; and a
no-mutation baseline runs first, so a mutation cannot redden an already-red test
and be counted a kill. Each mutation is the one edit its site names, reverted
with `git checkout --` before the next runs — the restore that leaves an mtime
newer than the mutant's artifacts, an mtime-preserving restore an earlier round
used left a stale binary behind and produced a false red — and the patched files
are read back clean after every one, which is a narrower check than the whole
tree because a documentation edit beside a battery is not a failed revert. The
fourth is narrower than the second and says so rather than claiming it. It is a
shell script over one module filter, so it resolves no witness through `-- --list`
and refuses no build failure as a verdict, and it carries the two properties that
matter in other places instead: a no-mutation baseline of all twenty-two cases
runs before either mutation, so a filter that selects nothing cannot read as a
kill, and the three patched files' sha256 are read back before and after the last
restore, so a failed revert is loud. Each mutation reddens exactly one case of
the twenty-two, which is the property a mutation reddening three would not have.

The review's delete regression is a behaviour and not a comment, so the entry
carries it. FIX 3 moved the door's actor onto the viewer's live controller flag
(`src/frame/scene_permission_facts.rs` 674), and the trash decision inside the
same handler still read `Scene::is_god_mode` — the settings rule the region
installs on the parcel map from `StaffGate::is_god_mode`, which folds
`implicit_gods` and `automatic_gods` and does not move on a toggle
(`ferroan-region`'s `staff.rs` 966–969). The pin reads one field at both of its
delete sites, `PermissionsModule.cs` 1272 for the admission and
`Scene.Inventory.cs` 2962 for the copy, so on a region with both mode keys off
and `m_useTrashOnDelete` off an eligible viewer who enabled god mode was admitted
as a god by the door and then had another owner's object removed with no
inventory copy queued. `Scene::presence_is_god` is now the frame's one reader of
that field and `derez_objects` binds it once per handler rather than per root,
because nothing moves the flag inside the loop and a per-root read would let one
delete answer the question twice within itself; `apply_god_mark`, which Q858's
FIX 3 had already moved onto the same flag inline, names the same function, so
the frame's two readers of the pin's one field name one source between them. Two
production readers are left on `is_god_mode` and `is_god_mode`'s own doc names
both: the object-owner walk (`src/frame/scene_object_owner.rs` 197, the pin's
1214, which [Q858](../../../docs/found/Q858.md) leaves) and the return context
(`PermissionsModule.cs` 1692), which asks the god flag beside the estate staff
the context holds and belongs to Q657's family. The numbers this paragraph names
are measured at the seventh hand-in's tip, and the note above about `5b880a1109`
covers the first paragraph's numbers and not these.

No viewer has run against this branch and the two-server compare stays pending,
as [AGENTS.md](../../../AGENTS.md) §7 requires. What is left open is named in
three places and not here: the friends' grants (Q862), the role change that
fires no push (Q770), the console's forced bypass result, whose writer
`HandleForcePermissions` (`PermissionsModule.cs` 464–486, the value at 483) is
not ported, so `bypass_value` answers `true` from the pin's own initialisers
(81–82) at every gate, and the slot divergence above.
