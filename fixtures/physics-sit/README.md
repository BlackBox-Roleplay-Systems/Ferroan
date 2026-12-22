# Physics-sit fixture

The physics sit host's evidence: what the pin's `ScenePresence.PhysicsSit`
(3673–3701) answers and what its `PhysicsSitResponse` (3716–3793) writes, over a
real TestScene presence at Pin10. [tools/physics-sit-oracle](../../tools/physics-sit-oracle/README.md)
records it and `cargo xtask physics-sit verify` holds it against the pin, so a
pin move fails until someone re-runs `generate` and confirms the host still
matches.

`responses.txt` carries twelve rows — 26 space-separated columns:

```
name kind status child shape_none no_actor returned seated
posX posY posZ rotX rotY rotZ rotW
worldX worldY worldZ
parented sitting presence_actor part_actor sit_animation
alert_count alert_packet alert_text_bytes
```

`kind` is 1 for `PhysicsSitResponse(status, part.LocalId, offset, orientation)`
called directly — the seam the row names, since the Jolt module's own `Sit` is
pinned by `fixtures/jolt-record/sit-ray.txt` and P3.25 — 2 for
`PhysicsSit(part, Vector3.Zero)` and 3 for `HandleAgentRequestSit`. `returned`
is the bool kind 2 answers and 0 for the two void calls. `seated` is
`sp.ParentPart != null` and `sitting` is `part.GetSittingAvatarsCount()` after
the call. The `pos` and `rot` columns are the presence's `OffsetPosition`
(`m_pos`, 3776) and `Rotation` (`m_bodyRot`, 3775), `world` the seated
`AbsolutePosition` the getter derives (786–822), `parented` whether
`sp.ParentID` is the seat part's own LocalId (3750) and `sit_animation`
`sp.sitAnimation` (292). Floats are the round-trippable `R` format; the header
names the revision the rows ran at.

Two columns are not what they look like, and both are the recording's own
honesty rather than a gap:

- **`parented` is a flag, not the number.** `Scene` allocates LocalIds from a
  random start (`Scene.cs` 870), so the value 3750 writes differs on every run
  and `verify` could never match it. The relation — the parent is the seat part
  — is what the row can state, and it is what the composition's parent
  assignment is.
- **`alert_text_bytes` is one byte short of the wire field on the agent-alert
  row.** It is `Util.StringToBytes256` (`Util.cs` 2880–2883) of the text the sit
  code handed the sender, which is what the capture holds: `TestClient` overrides
  both senders and raises the event with the caller's text
  (`Mock/TestClient.cs` 916–924). That is the whole wire field for the modal
  alert, whose sender adds nothing (3189), and one byte short for the agent
  alert, whose sender prepends its `/` before the same builder (3236–3237). The
  rule that adds it is pinned by [fixtures/alert-bytes](../alert-bytes/README.md)
  and is not restated here, so this column compares texts and never a packet's
  bytes.

`alert_packet` is `AlertMessage` for `SendAlertMessage`'s `AlertMessagePacket`
(3186–3192) or `AgentAlertMessage` for `SendAgentAlertMessage`'s
`AgentAlertMessagePacket` (3232–3243), named by the event that fired and not
inferred from the modal flag. `-` marks an absent column, which is a row that
raised no alert.

The two actor columns are different objects and both matter: `presence_actor`
is `sp.PhysicsActor != null`, what 3738's `RemoveFromPhysicalScene` takes away,
and `part_actor` is `part.PhysActor != null`, the part's own actor 3681 reads
and the `no_actor` flag clears. A row with `no_actor` 1 and `part_actor` 1 would
mean the branch never ran.

What the grid pins that the frame's own tests cannot:

- **The four statuses** `JoltSitAvatar` answers (39–44), over a root and over a
  linkset child: −1 answers nothing, 0 answers the modal alert, 1 and 3 seat and
  differ only in the sit animation they pick (3785–3788, `SIT` against
  `SIT_GROUND`).
- **The child's offset composition** (3759): the seat offset a child row records
  is the callback's `0 0 0.5` plus the child's own `0.5 0 0`, and the seated
  world position is the root's `128 128 25` plus that, `128.5 128 25.5`. The
  rotation half of 3757–3758 and 3778 is pinned by
  [fixtures/sit-pose](../sit-pose/README.md)'s kind-2 rows, which carry real
  root and child rotations through the same composition.
- **The seat the callback names is gone** (3727–3729): a row whose part id does
  not resolve records no alert, no seat and no parent, which is the difference
  between that return and the land refusal's.
- **The viewer route's missing refusal** (3681–3692), both halves: a `none`
  shape with no actor answers true with the modal alert and seats nothing, and
  every other shape with no actor answers false and lets the direct path seat.
  The `none` value only sticks on a child, because `PhysicsShapeType`'s setter
  replaces it with the default on a root (1943–1944).
- **The other refusal** (3579–3583): the manual sit a scripted-sit-only part
  refuses, the same words with no leading space on the non-modal agent-alert
  packet.
- **The two alerts as bytes**, which is the row's own claim: 3685/3723's modal
  alert and 3581's agent alert are the same text, and the two rows differ by the
  leading space `0x20` and by the packet — nothing else in the field. A recording
  that carried the status alone could not tell them apart.

The consuming tests are `the_recorded_alert_bytes_are_the_pins_own` and
`each_status_composes_what_the_pin_composes` in
`crates/ferroan-scene/src/frame/tests/physics_sit_replay.rs`. The first decodes
the three alert rows' fields and holds them against the two constants Ferroan
sends, so a text that lost its leading space, its period or the whole sentence
fails where the frame's own tests — which compare a constant against itself —
cannot. The second holds each of the four root rows' status, seated flag, seat
offset and sit animation against the literals its assertions use, so the
composition is compared against the pin's readback and not against a
transcription of it.