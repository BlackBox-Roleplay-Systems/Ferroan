## The object-permission facts (P5.116, Q876)

`src/frame/scene_permission_facts.rs` is the one place the frame gathers the
facts an object-permission check reads, and the twelve handlers that gathered
them by hand now read them from there. The file is a feature file and not a
split of a banner. Its `impl Scene` block holds `note_group_powers`, the stamp
the region's two pushes ride, `group_powers_copy`, the reader the service slot
takes, and `permission_facts`, the door; its `PermissionFacts` block holds the
four accessors a handler reaches for — `mode`, `bypass_value`, `group_powers`
and `actor` — and `actor` is the one that builds the pin's `ActionPermissions`
and runs a handler's body over it. `src/frame.rs` carries the `mod` declaration
(522), the test module's own `mod` line (39380), the attach stamp (11481 and
11498), the departure removal (12911), `with_target`'s `IsAttachment` read
(38198), `object_media_write`'s own `ActionTarget` (35641–35652) and the twelve
gates' bodies; `src/frame/scene_state.rs` (508) carries the `group_powers`
field, `src/frame/scene_open.rs` (472) and the two other `Scene` literals in
`src/frame.rs` (39607, 64721) its initialiser, and `src/frame/inbound.rs`
(1314) the second stamp, on the `Inbound::DeleteRights` arm. Its tests are
`src/frame/tests/permission_facts.rs`.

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
where it refuses a worn object (961–962, 1014–1015). Three differ on purpose and
keep their own read: the attach request's pre-check
(`src/frame/scene_attachments.rs` 547–566), which owes the pin's alert and so
cannot take a refusal that answers silently; `allows_permission_change`, whose
predicate `CanEditObjectPerms` (1362–1388) never reaches `GetObjectPermissions`
and so carries neither the attachment refusal nor the friends' grant, and which
is the only reader of the `mode` and `group_powers` accessors; and
`object_media_write`, whose part outlives the check and which resolves its own
target for the same reason. The attach pre-check above is the thirteenth read of
the facts and not one of the twelve gates; a fourteenth read is neither a gate
nor served here: the return path builds `parcels::returning::ReturnContext`
(`src/frame.rs` 38487–38501) rather than an `ActionPermissions`, and the pin's
`CanReturnObjects` asks `client.GetGroupPowers(ldata.GroupID)` (1743) — the
client-cache source `DeleteRights.groups` already is — so that path reads the
right slot and belongs to Q657's family.

The two group slots stay two. `ActionPermissions` carries `membership`, the
client's cache, and `service_group_powers`, the service's answer, and
`ActionPermissions::allows` picks between them from the action's own by-id
shape, so a handler names its action and the slots follow. What the handlers
gathered before this row made the two the same map — nine wired the service slot
to a closure over the login membership map and two wired it to a closure
answering `None` — which is why the by-id handlers answered from the client's
cache where the pin asks the service. They are still equal in production, and
that is worth saying plainly: the region fetches `config.groups.memberships(agent)`
once per arrival and puts the same map in `DeleteRights.groups`
(`ferroan-region`'s `circuit_dispatch.rs` 712–724, 839–842), and the attach
stamps the copy from that map, so both slots carry the same numbers until a row
gives the region a service fetch of its own or a push that moves one and not the
other. The door keeps them apart so that day costs nothing here, and so the age
bound below has somewhere to live.

The copy is bounded and the bound is the pin's own. The frame does no I/O (D39),
so no check may wait on `GroupsModule.GetMembershipData`; `note_group_powers`
keeps a `GroupPowersCopy` per viewer and `GROUP_POWERS_MAX_AGE` bounds how long
one push stands in for a check-time read. Sixty seconds is not Ferroan's number:
`RemoteConnectorCacheWrapper`, the addon that serves the group service, writes
every `GroupMembershipData` with `GROUPS_CACHE_TIMEOUT = 1 * 60`
(`RemoteConnectorCacheWrapper.cs` 49, written at 83), which
`ExpiringCacheOS.AddOrUpdate(key, value, expireSeconds)` turns into 60000 ms at
168–170 and clamps upward to that cache's own 30000 ms purge interval at 184
(`ExpiringCacheOS.cs` 61 is the constructor's own floor of 500 ms on that
interval, not the floor an entry is clamped to) — so at the pin a membership
answer is already up to sixty seconds old
between reads of the service. A copy past its age still answers and reports
[`region.group-powers-age`](../../../docs/limits/region.group-powers-age.md)
once per entry through `ferroan_diag::refuse` at `Kind::Soft`, because dropping
it would refuse every group right in the region sixty seconds after each login:
nothing refreshes the copy again until something pushes. The two triggers are
both pushes and both are the region's — the arrival at `Request::Attach`, and
the `Inbound::DeleteRights` arm at `src/frame/inbound.rs` 1308–1318, the door a
role change reaches. The entry dies with its viewer, the departure path removing
it beside the presence as [D203](../../../docs/decisions/D203-the-sit-claims-map.md)
does the sit claims. The gap a role change that fires no push leaves, and the
`ForgetAgent` the pin runs on every group and role change
(`RemoteConnectorCacheWrapper.cs` 137), are in
[D-Q876](../../../docs/decisions/D-Q876-group-powers-copy-age.md) and are the
notifier's, P5.31b (Q770).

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

The evidence is `src/frame/tests/permission_facts.rs`, nine cases over hand
built scenes — `ParcelMap::test_cover`, `StoredScene::admit` and the
`Request::Attach` post, with no frame thread running, so one post is one gate
call — each of which turns red when the fact it names reverts to the one the
handlers had: the region's mode switching the object gates off and the twelfth
gate reading that same mode, the service
copy answering the rez gate and not the login map, a deeded group's manipulate
in that copy opening the twelfth gate, the copy dying with its
viewer, a copy past its age still answering and reporting once, the friends'
grant on the addressed part answering the by-id delete, a worn object
refusing a stranger before the group rights, and the client's membership cache
answering the duplicate gate where the group service's copy does not.
The ninth replays eleven cases of
[fixtures/permissions/objects.json](../../../fixtures/permissions/objects.json)
— the table [P2.7a](../../../TASKS.md) opened and the
[permissions oracle](../../../tools/permissions-oracle/README.md) has kept, whose
`revision` field the case asserts is this pin — through the handlers rather than
through `ActionPermissions`, driving eight decisions per case (`allows_edit`,
`allows_by_id(EditById)`, `can_delete`, `allows_by_id(DeleteById)`,
`allows_by_id(Link)`, `allows_by_id(Delink)`, `allows_move` and `can_take`) and
comparing each against the pin's recorded answer, with the case count asserted so
a case the fixture drops cannot pass silently. `group-shared-client-only`,
`group-shared-service-only` and `group-shared-member` are the three that hold the
two slots apart, and `the_group_powers_copy_dies_with_its_viewer` is the
regression the copy's own guard exists for: without the attach stamp every
production check would read no service answer at all. One case lives beside the
code rather than in the test file, `the_group_powers_age_is_the_pins_own_cache_life`
in `scene_permission_facts.rs`, pinning the constant to sixty seconds so the two
drift apart nowhere. Each of fifteen was driven red in turn by reverting the fact it
names, one mutation at a time, each restored before the next ran and the tree
read back clean after the last, and the
ninth — the matrix — reddened in seven of those fifteen and stayed green in the
other eight, for the three reasons the table records; the table of sites and verdicts
is in [docs/found/Q876.md](../../../docs/found/Q876.md).

No viewer has run against this branch and the two-server compare stays pending,
as [AGENTS.md](../../../AGENTS.md) §7 requires. What is left open is named in
three places and not here: the friends' grants (Q862), the role change that
fires no push (Q770) and the console's forced bypass result, whose writer
`HandleForcePermissions` (`PermissionsModule.cs` 464–486, the value at 483) is
not ported, so `bypass_value` answers `true` from the pin's own initialisers
(81–82) at every gate.