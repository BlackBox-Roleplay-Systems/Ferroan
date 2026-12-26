// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Security.Cryptography;
using System.Text.Json;
using OpenMetaverse;
using OpenSim.Data.SQLite;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;

namespace Ferroan.PersistOracle;

static class Program
{
    internal static readonly UUID Region = new UUID("00000000-0000-0000-0000-000000000074");
    internal static readonly UUID Owner = new UUID("00000000-0000-0000-0000-000000000210");
    static readonly UUID RootId = new UUID("00000000-0000-0000-0000-0000000000a1");
    static readonly UUID ChildId = new UUID("00000000-0000-0000-0000-0000000000a2");
    static readonly UUID ItemId = new UUID("00000000-0000-0000-0000-0000000000b1");
    static readonly UUID AssetId = new UUID("00000000-0000-0000-0000-0000000000b2");
    internal static readonly UUID ParcelId = new UUID("00000000-0000-0000-0000-0000000000c1");
    static readonly UUID RootTexture = new UUID("00000000-0000-0000-0000-0000000000d2");
    static readonly UUID ChildTexture = new UUID("00000000-0000-0000-0000-0000000000d3");
    static readonly UUID SoundId = new UUID("00000000-0000-0000-0000-0000000000d1");
    const int ClaimDate = 1700000000;

    static int Main(string[] args)
    {
        try
        {
            if (args.Length < 2)
            {
                Usage();
                return 2;
            }
            switch (args[0])
            {
                case "schema" when args.Length == 2:
                    Schema(args[1]);
                    return 0;
                case "write" when args.Length == 2:
                    Write(args[1]);
                    return 0;
                case "read" when args.Length == 2:
                    Console.WriteLine(Read(args[1]));
                    return 0;
                case "remove" when args.Length == 2:
                    Remove(args[1]);
                    return 0;
                case "edit" when args.Length == 3 && long.TryParse(args[2], out long ticks):
                    Edit(args[1], ticks);
                    return 0;
                case "land-edit" when args.Length == 3:
                    Console.WriteLine(LandEditRunner.Run(args[1], args[2]));
                    return 0;
                default:
                    Usage();
                    return 2;
            }
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    static string Connection(string path) => "Data Source=" + Path.GetFullPath(path) + ";Version=3;";

    internal static SQLiteSimulationData Open(string path, bool create)
    {
        string full = Path.GetFullPath(path);
        bool exists = File.Exists(full);
        if (create && exists)
            throw new IOException("persist oracle needs a fresh database");
        if (!create && !exists)
            throw new IOException("persist oracle needs an existing database");
        string directory = Path.GetDirectoryName(full);
        if (!string.IsNullOrEmpty(directory))
            Directory.CreateDirectory(directory);
        var store = new SQLiteSimulationData();
        store.Initialise(Connection(full));
        return store;
    }

    static void Schema(string path)
    {
        Open(path, true);
    }

    static void Write(string path)
    {
        SQLiteSimulationData store = Open(path, true);
        SceneObjectGroup group = SeedGroup();
        store.StoreObject(group, Region);
        SceneObjectPart child = null;
        foreach (SceneObjectPart part in group.Parts)
        {
            if (part.UUID == ChildId)
                child = part;
        }
        if (child == null)
            throw new InvalidDataException("seeded linkset has no child");
        var inventory = (SceneObjectPartInventory)child.Inventory;
        store.StorePrimInventory(child.UUID, inventory.GetInventoryItems());
        store.StoreLandObject(SeedParcel());
        Console.WriteLine(SnapshotText(store));
    }

    static void Usage()
    {
        Console.Error.WriteLine("usage: PersistOracle schema|write|read|remove <database>");
        Console.Error.WriteLine("usage: PersistOracle edit <database> <ticks>");
        Console.Error.WriteLine("usage: PersistOracle land-edit <database> <edit-json>");
    }

    static void Edit(string path, long ticks)
    {
        SQLiteSimulationData store = Open(path, false);
        List<SceneObjectGroup> groups = store.LoadObjects(Region);
        if (groups.Count != 1)
            throw new InvalidDataException("edit needs the one seeded linkset");
        SceneObjectGroup group = groups[0];
        int rootCrc = 0;
        int childCrc = 0;
        foreach (SceneObjectPart part in group.Parts)
        {
            if (part.UUID == RootId)
                rootCrc = part.PseudoCRC;
            if (part.UUID == ChildId)
                childCrc = part.PseudoCRC;
        }
        if (rootCrc != 7401 || childCrc != 7402)
            throw new InvalidDataException("live crc is not the seeded revision");
        int stamped = unchecked((int)ticks);
        group.RootPart.Name = "edited root";
        foreach (SceneObjectPart part in group.Parts)
            part.PseudoCRC = stamped;
        store.StoreObject(group, Region);
        foreach (SceneObjectPart part in group.Parts)
        {
            var inventory = (SceneObjectPartInventory)part.Inventory;
            store.StorePrimInventory(part.UUID, inventory.GetInventoryItems());
        }
    }

    static void Remove(string path)
    {
        SQLiteSimulationData store = Open(path, false);
        store.RemoveObject(RootId, Region);
        Console.WriteLine(SnapshotText(store));
    }

    static string Read(string path)
    {
        return SnapshotText(Open(path, false));
    }

    static string SnapshotText(SQLiteSimulationData store)
    {
        List<SceneObjectGroup> groups = store.LoadObjects(Region);
        List<LandData> land = store.LoadLandObjects(Region);
        return JsonSerializer.Serialize(Snapshot(groups, land));
    }

    static SceneObjectGroup SeedGroup()
    {
        PrimitiveBaseShape box = PrimitiveBaseShape.Default;
        box.Textures = new Primitive.TextureEntry(RootTexture);
        var root = new SceneObjectPart(Owner, box, new Vector3(128, 128, 25), Quaternion.Identity, Vector3.Zero)
        {
            UUID = RootId,
            Name = "linked root",
            Description = "parent",
            Text = "seeded linkset",
            CreationDate = ClaimDate,
            PseudoCRC = 7401,
            Color = 0xd04080ff,
            ClickAction = (byte)ClickAction.Sit,
            Material = (byte)Material.Glass,
            Friction = 0.7f,
            Density = 1001f,
            GravityModifier = 1.25f,
            Restitution = 0.25f,
        };
        var group = new SceneObjectGroup(root);
        PrimitiveBaseShape childShape = PrimitiveBaseShape.Default;
        childShape.Textures = new Primitive.TextureEntry(ChildTexture);
        childShape.SetScale(0.75f);
        var child = new SceneObjectPart(
            Owner, childShape, new Vector3(128, 128, 25), Quaternion.Identity, new Vector3(1, 2, 0.5f))
        {
            UUID = ChildId,
            Name = "linked child",
            Description = "child part",
            CreationDate = ClaimDate,
            PseudoCRC = 7402,
            PhysicsShapeType = 2,
            Sound = SoundId,
            SoundFlags = 1,
            SoundGain = 0.25f,
        };
        group.AddPart(child);
        var item = new TaskInventoryItem
        {
            ItemID = ItemId,
            AssetID = AssetId,
            Name = "child-note",
            Description = "from the child",
            InvType = (int)InventoryType.Notecard,
            Type = (int)AssetType.Notecard,
            OwnerID = Owner,
            CreatorID = Owner,
            CreationDate = ClaimDate,
        };
        child.Inventory.AddInventoryItem(item, false);
        return group;
    }

    static FixtureLand SeedParcel()
    {
        var data = new LandData
        {
            GlobalID = ParcelId,
            LocalID = 1,
            OwnerID = Owner,
            ClaimDate = ClaimDate,
            Area = 65536,
            Bitmap = Enumerable.Repeat((byte)0xFF, 512).ToArray(),
        };
        return new FixtureLand(data, Region);
    }

    static object Snapshot(List<SceneObjectGroup> groups, List<LandData> land)
    {
        var objects = new List<object>();
        foreach (SceneObjectGroup group in groups.OrderBy(item => item.UUID.ToString(), StringComparer.Ordinal))
        {
            var parts = new List<SceneObjectPart>();
            foreach (SceneObjectPart part in group.Parts)
                parts.Add(part);
            parts.Sort((left, right) =>
            {
                int link = left.LinkNum.CompareTo(right.LinkNum);
                return link != 0
                    ? link
                    : string.CompareOrdinal(left.UUID.ToString(), right.UUID.ToString());
            });
            var encoded = new List<object>();
            foreach (SceneObjectPart part in parts)
                encoded.Add(Part(part));
            objects.Add(new { uuid = group.UUID.ToString(), parts = encoded });
        }
        var parcels = new List<object>();
        int access = 0;
        foreach (LandData parcel in land.OrderBy(item => item.GlobalID.ToString(), StringComparer.Ordinal))
        {
            access += parcel.ParcelAccessList == null ? 0 : parcel.ParcelAccessList.Count;
            // Q648: every stored field and each access row, so the snapshot
            // tells the parcel-store legs apart field for field instead of
            // by a count. The top-level access count stays.
            parcels.Add(LandEntry(parcel));
        }
        return new { region = Region.ToString(), objects, land = parcels, access };
    }

    /// <summary>
    /// One stored parcel, every column the pin's <c>fillLandRow</c> writes
    /// (SQLiteSimulationData.cs 2439-2508) plus the bitmap digest and the
    /// access rows in stored order.
    /// </summary>
    internal static object LandEntry(LandData parcel) => new
    {
        uuid = parcel.GlobalID.ToString(),
        local_id = parcel.LocalID,
        name = parcel.Name,
        description = parcel.Description,
        owner = parcel.OwnerID.ToString(),
        group = parcel.GroupID.ToString(),
        group_owned = parcel.IsGroupOwned,
        area = parcel.Area,
        auction_id = parcel.AuctionID,
        // ParcelCategory's backing is sbyte (OpenMetaverse 1.2.9), so the
        // (sbyte) cast is the stored value and (int) sign-extends it.
        category = (int)(sbyte)parcel.Category,
        claim_date = parcel.ClaimDate,
        claim_price = parcel.ClaimPrice,
        sale_price = parcel.SalePrice,
        status = (int)parcel.Status,
        flags = parcel.Flags,
        landing_type = parcel.LandingType,
        media_auto_scale = parcel.MediaAutoScale,
        media_id = parcel.MediaID.ToString(),
        media_url = parcel.MediaURL,
        music_url = parcel.MusicURL,
        pass_hours = parcel.PassHours,
        pass_price = parcel.PassPrice,
        snapshot_id = parcel.SnapshotID.ToString(),
        location = new[] { parcel.UserLocation.X, parcel.UserLocation.Y, parcel.UserLocation.Z },
        look_at = new[] { parcel.UserLookAt.X, parcel.UserLookAt.Y, parcel.UserLookAt.Z },
        auth_buyer = parcel.AuthBuyerID.ToString(),
        other_clean_time = parcel.OtherCleanTime,
        dwell = parcel.Dwell,
        media_type = parcel.MediaType,
        media_description = parcel.MediaDescription,
        media_width = parcel.MediaWidth,
        media_height = parcel.MediaHeight,
        media_loop = parcel.MediaLoop,
        obscure_media = parcel.ObscureMedia,
        obscure_music = parcel.ObscureMusic,
        see_avs = parcel.SeeAVs,
        any_av_sounds = parcel.AnyAVSounds,
        group_av_sounds = parcel.GroupAVSounds,
        bitmap_sha256 = Sha(parcel.Bitmap),
        access_rows = AccessRows(parcel),
    };

    static object[] AccessRows(LandData parcel)
    {
        if (parcel.ParcelAccessList == null)
            return Array.Empty<object>();
        var rows = new List<object>();
        foreach (LandAccessEntry entry in parcel.ParcelAccessList)
        {
            rows.Add(new
            {
                agent = entry.AgentID.ToString(),
                flags = (uint)entry.Flags,
                expires = entry.Expires,
            });
        }
        return rows.ToArray();
    }

    /// <summary>
    /// The record the <c>land-edit</c> leg prints: one stored <c>LandData</c>
    /// as the parcel-props oracle records it, plus the columns
    /// <c>fillLandRow</c> writes that the parcel-props record does not carry.
    /// </summary>
    internal static object Record(LandData land) => new
    {
        localId = land.LocalID,
        globalId = land.GlobalID.ToString(),
        name = land.Name,
        description = land.Description,
        ownerId = land.OwnerID.ToString(),
        groupId = land.GroupID.ToString(),
        isGroupOwned = land.IsGroupOwned,
        flags = land.Flags,
        category = (int)(sbyte)land.Category,
        area = land.Area,
        auctionId = land.AuctionID,
        claimDate = land.ClaimDate,
        claimPrice = land.ClaimPrice,
        salePrice = land.SalePrice,
        status = (int)land.Status,
        landingType = land.LandingType,
        mediaAutoScale = land.MediaAutoScale,
        mediaId = land.MediaID.ToString(),
        mediaUrl = land.MediaURL,
        musicUrl = land.MusicURL,
        passPrice = land.PassPrice,
        passHours = land.PassHours,
        snapshotId = land.SnapshotID.ToString(),
        userLocation = new[] { land.UserLocation.X, land.UserLocation.Y, land.UserLocation.Z },
        userLookAt = new[] { land.UserLookAt.X, land.UserLookAt.Y, land.UserLookAt.Z },
        authBuyerId = land.AuthBuyerID.ToString(),
        otherCleanTime = land.OtherCleanTime,
        dwell = land.Dwell,
        mediaType = land.MediaType,
        mediaDescription = land.MediaDescription,
        mediaWidth = land.MediaWidth,
        mediaHeight = land.MediaHeight,
        mediaLoop = land.MediaLoop,
        obscureMedia = land.ObscureMedia,
        obscureMusic = land.ObscureMusic,
        seeAvs = land.SeeAVs,
        anyAvSounds = land.AnyAVSounds,
        groupAvSounds = land.GroupAVSounds,
        bitmapSha256 = Sha(land.Bitmap),
        access = land.ParcelAccessList == null
            ? Array.Empty<object>()
            : land.ParcelAccessList
                  .Select(entry => (object)new
                  {
                      agentId = entry.AgentID.ToString(),
                      flags = (uint)entry.Flags,
                      expires = entry.Expires,
                  })
                  .ToArray(),
    };

    static object Part(SceneObjectPart prim)
    {
        var items = new List<object>();
        var inventory = (SceneObjectPartInventory)prim.Inventory;
        List<TaskInventoryItem> stored = inventory.GetInventoryItems();
        stored.Sort((left, right) => string.CompareOrdinal(left.Name, right.Name));
        foreach (TaskInventoryItem item in stored)
        {
            items.Add(new
            {
                id = item.ItemID.ToString(),
                name = item.Name,
                asset = item.AssetID.ToString(),
                inv = item.InvType,
                type = item.Type,
                description = item.Description ?? "",
                owner = item.OwnerID.ToString(),
            });
        }
        byte[] texture = prim.Shape.TextureEntry ?? Array.Empty<byte>();
        byte[] extra = prim.Shape.ExtraParams ?? Array.Empty<byte>();
        return new
        {
            uuid = prim.UUID.ToString(),
            link = prim.LinkNum,
            name = prim.Name,
            text = prim.Text,
            description = prim.Description,
            flags = (uint)prim.Flags,
            volume = prim.VolumeDetectActive,
            creator = prim.CreatorIdentification,
            owner = prim.OwnerID.ToString(),
            pos = Bits(prim.GroupPosition),
            off = Bits(prim.OffsetPosition),
            rot = Bits(prim.RotationOffset),
            scale = Bits(prim.Shape.Scale),
            pcode = prim.Shape.PCode,
            path_curve = prim.Shape.PathCurve,
            profile_curve = prim.Shape.ProfileCurve,
            click = prim.ClickAction,
            material = prim.Material,
            shape_type = prim.PhysicsShapeType,
            density_bits = BitConverter.SingleToInt32Bits(prim.Density),
            friction_bits = BitConverter.SingleToInt32Bits(prim.Friction),
            gravity_bits = BitConverter.SingleToInt32Bits(prim.GravityModifier),
            bounce_bits = BitConverter.SingleToInt32Bits(prim.Restitution),
            sound = prim.Sound.ToString(),
            gain_bits = BitConverter.SingleToInt32Bits((float)prim.SoundGain),
            color = prim.Color,
            pseudo = prim.PseudoCRC,
            texture_sha256 = Sha(texture),
            extra_sha256 = Sha(extra),
            items,
        };
    }

    static int[] Bits(Vector3 value) => new[]
    {
        BitConverter.SingleToInt32Bits(value.X),
        BitConverter.SingleToInt32Bits(value.Y),
        BitConverter.SingleToInt32Bits(value.Z),
    };

    static int[] Bits(Quaternion value) => new[]
    {
        BitConverter.SingleToInt32Bits(value.X),
        BitConverter.SingleToInt32Bits(value.Y),
        BitConverter.SingleToInt32Bits(value.Z),
        BitConverter.SingleToInt32Bits(value.W),
    };

    static string Sha(byte[] data)
    {
        if (data == null)
            data = Array.Empty<byte>();
        return Convert.ToHexString(SHA256.HashData(data)).ToLowerInvariant();
    }
}
