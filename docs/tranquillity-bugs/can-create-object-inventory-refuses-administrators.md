# CanCreateObjectInventory refuses administrators when AllowedScriptCreators is Administrators

## Location

`Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs`
2445-2470 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, the clause at
2463-2467. Its sibling `CanCreateUserInventory` is 2478-2488 and carries the
clause at 2483-2485. Reached from the scene's handler fan-out at
`Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs` 1086-1098, which
`Scene.Inventory.RezNewScript` calls at 2680 for the viewer's "New Script".

## The bug

The object gate tests the creator list and returns:

```csharp
if ((int)InventoryType.LSL == invType)
{
    if (m_allowedScriptCreators == UserSet.Administrators)
     return false;
}
```

The user-inventory gate beside it tests the same field and exempts the
administrator:

```csharp
if ((int)InventoryType.LSL == invType)
    if (m_allowedScriptCreators == UserSet.Administrators && !IsAdministrator(userID))
        return false;
```

`IsAdministrator` is missing from the object gate, so the two gates disagree
about who an operator is. The field starts at `UserSet.All` (96) and only the
`allowed_script_creators` ini key (175-176) moves it, so the defect is dormant on
a stock region and live on any region that sets the key to `Administrators` or
`gods` — and on that region it refuses **every** agent creating an LSL item in an
object's inventory, administrators included, while the same region admits those
same administrators to create an LSL item in their own. The object gate is the
stricter of the two, which is the opposite of what the key's name promises: an
operator who narrows script creation to administrators narrows it to nobody.

The clause also ignores the invType the object gate was handed for the LSL case
and nothing else — `invType` decides no other arm — so the whole of the
method's item-type sensitivity is this one comparison.

## Impact

- An administrator cannot put a new script into an object's Contents on a region
  that sets `allowed_script_creators`, and the refusal is silent: `RezNewScript`
  returns null and the viewer sees no error, only a script that never appears.
- The two inventory-creation gates give opposite answers for one agent, so a
  region's behaviour depends on which door the viewer used.
- `m_bypassPermissions` (2448) answers first, so the defect hides entirely on a
  region running with bypass on, which is how it survives to a production grid.

## Ferroan's approach

Ferroan does not port the clause, and Q897 (P5.103a) records why in
`crates/ferroan-scene/src/object_permissions.rs`, beside
`ActionPermissions::can_create_object_inventory`: `allowed_script_creators` is
read nowhere in the workspace, so the field cannot move off its `UserSet.All`
initializer and the clause is unreachable. Half-applying it would refuse an
agent the pin admits, which is worse than the pin's own defect, and
`docs/found/Q846.md` gives the same reading for this key. The ported method
therefore takes no item type: `invType` decides nothing the gate can decide, and
an argument it ignored would promise a decision it does not make. A row that
reads the key adds the field, the clause and the argument together, and should
carry the sibling's `!IsAdministrator` — or fix both gates at once, as a
documented behaviour change.

## Upstream fix

Add `&& !IsAdministrator(userID)` to 2465, as 2484 has, so the two gates agree
about an operator. The two-clause form of the object gate could then be folded
into the sibling's shape, since neither gate reads anything the other does not.