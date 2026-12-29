## The object-permission facts (P5.116, Q876)

`src/frame/scene_permission_facts.rs` is the one place the frame gathers the
facts an object-permission check reads, and the twelve handlers that gathered
them by hand now read them from there. The file is a feature file and not a
split of a banner. Its `impl Scene` block holds the six the frame calls and the
one the tests alone call: `note_group_powers` (171), the stamp every refresh
rides, `note_group_powers_failed` (201), the pin's `finally` for a fetch that
answered nothing, `ask_group_powers` (234), the revalidation a stale read
raises, `group_powers_copy` (266), the reader the service slot takes,
`permission_facts` (299), the door, `permission_facts_carrying` (333), the door
for an answer fetched off the frame thread and carried back, and
`age_group_powers` (515), which only a test calls. Its `PermissionFacts` block
holds the four accessors a handler reaches for — `mode` (378), `bypass_value`
(385), `group_powers` (393) and `actor` (435) — and `actor` is the one that
builds the pin's `ActionPermissions` and runs a handler's body over it. The
struct carries four fields, and the fourth is new with the review round's second
finding: `service`, the viewer's own copy, and `carried`, an answer read for
this very agent off the frame thread, which wins over `service` and is read
instead of it rather than after it. `src/frame.rs` carries the `mod` declaration
(522), the test module's own `mod` line (39411), the attach stamp (11569), the
`Request::GroupPowersUpdated` arm (12223) and the two calls inside it (12229,
12234), the departure removal (12995), `with_target`'s `IsAttachment` read
(38346), `object_media_write`'s own `ActionTarget` (35777–35788),
`apply_permission_packet` (35873), `can_rez_at_with` (23248) and the twelve
gates' bodies; `src/frame/scene_state.rs` (508) carries the `group_powers` field
and (1053, 1056) the queue's sender and its held receiver,
`src/frame/scene_open.rs` (359–360, 478, 574–575, 673) builds the channel and
the three initialisers it feeds and (823–826) hands the receiver to the region,
and `src/frame/inbound.rs` (1308, 1314) carries the second stamp, on the
`Inbound::DeleteRights` arm. The queue is `src/group_powers.rs` and its worker
is `ferroan-region`'s `src/group_powers_drive.rs`. Its tests are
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

The bare line numbers in the paragraph above are measured at `847fa1debd`, the
tip this branch merged `origin/main` `5f41b0b001` onto, and the merge moved
every file it names: `frame.rs` +1482 lines, `ferroan-region`'s `main.rs` +1447,
`frame/scene_state.rs` +157, `frame/scene_open.rs` +24, `frame/inbound.rs` +33
and `frame/scene_attachments.rs` +9. They are not re-pointed. A bare number
carries no path and no symbol, so resolving one is a hand job and not a check,
and the two places this row's record could resolve mechanically — the
twelve-callers table's gate column in [docs/found/Q876.md](../../../docs/found/Q876.md)
and the file-qualified cites in the same document and in this one — are
re-pointed there and named.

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
(`src/frame/scene_attachments.rs` 564), with the viewer guard the pin's 1479
needs ahead of it (544), and the new case walks all three modes and reads the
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
717–727, 844–847), the attach stamped the copy from that map, and nothing moved
either one afterwards. The review round's first finding gave the region fetches
of its own — the (386) read and the revalidation — and those move the copy and
not `DeleteRights.groups`, so the presence-form gates now read a login snapshot
while the by-id gates read a revalidated copy. Which slot the presence form
should read once a revalidation has answered is an open question, recorded in
[docs/found/Q876.md](../../../docs/found/Q876.md) rather than closed here,
because closing it puts a second writer on the field Q770's notifier owns. The
door keeps the slots apart so that question costs nothing: a third source
arrives as a third slot, which is what the carried answer is, and `can_rez_at`
keeps the viewer path while `can_rez_at_with` (23248) takes the map the region's
script-rez worker fetched for the parcel's owner — the pin asks the service by
UUID at check time with no presence in the question (`Scene.Inventory.cs` 3498,
`PermissionsModule.cs` 1814 over 552), so an offline owner's parcel group still
rez'd there. The carried map is not a fallback behind the viewer's copy, because
a copy a role change has not reached is still a copy.

The copy is bounded and the bound is the pin's own. The frame does no I/O (D39),
so no check may wait on `GroupsModule.GetMembershipData`; `note_group_powers`
keeps a `GroupPowersCopy` per viewer and `GROUP_POWERS_MAX_AGE` (89) bounds how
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
never has to choose because its read blocks until its own fetch answers. It also
asks, which is the fourth of the four refresh triggers and the only one that is
not a push. The first is the arrival at `Request::Attach` (11569), carrying the
region's fetch; the second is the `Inbound::DeleteRights` arm
(`src/frame/inbound.rs` 1321, 1327), the door a role change reaches; the third
is the (386) `AgentDataUpdateRequest`'s own read, which posts the agent's whole
membership list through `TerrainFrame::group_powers_updated` because the lookup
`SendDataUpdate` makes fills the pin's own cache entry as a side effect
(`RemoteConnectorCacheWrapper.cs` 397) and Ferroan's frame holds its own copy of
that entry. The fourth is `ask_group_powers` (234): the read posts one
`GroupPowersJob` onto a queue bounded at sixteen
([`region.group-powers-jobs`](../../../docs/limits/region.group-powers-jobs.md),
`src/group_powers.rs` 68), one long-lived task in `ferroan-region`'s
`group_powers_drive.rs` drains it serially — one fetch at a time, as D6 allows
and a task per stale viewer does not — reads `GroupsClient::memberships`
(`ferroan-region`'s `groups.rs` 382), the pin's own delegate over
`GetMembershipData`, and posts the answer back through the same door. The mark
holding it to one job per agent per cache life is the pin's `m_ActiveRequests`
(52, held at 385, released in the `finally` at 401), and a failed fetch posts
`None`, which is that `finally`: the copy stays, only the mark goes, and the
next read past the age asks again. A full and a closed queue are Ferroan's own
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

No viewer has run against this branch and the two-server compare stays pending,
as [AGENTS.md](../../../AGENTS.md) §7 requires. What is left open is named in
three places and not here: the friends' grants (Q862), the role change that
fires no push (Q770), the console's forced bypass result, whose writer
`HandleForcePermissions` (`PermissionsModule.cs` 464–486, the value at 483) is
not ported, so `bypass_value` answers `true` from the pin's own initialisers
(81–82) at every gate, and the slot divergence above.