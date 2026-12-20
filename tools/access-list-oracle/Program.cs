// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Reflection;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.World.MoneyModule;
using OpenSim.Services.Interfaces;

namespace Ferroan.AccessListOracle;

/// <summary>
/// Observations of the pinned parcel access and ban list paths at Pin10
/// 7dbaf74dd6: <c>LandManagementModule.ClientOnParcelAccessListRequest</c>
/// (LandManagementModule.cs 672-681) into <c>LandObject.SendAccessList</c>
/// (LandObject.cs 1075-1113), and
/// <c>ClientOnParcelAccessListUpdateRequest</c> (683-730) into
/// <c>LandObject.UpdateAccessList</c> (1115-1172).
/// </summary>
/// <remarks>
/// Every case drives the real <c>LandManagementModule</c> — initialised,
/// added to a real <c>Scene</c> and region-loaded the way
/// <c>RegionServer.cs</c> does — over a real <c>LandObject</c> added through
/// the module's own <c>AddLandObject</c>, with the real
/// <c>DefaultPermissionsModule</c> installed through <c>Initialise</c> and
/// <c>AddRegion</c> (the path that wires <c>CanEditParcelProperties</c> into
/// the scene's permission event, PermissionsModule.cs 241, 273). The
/// land-object-updated event is counted, and the stored
/// <c>LandData</c> is read back after every call, so the record shows both
/// the lists the parcel holds and whether the pin's <c>UpdateLandObject</c>
/// (721-723) ran. The wire section rebuilds each reply packet with the
/// pinned OpenMetaverse classes the way <c>LLClientView.SendLandAccessListData</c>
/// (LLClientView.cs 6895-6920) does and serialises it with the pin's own
/// <c>Packet.ToBytes</c> and <c>Helpers.ZeroEncode</c> — the same two calls
/// the send path reaches through <c>LLUDPServer.SendPacket</c> (706) and
/// <c>SendPacketData</c> (763-794). Nothing here reimplements a decision.
/// </remarks>
static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID ParcelGroup = Id("f1");
    static readonly UUID AgentA = Id("c1");
    static readonly UUID AgentB = Id("c2");
    static readonly UUID AgentC = Id("c3");
    static readonly UUID AgentD = Id("c4");
    static readonly UUID AgentE = Id("c5");
    static readonly UUID AgentF = Id("c6");
    static readonly UUID AgentG = Id("c7");
    static readonly UUID AgentH = Id("c8");
    static readonly UUID Banned = Id("b2");
    static readonly UUID Session = Id("5e1");

    const int RegionSize = 256;

    /// <summary>
    /// <c>LandData</c>'s own default flags (LandData.cs 60-64), the value the
    /// parcel-props oracle uses too: bit 9 (<c>ParcelFlags.UseAccessList</c>,
    /// 512) and bit 10 (<c>ParcelFlags.UseBanList</c>, 1024) are both off, so
    /// the update's <c>|=</c> and the clear-all's <c>&amp;= ~</c> are each
    /// observable on a parcel that starts from it.
    /// </summary>
    const uint BaseFlags = 0x2800_204b;

    static readonly (string Name, UUID Id)[] Users =
    [
        ("estateOwner", EstateOwner),
        ("manager", Manager),
        ("parcelOwner", ParcelOwner),
        ("stranger", Stranger),
        ("parcelGroup", ParcelGroup),
        ("agentA", AgentA),
        ("agentB", AgentB),
        ("agentC", AgentC),
        ("agentD", AgentD),
        ("agentE", AgentE),
        ("agentF", AgentF),
        ("agentG", AgentG),
        ("agentH", AgentH),
        ("banned", Banned),
        ("zero", UUID.Zero),
    ];

    static UUID User(string name) => name switch
    {
        "estateOwner" => EstateOwner,
        "manager" => Manager,
        "parcelOwner" => ParcelOwner,
        "stranger" => Stranger,
        "parcelGroup" => ParcelGroup,
        "agentA" => AgentA,
        "agentB" => AgentB,
        "agentC" => AgentC,
        "agentD" => AgentD,
        "agentE" => AgentE,
        "agentF" => AgentF,
        "agentG" => AgentG,
        "agentH" => AgentH,
        "banned" => Banned,
        "zero" => UUID.Zero,
        _ => throw new InvalidOperationException($"unknown user {name}"),
    };

    static string NameOf(UUID id) => Users.FirstOrDefault(u => u.Id == id).Name
        ?? throw new InvalidOperationException($"unrecorded agent {id}");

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

    /// <summary>One seeded <c>LandAccessEntry</c>. <paramref name="ExpiresOffset"/>
    /// is seconds from the case's seed instant, and null is the absolute 0 —
    /// the never-expiring row 1085 keeps on its second test; the fixture
    /// stores offsets, so a regenerated run records the same file. A zero
    /// offset is the row whose expiry equals the seed instant, which 1085's
    /// <c>&gt; now</c> refuses at any drift; keep the positive offsets at a
    /// minute or more, so a second boundary between the seed and the call
    /// cannot flip the row's own classification.</summary>
    record Seed(string Agent, int? ExpiresOffset, uint Flags);

    /// <summary>One <c>ParcelAccessListRequest</c> (672-681). The pin's
    /// <c>SendAccessList</c> reads neither the flags nor the sequence
    /// (1075-1077), and a case may send any value to show it.</summary>
    record Request(uint Flags = 0, int SequenceId = 0, int? LandLocalId = null);

    /// <summary>One packet block as <c>HandleParcelAccessListUpdate</c>
    /// (LLClientView.cs 10846-10872) reads it: the ID, the Time and the
    /// block's own Flags. The stored entry takes the packet's masked flags,
    /// not the block's (LandObject.cs 1157-1162), so the two differ on
    /// purpose wherever the case is not a plain bucket.</summary>
    record Entry(string Agent, int? ExpiresOffset, uint BlockFlags);

    /// <summary>One <c>ParcelAccessListUpdate</c> (683-730).</summary>
    record Update(uint Flags, string Transaction, List<Entry> Entries = null);

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        // Who sends the packet. "owner", "estate-owner", "manager", "admin",
        // "stranger", or "stranger" plus "member".
        string Actor = "owner",
        bool Member = false,
        ulong Powers = 0,
        int UserLevel = 0,
        bool GroupOwned = false,
        string GroupId = null,
        string OwnerId = null,
        // The parcel's flags before the case; null keeps LandData's own
        // default, the same value every case sets explicitly.
        uint? SeedFlags = null,
        List<Seed> Seed = null,
        bool TaxFree = false,
        bool EstateManagers = false,
        // The region runs without a `DefaultPermissionsModule`, so
        // `Scene.Permissions` finds no handler and answers true
        // (Scene.Permissions.cs 911-923, 942-953).
        bool NoPermissionsModule = false,
        Request Request = null,
        List<Update> Updates = null);

    /// <summary>One wire packet input: the arguments
    /// <c>SendLandAccessListData</c> (6895-6920) takes, with the block values
    /// fixed so the recorded bytes regenerate exactly.</summary>
    record WireCase(string Id, string Agent, uint Flags, int LocalId, List<WireEntry> Entries);

    record WireEntry(string Agent, int Time, uint BlockFlags);

    static readonly Case[] Cases =
    [
        // ---- the request: both lists, expired rows, the zero entry ----
        // Every bucket rule in one case: a future access row, the never-
        // expiring ban row, an expired access row, an access row whose expiry
        // equals the seed instant (1085 keeps `> now || == 0`, so the row is
        // gone at any drift), an experience row (flags 8) and a `Both` row
        // (flags 3) that no bucket takes (1087-1094 compare with `==`). The
        // two unbucketed rows are never-expiring, so their absence is the
        // bucket test's, not the expiry's.
        new("both-lists",
            Seed:
            [
                new("agentA", 3600, 1),
                new("banned", null, 2),
                new("agentB", -60, 1),
                new("agentC", 0, 1),
                new("agentD", null, 8),
                new("agentE", null, 3),
            ],
            Request: new()),
        // An empty parcel answers each list as the single zero entry
        // (1098-1112), the block's flags the bucket's (6911).
        new("empty-lists", Request: new()),
        // One side empty, one side not.
        new("only-access", Seed: [new("agentA", 86400, 1)], Request: new()),
        new("only-ban", Seed: [new("banned", null, 2)], Request: new()),
        // Everything expired: both lists are the zero entry.
        new("expired-only",
            Seed: [new("agentA", -3600, 1), new("banned", -1, 2)],
            Request: new()),
        // The stored order travels: three access rows and two ban rows, all
        // unexpired, come back in the order the parcel holds them. Never-
        // expiring and far-future rows mix, so the order is the only thing
        // the reply can get wrong.
        new("stored-order",
            Seed:
            [
                new("agentF", null, 1),
                new("agentA", 3600, 1),
                new("banned", null, 2),
                new("agentG", 3600, 1),
                new("agentH", null, 2),
            ],
            Request: new()),
        // A missing parcel answers nothing (`land?.`, 680): no reply rows.
        new("unknown-parcel", Request: new(0, 0, 999)),
        // The packet's flags and sequence reach a method that reads neither
        // (1075-1077): the full mask and a nonzero sequence answer the same
        // reply as zeros would.
        new("request-flags-ignored",
            Seed: [new("agentA", null, 1)],
            Request: new(0x1B, 42)),
        // A far-future row stays; the never-expiring row stays on its own test.
        new("far-future",
            Seed: [new("agentA", 31536000, 1), new("agentB", null, 2)],
            Request: new()),

        // ---- the update: the Use flags, the clear, the gates ----
        // The first packet on a transaction clears before adding (1124-1130):
        // the seeded access row goes, the new one stores under the packet's
        // masked flags, and UseAccessList (512) turns on over the base.
        new("access-update-turns-on-use-flag",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Updates: [new(1, "t1", [new("agentB", 3600, 1)])]),
        // The ban side: UseBanList (1024) turns on.
        new("ban-update-turns-on-use-flag",
            SeedFlags: BaseFlags,
            Seed: [new("banned", 0, 2)],
            Updates: [new(2, "t1", [new("agentB", 3600, 2)])]),
        // The stored flags are the packet's masked word (1161), not the
        // block's: two blocks with different flags store under 3 alike, and
        // both Use bits turn on.
        new("combined-flags-store-masked-word",
            SeedFlags: BaseFlags,
            Updates: [new(3, "t1", [new("agentA", 0, 1), new("banned", 0, 2)])]),
        // The delete all command (1141-1151): the zero agent removes the
        // matching rows and clears the matching Use bit, and leaves the other
        // list's rows and bit alone.
        new("clear-all-access",
            SeedFlags: BaseFlags | 512 | 1024,
            Seed: [new("agentA", 0, 1), new("banned", 0, 2)],
            Updates: [new(1, "t1", [new("zero", 0, 1)])]),
        new("clear-all-ban",
            SeedFlags: BaseFlags | 512 | 1024,
            Seed: [new("agentA", 0, 1), new("banned", 0, 2)],
            Updates: [new(2, "t1", [new("zero", 0, 2)])]),
        // The mask gate (689-690): flags 0 and flags 4 store nothing.
        new("mask-gate-zero",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Updates: [new(0, "t1", [new("agentB", 0, 1)])]),
        new("mask-gate-outside",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Updates: [new(4, "t1", [new("agentB", 0, 1)])]),
        // Flags 5 masks to 1: the access bit alone runs, and the stored flags
        // are 1, not 5.
        new("mask-mixed-5",
            SeedFlags: BaseFlags,
            Updates: [new(5, "t1", [new("agentA", 0, 5)])]),
        // The estate's TaxFree (692-693): the update returns before the
        // lookup, so the stored lists and flags stay.
        new("tax-free-keeps-stored",
            SeedFlags: BaseFlags | 512,
            Seed: [new("agentA", 0, 1)],
            TaxFree: true,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        // The permission gate (716-717): a stranger is refused, the estate
        // manager is refused (the handler passes allowManager false, and the
        // helper drops it anyway — TB233), the administrator passes.
        new("stranger-refused",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Actor: "stranger",
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("estate-manager-refused",
            SeedFlags: BaseFlags,
            EstateManagers: true,
            Actor: "manager",
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("admin-stores",
            SeedFlags: BaseFlags,
            Actor: "admin",
            UserLevel: 200,
            Updates: [new(2, "t1", [new("banned", 0, 2)])]),
        // The group path (GenericParcelOwnerPermission 1143-1144): a member
        // of the group-owned parcel's group with the asked power passes; a
        // member without it is refused; the ban power passes the ban bit.
        new("group-member-allowed",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("group-member-wrong-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("group-member-ban-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(2, "t1", [new("agentB", 0, 2)])]),
        // With no permissions module the handler-less Scene.Permissions
        // answers true (942-953) and a stranger's update stores.
        new("stranger-no-permissions-module-stores",
            SeedFlags: BaseFlags,
            Actor: "stranger",
            NoPermissionsModule: true,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),

        // ---- the transaction (1124-1152) ----
        // The second packet on the same transaction appends without clearing.
        new("transaction-append",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(1, "t1", [new("agentB", 0, 1)]),
            ]),
        // A new transaction id clears the first's rows before adding.
        new("transaction-new-id-clears",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(1, "t2", [new("agentB", 0, 1)]),
            ]),
        // The cache tracks each flags word on its own: the ban packet's id
        // does not suppress the next access packet's clear, and reusing the
        // first packet's id appends to the access rows.
        new("transaction-per-flags",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(2, "t2", [new("banned", 0, 2)]),
                new(1, "t1", [new("agentC", 0, 1)]),
            ]),
        // The delete all removes the transaction entry (1149): the next
        // packet on the same id is again a first packet, so the zero agent
        // clears again instead of storing a zero row.
        new("clear-all-removes-transaction",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("zero", 0, 1)]),
                new(1, "t1", [new("zero", 0, 1)]),
            ]),
        // Inside an open transaction the zero agent is an ordinary row: the
        // delete-all test runs only on the first packet (1128, 1142).
        new("zero-agent-row-within-transaction",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(1, "t1", [new("zero", 0, 1)]),
            ]),
        // The ban update leaves the access bit on: `|=` (1168-1171), not `=`.
        new("ban-update-keeps-access-bit",
            SeedFlags: BaseFlags | 512,
            Updates: [new(2, "t1", [new("banned", 0, 2)])]),

        // ---- the experience flags (Q662, P5.4b) ----
        // The shared handler masks 8 and 0x10 like any other bit and stores
        // the rows under the packet's word; no Use bit belongs to them
        // (1145-1148, 1168-1171 test only the access and ban bits). The two
        // owner cases record the storage; the member cases record the powers
        // the row names — flag 8 asks LandManageAllowed (536870912, 708-709)
        // and flag 0x10 asks LandManageBanned (1073741824, 710-711) — one
        // power per member, so a transposed pair, a dropped bit or a fold
        // accepting any asked power moves the record. IsGroupMember's
        // (held & powers) == powers (PermissionsModule.cs 539) makes the
        // 0x18 pair ask both powers at once.
        new("experience-allow-stores",
            SeedFlags: BaseFlags,
            Actor: "owner",
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        new("experience-block-stores",
            SeedFlags: BaseFlags,
            Actor: "owner",
            Updates: [new(0x10, "t1", [new("agentE", 0, 0x10)])]),
        // The allow entry through the group rule: a member of the
        // group-owned parcel's group holding LandManageAllowed only stores
        // under 8, and the parcel's flags stand.
        new("experience-allow-member-allowed-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        // The allow bit asks LandManageAllowed, which this member — holding
        // the block power only — does not: refused (716-717), the seeded
        // access row stands and the parcel is never updated (no
        // LandObjectUpdated event, 723).
        new("experience-allow-member-block-power",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        // The mirror: a member holding LandManageBanned only stores the block
        // entry under 0x10, and the parcel's flags stand.
        new("experience-block-member-banned-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(0x10, "t1", [new("agentE", 0, 0x10)])]),
        // The mirror's refusal: the block bit asked by a member holding
        // LandManageAllowed only. It lacks the power the bit asks (710-711),
        // so 716-717 refuses and the seeded access row stands.
        new("experience-block-member-allowed-power",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(0x10, "t1", [new("agentE", 0, 0x10)])]),
        // A stranger holds no power at all: the allow bit refuses as the
        // access bit does.
        new("experience-allow-stranger-refused",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Actor: "stranger",
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        // Flags 0x9 (access and experience allow) ask one power — both bits
        // map to LandManageAllowed — and store under the masked word 9, which
        // turns UseAccessList on; the block's own flag (8) never reaches the
        // row (1157-1162).
        new("experience-mixed-9-allowed-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(9, "t1", [new("agentD", 0, 8)])]),
        // Flags 0x18 ask both powers: a member holding only one is refused
        // (539's fold), and a member holding both stores under 0x18 with no
        // Use bit belonging to it.
        new("experience-mixed-18-allowed-only-refused",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(0x18, "t1", [new("agentD", 0, 0x18)])]),
        new("experience-mixed-18-both-powers-stores",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912 | 1073741824,
            Updates: [new(0x18, "t1", [new("agentD", 0, 0x18)])]),
        // The lone zero agent on flag 8 (1141-1151): the flag-8 row goes and
        // the 0x10 row stands beside the access and ban rows, with both Use
        // bits the seed carried — 1145-1148 test only the access and ban
        // bits, so a flag-8 clear moves neither.
        new("clear-all-experience",
            SeedFlags: BaseFlags | 512 | 1024,
            Seed:
            [
                new("agentA", 0, 1),
                new("banned", 0, 2),
                new("agentD", 0, 8),
                new("agentE", 0, 0x10),
            ],
            Updates: [new(8, "t1", [new("zero", 0, 8)])]),
        // The first packet of a flag-8 transaction clears the rows whose
        // stored flags touch 8 (1132-1139) — the flag-8 row and the mixed
        // word stored under 9 both go, 9 & 8 being 8, where an equality clear
        // would have left the mixed word — keeps the access row and the block
        // row, and appends the packet's two entries under 8.
        new("experience-transaction-clear-masks",
            SeedFlags: BaseFlags,
            Seed:
            [
                new("agentA", 0, 1),
                new("agentD", 0, 8),
                new("agentF", 0, 9),
                new("agentE", 0, 0x10),
            ],
            Updates: [new(8, "t1", [new("agentB", 0, 8), new("agentC", 0, 8)])]),
        // What the viewer sees of the stored experience rows: the pin buckets
        // 8 and 0x10 into the allowed and blocked lists (1091-1094) and sends
        // neither, so the reply carries only the access and ban buckets. The
        // experience rows never expire, so their absence is the bucket test's,
        // not 1085's.
        new("experience-rows-not-sent",
            Seed:
            [
                new("agentA", null, 1),
                new("banned", null, 2),
                new("agentD", null, 8),
                new("agentE", null, 0x10),
            ],
            Request: new()),
    ];

    /// <summary>
    /// The wire cases: fixed inputs, so the recorded bytes regenerate exactly.
    /// Each mirrors a shape <c>SendAccessList</c> produces — an empty bucket's
    /// single zero entry (1100, 1108) and filled buckets (1104, 1112) — with
    /// the times fixed at values that need no clock.
    /// </summary>
    static readonly WireCase[] WireCases =
    [
        new("wire-access-empty", "parcelOwner", 1, 7, [new("zero", 0, 1)]),
        new("wire-ban-empty", "parcelOwner", 2, 7, [new("zero", 0, 2)]),
        new("wire-access-filled", "parcelOwner", 1, 7,
            [new("agentA", 0, 1), new("agentB", 1700000000, 1)]),
        new("wire-ban-filled", "stranger", 2, 3,
            [new("banned", 1, 2), new("agentC", 2147483647, 2)]),
        new("wire-many-entries", "parcelOwner", 1, 1,
            [new("agentA", 0, 1), new("agentB", 0, 1), new("agentC", 0, 1), new("agentD", 0, 1)]),
    ];

    /// <summary>One <c>ClientParcelBuyPass</c> (LandManagementModule.cs
    /// 556-669) input. The target is always the sender: <c>HandleParcelBuyPass</c>
    /// (LLClientView.cs 8946-8956) invokes the event with the circuit's own
    /// <c>m_agentId</c>, never the packet's <c>AgentData.AgentID</c>, so the
    /// actor is both the sender and the target. <see cref="PassHours"/> and
    /// <see cref="PassPrice"/> leave the LandData default (0, 0) when null;
    /// <see cref="SeedFlags"/> leaves LandData's own default flags.
    /// <see cref="Money"/> names the region's money module: <c>"none"</c>
    /// registers nothing, <c>"shipped"</c> registers the pin's own
    /// <c>SampleMoneyModule</c> behind the recorder, <c>"not-covered"</c> and
    /// <c>"move-failed"</c> register a recorder that answers false where the
    /// shipped module always answers true (an input the shipped module never
    /// gives, which the pin's code must still handle), and
    /// <c>"disabled-module"</c> initialises the shipped module with an
    /// <c>[Economy]</c> section naming another module and runs its
    /// <c>AddRegion</c>, which registers nothing (SampleMoneyModule.cs
    /// 248-263, 130-132).</summary>
    record PassCase(
        string Id,
        string Actor = "stranger",
        float? PassHours = null,
        int? PassPrice = null,
        uint? SeedFlags = null,
        bool GroupOwned = false,
        string OwnerId = null,
        bool TaxFree = false,
        List<Seed> Seed = null,
        string Money = "none",
        int? LandLocalId = null);

    /// <summary>The pass cases. The flags of every granting case carry
    /// <c>ParcelFlags.UsePassList</c> (2048) over the base, so the unset-flag
    /// refusal has its complement; the seed offsets read from the instant the
    /// handler's own <c>Util.UnixTimeSinceEpoch()</c> (599) takes, which the
    /// run pins to one second per attempt (see <c>ObservePass</c>).</summary>
    static readonly PassCase[] PassCases =
    [
        // ---- the silent refusals (564-588): no alert, no event, no entry ----
        // PassHours 0 (571-572) before anything else that could speak.
        new("pass-hours-zero",
            PassHours: 0f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // The owner buying the parcel's own pass (574-575).
        new("owner-refused",
            Actor: "owner", PassHours: 2f,
            SeedFlags: BaseFlags | 2048),
        // The estate's TaxFree (577-578).
        new("tax-free-refused",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            TaxFree: true,
            Money: "shipped"),
        // UsePassList unset (587-588): the base flags carry no 2048 bit.
        new("use-pass-list-unset",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags,
            Money: "shipped"),
        // A missing parcel answers nothing (564-565), with no warning: the
        // update path's 726-729 log belongs to the update.
        new("unknown-parcel",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            LandLocalId: 999),
        // The check order the silent refusals fix: the owner runs before the
        // group-owned alert (574 before 581), and TaxFree before it too
        // (577 before 581).
        new("owner-group-owned-silent",
            Actor: "owner", GroupOwned: true,
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        new("tax-free-group-owned-silent",
            GroupOwned: true,
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            TaxFree: true,
            Money: "shipped"),
        // TaxFree before the already-allowed alert (577 before 604): the
        // never-expiring row stays and nothing speaks.
        new("tax-free-already-silent",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            TaxFree: true,
            Seed: [new("stranger", null, 1)],
            Money: "shipped"),

        // ---- the alert refusals ----
        // The group-owned alert (581-585), spelling and all, asked with the
        // Use bit unset so the case also fixes the order (581 before 587).
        new("group-owned-alert",
            GroupOwned: true,
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags,
            Money: "shipped"),
        // The never-expiring row (604-608): absolute 0, not an offset.
        new("already-has-access",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", null, 1)],
            Money: "shipped"),
        // The quarter rule (610-623) in its three forms. The thresholds:
        // PassHours 1 -> expires 3600, threshold (int)(0.25*3600+0.5) = 900;
        // PassHours 3 -> expires 10800, threshold 2700; PassHours 0.05 ->
        // expires 180, threshold 45.
        new("quarter-hours",
            PassHours: 3f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 9000, 1)],
            Money: "shipped"),
        new("quarter-hours-repeating",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 4800, 1)],
            Money: "shipped"),
        new("quarter-minutes",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 1800, 1)],
            Money: "shipped"),
        new("quarter-minutes-boundary-over",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 901, 1)],
            Money: "shipped"),
        new("quarter-seconds",
            PassHours: 0.05f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 50, 1)],
            Money: "shipped"),
        // currenttime == threshold is not ">": the pass buys and the row's
        // remainder joins the new expiry (611, 632-633).
        new("quarter-boundary-equal-grants",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 900, 1)],
            Money: "shipped"),
        // The FindIndex predicate is flags equality with Access (592-598): a
        // Both row (3) and a Ban row (2) of the target are not matches, so
        // the purchase adds a second row for the target and keeps the stored
        // order of the others.
        new("both-row-not-access",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 3600, 3), new("agentB", 86400, 1)],
            Money: "shipped"),
        new("ban-row-not-access",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 3600, 2)],
            Money: "shipped"),

        // ---- the grants ----
        // Price 0 grants without asking the module (635: cost != 0 fails).
        new("price-zero-grants",
            PassHours: 2f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        new("price-zero-no-module",
            PassHours: 2f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048),
        // Fractional hours: (int)(3600.0*0.5+0.5) = 1800 (600).
        new("fractional-pass-hours-expires",
            PassHours: 0.5f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // The section 5 grant: priced, no module registered (663-668).
        new("priced-no-module-grants",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048),
        // The disabled module registers nothing, so the priced pass takes the
        // same grant (AddRegion's m_enabled guard, 130-132).
        new("disabled-module-grants",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "disabled-module"),
        // The shipped module: AmountCovered true, MoveMoney true with the
        // LandPassSale type and the description's spelling, the entry stores,
        // and GetBalance stays 0 (634-661, SampleMoneyModule.cs 780-795,
        // 864-871).
        new("priced-shipped-moves-money",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        new("priced-shipped-fractional-description",
            PassHours: 1.5f, PassPrice: 100,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // A PassHours exactly on the description's rounding tie: 0.0625 is
        // binary-exact, so "0.###" must round it, and the two runtimes do
        // not always round the same way. The pin's answer, measured here,
        // is what the port reproduces.
        new("description-tie",
            PassHours: 0.0625f, PassPrice: 100,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // The remainder joins the expiry and the replaced row moves to the
        // end (656-658): the seed holds the target's row first and another
        // agent's after it.
        new("accumulate-remaining",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 300, 1), new("agentB", 86400, 1)],
            Money: "shipped"),
        // A past expiry is not "> 0": no remainder joins (632-633), and the
        // old row still goes (656-657).
        new("expired-row-no-accumulate",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", -600, 1), new("agentB", 86400, 1)],
            Money: "shipped"),
        // The two money-path alerts (642-654): both modal, both store nothing.
        new("not-covered-alert",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 300, 1)],
            Money: "not-covered"),
        new("move-failed-alert",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "move-failed"),
    ];

    /// <summary>The recording stand-in for the region's <c>IMoneyModule</c>.
    /// In shipped mode every answer delegates to the pin's own
    /// <c>SampleMoneyModule</c> instance, so the recorded answers are the
    /// module's (AmountCovered true, MoveMoney true, GetBalance 0); the
    /// failure modes answer false themselves, which the shipped module never
    /// does. The calls the handler makes are recorded with their arguments;
    /// nothing else the interface declares is reached by 556-669, and a call
    /// to one of those throws.</summary>
    sealed class MoneyProbe : IMoneyModule
    {
        readonly SampleMoneyModule shipped;
        readonly bool coveredAnswer;
        readonly bool moveAnswer;

        public MoneyProbe(bool shippedMode, bool covered, bool moved)
        {
            // The shipped module's stubs read no configuration (780-795,
            // 864-871), so the instance is never initialised; the failure
            // modes answer without a delegate at all.
            shipped = shippedMode ? new SampleMoneyModule() : null;
            coveredAnswer = covered;
            moveAnswer = moved;
        }

        public List<object> Calls { get; } = [];

        public bool AmountCovered(UUID agentID, int amount)
        {
            Calls.Add(new
            {
                method = "amount_covered",
                agent = NameOf(agentID),
                amount = amount,
            });
            return shipped is not null ? shipped.AmountCovered(agentID, amount) : coveredAnswer;
        }

        public bool MoveMoney(UUID fromUser, UUID toUser, int amount, MoneyTransactionType type, string text)
        {
            Calls.Add(new
            {
                method = "move_money",
                agent = NameOf(fromUser),
                to = NameOf(toUser),
                amount = amount,
                type = (int)type,
                text = text,
            });
            return shipped is not null ? shipped.MoveMoney(fromUser, toUser, amount, type, text) : moveAnswer;
        }

        public int GetBalance(UUID agentID) => shipped is not null ? shipped.GetBalance(agentID) : 0;

        public bool ObjectGiveMoney(UUID objectID, UUID fromID, UUID toID, int amount, UUID txn, out string reason)
            => throw Unexpected(nameof(ObjectGiveMoney));

        public bool UploadCovered(UUID agentID, int amount) => throw Unexpected(nameof(UploadCovered));

        public void ApplyCharge(UUID agentID, int amount, MoneyTransactionType type, string extraData = "")
            => throw Unexpected(nameof(ApplyCharge));

        public void ApplyUploadCharge(UUID agentID, int amount, string text)
            => throw Unexpected(nameof(ApplyUploadCharge));

        public void MoveMoney(UUID fromUser, UUID toUser, int amount, string text)
            => throw Unexpected(nameof(MoveMoney));

        public int UploadCharge => shipped?.UploadCharge ?? 0;

        public int GroupCreationCharge => shipped?.GroupCreationCharge ?? 0;

        public event ObjectPaid OnObjectPaid
        {
            add { }
            remove { }
        }
    }

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    static object Observe(Case c)
    {
        UUID actor = ActorId(c.Actor);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            info.EstateSettings.AddEstateManager(Manager);
        info.EstateSettings.TaxFree = c.TaxFree;

        var config = new Settings().Config();
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[0] == Scope && (UUID)a[1] == actor
                ? new UserAccount { UserLevel = c.UserLevel }
                : throw Unexpected(m)));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
        {
            if (m != "GetMembershipData" || a.Length != 2)
                throw Unexpected(m);
            return c.Member && MemberOf(c, (UUID)a[0])
                ? new GroupMembershipData { GroupPowers = c.Powers }
                : null;
        }));

        if (!c.NoPermissionsModule)
        {
            var module = new DefaultPermissionsModule();
            module.Initialise(config);
            module.AddRegion(scene);
            if (scene.RequestModuleInterface<IPermissionsModule>() != module)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");
        }

        // The console the module's RegisterCommands (2698+) writes to.
        var commands = new RecordingCommands();
        MainConsole.Instance = InputProxy.For<ICommandConsole>((m, a) => m switch
        {
            "get_Commands" => commands,
            _ => throw Unexpected(m),
        });

        var land = new LandData
        {
            GlobalID = Id("d1"),
            LocalID = 1,
            Name = "Your Parcel",
            Description = "",
            OwnerID = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId),
            GroupID = c.GroupId is null ? UUID.Zero : new UUID(c.GroupId),
            IsGroupOwned = c.GroupOwned,
            Flags = c.SeedFlags ?? BaseFlags,
        };
        // The seed instant every offset reads from. SendAccessList takes its
        // own reading at the call (1078); the case's offsets keep the two
        // readings' answers identical (fixtures/access-list/README.md).
        int seedNow = Util.UnixTimeSinceEpoch();
        foreach (Seed s in c.Seed ?? [])
        {
            land.ParcelAccessList.Add(new LandAccessEntry
            {
                AgentID = User(s.Agent),
                Expires = s.ExpiresOffset is { } offset
                    ? unchecked(seedNow + offset)
                    : 0,
                Flags = (AccessList)s.Flags,
            });
        }

        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap("all") };
        var landModule = new LandManagementModule();
        landModule.Initialise(config);
        landModule.AddRegion(scene);
        landModule.RegionLoaded(scene);
        ILandObject added = landModule.AddLandObject(parcel);
        if (added is null)
            throw new InvalidOperationException("AddLandObject refused the parcel");
        int localId = added.LandData.LocalID;

        // The pin's UpdateLandObject (721-723, 252-275) swaps the land
        // object's LandData and triggers the updated event, which is the
        // added event (EventManager.cs 2057-2060). Count it from here, past
        // AddLandObject's own trigger.
        int events = 0;
        scene.EventManager.OnLandObjectAdded += _ => events++;

        var replies = new List<(List<LandAccessEntry> Entries, uint Flag, int LocalId)>();
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "SendLandAccessListData" => RecordSend(replies, a),
            "get_AgentId" => actor,
            _ => throw Unexpected(m),
        });

        object[] requestRecord = null;
        if (c.Request is { } request)
        {
            landModule.ClientOnParcelAccessListRequest(
                actor, Session, request.Flags, request.SequenceId,
                request.LandLocalId ?? localId, client);
            requestRecord = replies
                .Select(r => (object)new
                {
                    flags = r.Flag,
                    localId = r.LocalId,
                    entries = r.Entries
                        .Select(e => new
                        {
                            agent = NameOf(e.AgentID),
                            expiresOffset = e.Expires == 0
                                ? (int?)null
                                : unchecked(e.Expires - seedNow),
                            entryFlags = (uint)e.Flags,
                        })
                        .ToArray(),
                })
                .ToArray();
        }

        var steps = new List<object>();
        foreach (Update u in c.Updates ?? [])
        {
            LandData before = parcel.LandData;
            int eventsBefore = events;
            var entries = (u.Entries ?? [])
                .Select(e => new LandAccessEntry
                {
                    AgentID = User(e.Agent),
                    Expires = e.ExpiresOffset is { } offset
                        ? unchecked(seedNow + offset)
                        : 0,
                    Flags = (AccessList)e.BlockFlags,
                })
                .ToList();
            landModule.ClientOnParcelAccessListUpdateRequest(
                actor, u.Flags, TransactionId(u.Transaction), localId, entries, client);
            LandData after = parcel.LandData;
            steps.Add(new
            {
                flags = after.Flags,
                access = after.ParcelAccessList
                    .Select(e => new
                    {
                        agent = NameOf(e.AgentID),
                        expiresOffset = e.Expires == 0
                            ? (int?)null
                            : unchecked(e.Expires - seedNow),
                        flags = (uint)e.Flags,
                    })
                    .ToArray(),
                updateLandObject = !ReferenceEquals(before, after),
                landObjectUpdatedEvents = events - eventsBefore,
            });
        }

        return new
        {
            id = c.Id,
            localId,
            replies = requestRecord,
            steps = steps.ToArray(),
        };
    }

    /// <summary>One observation of <c>ClientParcelBuyPass</c> (556-669). The
    /// scene, the module and the parcel are built the way <c>Observe</c>
    /// builds them, minus the permissions module the handler never asks for.
    /// The seed offsets and every recorded expiry read from the instant the
    /// handler's own <c>Util.UnixTimeSinceEpoch()</c> (599) takes: the run
    /// reads <c>t1</c> immediately before the call and again immediately
    /// after, and retries the case while the two differ, so <c>t1</c> is the
    /// handler's reading exactly and the recording carries no
    /// second-boundary drift. The money path's thread-pool delegate (637-661)
    /// runs on the calling thread through the pin's own
    /// <c>FireAndForgetMethod.RegressionTest</c> (Util.cs 3379-3388,
    /// 3435-3437), which Main sets, so the recorded state is the state after
    /// the delegate ran.</summary>
    static object ObservePass(PassCase c)
    {
        UUID actor = ActorId(c.Actor);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.TaxFree = c.TaxFree;

        var config = new Settings().Config();
        var scene = new FixtureScene(info, config);

        // The console the module's RegisterCommands (2698+) writes to.
        var commands = new RecordingCommands();
        MainConsole.Instance = InputProxy.For<ICommandConsole>((m, a) => m switch
        {
            "get_Commands" => commands,
            _ => throw Unexpected(m),
        });

        var land = new LandData
        {
            GlobalID = Id("d1"),
            LocalID = 1,
            Name = "Your Parcel",
            Description = "",
            OwnerID = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId),
            GroupID = UUID.Zero,
            IsGroupOwned = c.GroupOwned,
            Flags = c.SeedFlags ?? BaseFlags,
            PassHours = c.PassHours ?? 0f,
            PassPrice = c.PassPrice ?? 0,
        };

        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap("all") };
        var landModule = new LandManagementModule();
        landModule.Initialise(config);
        landModule.AddRegion(scene);
        landModule.RegionLoaded(scene);
        ILandObject added = landModule.AddLandObject(parcel);
        if (added is null)
            throw new InvalidOperationException("AddLandObject refused the parcel");
        int localId = added.LandData.LocalID;

        // The grant's TriggerLandObjectUpdated (659, 668) is the added event
        // (EventManager.cs 2057-2060), counted here past AddLandObject's own.
        int events = 0;
        scene.EventManager.OnLandObjectAdded += _ => events++;

        MoneyProbe money = null;
        switch (c.Money)
        {
            case "none":
                break;
            case "shipped":
                money = new MoneyProbe(shippedMode: true, covered: true, moved: true);
                scene.RegisterModuleInterface<IMoneyModule>(money);
                break;
            case "not-covered":
                money = new MoneyProbe(shippedMode: false, covered: false, moved: true);
                scene.RegisterModuleInterface<IMoneyModule>(money);
                break;
            case "move-failed":
                money = new MoneyProbe(shippedMode: false, covered: true, moved: false);
                scene.RegisterModuleInterface<IMoneyModule>(money);
                break;
            case "disabled-module":
                // The shipped module under a section naming another module:
                // ReadConfigAndPopulate (248-263) disables it and AddRegion's
                // guard (130-132) registers nothing, so the handler's
                // RequestModuleInterface (634) finds no module.
                var disabled = new SampleMoneyModule();
                disabled.Initialise(DisabledMoneyConfig());
                disabled.AddRegion(scene);
                break;
            default:
                throw new InvalidOperationException($"unknown money mode {c.Money}");
        }
        bool moduleRegistered = scene.RequestModuleInterface<IMoneyModule>() is not null;

        var alerts = new List<(string Text, bool Modal)>();
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "SendAgentAlertMessage" => RecordAlert(alerts, a),
            "get_AgentId" => actor,
            _ => throw Unexpected(m),
        });

        // Retry until the call stays inside one second, so the handler's own
        // reading (599) equals the instant the seeds and the record read from.
        // The seeds go through the LandObject's own LandData: its constructor
        // copied the one handed in (LandObject.cs 325), and the handler's
        // lookup reads the copy.
        int t1;
        for (int attempt = 0;; attempt++)
        {
            if (attempt > 100)
                throw new InvalidOperationException("the call never stayed inside one second");
            parcel.LandData.ParcelAccessList.Clear();
            money?.Calls.Clear();
            alerts.Clear();
            events = 0;
            t1 = Util.UnixTimeSinceEpoch();
            foreach (Seed s in c.Seed ?? [])
            {
                parcel.LandData.ParcelAccessList.Add(new LandAccessEntry
                {
                    AgentID = User(s.Agent),
                    Expires = s.ExpiresOffset is { } offset
                        ? unchecked(t1 + offset)
                        : 0,
                    Flags = (AccessList)s.Flags,
                });
            }
            landModule.ClientParcelBuyPass(client, actor, c.LandLocalId ?? localId);
            if (Util.UnixTimeSinceEpoch() == t1)
                break;
        }

        LandData stored = parcel.LandData;
        return new
        {
            id = c.Id,
            localId,
            alerts = alerts
                .Select(a => new { text = a.Text, modal = a.Modal })
                .ToArray(),
            money = money?.Calls.ToArray(),
            module_registered = moduleRegistered,
            balance_after = money is null ? (int?)null : money.GetBalance(actor),
            access = stored.ParcelAccessList
                .Select(e => new
                {
                    agent = NameOf(e.AgentID),
                    expiresOffset = e.Expires == 0
                        ? (int?)null
                        : unchecked(e.Expires - t1),
                    flags = (uint)e.Flags,
                })
                .ToArray(),
            land_object_updated_events = events,
        };
    }

    /// <summary>An <c>[Economy]</c> section naming another module, the shape
    /// the shipped config uses to disable it (Q614's <c>None</c> row).</summary>
    static IConfigSource DisabledMoneyConfig()
    {
        var config = new IniConfigSource();
        config.AddConfig("Economy").Set("EconomyModule", "None");
        return config;
    }

    /// <summary>The recording stand-in for the alert call the handler makes
    /// (583, 606, 614-621, 644, 652): <c>SendAgentAlertMessage</c> takes the
    /// text and the modal flag and returns nothing.</summary>
    static object RecordAlert(List<(string Text, bool Modal)> alerts, object[] a)
    {
        alerts.Add(((string)a[0], (bool)a[1]));
        return null;
    }

    /// <summary>The recording stand-in for the one call
    /// <c>SendAccessList</c> makes on the client (1100, 1104, 1108, 1112):
    /// it takes the entries, the bucket's flag and the local id, and returns
    /// nothing, as <c>IClientAPI.SendLandAccessListData</c> does.</summary>
    static object RecordSend(
        List<(List<LandAccessEntry> Entries, uint Flag, int LocalId)> replies,
        object[] a)
    {
        replies.Add(((List<LandAccessEntry>)a[0], (uint)a[1], (int)a[2]));
        return null;
    }

    /// <summary>The transaction id each name stands for; the fixture never
    /// records one, the cache holds it (LandObject.cs 64).</summary>
    static UUID TransactionId(string name) => name switch
    {
        "t1" => Id("7a1"),
        "t2" => Id("7a2"),
        _ => throw new InvalidOperationException($"unknown transaction {name}"),
    };

    static bool MemberOf(Case c, UUID group)
    {
        // The parcel's own group: the membership the permission check asks
        // for is the group-owned parcel's (GenericParcelOwnerPermission
        // 1143-1144).
        UUID held = c.GroupId is { Length: > 0 } stored ? new UUID(stored) : UUID.Zero;
        return group == held;
    }

    /// <summary>The id each actor name sends. "admin" is the stranger with a
    /// grid level of 200, which <c>IsGridAdministrator</c> (PermissionsModule.cs
    /// 641-660) reads from the account service when there is no scene presence.</summary>
    static UUID ActorId(string actor) => actor switch
    {
        "owner" => ParcelOwner,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        "admin" => Stranger,
        "member" => Stranger,
        _ => throw new InvalidOperationException($"unknown actor {actor}"),
    };

    static bool[,] Bitmap(string cells)
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = 0; x < side; x++)
                bitmap[x, y] = cells switch
                {
                    "all" => true,
                    _ => throw new InvalidOperationException($"unknown cells {cells}"),
                };
        return bitmap;
    }

    /// <summary>
    /// The wire bytes one <c>SendLandAccessListData</c> (LLClientView.cs
    /// 6895-6920) puts on the socket: the pinned OpenMetaverse packet class
    /// built the way the method builds it, serialised with the pin's
    /// <c>Packet.ToBytes</c>, then zero-coded with the pin's
    /// <c>Helpers.ZeroEncode</c> — the two calls
    /// <c>LLUDPServer.SendPacket</c> (706) and <c>SendPacketData</c>
    /// (763-794) reach. The datagram's sequence is zero here: the send path
    /// writes the client's own sequence over it at 1121-1124, and the
    /// comparison test builds with sequence zero too.
    /// </summary>
    static object ObserveWire(WireCase w)
    {
        UUID agent = User(w.Agent);
        var accessList = w.Entries
            .Select(e => new LandAccessEntry
            {
                AgentID = User(e.Agent),
                Expires = e.Time,
                Flags = (AccessList)e.BlockFlags,
            })
            .ToList();

        var replyPacket = (ParcelAccessListReplyPacket)Packet.BuildPacket(PacketType.ParcelAccessListReply);
        replyPacket.Data.AgentID = agent;
        replyPacket.Data.Flags = w.Flags;
        replyPacket.Data.LocalID = w.LocalId;
        replyPacket.Data.SequenceID = 0;
        var list = new ParcelAccessListReplyPacket.ListBlock[accessList.Count];
        for (int i = 0; i < accessList.Count; i++)
        {
            list[i] = new ParcelAccessListReplyPacket.ListBlock
            {
                Flags = w.Flags,
                ID = accessList[i].AgentID,
                Time = accessList[i].Expires,
            };
        }
        replyPacket.List = list;
        replyPacket.Header.Zerocoded = true;

        byte[] data = replyPacket.ToBytes();
        var buffer = new byte[1400];
        int zeroLength = Helpers.ZeroEncode(data, data.Length, buffer);
        return new
        {
            id = w.Id,
            agent = w.Agent,
            flags = w.Flags,
            localId = w.LocalId,
            entries = w.Entries
                .Select(e => new { agent = e.Agent, time = e.Time, blockFlags = e.BlockFlags })
                .ToArray(),
            plain = Convert.ToHexString(data),
            zero = Convert.ToHexString(buffer, 0, zeroLength),
        };
    }

    /// <summary>The console stand-in behind <c>MainConsole.Instance</c>: the
    /// module's <c>RegisterCommands</c> (2698+) only adds commands.</summary>
    sealed class RecordingCommands : ICommands
    {
        public void FromXml(System.Xml.XmlElement root, CommandDelegate fn) => throw Unexpected(nameof(FromXml));
        public List<string> GetHelp(string[] cmd) => throw Unexpected(nameof(GetHelp));
        public void AddCommand(string module, bool shared, string command, string help, string longhelp, CommandDelegate fn) { }
        public void AddCommand(string module, bool shared, string command, string help, string longhelp, string descriptivehelp, CommandDelegate fn) { }
        public bool HasCommand(string command) => throw Unexpected(nameof(HasCommand));
        public string[] FindNextOption(string[] command, bool term) => throw Unexpected(nameof(FindNextOption));
        public string[] Resolve(string[] command) => throw Unexpected(nameof(Resolve));
        public System.Xml.XmlElement GetXml(System.Xml.XmlDocument doc) => throw Unexpected(nameof(GetXml));
    }

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: AccessListOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        // The pin's own regression-test scheduling (Util.cs 94-107): the
        // money path's thread-pool delegate (LandManagementModule.cs 637)
        // runs on the calling thread, so every case's recorded state is the
        // state after the delegate ran. The delegate body is untouched.
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        string json;
        int count;
        try
        {
            var rows = Cases.Select(input => new { input, observed = Observe(input) }).ToArray();
            var wires = WireCases.Select(ObserveWire).ToArray();
            var passes = PassCases.Select(input => new { input, observed = ObservePass(input) }).ToArray();
            count = rows.Length;
            var fixture = new
            {
                revision = args[3],
                regionSize = RegionSize,
                users = Users.ToDictionary(u => u.Name, u => u.Id.ToString()),
                cases = rows,
                wire = wires,
                buy_pass = passes,
            };
            var options = new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"access-list: {error}");
            return 1;
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"access-list: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("access-list: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"access-list: {count} cases, {PassCases.Length} pass cases and {WireCases.Length} wire packets {args[0]} passed");
        return 0;
    }
}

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