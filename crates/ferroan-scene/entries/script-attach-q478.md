## Script attach and detach (Q478)

The seven attach-path calls of P4.G9.4 — `llAttachToAvatar`, `llAttachToAvatarTemp`,
`llDetachFromAvatar`, `llGetAttached`, `llGetAttachedList` and the two
`llGetAttachedListFiltered` overloads — live in `src/frame/scene_script_attach.rs`,
one `pub(super)` handler each, with the seven dispatch arms and the module
declaration in `src/frame.rs`. They ride Q571c's `AttachObject` door
(`AttachmentsModule.cs` 594–601 at Pin10 `7dbaf74dd6`) rather than adding a second
way to attach, carry the detach's gates to the pin's `DetachSingleAttachmentToInv`
(`AttachmentsModule.cs` 916) — Q571h's, landed and brought in by this row's merge
of origin/main — which the handler calls with the wearer and the group's root, and
post the `attach` event over Q450c's channel once the seat has answered. The `PERM_ATTACH`
bit the three permission gates read is Q809's, and `scene_permissions.rs` widened
it to `pub(super)` for them (3917, 3950 and 4018). This paragraph is the
architecture row's own Q478 clause: that row is one table line every item used to
extend and two items touching it clash, so the clause lives here and not in it.

Two test files hold the row, and they divide by what the recording can carry.
`src/frame/tests/attach_replay.rs` replays the script oracle's `attach` recording
over its six sections. `src/frame/tests/attach_gates.rs` holds what no section of
that recording reaches, against the pin's text.

The recording reaches one of the detach's seven gates. All three batteries hold
exactly one `llDetachFromAvatar()`, at `attach.lsl` 48, and it runs while nothing
is worn — that file's first `llAttachToAvatar(CHEST)` is line 50, and the other two
batteries never detach — so the not-worn gate (4014–4015) is the only one any
section takes, and the battery says so itself at 46–47.

The frame tests reach the other six through the two doors the LSL one will not
open. `llAttachToAvatar`'s own permission gate (3917–3921) reads the same
`PermsMask` bit 4018 reads, so a group whose grant lacks `PERMISSION_ATTACH` cannot
be worn by the call the recording runs; `Client_OnObjectAttach` (1454–1503) checks
`CanTakeObject` (1479) and calls `AttachObject` (1489) without reading the item's
mask at all, and Q571c's `frame/tests/attach.rs` lends `attach_post`, which applies
that post, and `root_of_uuid`, which resolves the root's local id, with the other
fixture builders and the bound guard widened to `pub(super)` for this. The wearer
gate needs no door at all: `Request::Remove` removes a presence and lifts no
attachment, which is 4027–4028's worn group with no wearer, and `wearer_of` reads
the presence-side lists because the group side carries no wearer (Q571a), so
removing the presence is what makes the read answer none.

The options form's positive result is the other half of the round. No recorded
section makes the list form return an entry: `lfo` (`[1, 1, 1, 5]`, `attach.lsl` 36)
runs before the file's first attach, `lf3` (`[1, 5]`, 59) runs after it and names
LHand where the group is at Chest, `nf2` (`[1, 1]`, 40) names a presence the rig has
none of, and `h4` (`[1, 31, 1, 1]`, `attach-hud.lsl` 38) does name the worn HUD's
own point, which 10359's first disjunct drops before the set is consulted. So
replacing 10359's second clause with `false` passes every section. The frame tests
wear two groups at Chest, the second with the append bit so Q571c's wear-replace
leaves both there, and take the entries and the order from 10356–10360's walk.

The two attach forms carry the rest. 3932 and 3968 cast the point argument to
`uint` and let 632's mask strip bit 7 inside `AttachObjectInternal`, while
Ferroan's door takes a `u8` and `resolve_point` applies the same mask ahead of
671–675's bound, so a narrowing keeps the low seven bits the mask would have kept
and the two agree for every argument the LSL door can carry: 129 reaches both as
Chest and wears, 200 reaches both as 72 and is refused. A review reading took the
narrowing for a divergence and the wear is the measurement that answers it, since
3932 ignores what the door returns and the point the group lands on is the only
witness. 3962–3966's non-owner leg is the row's loudest answer and no battery
reaches it, every recorded group being worn by its own owner, so the frame test
seats the second agent, hangs the grant on it, and holds both of the leg's
branches: the pin's own `ScriptShoutError` text with the throttle's 15 ms beside
the group still unworn for a wearer without the transfer right (3979), and the
transfer itself for one with it — `give_to_temp_wearer` (`stored_scene.rs`)
moving the owner, zeroing the grants, resetting the sale and leaving the click
action — with the group then worn at the point.

Each of the eleven was then mutated against, every leg restoring the handler from a
pristine copy and re-hashing it afterwards, and the battery splits in two by what
the handler's answers can show. Dropping the shout reddens
`the_detach_shouts_when_the_grant_holds_no_attach_permission`, and moving 4023–4024
ahead of 4018–4022 reddens the same test, because that case's zero granter is not
the owner. Removing the point set's `points.Contains` half reddens
`the_options_form_lists_the_groups_at_the_named_point_in_wear_order`; forcing the
whole clause false reddens that one and
`the_options_form_lists_every_public_group_when_no_pair_names_a_point` beside it;
and making the set match every point reddens
`the_options_form_lists_nothing_for_a_point_nobody_is_worn_at`. Dropping 632's
mask reddens `the_attach_point_reaches_the_mask_the_way_the_pins_does` and leaves
the 200 case green, because 200 is refused with or without it, so dropping
671–675's bound is what reddens
`the_attach_point_above_the_bound_is_refused_after_the_mask`. Dropping 3962–3966's
leg, and paraphrasing the text it shouts, each redden
`the_temp_form_refuses_a_wearer_without_the_transfer_right`, the second of the two
proving the text is the pin's own and not a string the handler builds for itself.

And two of the eleven prove nothing observable today, which is why the module says
so in its own doc rather than leaving it to be discovered. Dropping 4023–4024's
granter gate or 4027–4028's wearer gate leaves all eleven green: every refusal in
that body answers the same silent void, so no answer distinguishes one of those
states from another and the shout is the only one that does. They are
characterization pins for the landing that makes 4029's tail do something, and that
landing owes them unchanged until its method is called there.