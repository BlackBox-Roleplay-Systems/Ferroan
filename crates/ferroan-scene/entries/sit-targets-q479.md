## Sit targets and unsit from scripts (Q479)

The six sit-target calls of P4.G9.5 — `llSitTarget`, `llLinkSitTarget`,
`llAvatarOnSitTarget`, `llAvatarOnLinkSitTarget`, `llUnSit` and `llSitOnLink` —
live in `src/frame/scene_sit_target.rs`, one `pub(super)` handler each, with the
six dispatch arms in name order and the module declaration in `src/frame.rs`.
They bind to the sit path that already exists and open no second one: the
occupancy a sit records is `Scene::sit_claims`, the pin's `SitTargetAvatar`
(`SceneObjectPart.cs` 1619, written by `AddSittingAvatar` 5867-5868 and cleared
by `RemoveSittingAvatar` 5892-5901), the seat an avatar holds is
`Body::sitting_on`, reading the pin's `ParentID`, and `llUnSit` stands through
`Scene::stand_up_presence`, the region's one stand path, over Q198's
viewer-facing sit and Q199a's physics sit host ([physics-sit-host-q199a.md](physics-sit-host-q199a.md),
and [sit.md](sit.md) for the seat itself). The six bindings are ids 47900-47905
under `crates/ferroan-scripting/src/bindings/` on the `ll` table, their argument
letters and result kinds following the pin's signatures (`LSLSystemAPI.cs` 4038,
4069, 4075, 4096, 4103 and 21196 at Pin10 `7dbaf74dd6`).

`llSitTarget` and `llLinkSitTarget` both write the target through
`ScriptFieldEdit::SitTarget` in `stored_scene.rs`, the edit `PrimSetSitTarget`
(`LSLSystemAPI.cs` 4058-4068) produces: an active target — the offset is not the
zero vector — holds each axis to SL's [-300, 300] m and a unit rotation, and the
zero offset is an inactive target at the zero offset with the identity rotation.
The clamp is `Math.Clamp(offset.Axis, -300f, 300f)` (4061-4062), and because
`f32::clamp` compares with `<` and `>` a NaN axis compares against neither limit
and passes through, as .NET's operator-based clamp leaves it; the normalisation
is `NormalizedRot` (2028-2032), a zero-length or NaN rotation reading as the
identity. `llSitTarget` addresses the host part itself, as the pin does, while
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
owner, or a god. There is no owner case — the 4082 comment records that the owner
is no exception and 4083 that Halcyon and YEngine have none either — so a refusal
is the pin's silence. A null host, an empty or unparseable id, no presence, or a
presence not seated on an object (`ParentID == 0`) all return without standing
anyone, and the stand runs through `Scene::stand_up_presence` (Q199b), nothing
here standing anyone a second way.

`llSitOnLink` (21196-21252) is the row's recorded divergence. The pin's codes in
its order are -1 for a null host or an id that does not parse, -3
(`XP_ERROR_NOT_EXPERIENCE`) when `HasExperiencePermission` (21829-21844)
refuses, then the sit path's -2 already seated, -1 no part, -2 occupied and 0
seated. The gate reads `GetExperienceAdapter()` (21835) and answers false when it
is null (21836), and Ferroan carries per-item `experience_id` fields but no
experience adapter and no agent grants, so the gate refuses for every agent: a
parseable id answers -3, the code the pin answers without experiences, and an id
the grammar refuses — distinguished from the zero key by `omv_uuid_parsed` —
answers -1. The sit path behind the gate is unreachable here, so the row records
the gate rather than carrying dead branches for it. A second divergence the row
does not carry: the pin's comment at 4056 records that the region stores do not
save the sit-target state, so after a restart such a target is off, while
Ferroan's object serialization writes it and the region persists it, so whether a
script-set target survives a Ferroan restart is not settled by this row, which
touches neither the save nor the load path. [docs/found/Q479.md](../../../docs/found/Q479.md)
records both.

The row's tests are the three pure value-rule unit tests beside the handlers,
over the clamp, the normalisation and the active/inactive edit. The script
oracle's recording and the live bot sit/unseat comparison the row asks for are
not yet carried, so both are pending and not claimed here; the handler-level
behavioural tests they would drive are owed with them.
