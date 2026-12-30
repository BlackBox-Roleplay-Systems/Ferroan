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

Q897 (P5.103a) ports the clause and reproduces the defect rather than repairing
it. `crates/ferroan-scene/src/object_permissions.rs` carries
`ActionPermissions::can_create_object_inventory`, which takes the inventory type
and a `script_creators_admins_only` flag and refuses LSL creation under the
Administrators setting with no `IsAdministrator` test beside it, as 2465 has
none. `crates/ferroan-region/src/config.rs` reads the key that moves the field —
`allowed_script_creators`, from both ini sections the pin reads (`Startup` and
`Permissions`) with `gods` folded in — and `crates/ferroan-scene/src/frame/scene_rez_new_script.rs`
carries the flag from the stored scene to the gate at the call site 2680 becomes.
The pin's bypass order is preserved ahead of it: `PermissionMode::Bypass`
returns `bypass_value` before the presence test 2450, and `NoModule` returns
true, as 2448 does.

The recommendation below is deliberately **not** followed. AGENTS.md section 1
makes a behaviour change its own documented decision and not something a
porting row takes in passing, and an operator who set the key to narrow script
creation would see their Contents tab start admitting an agent the reference
region refuses — a divergence from the pin in the direction nobody asked for.
`docs/found/Q846.md` gives the same reading for this key. The disagreement is
also the recorded evidence rather than an argument about it:
`fixtures/permissions/script-creators.json`, written by `cargo xtask permissions
generate` from the pin's own module, holds `gods-estate-owner-admin`,
`administrators-estate-owner-admin` and `numeric-one-estate-owner-admin`, each of
which puts an agent `IsAdministrator` (622-623) answers true for on a region
with bypass off and records `lsl_owner` **false** beside `user_inventory_owner`
**true** — the two doors, one agent, opposite answers, at the pin. A Rust gate
that carried the sibling's exemption would disagree with all three rows.

An earlier revision of this file said Ferroan did not port the clause, because
`allowed_script_creators` was read nowhere in the workspace and the field could
therefore not move off its `UserSet.All` initializer. Q897 reads the key, so
that reasoning no longer describes the tree; the conclusion it reached — that
the row should not repair the defect on the way past — is the one the row acted
on.

## Upstream fix

Add `&& !IsAdministrator(userID)` to 2465, as 2484 has, so the two gates agree
about an operator. The two-clause form of the object gate could then be folded
into the sibling's shape, since neither gate reads anything the other does not.