# RaiseCollisionScriptEvents empty catch

## Location

`ScenePresence.cs` 7367 at Pin10 `7dbaf74dd6` (Pin9 `41f18f983b` has the same).

## The bug

The `RaiseCollisionScriptEvents` method wraps the collision-event logic in a `try` block with an empty `catch`; the parcel gate at 7222-7224 returns ahead of the try:

```csharp
private void RaiseCollisionScriptEvents(Dictionary<uint, ContactPoint> coldata)
{
    int nattachments = m_attachments.Count;
    if (!ParcelAllowThisAvatarSounds && nattachments == 0)
        return;

    try
    {
        // ... 140 lines of collision event logic ...
    }
    catch { }
}
```

The empty `catch` swallows every exception silently. A fault in the collision event logic — a null reference, an index out of bounds, a script event that throws — leaves no trace in the log and no alert to the user. The avatar's collision state (`m_lastColliders`, `m_lastLandCollide`) is left in whatever state the exception interrupted, so the next frame's collision events are computed from a corrupted baseline.

## Impact

- Collisions that should raise script events may not, with no diagnostic.
- The avatar's collision state can become inconsistent after a fault, causing subsequent frames to send the wrong start/end events.
- Debugging a collision script that stopped firing requires adding logging to the C# source, because the fault is invisible.

## Ferroan's approach

Ferroan does not copy the empty `catch`. When the script event wiring is added, a fault that can happen — a missing attachment, a script event that refuses, a bounds violation — will go to the diagnostics helper (`ferroan-diag`) with a stable limit id, so a limit hit always leaves a readout. The avatar's collision state will be updated only after the event logic succeeds, so a fault does not corrupt the baseline for the next frame. The current state-tracking code (Q842b2 foundational part) has no event logic yet and no diagnostics calls.

## Upstream fix

The upstream fix is to log the exception and its stack trace, and to reset the collision state to a safe value (empty colliders, no land collision) before returning. This lets the next frame start from a clean baseline and gives the operator a diagnostic to work with.