// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Services.Interfaces/IUserAccountService.cs
//   Source/OpenSim.Services.Interfaces/IGridService.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `admin_create_user` and `admin_create_user_email` bodies (P5.76a3,
//! Q694c): `XmlRpcCreateUserMethod` (`RemoteAdminPlugin.cs` 1165–1230) and the
//! `CreateUser` helper behind it (2561–2629), at Pin10 `7dbaf74dd6`. Both names
//! register to the one method (144–145), so both reach this body and the
//! difference between them is only whether the request carries `user_email`.
//!
//! The flow runs in the pin's order and answers the pin's messages, every one of
//! them from `fixtures/remote-admin/create-user.json`, which
//! `tools/remote-admin-oracle` recorded from the pinned C#: the success path,
//! the name-taken and store-refused refusals, every parameter check and the
//! coordinate conversion, the home-region fallback, and the password, home and
//! inventory steps. The account, grid and inventory calls are the clients
//! [`crate::grid`] and [`crate::inventory`] already carry; the `setaccount`
//! cells are [`UserAccount.ToKeyValuePairs`] (`IUserAccountService.cs`
//! 172–197) as [`crate::grid::store_user_account`] posts them.
//!
//! # What the created user is
//!
//! The pin stores a `UserAccount` through the account service and sets its
//! password, home and inventory through their services. Ferroan does the same
//! over the configured URIs. The password is the one value the pin never puts in
//! a log, an error text or the `setaccount` call, and neither does Ferroan;
//! its `SetPassword` is the pin connector's own faithful answer of false, so a
//! scene with an authentication service always warns and one without skips the
//! step. Every divergence this row takes — `UpdateUserAppearance` left to Q695,
//! the request lock, the always-present grid service, and the .NET text of a
//! failed inventory post, which the fixture masks — is recorded in
//! [docs/found/Q694c.md](../../../docs/found/Q694c.md).

use uuid::Uuid;

use ferroan_http::{Field, FieldMap};

use crate::create_region::{
    NULL_REFERENCE, cast_string, check_integers, check_strings, convert_to_u32, member,
};
use crate::grid::{account_principal_by_name, store_user_account};
use crate::remote_admin::{AdminServices, Value};

/// The tracing target the listener and its methods log under.
const LOG: &str = "ferroan::remote-admin";

/// `UUID.Zero.ToString()` (1224), the avatar the catch answers on every throw.
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// `Scene.InventoryService`'s throw (`Scene.cs` 636–652), verbatim. The getter
/// throws when no module registered an inventory service instead of answering
/// null, so `CreateUser`'s guard at 2610 never runs and the read at 2568 — which
/// precedes the account lookup at 2570 and the store at 2582 — fails the whole
/// create. Ferroan's `None` is that scene: the key is optional (`config.rs` 922)
/// and `InventoryClient::new` builds no client for an empty URI
/// (`inventory.rs` 135–141).
const NO_INVENTORY_SERVICE: &str = "No IInventoryService available. This could happen if the config_include folder doesn't exist or if the OpenSim.ini [Architecture] section isn't set.  Please also check that you have the correct version of your inventory service dll.  Sometimes old versions of this dll will still exist.  Do a clean checkout and re-create the opensim.ini from the opensim.ini.example.";

/// The three service URLs the fresh account carries, empty (`CreateUser`
/// 2576–2579), which `ToKeyValuePairs` (189–194) concatenates as the pin does:
/// each key, `*`, its value (empty, never null here) and `;`.
const SERVICE_URLS: &str = "HomeURI*;InventoryServerURI*;AssetServerURI*;";

/// `XmlRpcCreateUserMethod` (1165–1230), with the `CreateUser` helper (2561–
/// 2629) inlined behind it. `members` is the request struct the auth already
/// checked; `thrown` is the reply's member list, which the parameter checks push
/// `accepted` false into before they refuse (2431–2458) and the catch pushes the
/// zero avatar into before it rethrows. `Ok` carries the success members the
/// body pushes at 1217–1218.
pub async fn admin_create_user(
    services: Option<&AdminServices>,
    members: &[(String, Value)],
    thrown: &mut Vec<(String, Value)>,
) -> Result<Vec<(String, Value)>, String> {
    // 1167: the request line, before the request lock and the body's try.
    tracing::info!(target: LOG, "CreateUser: new request");
    match create_user_body(services, members, thrown).await {
        Ok(rows) => Ok(rows),
        // 1222–1226: the catch sets the avatar to the zero id on every throw and
        // rethrows. `invoke` then writes `success` false and the message over the
        // members the body and the checks left, so the zero avatar stands beside
        // them rather than replacing one.
        Err(message) => {
            thrown.push((
                "avatar_uuid".to_owned(),
                Value::String(ZERO_UUID.to_owned()),
            ));
            Err(message)
        }
    }
}

/// The body the request lock wraps (1172–1229): the checks, the conversions, the
/// home lookup, the account, and the success members. Every `Err` here is an
/// exception the pin's catch at 1222 answers with the zero avatar.
async fn create_user_body(
    services: Option<&AdminServices>,
    members: &[(String, Value)],
    thrown: &mut Vec<(String, Value)>,
) -> Result<Vec<(String, Value)>, String> {
    // 1177–1181: the three string parameters, in the order the array lists them.
    let checked = check_strings(
        members,
        thrown,
        &["user_firstname", "user_lastname", "user_password"],
    )?;
    let [first, last, password] = <[&str; 3]>::try_from(checked)
        .map_err(|_| "internal: the checked strings do not match the names asked")?;
    // 1182: the two integer parameters, presence only. The conversions run at the
    // fields that read them, with the converters' own texts.
    check_integers(members, thrown, &["start_region_x", "start_region_y"])?;
    // 1189–1190: the region coordinates. `Convert.ToUInt32` answers the recorded
    // refusal for a value it cannot convert. `CheckIntegerParams` admitted both
    // names at 1182, so the lookup answers a value; the nil the fallback reads is
    // the absent member that check would already have refused.
    let nil = Value::Nil;
    let region_x = convert_to_u32(member(members, "start_region_x").unwrap_or(&nil))?;
    let region_y = convert_to_u32(member(members, "start_region_y").unwrap_or(&nil))?;
    // 1192–1194: the email, the empty text when the request carries no
    // `user_email`, the member's text when it does, the cast fault for a value
    // that is neither text nor nil, and null — the pair the connector skips — for
    // a nil member.
    let email = match members.iter().find(|(key, _)| key == "user_email") {
        None => Some(String::new()),
        Some((_, Value::Nil)) => None,
        Some((_, Value::String(text))) => Some(text.clone()),
        Some((_, other)) => return Err(cast_string(other)),
    };
    // 1196–1197: the scene's scope. A listener built without services is the
    // pin's scene manager holding no scene, `CurrentOrFirstScene` is then null,
    // and 1197 throws the runtime's null-reference text.
    let Some(services) = services else {
        return Err(NULL_REFERENCE.to_owned());
    };
    let scope = services.scope_id;
    // 1201–1202: the home is the region at the request's world position.
    // `Util.RegionToWorldLoc` shifts the region coordinate left by eight
    // (`Util.cs` 450–453), unchecked as the pin's `uint` is, and the `(int)` cast
    // at 1202 wraps as its own.
    let world_x = region_x.wrapping_shl(8) as i32;
    let world_y = region_y.wrapping_shl(8) as i32;
    let home = services
        .grid
        .region_id_by_position(scope, world_x, world_y)
        .await;
    // 1203–1205: a null home at a non-zero position warns and the default home is
    // used. A failed call reads as null here too, the connector's catch
    // (`GridServicesConnector.cs` 285–289); a region whose `uuid` the
    // constructor leaves at the zero id is a region, not a null, and does not
    // warn.
    if !matches!(&home, Ok(Some(_))) && (region_x != 0 || region_y != 0) {
        tracing::warn!(
            target: LOG,
            "No region at {region_x},{region_y} for the home of new user account {first} {last}; the default home is used"
        );
    }
    // 1207: the account, or null when the name is taken or the store refuses. An
    // `Err` is a throw the body does not answer — the scene's own inventory
    // service (2568) or the inventory post's rethrow (2612) — and the catch at
    // 1222–1226 answers the zero avatar for it.
    let account =
        create_account(services, first, last, password, email, home.ok().flatten()).await?;
    // 1209–1211: a null account throws.
    let Some(account) = account else {
        return Err(format!("failed to create new user {first} {last}"));
    };
    // 1215: `UpdateUserAppearance` is Q695's (P5.76c). It writes no reply member
    // — the appearance it establishes is the avatar's, not the reply's — so the
    // create reply is byte-identical without it (docs/found/Q694c.md).
    // 1217–1218: the success members, in the order the pin writes them.
    let rows = vec![
        ("success".to_owned(), Value::Boolean(true)),
        ("avatar_uuid".to_owned(), Value::String(account.to_string())),
    ];
    // 1220: the created line.
    tracing::info!(target: LOG, "CreateUser: User {first} {last} created, UUID {account}");
    // 1228: the completion line, after the body and on the success path alone; a
    // throw rethrows past it.
    tracing::info!(target: LOG, "CreateUser: request complete");
    Ok(rows)
}

/// `CreateUser` (2561–2629): the principal the flow stores, or `None` when the
/// name is taken (2624–2628) or the store refuses (2620–2622). `home` is the
/// region id the request named, `None` when no region was there. An `Err` is an
/// exception the pin lets escape: the scene's inventory service (2568) or the
/// inventory post's own rethrow (2612), both of which reach the catch at
/// 1222–1226 with the account either unstored or already stored.
async fn create_account(
    services: &AdminServices,
    first: &str,
    last: &str,
    password: &str,
    email: Option<String>,
    home: Option<Uuid>,
) -> Result<Option<Uuid>, String> {
    // 2568: the inventory service is the last of the five `CreateUser` reads off
    // the scene, and the read is what fails when no module registered one — the
    // getter throws (`Scene.cs` 636–652) rather than answering null, so the
    // guard at 2610 never runs. The create therefore fails before the lookup at
    // 2570 and stores no account row, a name that is already taken included.
    let inventory = services.inventory.as_ref().ok_or(NO_INVENTORY_SERVICE)?;
    let scope = services.scope_id;
    // 2570: the by-name lookup. A name already taken is the pin's `LogError` and
    // a null account; a failed call reads as a null too, the connector's catch
    // (`UserAccountServicesConnector.cs` 364–400).
    let existing = account_principal_by_name(&services.accounts_uri, scope, first, last).await;
    if let Ok(Some(_)) = existing {
        // 2626: the name is taken.
        tracing::error!(target: LOG, "A user with the name {first} {last} already exists!");
        return Ok(None);
    }
    // 2573: a fresh account, `UUID.Random()` (a v4) and `Created` at the epoch's
    // seconds (`Util.cs` 1143–1147). The recording normalizes both.
    let principal = Uuid::new_v4();
    let created = unix_seconds();
    // 2582: `StoreUserAccount`, the connector's answer a false on a failed call.
    let pairs = account_pairs(first, last, email, principal, scope, created);
    if !store_user_account(&services.accounts_uri, &pairs)
        .await
        .unwrap_or(false)
    {
        // 2621: the store refused.
        tracing::error!(target: LOG, "Account creation failed for account {first} {last}");
        return Ok(None);
    }
    // 2585–2591: the password step. The pin's `AuthenticationServicesConnector`
    // answers `SetPassword` false without posting (155–159), which
    // [`crate::authentication::AuthClient::set_password`] carries, so this warns
    // whenever the scene carries an authentication service and skips the step
    // when it does not. The password itself is never logged.
    if let Some(auth) = &services.auth
        && !auth.set_password(principal, password)
    {
        tracing::warn!(target: LOG, "Unable to set password for account {first} {last}.");
    }
    // 2596–2604: the home region. The grid service is always present in a
    // Ferroan region, so a zero home falls to the grid's default regions and then
    // to the region this request was made to, rather than to none.
    let mut home_region = home.unwrap_or_else(Uuid::nil);
    if home_region.is_nil() {
        let defaults = services
            .grid
            .default_region_ids(Uuid::nil())
            .await
            .unwrap_or_default();
        if let Some(default) = defaults.first() {
            home_region = *default;
        }
    }
    if home_region.is_nil() {
        home_region = services.region_id;
    }
    // 2606–2608: `SetHome`. A false — which a failed call also answers — warns.
    let user_id = principal.to_string();
    if services
        .grid_user
        .set_home(&user_id, home_region, [128.0, 128.0, 0.0], [0.0, 1.0, 0.0])
        .await
        .is_err()
    {
        tracing::warn!(
            target: LOG,
            "Unable to set home {home_region} for account {first} {last}."
        );
    }
    // 2610–2616: `CreateUserInventory`, on the service 2568 already answered. A
    // `CheckReturn` false warns and the method still succeeds, and a zero-length
    // body is that face: the pin's helper answers an empty dictionary for it
    // (`XInventoryServicesConnector.cs` 838–862) and `CheckReturn` (132–146) is
    // false on it. A transport failure or a non-success status is the other face
    // and not a false — the helper rethrows it (835–847), `CreateUser` does not
    // catch it, and the account is already stored when the catch at 1222–1226
    // answers the zero avatar.
    match inventory.create_user_inventory(principal).await {
        Ok(true) => {}
        Ok(false) => {
            tracing::warn!(target: LOG, "Unable to create inventory for account {first} {last}.");
        }
        // The pin's message here is its HTTP client's own, which no port can
        // spell, so Ferroan answers the client's (docs/found/Q694c.md).
        Err(error) => return Err(error.to_string()),
    }
    // 2618: the account is created.
    tracing::info!(target: LOG, "Account {first} {last} created successfully");
    // 2619: the account.
    Ok(Some(principal))
}

/// The `setaccount` cells: `UserAccount.ToKeyValuePairs`
/// (`IUserAccountService.cs` 172–197) in the order the pin's dictionary holds
/// them, with the three null cells (`UserTitle`, `UserCountry`, `DisplayName`)
/// the connector skips (322–326) and `Email` skipped when the request's
/// `user_email` was nil. Every value is the `.ToString()` the connector posts
/// (328); `LocalToGrid` is the field's `true` initializer (93) and `UserLevel`,
/// `UserFlags` and `NameChanged` their zero defaults.
fn account_pairs(
    first: &str,
    last: &str,
    email: Option<String>,
    principal: Uuid,
    scope: Uuid,
    created: u64,
) -> FieldMap {
    let mut pairs = FieldMap::new();
    pairs.insert("FirstName".into(), Field::Str(first.to_owned()));
    pairs.insert("LastName".into(), Field::Str(last.to_owned()));
    if let Some(email) = email {
        pairs.insert("Email".into(), Field::Str(email));
    }
    pairs.insert("PrincipalID".into(), Field::Str(principal.to_string()));
    pairs.insert("ScopeID".into(), Field::Str(scope.to_string()));
    pairs.insert("Created".into(), Field::Str(created.to_string()));
    pairs.insert("UserLevel".into(), Field::Str("0".to_owned()));
    pairs.insert("UserFlags".into(), Field::Str("0".to_owned()));
    pairs.insert("LocalToGrid".into(), Field::Str("True".to_owned()));
    pairs.insert("NameChanged".into(), Field::Str("0".to_owned()));
    pairs.insert("ServiceURLs".into(), Field::Str(SERVICE_URLS.to_owned()));
    pairs
}

/// `Util.UnixTimeSinceEpoch()` (1143–1147), the account's `Created`: the epoch's
/// seconds now. The recording normalizes it, as it does the random principal.
fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}
