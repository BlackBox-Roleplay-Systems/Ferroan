# Owner lookups

`cargo xtask live owner-lookups` proves the region's account, group and alias lookups against the pinned Robust services. The response bodies stay in the scratch run. They are not republished.

The account phase copies `fixtures/db/sqlite/UserAccount.db`, creates one principal through `createuser`, and posts `METHOD=getaccount`. The known id is present for the zero scope and for another scope, because `GetUserAccount` falls back to the zero-scope account. An unknown id is `result` `null`. The zero agent sends no request.

The groups phase copies `fixtures/db/sqlite/os_groups_Store.db`, applies [the group-memberships seed](../group-memberships/seed.sql), and posts `METHOD=GETGROUP` with `RequestingAgentID` zero. East and West are records. A missing id is `RESULT` `NULL`. The zero id sends no request. The Local connector reads that same file through the in-process Groups V2 service (Q747), whose grid-user pool opens on it as well: the pinned Robust's startup migrates `GridUserStore` there the same way, and it has served its `GETGROUP` before the local read, so the second pool finds its table. A config with no groups module reports no group.

The alias phase starts MySQL, applies the pin's `UserAlias.migrations`, inserts one alias, and posts `METHOD=getuserforalias`. The known alias returns its user. An unknown alias is `result` `null`. The connector is on only when `[Modules] UserAliasServices` is `RemoteUserAliasServicesConnector`.

Run `cargo xtask live build` and `cargo xtask live owner-lookups` under the shared live lock with a free port base and `UseSharedCompilation=false`.
