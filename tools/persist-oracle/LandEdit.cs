// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Reflection;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Data.SQLite;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.PersistOracle;

/// <summary>
/// The Q648 land-edit leg: the pinned <c>LandObject.UpdateLandProperties</c>
/// (LandObject.cs 528-722 at Pin10 7dbaf74dd6) runs against the parcel the
/// store holds, the <c>ILandChannel</c> proxy captures the <c>LandData</c>
/// the pin hands to <c>UpdateLandObject</c> (LandObject.cs 719), and the
/// real <c>SQLiteSimulationData.StoreLandObject</c> (1073-1127) writes it —
/// the chain the viewer's packet reaches through
/// <c>LandManagementModule.UpdateLandObject</c> (252-275),
/// <c>TriggerLandObjectAdded</c> (EventManager.cs 2057-2060) and the
/// <c>Scene.cs</c> 953 wiring to <c>StoreLandObject</c>. Nothing here
/// reimplements the edit or the store; the harness is the parcel-props
/// oracle's, down to the services it answers.
/// </summary>
/// <remarks>
/// After the first store, <c>SetParcelOtherCleanTime</c>
/// (LandManagementModule.cs 2375-2390) assigns the clean time at 2387 and
/// calls the same <c>UpdateLandObject</c> at 2389. Its permissions gate is
/// the Q647-proven <c>CanEditParcelProperties(LandOptions)</c> call at 2384,
/// so this leg runs the store half: the assignment, then the second store.
/// </remarks>
static class LandEditRunner
{
    static readonly UUID Scope = new("00000000-0000-4000-8000-00000005c0be");

    public static string Run(string path, string editPath)
    {
        SQLiteSimulationData store = Program.Open(path, false);
        List<LandData> land = store.LoadLandObjects(Program.Region);
        if (land.Count != 1)
            throw new InvalidDataException("land-edit needs the one seeded parcel");
        LandData parcelData = land[0];
        if (parcelData.GlobalID != Program.ParcelId)
            throw new InvalidDataException("the seeded row is not the fixture parcel");

        JsonDocument edit = JsonDocument.Parse(File.ReadAllText(editPath));

        // The seeded parcel stores no access rows, so the leg's edit JSON
        // carries the access list this leg and the Ferroan leg both hand
        // their stores: a duplicate pair plus two distinct entries. The
        // injection lands on the loaded LandData before the chain runs, so
        // the pin's LandData.Copy carries it through UpdateLandProperties
        // and StoreLandObject dedups it by (AgentID, Flags) first occurrence
        // (SQLiteSimulationData.cs 1114-1124). The flags stay off
        // AccessList.Ban (2) so HasBanEntry (LandObject.cs 727-735) does not
        // fold a ban-flag delta into the record's flags.
        foreach (JsonElement entry in edit.RootElement.GetProperty("access").EnumerateArray())
        {
            parcelData.ParcelAccessList.Add(new LandAccessEntry
            {
                AgentID = new UUID(entry.GetProperty("agent").GetString()),
                Expires = entry.GetProperty("expires").GetInt32(),
                Flags = (AccessList)entry.GetProperty("flags").GetUInt32(),
            });
        }

        // The scene the pin's LandObject runs in: a real RegionInfo over the
        // fixture's estate — the owner is the estate owner, so the owner edit
        // needs no role to pass — and the real DefaultPermissionsModule
        // registered the way PermissionsModule.cs 273 does.
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = 256,
            RegionSizeY = 256,
        };
        info.EstateSettings.EstateOwner = Program.Owner;
        info.EstateSettings.DenyMinors = false;
        info.EstateSettings.DenyAnonymous = false;
        info.RegionSettings.AllowLandResell = true;
        var config = new Settings().Config();
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[0] == Scope && (UUID)a[1] == Program.Owner
                ? new UserAccount { UserLevel = 0 }
                : throw Unexpected(m)));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
            m == "GetMembershipData" ? null : throw Unexpected(m)));
        var module = new DefaultPermissionsModule();
        module.Initialise(config);
        module.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() != module)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        var parcel = new LandObject(parcelData, scene) { LandBitmap = FullRegion() };
        LandData stored = null;
        int storedLocalId = -1;
        scene.LandChannel = InputProxy.For<ILandChannel>((m, a) =>
        {
            if (m != "UpdateLandObject" || a.Length != 2 || a[0] is not int localId)
                throw Unexpected(m);
            storedLocalId = localId;
            stored = (LandData)a[1];
            return null;
        });
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => Program.Owner,
            _ => throw Unexpected(m),
        });

        bool updated = parcel.UpdateLandProperties(
            ArgsFromEdit(edit.RootElement), client, out _, out _);
        if (stored is null)
            throw new InvalidDataException("UpdateLandObject never fired");
        if (storedLocalId != parcelData.LocalID)
            throw new InvalidDataException(
                $"UpdateLandObject named local id {storedLocalId}, expected {parcelData.LocalID}");

        // LandManagementModule.UpdateLandObject (252-275) fires the event
        // Scene.cs 953 wires to StoreLandObject; this leg runs that handler
        // on the captured LandData. The pin replaces the land object's data
        // with what was stored (263-270), so the clean-time edit below runs
        // against the stored copy, as SetParcelOtherCleanTime does.
        store.StoreLandObject(new FixtureLand(stored, Program.Region));
        object first = Program.Record(stored);
        parcel.LandData = stored;
        int cleanSeconds = edit.RootElement.GetProperty("cleanSeconds").GetInt32();
        stored.OtherCleanTime = cleanSeconds;
        store.StoreLandObject(new FixtureLand(stored, Program.Region));
        object second = Program.Record(stored);

        return JsonSerializer.Serialize(new { updated, stored = first, cleanStored = second });
    }

    static LandUpdateArgs ArgsFromEdit(JsonElement edit)
    {
        // LLClientView.cs 10908-10930 reads every field from the packet, so
        // the xtask writes the viewer's echo of the stored row with the
        // changed fields set. The packet carries none of the media type,
        // description, size or loop and none of the avatar settings, so those
        // args stay at their defaults and
        // WithoutMediaDetailsAndAvatarSettings is true.
        var args = new LandUpdateArgs { WithoutMediaDetailsAndAvatarSettings = true };
        args.Name = edit.GetProperty("name").GetString();
        args.Desc = edit.GetProperty("desc").GetString();
        args.ParcelFlags = edit.GetProperty("parcelFlags").GetUInt32();
        args.SalePrice = edit.GetProperty("salePrice").GetInt32();
        args.AuthBuyerID = new UUID(edit.GetProperty("authBuyerId").GetString());
        args.GroupID = new UUID(edit.GetProperty("groupId").GetString());
        args.Category = (ParcelCategory)edit.GetProperty("category").GetByte();
        JsonElement at = edit.GetProperty("userLocation");
        args.UserLocation = new Vector3(at[0].GetSingle(), at[1].GetSingle(), at[2].GetSingle());
        JsonElement look = edit.GetProperty("userLookAt");
        args.UserLookAt = new Vector3(look[0].GetSingle(), look[1].GetSingle(), look[2].GetSingle());
        args.LandingType = edit.GetProperty("landingType").GetByte();
        args.MusicURL = edit.GetProperty("musicUrl").GetString();
        args.MediaURL = edit.GetProperty("mediaUrl").GetString();
        args.MediaID = new UUID(edit.GetProperty("mediaId").GetString());
        args.MediaAutoScale = edit.GetProperty("mediaAutoScale").GetByte();
        args.PassPrice = edit.GetProperty("passPrice").GetInt32();
        args.PassHours = edit.GetProperty("passHours").GetSingle();
        args.SnapshotID = new UUID(edit.GetProperty("snapshotId").GetString());
        return args;
    }

    /// <summary>
    /// The whole-region bitmap: the seeded parcel is the 256 m parcel, so
    /// every cell is the parcel's, as the parcel-props oracle's "all" cells
    /// are.
    /// </summary>
    static bool[,] FullRegion()
    {
        var bitmap = new bool[256, 256];
        for (int x = 0; x < 256; x++)
        {
            for (int y = 0; y < 256; y++)
                bitmap[x, y] = true;
        }
        return bitmap;
    }

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    /// <summary>The `[Startup]` keys <c>DefaultPermissionsModule.Initialise</c> reads.</summary>
    record Settings(
        string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true,
        bool allow_grid_gods = true,
        bool region_owner_is_god = false,
        bool region_manager_is_god = false,
        bool force_grid_gods_only = false,
        bool automatic_gods = false,
        bool implicit_gods = false,
        bool propagate_permissions = true)
    {
        public IConfigSource Config()
        {
            var config = new IniConfigSource();
            var startup = config.AddConfig("Startup");
            foreach (var setting in JsonSerializer.SerializeToElement(this).EnumerateObject())
                startup.Set(setting.Name, setting.Value.ToString());
            return config;
        }
    }

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }
}

/// <summary>The recording proxy the parcel-props oracle uses for its services.</summary>
public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read)
        where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}