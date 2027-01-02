-- Q893, row P4.G14.1c1: the moving case: a banned west parcel and a free east neighbour
--
-- Applied to the live harness home region by `Seed::BanNeighbour`
-- (`xtask/src/parcel_capture.rs`) after `fixtures/regionstore/objects.db` is
-- copied to the region's OpenSim.db and before
-- `fixtures/parcel-overlay/home-region.sql`, which rewrites RegionUUID to
-- 6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01 and drops repeated (LandUUID,
-- AccessUUID) pairs. The region id below is therefore the Q60a seed's, as in
-- hide.sql and parcels.sql, and not the live one.
--
-- The bitmaps are the committed `fixtures/regionstore/hide.sql` pair, decoded
-- and re-emitted: 512 bytes are 4096 cells of a 64 by 64 grid at
-- `Constants.LandUnit` 4 m (`Constants.cs` 56, `LandObject.cs` 357 at Pin10
-- 7dbaf74dd6d4c520d31875b7e37a31fade29323a), eight cells to a byte, and
-- `ConvertBytesToLandBitmap` (1651-1710) advances x first and wraps y (1686,
-- 1701), so a byte's bits run down a column and not along a row. hide.sql's
-- first row is therefore the cells x < 32 -- the west half, x < 128 m -- and
-- its second the cells x >= 32, the east half. This file changes the flags,
-- the owners, the names and the access rows and nothing of the geometry, and
-- the generator asserts both spans before it writes either row.
--
-- `LandFlags` carries `ParcelFlags.UseBanList` 1024 on a parcel that has to be
-- able to refuse and 0 on one that has not to:
-- `LandObject.IsBannedFromLand_inner` (890-903) reads no access row at all
-- unless that bit is set (892), and
-- `crates/ferroan-scene/src/frame/scene_ban_enforcement.rs` 316-327 is the
-- same test. The banned parcel's `landaccesslist` row carries `Flags` 2,
-- `AccessList.Ban`, which `IsBannedFromLand_inner` compares with `==` at 897
-- and not with a mask: `crates/ferroan-scene/src/parcels/access.rs` 76 says
-- the same of 1087-1094, and `AccessList.Both` 3 matches no bucket on its own.
-- The store's `landaccesslist` has no expiry column, so `e.Expires == 0` at
-- 898 and the ban is permanent.
--
-- The banned account is the harness chat account 8c4e1a70-2b59-4d6f-9e13-5a7c0d8b2f44 (`xtask/src/live.rs`
-- 27). It is not the estate owner 4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55 (`live.rs` 25), it owns no parcel
-- below, and it is on no estate manager list, so none of the four exemptions
-- `LandObject.IsBannedFromLand` (873-887) tests ahead of the inner one --
-- TaxFree, administrator, estate manager or owner, the parcel's own owner --
-- reaches it. Every parcel below is owned by the estate owner, which is also
-- what a scripted object's `owner: "estate"` resolves to, so the permission
-- leg of the script door (`LSLSystemAPI.cs` 4500-4504 `OsslAgentTeleportAllowed`
-- over 12606-12614 `OsslLandOwnerAllows`, porting `OSSL_Api.cs` 895-933) admits
-- the call whichever parcel the target stands on, and the land rule is the only
-- thing left to judge.

-- Banned West is the parcel the script's target stands in: every cell of
-- x < 128 m. Free East is its neighbour and the parcel the rule narrows
-- the agent into, `Scene.TestLandRestrictions` (`Scene.cs` 4593-4647) at
-- 4618-4624 calling `GetNearestAllowedParcel` (6216-6248) and then
-- `LandObject.GetNearestPoint` (179-182).
INSERT INTO land
(UUID, RegionUUID, LocalLandID, Bitmap, Name, Desc, OwnerUUID, IsGroupOwned, Area, AuctionID, Category, ClaimDate, ClaimPrice, GroupUUID, SalePrice, LandStatus, LandFlags, LandingType, MediaAutoScale, MediaTextureUUID, MediaURL, MusicURL, PassHours, PassPrice, SnapshotUUID, UserLocationX, UserLocationY, UserLocationZ, UserLookAtX, UserLookAtY, UserLookAtZ, AuthbuyerID, OtherCleanTime, Dwell, MediaType, MediaDescription, MediaSize, MediaLoop, ObscureMedia, ObscureMusic, SeeAVs, AnyAVSounds, GroupAVSounds)
VALUES
 ('bbbbbbbb-0000-4000-8000-0000000000b1', '11111111-1111-1111-1111-111111111111', 1,
 X'FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000', 'Banned West', '',
 '4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55', 'False', 0,
 0, 0, 1700000000,
 0, '00000000-0000-0000-0000-000000000000', 0,
 0, 1024, 0,
 0, '00000000-0000-0000-0000-000000000000', '',
 '', 0, 0,
 '00000000-0000-0000-0000-000000000000', 0, 0,
 0, 0, 0,
 0, '00000000-0000-0000-0000-000000000000', 0,
 0, 'none/none', '',
 '0,0', 0, 0,
 0, 1, 1,
 1);

INSERT INTO land
(UUID, RegionUUID, LocalLandID, Bitmap, Name, Desc, OwnerUUID, IsGroupOwned, Area, AuctionID, Category, ClaimDate, ClaimPrice, GroupUUID, SalePrice, LandStatus, LandFlags, LandingType, MediaAutoScale, MediaTextureUUID, MediaURL, MusicURL, PassHours, PassPrice, SnapshotUUID, UserLocationX, UserLocationY, UserLocationZ, UserLookAtX, UserLookAtY, UserLookAtZ, AuthbuyerID, OtherCleanTime, Dwell, MediaType, MediaDescription, MediaSize, MediaLoop, ObscureMedia, ObscureMusic, SeeAVs, AnyAVSounds, GroupAVSounds)
VALUES
 ('ffffffff-0000-4000-8000-0000000000f1', '11111111-1111-1111-1111-111111111111', 2,
 X'00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF00000000FFFFFFFF', 'Free East', '',
 '4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55', 'False', 0,
 0, 0, 1700000000,
 0, '00000000-0000-0000-0000-000000000000', 0,
 0, 0, 0,
 0, '00000000-0000-0000-0000-000000000000', '',
 '', 0, 0,
 '00000000-0000-0000-0000-000000000000', 0, 0,
 0, 0, 0,
 0, '00000000-0000-0000-0000-000000000000', 0,
 0, 'none/none', '',
 '0,0', 0, 0,
 0, 0, 1,
 1);

-- The ban. One row, one parcel, one account, `Flags` 2 = `AccessList.Ban`.
INSERT INTO landaccesslist (LandUUID, AccessUUID, Flags) VALUES ('bbbbbbbb-0000-4000-8000-0000000000b1', '8c4e1a70-2b59-4d6f-9e13-5a7c0d8b2f44', 2);
