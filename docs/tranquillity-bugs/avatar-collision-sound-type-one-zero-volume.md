# AvatarCollisionSound plays a material sound for a silenced type-1 part

## Location

`CollisionSounds.cs` 292-295 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
(Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4` has the same, ten lines lower),
reached from `ScenePresence.RaiseCollisionScriptEvents` at 7310. The prim door's
answer is `CollisionSounds.PartCollisionSound` 133 with 153-154.

## The bug

`AvatarCollisionSound` picks the sound with one compare:

```csharp
if (otherPart.CollisionSoundType < 0)
    continue;
if (otherPart.CollisionSoundType == 1 && otherPart.CollisionSoundVolume > 0f)
    otherPart.SendCollisionSound(otherPart.CollisionSound, otherPart.CollisionSoundVolume, colInfo.position);
else
{
    float volmod = 1.0f;
    …
```

The `> 0f` is inside the type-1 test, so a part that is type 1 **and** at volume
zero fails it and falls into the `else`. There `volmod` stays at its 1.0 initial
value, the type-2 branch at 297-302 does not fire, and the part is treated exactly
as an ordinary type-0 surface: the avatar's speed curve runs, the cap applies and
`m_PartPart[thisMatScaled + otherMaterial]` — the flesh row, `thisMaterial` fixed
at 4 (262) — is sent at the struck part's material. A script that asked for a
named sound at zero volume hears a wood-against-flesh thud instead of silence.

The two doors disagree on the same part. `PartCollisionSound` reads
`volume = part.CollisionSoundVolume` at 133, leaves it alone for type 1 (143-147)
and returns at 153-154 when it is zero, so the prim's own collision is silent.
`llCollisionSound(name, 0.0)` builds the state that triggers this: a resolved
sound asset sets `CollisionSound`, `CollisionSoundVolume = 0.0` and
`CollisionSoundType = 1` (`LSL_Api.cs` 5767-5769, reached from `llCollisionSound`
5741-5744). An empty name is not affected — `SetPartCollisionSound` 5752-5758
sets the type to -1, which the `CollisionSoundType < 0` guard at 290-291 catches
on both doors.

## How it was seen

The probe `type-one-volume-zero-falls-through` of
`case avatar-collision-sound` in `fixtures/jolt-file/collision/replay.txt`
(`cargo xtask jolt file`). It registers one Wood (material 3) partner part with
`CollisionSound` set to a recorded selected uuid and `CollisionSoundVolume` set
to `00000000`, then strikes it at 10 m/s. The `part other` row names the selected
sound and the zero volume; the `send` row that follows names
`be7295c0-a158-11e1-b3dd-0803204c9a66`, the flesh-against-wood cell of
`m_PartPart`, at `3FC99999A0000000` — 0.2, the capped curve at 10 m/s — and not
the selected sound. `type-two-half` beside it, the same part at type 2 and volume
0.5 and struck at 4 m/s and not 10, sends the same cell at `3FB99999A0000000` —
0.1, the curve's own 0.2 at 4 m/s, which the cap does not bite, times `volmod`
0.5 — so the pair tells a fall-through from an intended `volmod` of 1.0. The
recording's 0.4 is a third probe and not this one: `cap-before-volmod`, type 2 at
volume 2.0 struck at 8 m/s, the cap's 0.2 times `volmod` 2.0. The unit test
`a_selected_sound_plays_at_any_speed_and_a_zero_one_falls_through` asserts the
selected send and the fall-through's 0.2 and not that 0.1; the test that carries
a `volmod`-multiplied type-2 send is
`volmod_multipplies_after_the_cap_and_a_zero_type_two_skips`, and its 0.4 is the
8 m/s probe named above.

## Ferroan's approach

Ferroan carries the behaviour, not the fix: `avatar_collision_sound` reproduces
292-295 exactly, guard and `else` together, and the comment at each says which
line it is. Viewers hear what the pinned server tells them to hear, and a pin move
that fixes this upstream regenerates `replay.txt` against the fixed behaviour —
the probe's two rows change and nothing in the Rust does but the line numbers.

## Upstream fix

Move the volume test out of the type-1 branch, or make the `else` skip a part
whose type is 1:

```csharp
if (otherPart.CollisionSoundType == 1)
{
    if (otherPart.CollisionSoundVolume > 0f)
        otherPart.SendCollisionSound(otherPart.CollisionSound, otherPart.CollisionSoundVolume, colInfo.position);
    continue;
}
```

The second form also makes the avatar door agree with `PartCollisionSound` 153-154
on a silenced part. Both change what a viewer hears, so both belong upstream
first (D7) rather than in Ferroan alone.