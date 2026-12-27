## Sit targets and unsit from scripts (Q479)

The six sit-target calls of P4.G9.5 — `llSitTarget`, `llLinkSitTarget`,
`llAvatarOnSitTarget`, `llAvatarOnLinkSitTarget`, `llUnSit` and `llSitOnLink` —
live in `src/frame/scene_sit_target.rs`, one `pub(super)` handler each, with the
six dispatch arms in name order and the module declaration in `src/frame.rs`.
They bind to the sit path that already exists and open no second one: the
occupancy a sit records is `Scene::sit_claims`, the pin's `SitTargetAvatar`
(`SceneObjectPart.cs` 1619, written by `AddSittingAvatar` 5867-5868 and cleared
by `RemoveSittingAvatar` 5892-5901), the seat an avatar holds is the one the
pin's `ParentID` names, read across both of Ferroan's pipelines — the viewer's
`Avatar::seat` and the NPC door's `Body::sitting_on` — and `llUnSit` stands
through the region's own door for whichever of the two holds it, over Q198's
viewer-facing sit, Q199a's physics sit host and Q199b's stand
([physics-sit-host-q199a.md](physics-sit-host-q199a.md),
and [sit.md](sit.md) for the seat itself). The six bindings are ids 47900-47905
under `crates/ferroan-scripting/src/bindings/` on the `ll` table, their argument
letters and result kinds following the pin's signatures: `llSitTarget` 4038-4042,
`llLinkSitTarget` 4096-4101, `llAvatarOnSitTarget` 4069-4074,
`llAvatarOnLinkSitTarget` 4103-4112, `llUnSit` 4075-4095 and `llSitOnLink`
21196-21252, every one of them in `LSLSystemAPI.cs` at Pin10 `7dbaf74dd6`.

`llSitTarget` and `llLinkSitTarget` both write the target through
`ScriptFieldEdit::SitTarget` in `stored_scene.rs`, the edit `PrimSetSitTarget`
(`LSLSystemAPI.cs` 4058-4068) produces: an active target — the offset is not the
zero vector — holds each axis to SL's [-300, 300] m and a unit rotation, and the
zero offset is an inactive target at the zero offset with the identity rotation.
The clamp is `Math.Clamp(offset.Axis, -300f, 300f)` (4061-4062), and because
`f32::clamp` compares with `<` and `>` a NaN axis compares against neither limit
and passes through, as .NET's operator-based clamp leaves it; the normalisation
is `NormalizedRot` (2028-2032), whose own test at 2031 —
`len < 1e-6f || float.IsNaN(len)` — reads a length under that band, zero
included, or a NaN one as the identity, and the port carries that test clause
for clause. `llSitTarget` addresses the host part itself, as the pin does, while
`llLinkSitTarget` is the row's only loop, over `GetLinkParts`, and an empty
selection runs nothing — the pin's own answer for a link number no part carries.
The two readers answer the agent `Scene::sit_claims` holds for the part, the zero
key when the claim is absent or names an agent that is no longer a presence, the
way `sit_claim_active` reads occupancy, and `llAvatarOnLinkSitTarget` takes the
first selected part whose claim is live.

`llUnSit` (4075-4095) stands the agent the key names up when the calling object
may. The stand runs when the avatar is seated on this object — the seat part's
group is the host's group — or, failing that, when the host's owner holds parcel
powers over the parcel the avatar sits on: `has_parcel_powers` is the pin's
`HasParcelPowers` (11149-11164) with the null `powers` argument, so the
group-power branches never run and "No group role qualifies" (4090) holds,
leaving the land's owner, a group-owned parcel's group, an estate manager or
owner, or a god. The point that lookup reads is the sitter's **live**
`AbsolutePosition` (4091-4092), and `seated_land_point` recomposes the seated
getter (`ScenePresence.cs` 812-819 — the seat group's root position plus the
seat offset turned by the root's rotation) from the store on every call. The
pose is not that point: the sit doors write the getter into it once, and nothing
rewrites it while the avatar sits, because the seated body takes no movement
(`motion.rs`'s `seated || object_seat` return). A seat the script moves with
`llSetPos`, turns with `llSetRot` or a vehicle carries therefore moves the land
point with it, and a handler reading the pose would test the boarding point. A
seat the store no longer holds answers `m_pos`, the offset itself (822's
fall-through for a `ParentPart` the pin cannot resolve), which while seated is
the seat offset unrotated. There is no owner case — the 4082 comment records
that the owner is no exception and 4083 that Halcyon and YEngine have none
either — so a refusal is the pin's silence. A null host, an empty or unparseable
id, no presence, or a presence not seated on an object (`ParentID == 0`) all
return without standing anyone. The stand runs through the region's own door for
the pipeline the seat came from — `Scene::clear_seat` for the viewer's record and
`Scene::stand_up_presence` for the NPC's (Q199b) — because each releases the
seat its own pipeline holds, so neither leaves a seat reference behind; nothing
here stands anyone a third way.

`llSitOnLink` (21196-21252) is the row's recorded gate. The pin's codes in
its order are -1 for a null host or an id that does not parse, -3
(`XP_ERROR_NOT_EXPERIENCE`) when `HasExperiencePermission` (21829-21844)
refuses, then the sit path's -2 already seated, -1 no part, -2 occupied and 0
seated. The gate refuses a script no experience was ever bound to, at three
points in order: a zero agent (21831), a zero script experience (21833) and a
null adapter (21836). The second is what decides it here, and it does not depend
on the adapter — `GetScriptExperienceId` (21814-21823) returns `UUID.Zero` unless
the adapter is present *and* the script's own inventory item carries a non-zero
`ExperienceID`, which `PhloxExperienceAdapter.GetScriptExperience`
(`PhloxExperienceAdapter.cs` 230-237) reads off the item with a Zero fallback.
What this host is missing is that seam and not the field: the adapter is built
per call from the region's `IExperienceService` or `IExperienceModule`
(`GetExperienceAdapter` 21799-21805, with `IsAvailable` at
`PhloxExperienceAdapter.cs` 48) and the script host registers neither, so
`GetExperienceModule` is null and the item's id is never read — for every script,
with the region's module present or not. The region side does carry both:
Ferroan's `InventoryItem` has an `experience_id` column
(`crates/ferroan-scene/src/objects.rs`) and the region ports the experience
module's caps (`crates/ferroan-region/src/experience_caps.rs`), and nothing on
this path reads either. So a parseable id answers -3, and an id the grammar
refuses — distinguished from the zero key by `omv_uuid_parsed` — answers -1. The
sit path behind the gate is unreachable here, and a later row that wires the host
to the module reads the stored id and continues into it; this row records the
gate rather than carrying dead branches for it. The pin's
YEngine side carries a second `llSitOnLink` (`LSL_Api.cs` 19214-19269) on SL's
`SIT_*` codes (`LSL_Constants.cs` 1092-1099, with `SIT_OK` 1318), where the same
script answers -1 and a region with no experience module answers 0; the row
follows the Phlox body, the engine the script oracle runs, and records the other
beside it rather than merging the two. A second divergence the row
does not carry: the pin's comment at 4056 records that the region stores do not
save the sit-target state, so after a restart such a target is off, while
Ferroan's object serialization writes it and the region persists it, so whether a
script-set target survives a Ferroan restart is not settled by this row, which
touches neither the save nor the load path. [docs/found/Q479.md](../../../docs/found/Q479.md)
records both.

The row's tests come in three layers. Beside the handlers are the pure value-rule
unit tests, over the clamp, the normalisation — both edges of the pin's 1e-6
band and the NaN case — and the active/inactive edit. In
`src/frame/tests/sit_target_replay.rs` the six calls are driven through
`Scene::scene_call`, the door the bindings reach, on frames built by hand: the
two writers' edit read back out of the store, `llLinkSitTarget`'s selection at a
child link, at a number past the last prim and at `LINK_SET`, the two readers'
claim over a live presence and over one whose agent has left, `llUnSit`'s stand
on the seat's own group for a viewer and for an NPC seated through the NPC
module's own door, and on the host owner's parcel powers against a stranger's —
each power of `has_parcel_powers` in its own case, the land's owner, a
group-owned parcel's group with the mark on and off, the estate's owner or one
of its managers, and a god — and, for the live land point, the seat walked 6 m
across a two-parcel split with `llSetPos` in both directions and turned a
quarter turn with `llSetRot`, each case holding the stand or the refusal the
recomposed getter gives while the pose still holds the boarding point — the
calls that name no sitter, and `llSitOnLink`'s -1 and -3. What
those assert is what the handlers answer, for figures read off the pin; they are
not a capture of it. The third layer runs the markers themselves:
`crates/ferroan-scripting/tests/sit_target_bindings.rs` rez's one LSL script
through the real engine with a capturing bridge installed, so each call crosses
the C++ readers, the generated count checks and decode and the kind admission on
the path the region drives, and the test holds the six ids in call order, every
literal in its own kind's slots, and the key and integer answers back at the
script — a marker whose letters, stack positions or result kind were wrong fails
the run instead of being restated by it. The script oracle's recording of the
same six calls and the live bot sit/unseat comparison are not yet carried, so
both stay pending and not claimed here.
