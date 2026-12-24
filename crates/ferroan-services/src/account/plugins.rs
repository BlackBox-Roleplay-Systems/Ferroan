// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The two optional plugins `UserAccountService`'s constructor loads.
//!
//! The pin reads `InventoryService` and `AvatarService` out of
//! `[UserAccountService]` and hands each to `LoadPlugin<T>`
//! (`UserAccountService.cs` 76-82), so the account service holds an
//! `IInventoryService` and an `IAvatarService` and never a concrete store.
//! Ferroan serves both services in this process, so the seam is a trait rather
//! than a DLL: `ferroan-robust` opens the inventory and avatar services once and
//! passes the same handles in, which is what keeps a store from being opened
//! twice. The traits are also the seam the recording's two unguarded shapes need
//! — an inventory service whose `CreateUserInventory` answers false, and one
//! whose call raises — because a real `InventoryService` answers false only when
//! the principal already has a root folder, and then the folders are there.
//!
//! Every method names the pin's own one: `CreateUserInventory`
//! (`XInventoryService.cs` 121), `GetFolderForType` (393), `GetRootFolder` (369),
//! `GetItem` (755), `AddFolder` (508), `AddItem` (646), and the avatar service's
//! `GetAppearance` / `SetAppearance` (`AvatarService.cs` 56 and 62). The line
//! numbers are Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use uuid::Uuid;

use super::store::StoreError;
use crate::avatar::{AppearanceItem, AvatarAppearance, AvatarService};
use crate::inventory::{FolderBase, FolderView, InventoryService, ItemBase, ItemView};

/// One plugin call. The pin's calls are synchronous and raise; the boxed future
/// is how this crate's other service seams (`InventoryFuture` in
/// `inventory/data.rs`) answer, and `Send` keeps the handle usable from the
/// serving task.
pub type PluginFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, StoreError>> + Send + 'a>>;

/// `IInventoryService` as `UserAccountService.cs` uses it: the one call
/// `CreateUser` makes at 829, and the four the two appearance routines make.
pub trait UserInventory: Send + Sync {
    /// `CreateUserInventory` (121), which takes the per-principal stripe lock at
    /// 123-124 and delegates to `CreateUserInventoryLocked` (146): true only when
    /// that call created the root folder, so a principal that already has one
    /// answers false and gains no row (`result` is false at 152 and true at 159).
    fn create_user_inventory<'a>(&'a self, principal: Uuid) -> PluginFuture<'a, bool>;

    /// `GetFolderForType` (393): the principal's root folder for
    /// `FolderType.Root`, and the first folder of `kind` under the root
    /// otherwise. Null when the principal has no root folder, which is the null
    /// `CreateDefaultAppearanceEntries` dereferences at 870.
    fn get_folder_for_type<'a>(
        &'a self,
        principal: Uuid,
        kind: i32,
    ) -> PluginFuture<'a, Option<FolderView>>;

    /// `GetRootFolder` (369): the `My Inventory` folder, or the first
    /// root-level folder, or null.
    fn get_root_folder<'a>(&'a self, principal: Uuid) -> PluginFuture<'a, Option<FolderView>>;

    /// `GetItem` (755): the item with that `inventoryID`, or null.
    fn get_item<'a>(&'a self, user: Uuid, item: Uuid) -> PluginFuture<'a, Option<ItemView>>;

    /// `AddFolder` (508).
    fn add_folder<'a>(&'a self, folder: &'a FolderBase) -> PluginFuture<'a, bool>;

    /// `AddItem` (645): the store's `StoreItem`, with no existence or folder
    /// check.
    fn add_item<'a>(&'a self, item: &'a ItemBase) -> PluginFuture<'a, bool>;
}

impl UserInventory for InventoryService {
    fn create_user_inventory<'a>(&'a self, principal: Uuid) -> PluginFuture<'a, bool> {
        Box::pin(async move {
            self.create_user_inventory(principal)
                .await
                .map_err(StoreError::Inventory)
        })
    }

    fn get_folder_for_type<'a>(
        &'a self,
        principal: Uuid,
        kind: i32,
    ) -> PluginFuture<'a, Option<FolderView>> {
        Box::pin(async move {
            self.get_folder_for_type(principal, kind)
                .await
                .map_err(StoreError::Inventory)
        })
    }

    fn get_root_folder<'a>(&'a self, principal: Uuid) -> PluginFuture<'a, Option<FolderView>> {
        Box::pin(async move {
            self.get_root_folder(principal)
                .await
                .map_err(StoreError::Inventory)
        })
    }

    fn get_item<'a>(&'a self, user: Uuid, item: Uuid) -> PluginFuture<'a, Option<ItemView>> {
        Box::pin(async move {
            self.get_item(user, item)
                .await
                .map_err(StoreError::Inventory)
        })
    }

    fn add_folder<'a>(&'a self, folder: &'a FolderBase) -> PluginFuture<'a, bool> {
        Box::pin(async move { self.add_folder(folder).await.map_err(StoreError::Inventory) })
    }

    fn add_item<'a>(&'a self, item: &'a ItemBase) -> PluginFuture<'a, bool> {
        Box::pin(async move { self.add_item(item).await.map_err(StoreError::Inventory) })
    }
}

/// `IAvatarService` as `UserAccountService.cs` uses it: the one call
/// `CreateDefaultAppearanceEntries` makes at 981 and the two
/// `EstablishAppearance` makes at 1010 and 1023.
pub trait UserAvatar: Send + Sync {
    /// `GetAppearance` (`AvatarService.cs` 56): `GetAvatar` then
    /// `ToAvatarAppearance`. `GetAvatar` (68-89) never answers null, but
    /// `ToAvatarAppearance` can: its catch (`IAvatarService.cs` 452-456)
    /// answers null when a stored row fails to parse, which is the null
    /// `EstablishAppearance` tests at 1010-1016 and answers with the default
    /// entries. A model whose rows are simply absent is the other path —
    /// `Data.Count == 0` at 278-279 answers the six defaults — and this method
    /// answers `None` for the parse failure alone.
    fn get_appearance<'a>(&'a self, id: Uuid) -> PluginFuture<'a, Option<AvatarAppearance>>;

    /// `SetAppearance` (`AvatarService.cs` 62): replaces the principal's rows.
    fn set_appearance<'a>(
        &'a self,
        id: Uuid,
        appearance: &'a AvatarAppearance,
    ) -> PluginFuture<'a, bool>;
}

impl UserAvatar for AvatarService {
    fn get_appearance<'a>(&'a self, id: Uuid) -> PluginFuture<'a, Option<AvatarAppearance>> {
        Box::pin(async move { self.get_appearance(id).await.map_err(StoreError::Avatar) })
    }

    fn set_appearance<'a>(
        &'a self,
        id: Uuid,
        appearance: &'a AvatarAppearance,
    ) -> PluginFuture<'a, bool> {
        Box::pin(async move {
            self.set_appearance(id, appearance)
                .await
                .map_err(StoreError::Avatar)
        })
    }
}

/// The two handles and the flag the ini's third key sets, as
/// `ferroan-robust` hands them to the account service. Every field is `Option`
/// or a plain flag because each of the three the pin reads can be absent:
/// `LoadPlugin` leaves the field null when the ini names no DLL (76-82), and
/// `GetBoolean("CreateDefaultAvatarEntries", false)` defaults to false (84).
#[derive(Clone, Default)]
pub struct AccountPlugins {
    /// `m_InventoryService` (54), loaded at 76-78.
    pub inventory: Option<Arc<dyn UserInventory>>,
    /// `m_AvatarService` (55), loaded at 80-82.
    pub avatar: Option<Arc<dyn UserAvatar>>,
    /// `m_CreateDefaultAvatarEntries` (49), read at 84.
    pub create_default_avatar_entries: bool,
}

impl std::fmt::Debug for AccountPlugins {
    /// The two handles are trait objects, so neither can be printed; what a
    /// readout needs is which of the three the ini asked for.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountPlugins")
            .field("inventory", &self.inventory.is_some())
            .field("avatar", &self.avatar.is_some())
            .field(
                "create_default_avatar_entries",
                &self.create_default_avatar_entries,
            )
            .finish()
    }
}

impl AccountPlugins {
    /// No plugins at all: the shape this service had before Q813b, and the one
    /// the recording's `no-inventory-service` case builds.
    pub fn none() -> Self {
        Self::default()
    }

    /// The two in-process handles over the same stores `ferroan-robust` already
    /// opened for the two HTTP services.
    pub fn in_process(
        inventory: Option<Arc<InventoryService>>,
        avatar: Option<Arc<AvatarService>>,
        create_default_avatar_entries: bool,
    ) -> Self {
        Self {
            inventory: inventory.map(|service| service as Arc<dyn UserInventory>),
            avatar: avatar.map(|service| service as Arc<dyn UserAvatar>),
            create_default_avatar_entries,
        }
    }

    /// `AvatarAppearance()`'s layers with the six default wearables replaced one
    /// slot at a time, the way `CreateDefaultAppearanceEntries` does at 974-979
    /// with `ap.SetWearable(i, wearables[i])`. `SetWearable` clears the layer and
    /// adds the source's items (`AvatarAppearance.cs` 516-531), so the defaults a
    /// fresh appearance carries are gone rather than joined; the six slots are
    /// `AvatarWearable`'s BODY, SKIN, HAIR, EYES, SHIRT and PANTS
    /// (`AvatarWearable.cs` 50-55), which is the order
    /// [`crate::avatar::DEFAULT_ITEMS`] is stored in, so `wearables`
    /// is indexed by slot and the pin's out-of-order assignments at 967-972
    /// (EYES, BODY, SKIN, HAIR, SHIRT, PANTS) need no reordering here.
    pub(crate) fn appearance_with(wearables: [AppearanceItem; 6]) -> AvatarAppearance {
        let mut appearance = AvatarAppearance::default();
        for (slot, item) in wearables.iter().enumerate() {
            appearance.wearables[slot].replace_all(std::slice::from_ref(item));
        }
        appearance
    }
}
