# InventoryTransferModule.RegionLoaded reads m_Scenelist[0] of a list AddRegion never filled

## Location

`Source/OpenSim.Region.CoreModules/Avatar/Inventory/Transfer/InventoryTransferModule.cs` 81-96 at Pin10 `7dbaf74dd6`, with the loader that reaches it at `Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs` 337-340 and 486-489.

## The bug

`AddRegion` 68-79 is the only writer of `m_Scenelist` — `Add` at 73, the `Clear` at 91 commented out — and it returns at 70-71 when the module is off. `RegionLoaded` has no such guard:

```csharp
public void AddRegion(Scene scene)
{
    if (!m_Enabled)
        return;

    m_Scenelist.Add(scene);
    ...
}

public void RegionLoaded(Scene scene)
{
    if (m_TransferModule == null)
    {
        m_TransferModule = m_Scenelist[0].RequestModuleInterface<IMessageTransferModule>();
```

`m_Enabled` starts true at 48 and is set false at 62 when `[Messaging] InventoryTransferModule` names a handler other than `InventoryTransferModule`, so the configuration the module documents as its own off switch is the configuration that empties the list. `RegionModulesControllerPlugin` calls `AddRegion` at 337 and `RegionLoaded` at 488 for every shared module with no enabled check of its own, because `m_Enabled` is private to the module and invisible to the loader; `InventoryTransferModule.ReplaceableInterface` is null at 118-121, so the module takes the 337 path and not the deferred loop's at 435. The result is `ArgumentOutOfRangeException` at 85 inside the region's module load.

`LureModule` is the same shape over the same event and has the guard: `RegionLoaded` 74-95 returns at 76-77 on `!m_Enabled` before it touches `m_scenes`. That is what makes 81-96's missing guard a slip rather than a deliberate difference.

## Impact

- A region configured with `[Messaging] InventoryTransferModule = <another handler>` throws during module load instead of running with inventory transfers off.
- The throw happens before `m_TransferModule` is assigned, so nothing later in the load can report which module caused it.
- Every other module on this event guards its own `RegionLoaded`, so the omission is not a convention the reader can rely on.

## How it was seen

Read while comparing the pin's subscribers of `OnIncomingInstantMessage` for Q907, which ports the inventory arm's four answer dialogs and needs the module's enablement folded the same way in both directions. `crates/ferroan-region/src/config.rs` reads `[Messaging] InventoryTransferModule` and defaults the arm on when the section is absent, because `Initialise` 52-66 leaves `m_Enabled` true in that case.

## Ferroan's approach

Ferroan does not carry the throw. `config.rs` folds the gate with the module's own `enabled` flag and the arm subscribes only when the fold says so, so a region that names another handler has no inventory subscription at all rather than one that refuses to load. The handler asks for a frame and holds none when the scene has not loaded, and answers `Outcome::Undelivered` on that branch instead of indexing a list (`crates/ferroan-region/src/grid_arms.rs`).

## Upstream fix

Copy `LureModule.RegionLoaded` 76-77: return at the top of 81-96 when `!m_Enabled`. One line, and it makes the module's documented off switch do what the comment at 56 says it does.
