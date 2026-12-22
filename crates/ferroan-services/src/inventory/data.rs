// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The one interface over the two inventory stores.
//!
//! [`IXInventoryData`](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/blob/7dbaf74dd6d4c520d31875b7e37a31fade29323a/Source/OpenSim.Data/IXInventoryData.cs)
//! (77–136) declares thirteen operations, and the pin loads one of three
//! plugins that implement it — `SQLiteXInventoryData`, `MySQLXInventoryData`
//! and `PGSQLXInventoryData` — through `LoadPlugin<IXInventoryData>`
//! (`XInventoryService.cs` 101). Ferroan holds the same two implementations of
//! the same thirteen operations as two concrete types, [`InventoryStore`] for
//! SQLite and MySQL (`store.rs`) and [`PostgresInventoryStore`] for PostgreSQL
//! (`pgsql.rs`), because their statements, their bounds' measurements and their
//! refusals differ backend by backend as the record at `docs/found/Q28b.md` and
//! `docs/found/Q28c.md` lists. This trait is what lets
//! [`InventoryService`](super::service::InventoryService) hold either: the
//! service is written against the interface the pin's service is written
//! against, and [`super::open`] picks the implementation from the configured
//! `StorageProvider` the way the pin's plugin loader does.
//!
//! The name is the pin's interface minus its `I`, following the crate's
//! `GridData` and `RegionStore` traits; `InventoryStore` is the concrete
//! SQLite and MySQL type's own name and stays it, so the trait cannot take it.
//!
//! Every method delegates to the concrete type's inherent method of the same
//! name, written out in full (`InventoryStore::get_folders`) so the delegation
//! cannot resolve back to the trait method. The inherent methods stay
//! inherent: the store tests in `tests.rs`, `mysql_tests.rs` and
//! `inventory_fuzz.rs` call them directly, and they are what the three
//! cross-reads compare against the pinned plugin.
//!
//! `pool_occupancy` and `closer` are not part of `IXInventoryData`. The
//! connector reports the pool's occupancy and closes it after the service has
//! moved into its router (`http.rs` 162 and 168, `docs/TESTING.md`), and both
//! reads come off the pool either store holds, so they belong on the interface
//! the HTTP layer reaches through.

use std::future::Future;
use std::pin::Pin;

use uuid::Uuid;

use super::model::{Folder, Item};
use super::pgsql::PostgresInventoryStore;
use super::store::{InventoryStore, StoreError};

/// One store operation's future, boxed so [`InventoryData`] is object safe.
///
/// The crate has no `async-trait` dependency and every store trait here uses
/// this shape — `regions::RegionFuture`, `presence::PresenceFuture` — so the
/// inventory one matches them.
pub type InventoryFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, StoreError>> + Send + 'a>>;

/// The thirteen `IXInventoryData` operations, over whichever backend's
/// `inventoryfolders` and `inventoryitems` tables the store serves.
///
/// The line numbers are `IXInventoryData.cs` at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Each implementation's own doc
/// carries that backend's divergences from the pin and from the other backend;
/// this trait states none, because a difference between two implementations is
/// the reason the two exist and not a property of the interface.
pub trait InventoryData: Send + Sync {
    /// `GetFolder(field, val)` (79): the folders whose `field` is `val`.
    fn get_folder<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, Vec<Folder>>;

    /// `GetFolders(fields, vals)` (80): the folders matching every term.
    fn get_folders<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, Vec<Folder>>;

    /// `GetItems(fields, vals)` (81): the items matching every term.
    fn get_items<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, Vec<Item>>;

    /// `StoreFolder(folder)` (83): `Ok(true)` when the row is stored.
    fn store_folder<'a>(&'a self, folder: &'a Folder) -> InventoryFuture<'a, bool>;

    /// `StoreItem(item)` (84): `Ok(true)` when the row is stored.
    fn store_item<'a>(&'a self, item: &'a Item) -> InventoryFuture<'a, bool>;

    /// `DeleteFolders(field, val)` (92): the folders matching one term.
    fn delete_folder<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, bool>;

    /// `DeleteFolders(fields, vals)` (100): the folders matching every term.
    fn delete_folders<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, bool>;

    /// `DeleteItems(field, val)` (108): the items matching one term.
    fn delete_item<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, bool>;

    /// `DeleteItems(fields, vals)` (116): the items matching every term.
    fn delete_items<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, bool>;

    /// `MoveItem(id, newParentFolderID)` (124).
    fn move_item<'a>(&'a self, id: &'a str, new_parent: &'a str) -> InventoryFuture<'a, bool>;

    /// `MoveFolder(id, newParentFolderID)` (132).
    fn move_folder<'a>(&'a self, id: &'a str, new_parent: &'a str) -> InventoryFuture<'a, bool>;

    /// `GetActiveGestures(principalID)` (134): the principal's gesture items
    /// flagged active.
    fn get_active_gestures(&self, principal_id: Uuid) -> InventoryFuture<'_, Vec<Item>>;

    /// `GetAssetPermissions(principalID, assetID)` (135): the OR of the
    /// principal's `inventoryCurrentPermissions` over the items with that asset,
    /// and zero when it has none.
    fn get_asset_permissions(&self, principal_id: Uuid, asset_id: Uuid)
    -> InventoryFuture<'_, i32>;

    /// The pool's occupancy, `(idle, max)` — the readout the connector reports.
    fn pool_occupancy(&self) -> (u32, u32);

    /// A handle that closes the store's pool after the service has moved into
    /// its router.
    fn closer(&self) -> ferroan_db::PoolCloser;
}

impl InventoryData for InventoryStore {
    fn get_folder<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, Vec<Folder>> {
        Box::pin(async move { InventoryStore::get_folder(self, field, val).await })
    }

    fn get_folders<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, Vec<Folder>> {
        Box::pin(async move { InventoryStore::get_folders(self, fields, vals).await })
    }

    fn get_items<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, Vec<Item>> {
        Box::pin(async move { InventoryStore::get_items(self, fields, vals).await })
    }

    fn store_folder<'a>(&'a self, folder: &'a Folder) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::store_folder(self, folder).await })
    }

    fn store_item<'a>(&'a self, item: &'a Item) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::store_item(self, item).await })
    }

    fn delete_folder<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::delete_folder(self, field, val).await })
    }

    fn delete_folders<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::delete_folders(self, fields, vals).await })
    }

    fn delete_item<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::delete_item(self, field, val).await })
    }

    fn delete_items<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::delete_items(self, fields, vals).await })
    }

    fn move_item<'a>(&'a self, id: &'a str, new_parent: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::move_item(self, id, new_parent).await })
    }

    fn move_folder<'a>(&'a self, id: &'a str, new_parent: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { InventoryStore::move_folder(self, id, new_parent).await })
    }

    fn get_active_gestures(&self, principal_id: Uuid) -> InventoryFuture<'_, Vec<Item>> {
        Box::pin(async move { InventoryStore::get_active_gestures(self, principal_id).await })
    }

    fn get_asset_permissions(
        &self,
        principal_id: Uuid,
        asset_id: Uuid,
    ) -> InventoryFuture<'_, i32> {
        Box::pin(async move {
            InventoryStore::get_asset_permissions(self, principal_id, asset_id).await
        })
    }

    fn pool_occupancy(&self) -> (u32, u32) {
        InventoryStore::pool_occupancy(self)
    }

    fn closer(&self) -> ferroan_db::PoolCloser {
        InventoryStore::closer(self)
    }
}

impl InventoryData for PostgresInventoryStore {
    fn get_folder<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, Vec<Folder>> {
        Box::pin(async move { PostgresInventoryStore::get_folder(self, field, val).await })
    }

    fn get_folders<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, Vec<Folder>> {
        Box::pin(async move { PostgresInventoryStore::get_folders(self, fields, vals).await })
    }

    fn get_items<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, Vec<Item>> {
        Box::pin(async move { PostgresInventoryStore::get_items(self, fields, vals).await })
    }

    fn store_folder<'a>(&'a self, folder: &'a Folder) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::store_folder(self, folder).await })
    }

    fn store_item<'a>(&'a self, item: &'a Item) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::store_item(self, item).await })
    }

    fn delete_folder<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::delete_folder(self, field, val).await })
    }

    fn delete_folders<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::delete_folders(self, fields, vals).await })
    }

    fn delete_item<'a>(&'a self, field: &'a str, val: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::delete_item(self, field, val).await })
    }

    fn delete_items<'a>(
        &'a self,
        fields: &'a [&'a str],
        vals: &'a [&'a str],
    ) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::delete_items(self, fields, vals).await })
    }

    fn move_item<'a>(&'a self, id: &'a str, new_parent: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::move_item(self, id, new_parent).await })
    }

    fn move_folder<'a>(&'a self, id: &'a str, new_parent: &'a str) -> InventoryFuture<'a, bool> {
        Box::pin(async move { PostgresInventoryStore::move_folder(self, id, new_parent).await })
    }

    fn get_active_gestures(&self, principal_id: Uuid) -> InventoryFuture<'_, Vec<Item>> {
        Box::pin(
            async move { PostgresInventoryStore::get_active_gestures(self, principal_id).await },
        )
    }

    fn get_asset_permissions(
        &self,
        principal_id: Uuid,
        asset_id: Uuid,
    ) -> InventoryFuture<'_, i32> {
        Box::pin(async move {
            PostgresInventoryStore::get_asset_permissions(self, principal_id, asset_id).await
        })
    }

    fn pool_occupancy(&self) -> (u32, u32) {
        PostgresInventoryStore::pool_occupancy(self)
    }

    fn closer(&self) -> ferroan_db::PoolCloser {
        PostgresInventoryStore::closer(self)
    }
}
