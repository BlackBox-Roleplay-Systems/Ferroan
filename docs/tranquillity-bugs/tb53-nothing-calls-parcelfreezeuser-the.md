# TB53

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB53 | 22 Nov 2026, manager's C# fix work (#488) | `Source/OpenSim.Region.CoreModules/Avatar/Chat/ChatModule.cs` `ParcelFreezeUser` (line 463) (`1d7abb8337`) | Nothing calls `ParcelFreezeUser`: the land module handles freezes on its own, so the chat module's freeze list is never filled and a frozen avatar can still chat. The method has no permission check, and unfreezing an avatar that is not frozen throws | [#529](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/529), merged on `develop` (Pin10 `7dbaf74dd6`; carried on `dev-build` since Pin8) | `c401bceecd` (Pin8, `dev-build`) | No fixture. Parcel freeze is not ported; the fix refuses chat while `AllowMovement` is false, and Ferroan will follow it when it ports freeze |
