// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `UserAccountService`, with the two optional plugins it loads for the
//! inventory and appearance work.
//!
//! `CreateUser` (767-854) trims the names, rejects a duplicate at scope zero,
//! and stores scope zero even when the caller passed another scope. It then
//! reaches the authentication, home-region, inventory and appearance blocks,
//! each of which runs only when the pin's own null test passes: this build
//! loads no authentication, grid or grid-user plugin, so the password is not
//! stored and the home-region warning at 824 is the one every recorded case
//! takes. The inventory and avatar plugins are the two the recording exercises,
//! and [`super::plugins`] is the seam they come through.
//!
//! The pin raises where it does not test, and the three shapes it raises in are
//! the ones this file answers with an error rather than a panic: an inventory
//! plugin that raises, the null `GetFolderForType` answer the appearance routine
//! dereferences at 870, 878, 936 and 952, and the null avatar plugin
//! `EstablishAppearance` calls at 1010. In all three the account row stored at
//! 791 stays, which is what the pin leaves behind and what Q813b must not leave
//! less of.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_types::{PERM_ALL, PERM_COPY};
use uuid::Uuid;

use super::model::{Account, ZERO_ID};
use super::plugins::{AccountPlugins, UserInventory};
use super::store::{AccountStore, StoreError};
use crate::avatar::{AppearanceItem, AvatarAppearance, DEFAULT_ITEMS, WearableLayers};
use crate::inventory::{
    ASSET_TYPE_BODY_PART, ASSET_TYPE_CLOTHING, ASSET_TYPE_LINK, FOLDER_TYPE_BODY_PART,
    FOLDER_TYPE_CLOTHING, FOLDER_TYPE_CURRENT_OUTFIT, FolderView, INV_TYPE_WEARABLE, ItemBase,
    ItemView,
};

pub trait Clock: Send + Sync {
    fn unix_time(&self) -> i32;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn unix_time(&self) -> i32 {
        let Ok(elapsed) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return 0;
        };
        i32::try_from(elapsed.as_secs()).unwrap_or(i32::MAX)
    }
}

/// A clock tests use so `Created` is not "now".
pub struct FixedClock {
    pub unix_time: i32,
}

impl Clock for FixedClock {
    fn unix_time(&self) -> i32 {
        self.unix_time
    }
}

pub struct NewAccount {
    pub principal_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub password: String,
    pub email: String,
    pub model: String,
}

pub struct AccountService {
    store: AccountStore,
    clock: Arc<dyn Clock>,
    plugins: AccountPlugins,
}

impl AccountService {
    pub fn pool_occupancy(&self) -> (u32, u32) {
        self.store.pool_occupancy()
    }

    /// The store the service reads and writes, the same accessor
    /// [`crate::inventory::InventoryService::store`] gives that service and
    /// what `AccountHttp::closer` reaches the pool through.
    pub(crate) fn store(&self) -> &AccountStore {
        &self.store
    }

    /// `UserAccountService(IConfigSource)` (57-84) less the three plugins this
    /// build does not load. `plugins` is the pair `LoadPlugin` would have
    /// filled and the `CreateDefaultAvatarEntries` read at 84; it is a
    /// parameter rather than a field with a default so that a caller cannot
    /// build a service that silently serves neither, which is the shape the
    /// recording's `no-inventory-service` and `no-avatar-service` cases need to
    /// be able to state.
    pub async fn open(
        store: AccountStore,
        clock: Arc<dyn Clock>,
        plugins: AccountPlugins,
    ) -> Result<Self, StoreError> {
        let service = Self {
            store,
            clock,
            plugins,
        };
        service.store.ensure_god(service.clock.unix_time()).await?;
        Ok(service)
    }

    pub async fn get_by_name(
        &self,
        scope_id: Uuid,
        first_name: &str,
        last_name: &str,
    ) -> Result<Option<Account>, StoreError> {
        let rows = if scope_id.is_nil() {
            self.store
                .get_where(&[("FirstName", first_name), ("LastName", last_name)])
                .await?
        } else {
            let scope = scope_id.to_string();
            let scoped = self
                .store
                .get_where(&[
                    ("ScopeID", scope.as_str()),
                    ("FirstName", first_name),
                    ("LastName", last_name),
                ])
                .await?;
            if !scoped.is_empty() {
                scoped
            } else {
                self.store
                    .get_where(&[
                        ("ScopeID", ZERO_ID),
                        ("FirstName", first_name),
                        ("LastName", last_name),
                    ])
                    .await?
            }
        };
        Ok(rows.into_iter().next())
    }

    pub async fn get_by_email(
        &self,
        scope_id: Uuid,
        email: &str,
    ) -> Result<Option<Account>, StoreError> {
        let rows = if scope_id.is_nil() {
            self.store.get_where(&[("Email", email)]).await?
        } else {
            let scope = scope_id.to_string();
            let scoped = self
                .store
                .get_where(&[("ScopeID", scope.as_str()), ("Email", email)])
                .await?;
            if !scoped.is_empty() {
                scoped
            } else {
                self.store
                    .get_where(&[("ScopeID", ZERO_ID), ("Email", email)])
                    .await?
            }
        };
        Ok(rows.into_iter().next())
    }

    pub async fn get_by_principal(
        &self,
        scope_id: Uuid,
        principal_id: Uuid,
    ) -> Result<Option<Account>, StoreError> {
        let principal = principal_id.to_string();
        let rows = if scope_id.is_nil() {
            self.store
                .get_where(&[("PrincipalID", principal.as_str())])
                .await?
        } else {
            let scope = scope_id.to_string();
            let scoped = self
                .store
                .get_where(&[
                    ("ScopeID", scope.as_str()),
                    ("PrincipalID", principal.as_str()),
                ])
                .await?;
            if !scoped.is_empty() {
                scoped
            } else {
                self.store
                    .get_where(&[("ScopeID", ZERO_ID), ("PrincipalID", principal.as_str())])
                    .await?
            }
        };
        Ok(rows.into_iter().next())
    }

    pub async fn search(&self, scope_id: Uuid, query: &str) -> Result<Vec<Account>, StoreError> {
        self.store.search(scope_id, query).await
    }

    /// SQLite `GetUsersWhere` for an id list (TB12).
    pub async fn get_many(&self, scope_id: Uuid, ids: &[Uuid]) -> Result<Vec<Account>, StoreError> {
        self.store.get_by_ids(scope_id, ids).await
    }

    pub async fn store_user(&self, account: &Account) -> Result<bool, StoreError> {
        self.store.store_account(account).await
    }

    pub async fn set_display_name(
        &self,
        principal_id: Uuid,
        display_name: &str,
    ) -> Result<bool, StoreError> {
        let Some(mut account) = self.get_by_principal(Uuid::nil(), principal_id).await? else {
            return Ok(false);
        };
        account.display_name = Some(display_name.to_string());
        account.name_changed = self.name_changed_now();
        self.store_user(&account).await
    }

    /// Returns the in-memory account, not a row read back after the insert.
    ///
    /// `scope_id` is accepted and ignored. The stored scope is zero.
    ///
    /// `CreateUser` (767-854). The pin's seventh parameter,
    /// `homeRegionIfNoDefault`, has no counterpart here: the home block reads
    /// it only inside `if (m_GridService != null)` (806-820), and this build
    /// loads no grid plugin, so the `else` arm at 821-825 is the one every
    /// call takes. An error from the inventory or appearance block is the pin's
    /// exception escaping: the account row stored at 791 stays either way, and
    /// `Ok(None)` is the pin's `return null` at 777 and 794.
    pub async fn create_user(
        &self,
        scope_id: Uuid,
        new_account: NewAccount,
    ) -> Result<Option<Account>, StoreError> {
        let _ = scope_id;
        let NewAccount {
            principal_id,
            first_name,
            last_name,
            password: _,
            email,
            model,
        } = new_account;
        let first_name = first_name.trim().to_string();
        let last_name = last_name.trim().to_string();
        if self
            .get_by_name(Uuid::nil(), &first_name, &last_name)
            .await?
            .is_some()
        {
            tracing::error!(
                "[USER ACCOUNT SERVICE]: A user with the name {first_name} {last_name} already \
                 exists!"
            );
            return Ok(None);
        }
        let account = Account {
            first_name,
            last_name,
            email,
            principal_id,
            scope_id: Uuid::nil(),
            user_level: 0,
            user_flags: 0,
            user_title: None,
            user_country: None,
            local_to_grid: true,
            service_urls: vec![
                ("HomeURI".to_string(), String::new()),
                ("InventoryServerURI".to_string(), String::new()),
                ("AssetServerURI".to_string(), String::new()),
            ],
            created: self.clock.unix_time(),
            display_name: None,
            name_changed: 0,
        };
        if !self.store_user(&account).await? {
            tracing::error!(
                "[USER ACCOUNT SERVICE]: Account creation failed for account {} {}",
                account.first_name,
                account.last_name
            );
            return Ok(None);
        }
        // 797-803, the authentication block. `m_AuthenticationService` is null
        // in this build, so neither `SetPassword` nor its warning runs and the
        // password the caller supplied is dropped here.
        tracing::warn!(
            "[USER ACCOUNT SERVICE]: Unable to retrieve default home region for account {} {}",
            account.first_name,
            account.last_name
        );
        // 827 is the pin's only null test on `m_InventoryService`. Both
        // appearance routines dereference it with no test of their own — 860, 928
        // and 1048 are `GetFolderForType` calls, not checks — because `CreateUser`
        // reaches them only from inside this block. Handing the handle to the two
        // routines as a parameter makes that structural fact a type fact, so
        // neither can be called without one and no variant is invented for a null
        // the pin cannot reach.
        if let Some(inventory) = self.plugins.inventory.as_deref() {
            let success = inventory
                .create_user_inventory(account.principal_id)
                .await?;
            if !success {
                tracing::warn!(
                    "[USER ACCOUNT SERVICE]: Unable to create inventory for account {} {}",
                    account.first_name,
                    account.last_name
                );
            } else {
                tracing::debug!(
                    "[USER ACCOUNT SERVICE]: Created user inventory for {} {}",
                    account.first_name,
                    account.last_name
                );
            }
            // The appearance block sits outside the success test (830-839), so a
            // principal whose inventory already existed still gets the six
            // items and the appearance.
            if self.plugins.create_default_avatar_entries {
                if model.is_empty() {
                    self.create_default_appearance_entries(account.principal_id, inventory)
                        .await?;
                } else {
                    self.establish_appearance(account.principal_id, &model, inventory)
                        .await?;
                }
            }
        }
        tracing::info!(
            "[USER ACCOUNT SERVICE]: Account {} {} {} created successfully",
            account.first_name,
            account.last_name,
            account.principal_id
        );
        Ok(Some(account))
    }

    /// `CreateDefaultAppearanceEntries` (856-983): the six wearable items and
    /// their six Current Outfit links, then the appearance itself when an avatar
    /// plugin is loaded.
    ///
    /// The two folder lookups at 860 and 862 both run before the first
    /// dereference, so a principal with no root folder answers the two
    /// `[XINVENTORY]` warnings the recording's `inventory-answers-false` case
    /// carries and then this error. The dereferences themselves are at the
    /// points the pin has them: `BodyPart` before the first `AddItem` (870),
    /// `CurrentOutfit` after it (878), and `Clothing` — whose lookup at 928 sits
    /// between the fourth body part's link and the shirt — at 936. Each early
    /// return therefore leaves exactly what the pin's `NullReferenceException`
    /// left: nothing for the first, the eyes item without its link for the
    /// second, and four items with four links for the third.
    async fn create_default_appearance_entries(
        &self,
        principal: Uuid,
        inventory: &dyn UserInventory,
    ) -> Result<(), StoreError> {
        tracing::debug!(
            "[USER ACCOUNT SERVICE]: Creating default appearance items for {principal}"
        );
        let body_parts = inventory
            .get_folder_for_type(principal, FOLDER_TYPE_BODY_PART)
            .await?;
        let current_outfit = inventory
            .get_folder_for_type(principal, FOLDER_TYPE_CURRENT_OUTFIT)
            .await?;
        let mut clothing: Option<FolderView> = None;
        let mut clothing_read = false;
        let mut slots: [Option<AppearanceItem>; 6] = [None, None, None, None, None, None];
        for (name, asset_type, flags, slot) in DEFAULT_APPEARANCE_ITEMS {
            let folder = if asset_type == ASSET_TYPE_CLOTHING {
                if !clothing_read {
                    clothing = inventory
                        .get_folder_for_type(principal, FOLDER_TYPE_CLOTHING)
                        .await?;
                    clothing_read = true;
                }
                clothing
                    .as_ref()
                    .ok_or(StoreError::MissingFolder("Clothing"))?
            } else {
                body_parts
                    .as_ref()
                    .ok_or(StoreError::MissingFolder("BodyPart"))?
            };
            let item = ItemBase {
                asset_id: DEFAULT_ITEMS[slot].asset,
                asset_type,
                name: name.to_string(),
                owner: principal,
                id: Uuid::new_v4(),
                inv_type: INV_TYPE_WEARABLE,
                folder: folder.id,
                creator_id: principal.to_string(),
                creator_data: String::new(),
                description: String::new(),
                next_permissions: PERM_ALL,
                current_permissions: PERM_ALL,
                base_permissions: PERM_ALL,
                everyone_permissions: PERM_ALL,
                group_permissions: PERM_ALL,
                group_id: Uuid::nil(),
                group_owned: false,
                sale_price: 0,
                sale_type: 0,
                flags,
                creation_date: self.clock.unix_time(),
                experience_id: Uuid::nil(),
            };
            inventory.add_item(&item).await?;
            let outfit = current_outfit
                .as_ref()
                .ok_or(StoreError::MissingFolder("CurrentOutfit"))?;
            self.create_current_outfit_link(
                inventory,
                INV_TYPE_WEARABLE,
                flags,
                name,
                item.id,
                principal,
                outfit.id,
            )
            .await?;
            slots[slot] = Some(AppearanceItem {
                item: item.id,
                asset: DEFAULT_ITEMS[slot].asset,
            });
        }
        if let Some(avatar) = &self.plugins.avatar {
            tracing::debug!(
                "[USER ACCOUNT SERVICE]: Creating default avatar entries for {principal}"
            );
            // INFALLIBLE: the loop above fills all six slots, and a null folder
            // answer returns before it reaches here.
            let wearables = slots.map(|item| {
                #[allow(clippy::expect_used)]
                item.expect("every slot is filled or the call has returned")
            });
            avatar
                .set_appearance(principal, &AccountPlugins::appearance_with(wearables))
                .await?;
        }
        Ok(())
    }

    /// `EstablishAppearance` (985-1033): the model's appearance copied onto the
    /// new principal, or the default entries when the model cannot be resolved.
    ///
    /// `model.Split()` with no separator is `split_whitespace` here: every run
    /// of whitespace, no empty entries. The three fallbacks log and call
    /// [`Self::create_default_appearance_entries`]; the first two are what the
    /// recording's `model-one-word` and `model-not-found` cases carry, and the
    /// third has no recorded case, because no recorded model's rows fail to
    /// decode.
    ///
    /// The null test at 1010-1016 is ported. `GetAvatar` (68-89) never answers
    /// null, but `ToAvatarAppearance` does: its catch at `IAvatarService.cs`
    /// 452-456 answers null when a stored row fails to parse, and Ferroan's
    /// `get_appearance` answers `None` for exactly that failure
    /// (`avatar/appearance.rs` 175-178). An absent row is the other path and
    /// stays one: `Data.Count == 0` at 278-279 answers the six defaults, which
    /// is what the recording's `model-no-appearance` case carries. The warning
    /// below is the pin's text as it renders, missing-bracket and all: the pin
    /// omits the opening bracket at 1013 and TB430 records the typo. A database
    /// error still escapes at the `?`, which is `GetAvatar` throwing before the
    /// `try` at 1019.
    async fn establish_appearance(
        &self,
        destination: Uuid,
        model: &str,
        inventory: &dyn UserInventory,
    ) -> Result<(), StoreError> {
        tracing::debug!(
            "[USER ACCOUNT SERVICE]: Establishing new appearance for {destination} - {model}"
        );
        let specifiers: Vec<&str> = model.split_whitespace().collect();
        if specifiers.len() != 2 {
            tracing::warn!(
                "[USER ACCOUNT SERVICE]: Invalid model name '{model}'. Falling back to Ruth for \
                 {destination}"
            );
            return self
                .create_default_appearance_entries(destination, inventory)
                .await;
        }
        let Some(model_account) = self
            .get_by_name(Uuid::nil(), specifiers[0], specifiers[1])
            .await?
        else {
            tracing::warn!(
                "[USER ACCOUNT SERVICE]: Requested model '{model}' not found. Falling back to \
                 Ruth for {destination}"
            );
            return self
                .create_default_appearance_entries(destination, inventory)
                .await;
        };
        // 1010 reads `m_AvatarService.GetAppearance` with no null test and sits
        // outside the `try` that opens at 1019, so the pin raises a
        // `NullReferenceException` here when the ini names no avatar plugin.
        // Ferroan answers an error instead; the row at 791 stays. `D-Q813b`
        // records this divergence and the sites beside it.
        let Some(avatar) = &self.plugins.avatar else {
            return Err(StoreError::NoAvatarPlugin);
        };
        // The null test at 1010-1016: the pin's warning as it renders, the
        // opening bracket it omits at 1013 and all (TB430), then the default
        // entries, then a return that skips the "Finished" debug at 1031 and
        // leaves `create_user`'s success log at 850 to run. A database error
        // still escapes at the `?`, which is `GetAvatar` throwing before the
        // `try` at 1019.
        let Some(mut model_appearance) = avatar.get_appearance(model_account.principal_id).await?
        else {
            tracing::warn!(
                "USER ACCOUNT SERVICE]: Requested model '{model}' does not have an established \
                 appearance. Falling back to Ruth for {destination}"
            );
            return self
                .create_default_appearance_entries(destination, inventory)
                .await;
        };
        // The `try` at 1019-1029 covers both calls, and its `catch` logs and
        // carries on: a failure here costs the new principal the model's
        // appearance and nothing else. `CopyWearablesAndAttachments` rewrites the
        // appearance in place — every layer it copies into and the whole
        // attachment map — and 1023 then stores that same object, so the two
        // calls share it rather than each taking a copy.
        let transferred = async {
            self.copy_wearables_and_attachments(
                destination,
                model_account.principal_id,
                &mut model_appearance,
                inventory,
            )
            .await?;
            avatar
                .set_appearance(destination, &model_appearance)
                .await?;
            Ok::<(), StoreError>(())
        }
        .await;
        if let Err(error) = transferred {
            tracing::warn!(
                "[USER ACCOUNT SERVICE]: Error transferring appearance for {destination} : {error}"
            );
        }
        tracing::debug!(
            "[USER ACCOUNT SERVICE]: Finished establishing appearance for {destination}"
        );
        Ok(())
    }

    /// `CopyWearablesAndAttachments` (1040-1199): every item the model wears or
    /// has attached, copied into the new principal's Clothing folder and linked
    /// into their Current Outfit folder, with the appearance rewritten to name
    /// the copies.
    ///
    /// The wrong-type branch at 1057-1068 is not ported. `GetFolderForType`
    /// queries `type = kind`, so the folder it answers always carries the type
    /// the branch tests for, and the `AddFolder` it would make is unreachable.
    ///
    /// The attachment order is the appearance's own sorted point order. The
    /// pin enumerates a `Dictionary`, and the recording's twelfth case carries
    /// one attachment, where order is unobservable, so no capture fixes it;
    /// `D-Q813b` records the order and the unguarded reads beside it.
    async fn copy_wearables_and_attachments(
        &self,
        destination: Uuid,
        source: Uuid,
        appearance: &mut AvatarAppearance,
        inventory: &dyn UserInventory,
    ) -> Result<(), StoreError> {
        if appearance.wearables.is_empty() {
            return Err(StoreError::NoWearables);
        }
        let Some(clothing) = inventory
            .get_folder_for_type(destination, FOLDER_TYPE_CLOTHING)
            .await?
        else {
            return Err(StoreError::NoClothingFolder);
        };
        // Read at 1054 with no test and dereferenced at 1133 and 1191, inside
        // the caller's `try`, so a null here is the exception the catch logs.
        let Some(outfit) = inventory
            .get_folder_for_type(destination, FOLDER_TYPE_CURRENT_OUTFIT)
            .await?
        else {
            return Err(StoreError::MissingFolder("CurrentOutfit"));
        };
        for index in 0..appearance.wearables.len() {
            let worn = appearance.wearables[index].items().to_vec();
            if worn.is_empty() {
                continue;
            }
            let mut copied = WearableLayers::default();
            for (position, wearable) in worn.iter().enumerate() {
                if wearable.item.is_nil() {
                    continue;
                }
                tracing::debug!(
                    "[XXX]: Getting item {} from avie {} for {} {}",
                    wearable.item,
                    source,
                    index,
                    position
                );
                let Some(item) = self.resolve_link(inventory, source, wearable.item).await? else {
                    tracing::warn!(
                        "[USER ACCOUNT SERVICE]: Error transferring {} to folder {}",
                        wearable.item,
                        clothing.id
                    );
                    continue;
                };
                let copied_item = self.copy_item(&item, destination, clothing.id);
                inventory.add_item(&copied_item).await?;
                tracing::debug!(
                    "[USER ACCOUNT SERVICE]: Added item {} to folder {}",
                    copied_item.id,
                    clothing.id
                );
                copied.add(AppearanceItem {
                    item: copied_item.id,
                    asset: wearable.asset,
                });
                self.create_current_outfit_link(
                    inventory,
                    INV_TYPE_WEARABLE,
                    item.flags,
                    &item.name,
                    copied_item.id,
                    destination,
                    outfit.id,
                )
                .await?;
            }
            appearance.wearables[index].replace_all(copied.items());
        }
        let attachments = std::mem::take(&mut appearance.attachments);
        let mut rebuilt: std::collections::BTreeMap<i32, Vec<AppearanceItem>> =
            std::collections::BTreeMap::new();
        for (point, attached) in &attachments {
            for wearable in attached {
                if wearable.item.is_nil() {
                    continue;
                }
                // The attachment leg reads `GetItem` once and resolves no link,
                // where the wearables leg above does at 1093-1099: 1156 reads it
                // once, 1158 tests only for null and 1172-1173 copy what it
                // answers, so an attachment that is a link is copied as the link
                // and the copy keeps the link's own asset id and inv type. 1187
                // then attaches that asset id and 1191 links the copy's own inv
                // type, which is why both come off `copied_item` below and not
                // off the appearance entry the way the wearables leg's does.
                let Some(item) = inventory.get_item(source, wearable.item).await? else {
                    tracing::warn!(
                        "[USER ACCOUNT SERVICE]: Error transferring {} to folder {}",
                        wearable.item,
                        clothing.id
                    );
                    continue;
                };
                let copied_item = self.copy_item(&item, destination, clothing.id);
                inventory.add_item(&copied_item).await?;
                tracing::debug!(
                    "[USER ACCOUNT SERVICE]: Added item {} to folder {}",
                    copied_item.id,
                    clothing.id
                );
                rebuilt.entry(*point).or_default().push(AppearanceItem {
                    item: copied_item.id,
                    asset: copied_item.asset_id,
                });
                tracing::debug!("[USER ACCOUNT SERVICE]: Attached {}", copied_item.id);
                self.create_current_outfit_link(
                    inventory,
                    copied_item.inv_type,
                    item.flags,
                    &item.name,
                    copied_item.id,
                    destination,
                    outfit.id,
                )
                .await?;
            }
        }
        appearance.attachments = rebuilt;
        Ok(())
    }

    /// `GetItem` followed by the link resolution at 1093-1099: a link whose
    /// asset is zero answers null, and any other link is read again by its
    /// `AssetID`. The second read's answer is not re-resolved, as the pin's is
    /// not either. The wearables leg is its only caller; the attachment leg
    /// reads `GetItem` once and resolves nothing, which is 1156 against 1091.
    async fn resolve_link(
        &self,
        inventory: &dyn UserInventory,
        source: Uuid,
        item: Uuid,
    ) -> Result<Option<ItemView>, StoreError> {
        let found = inventory.get_item(source, item).await?;
        let Some(found) = found else {
            return Ok(None);
        };
        if found.asset_type != ASSET_TYPE_LINK {
            return Ok(Some(found));
        }
        if found.asset_id.is_nil() {
            return Ok(None);
        }
        inventory.get_item(source, found.asset_id).await
    }

    /// The twenty-field copy at 1104-1123 and 1161-1180, with the new id the
    /// constructor gives and the Clothing folder as its parent. `CreationDate`
    /// is the source's, not the clock's: the pin copies the cell rather than
    /// letting the constructor's own stamp stand.
    fn copy_item(&self, item: &ItemView, destination: Uuid, folder: Uuid) -> ItemBase {
        let mut copied = ItemBase {
            asset_id: item.asset_id,
            asset_type: item.asset_type,
            name: item.name.clone(),
            owner: destination,
            id: Uuid::new_v4(),
            inv_type: item.inv_type,
            folder,
            creator_id: item.creator_id.clone(),
            creator_data: item.creator_data.clone(),
            description: item.description.clone(),
            next_permissions: item.next_permissions,
            current_permissions: item.current_permissions,
            base_permissions: item.base_permissions,
            everyone_permissions: item.everyone_permissions,
            group_permissions: item.group_permissions,
            group_id: item.group_id,
            group_owned: item.group_owned,
            sale_price: item.sale_price,
            sale_type: item.sale_type,
            flags: item.flags,
            creation_date: item.creation_date,
            experience_id: item.experience_id,
        };
        apply_next_owner_permissions(&mut copied);
        copied
    }

    /// `CreateCurrentOutfitLink` (1201-1223): the link whose `AssetID` names the
    /// item, carrying the item's own flags and name, and `PermissionMask.Copy`
    /// on all five permission cells.
    #[allow(clippy::too_many_arguments)]
    async fn create_current_outfit_link(
        &self,
        inventory: &dyn UserInventory,
        inv_type: i32,
        flags: u32,
        name: &str,
        item: Uuid,
        user: Uuid,
        folder: Uuid,
    ) -> Result<(), StoreError> {
        inventory
            .add_item(&ItemBase {
                asset_id: item,
                asset_type: ASSET_TYPE_LINK,
                name: name.to_string(),
                owner: user,
                id: Uuid::new_v4(),
                inv_type,
                folder,
                creator_id: user.to_string(),
                creator_data: String::new(),
                description: String::new(),
                next_permissions: PERM_COPY,
                current_permissions: PERM_COPY,
                base_permissions: PERM_COPY,
                everyone_permissions: PERM_COPY,
                group_permissions: PERM_COPY,
                group_id: Uuid::nil(),
                group_owned: false,
                sale_price: 0,
                sale_type: 0,
                flags,
                creation_date: self.clock.unix_time(),
                experience_id: Uuid::nil(),
            })
            .await?;
        Ok(())
    }

    fn name_changed_now(&self) -> u32 {
        let value = self.clock.unix_time();
        if value < 0 { 0 } else { value as u32 }
    }
}

/// `WearableType.Shape`, `.Skin`, `.Hair`, `.Eyes`, `.Shirt` and `.Pants`, the
/// six `Flags` values the default items carry at 876, 892, 908, 924, 942 and
/// 958. `AvatarWearable`'s slot constants (50-55) carry the same six numbers in
/// a different order — BODY 0, SKIN 1, HAIR 2, EYES 3, SHIRT 4, PANTS 5 — which
/// is the order [`crate::avatar::DEFAULT_ITEMS`] is stored in.
const WEARABLE_SHAPE: u32 = 0;
const WEARABLE_SKIN: u32 = 1;
const WEARABLE_HAIR: u32 = 2;
const WEARABLE_EYES: u32 = 3;
const WEARABLE_SHIRT: u32 = 4;
const WEARABLE_PANTS: u32 = 5;

/// The six items `CreateDefaultAppearanceEntries` makes, in the pin's creation
/// order — eyes (864), shape (880), skin (896), hair (912), then the Clothing
/// folder lookup at 928, then shirt (930) and pants (946) — each with its
/// asset type, its `WearableType` as `Flags`, and the `AvatarWearable` slot it
/// fills in the appearance at 967-972.
const DEFAULT_APPEARANCE_ITEMS: [(&str, i32, u32, usize); 6] = [
    ("Default Eyes", ASSET_TYPE_BODY_PART, WEARABLE_EYES, 3),
    ("Default Shape", ASSET_TYPE_BODY_PART, WEARABLE_SHAPE, 0),
    ("Default Skin", ASSET_TYPE_BODY_PART, WEARABLE_SKIN, 1),
    ("Default Hair", ASSET_TYPE_BODY_PART, WEARABLE_HAIR, 2),
    ("Default Shirt", ASSET_TYPE_CLOTHING, WEARABLE_SHIRT, 4),
    ("Default Pants", ASSET_TYPE_CLOTHING, WEARABLE_PANTS, 5),
];

/// `ApplyNextOwnerPermissions` (1228-1238). The pin's `InventoryType.Object`
/// branch reads `CurrentPermissions` and writes the same value back, which
/// changes nothing; it is recorded here rather than ported as a no-op statement.
fn apply_next_owner_permissions(item: &mut ItemBase) {
    item.current_permissions &= item.next_permissions;
    item.base_permissions &= item.next_permissions;
    item.everyone_permissions &= item.next_permissions;
}
