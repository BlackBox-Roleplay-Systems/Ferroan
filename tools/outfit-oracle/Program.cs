// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The wide copy and the stored appearance row, from the pin's own
// AvatarAppearance, for Q899 (P5.47c1).
//
// Two things here cannot be re-derived on the Ferroan side, and this probe is
// the witness for both. The first is the wide copy: `AvatarAppearance.cs`
// 256-294 carries `m_wearables` and `m_attachments` beside the four fields a
// viewer packet reads, gated on `copyWearables` at 259-275 and unconditional
// for the attachments at 291-294, and `AvatarLook.outfit` is Ferroan's copy of
// that pair. The second is the row: `BotPersistenceManager.cs` 294-310 writes
// `SerializeLLSDXmlString(sp.Appearance.Pack(new EntityTransferContext()))`
// into `persistent_bots.appearance_data` and 1074-1091 reads it back through
// `Unpack` (939-1068), so the column carries the same pair in the same LLSD
// shape and the shape is decided by the context, whose default outbound version
// is 0.8 (`EntityTransferContext.cs` 34-40, `VersionInfo.cs` 79) and therefore
// takes `Pack`'s `sendPV8` branch (781-845): `te8` rather than the `textures`
// face list, and `wrbls8` past `MAXWEARABLE_PV7`.
//
// The recording is four outfits. The first two differ in exactly one wearable
// layer and one attachment record and run through save, change and change back;
// the third reaches its points 6, 4 and 8 out of ascending order and lifts two
// of them before wearing them again, so the sequence `GetAttachments` answers,
// `Pack` writes and `Unpack` reads back is 8, 4, 6 and not a sorted walk's
// 4, 6, 8. The fourth wears `AvatarWearable.UNIVERSAL`, layer 16, the one slot
// past `MAXWEARABLE_PV7`, so its copy is seventeen layers long and its row is
// the one here that takes `Pack`'s `wrbls8` branch (811-819): `wrbls8` written
// ahead of `wearables`, and `Unpack` concatenating the tail at 978 and 984-985
// rather than placing it at its own index. Every item and asset id is compared:
// the wide copy of each, the LLSD its `Pack` produces, and the ids a fresh
// appearance's `Unpack` reads back out of it. The change-back case is compared
// against the save case by this program and by the consuming test, so a copy
// that loses an id reddens here and not only in Rust.
//
//   cargo xtask outfit generate   (writes fixtures/outfit/outfits.txt)
//   cargo xtask outfit verify     (compares against the committed file;
//                                  the revision header makes a pin move
//                                  stop the gate until someone re-runs)

using System.Globalization;
using System.Text;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;

namespace Ferroan.OutfitOracle;

static class Program
{
    // Outfit A and outfit B, which differ in the SHIRT layer and at attach
    // point 4 and nothing else. The ids are drawn, not captured: nothing here
    // touches a grid, and a drawn id keeps the fixture free of any account's.
    static readonly UUID ShirtA = new("11111111-1111-1111-1111-111111111111");
    static readonly UUID ShirtAssetA = new("22222222-2222-2222-2222-222222222222");
    static readonly UUID ShirtB = new("33333333-3333-3333-3333-333333333333");
    static readonly UUID ShirtAssetB = new("44444444-4444-4444-4444-444444444444");
    static readonly UUID HudA = new("55555555-5555-5555-5555-555555555555");
    static readonly UUID HudAssetA = new("66666666-6666-6666-6666-666666666666");
    static readonly UUID HudB = new("77777777-7777-7777-7777-777777777777");
    static readonly UUID HudAssetB = new("88888888-8888-8888-8888-888888888888");

    // The second record, which both outfits carry identically and with its item
    // and asset in the other order: a pack or a read that swapped the two
    // columns reddens here even where the record is the same in every case, and
    // the two outfits still differ in exactly one attachment.
    static readonly UUID FixedItem = new("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb");
    static readonly UUID FixedAsset = new("cccccccc-cccc-cccc-cccc-cccccccccccc");

    // The BODY layer both outfits wear, so the only layer that differs between
    // them is SHIRT and the two appearances are not merely different outfits.
    static readonly UUID BodyItem = new("99999999-9999-9999-9999-999999999999");
    static readonly UUID BodyAsset = new("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");

    const int HudPointA = 4;
    const int HudPointB = 6;

    // Outfit C's three points, which the order case reaches out of ascending
    // order. The ids are drawn as the rest are.
    const int OrderPointA = 6;
    const int OrderPointB = 4;
    const int OrderPointC = 8;
    static readonly UUID OrderItemA = new("d1d1d1d1-d1d1-4d1d-8d1d-d1d1d1d1d1d1");
    static readonly UUID OrderAssetA = new("d2d2d2d2-d2d2-4d2d-8d2d-d2d2d2d2d2d2");
    static readonly UUID OrderItemB = new("d3d3d3d3-d3d3-4d3d-8d3d-d3d3d3d3d3d3");
    static readonly UUID OrderAssetB = new("d4d4d4d4-d4d4-4d4d-8d4d-d4d4d4d4d4d4");
    static readonly UUID OrderItemC = new("d5d5d5d5-d5d5-4d5d-8d5d-d5d5d5d5d5d5");
    static readonly UUID OrderAssetC = new("d6d6d6d6-d6d6-4d6d-8d6d-d6d6d6d6d6d6");

    // Outfit D's UNIVERSAL layer, the one slot past `MAXWEARABLE_PV7` 16
    // (`AvatarAppearance.cs` 60) and the last id the pin's own `MAX_WEARABLES`
    // 17 (`AvatarWearable.cs` 75) admits, which is what makes its copy
    // seventeen layers long. The ids are drawn as the rest are.
    static readonly UUID UniversalItem = new("e1e1e1e1-e1e1-4e1e-8e1e-e1e1e1e1e1e1");
    static readonly UUID UniversalAsset = new("e2e2e2e2-e2e2-4e2e-8e2e-e2e2e2e2e2e2");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: OutfitOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        try
        {
            string text = Capture(args[3]);
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "outfits.txt"), text, args[0]);
            Console.Out.Write(text);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    /// One outfit: the BODY layer, the SHIRT layer the two outfits differ in,
    /// and the one attachment record they differ in beside a second record both
    /// carry. `SetAttachment` is the public door (634); `AppendAttachment` is
    /// internal (582) and this program is another assembly.
    static AvatarAppearance Outfit(UUID shirtItem, UUID shirtAsset, UUID hudItem, UUID hudAsset)
    {
        AvatarAppearance appearance = new AvatarAppearance();
        appearance.SetWearable(AvatarWearable.BODY, new AvatarWearable(BodyItem, BodyAsset));
        appearance.SetWearable(AvatarWearable.SHIRT, new AvatarWearable(shirtItem, shirtAsset));
        Wear(appearance, HudPointA, hudItem, hudAsset);
        // The two columns the other way round, which is the guard below.
        Wear(appearance, HudPointB, FixedAsset, FixedItem);
        return appearance;
    }

    /// Outfit C, the order case. It reaches three points out of ascending order
    /// and lifts two of them before wearing them again, so the sequence
    /// `GetAttachments` answers — and `Pack` writes and `Unpack` reads back — is
    /// 8, 4, 6 and not a sorted walk's 4, 6, 8. The lift is what makes the third
    /// figure the pin's and not merely an insertion order: `Remove` (645-646)
    /// hands each freed slot back on the dictionary's free list, most recently
    /// freed first, so 8 takes the slot 6 left and 6 takes the slot 8 left. A
    /// model that filled the first free slot answers 6, 4, 8 here and one that
    /// gave a re-added key a new slot at the end answers 4, 6, 8, which is a
    /// sorted walk's own answer. Both lifts happen before either wear comes
    /// back, because two slots on the free list is what tells a last-in first-out
    /// list from a first-free one.
    ///
    /// The SHIRT layer is outfit A's, because this case is about the attachment
    /// sequence and not about a layer, and each point's second wear reuses its
    /// own ids: the removed record is gone from the row either way, so the lift's
    /// only observable effect in a row is the order the records come back in.
    static AvatarAppearance OrderOutfit()
    {
        AvatarAppearance appearance = new AvatarAppearance();
        appearance.SetWearable(AvatarWearable.BODY, new AvatarWearable(BodyItem, BodyAsset));
        appearance.SetWearable(AvatarWearable.SHIRT, new AvatarWearable(ShirtA, ShirtAssetA));
        Wear(appearance, OrderPointA, OrderItemA, OrderAssetA);
        Wear(appearance, OrderPointB, OrderItemB, OrderAssetB);
        Wear(appearance, OrderPointC, OrderItemC, OrderAssetC);
        Lift(appearance, OrderPointA);
        Lift(appearance, OrderPointC);
        Wear(appearance, OrderPointA, OrderItemA, OrderAssetA);
        Wear(appearance, OrderPointC, OrderItemC, OrderAssetC);
        return appearance;
    }

    /// Outfit D, the wide case: outfit A's layers and its two records, plus one
    /// wear at `AvatarWearable.UNIVERSAL` (16). `SetWearable` (516-531) resizes
    /// `m_wearables` to `wearableId + 1` and fills every slot it added with an
    /// empty `AvatarWearable`, so the copy is seventeen layers long with PHYSICS
    /// (15) left empty and layer 16 carrying these ids — two more than the
    /// fifteen `DefaultWearables` (`AvatarWearable.cs` 226-253) installs, and the
    /// first length past `MAXWEARABLE_PV7` (60).
    ///
    /// That length is what `Pack` branches on. `count` is `m_wearables.Length`
    /// (804) under a 0.8 context, `count > MAXWEARABLE_PV7` (811) writes `wrbls8`
    /// for the layers from 16 up and then sets `count = MAXWEARABLE_PV7`, so the
    /// row carries `wrbls8` — inserted at 817, ahead of `wearables` at 828 — with
    /// the one layer past 15, and `wearables` with layers 0..15. `Unpack` then
    /// allocates `wears.Count + wears8Count` (978) and fills the tail at
    /// `i + wears.Count` (984-985), a concatenation and not an index placement:
    /// with one entry the two agree, so what this case witnesses is that the
    /// pin's own read answers seventeen layers with layer 16 filled and not
    /// fifteen, and that the key is in the document at all and ahead of
    /// `wearables`.
    ///
    /// Outfit A's layers and records are worn rather than a fresh appearance's,
    /// so `universal` and `save` differ in the two layers the resize adds — 15
    /// empty and 16 filled — and in nothing else, which is the consuming test's
    /// guard that those two layers are the only difference.
    static AvatarAppearance UniversalOutfit()
    {
        AvatarAppearance appearance = Outfit(ShirtA, ShirtAssetA, HudA, HudAssetA);
        appearance.SetWearable(
            AvatarWearable.UNIVERSAL,
            new AvatarWearable(UniversalItem, UniversalAsset)
        );
        return appearance;
    }

    /// `SetAttachment(point, item, asset)`, the wear write (634-688), which
    /// answers whether anything changed and this program throws on a refusal
    /// rather than record one.
    static void Wear(AvatarAppearance appearance, int point, UUID item, UUID asset)
    {
        if (!appearance.SetAttachment(point, item, asset))
            throw new InvalidOperationException("SetAttachment refused at " + point);
    }

    /// `SetAttachment(point, UUID.Zero, UUID.Zero)`, the nil-item branch (645-646)
    /// `IAvatarService.ToAvatarAppearance` posts at 406 to lift a stored row's
    /// point before it writes the row's own.
    static void Lift(AvatarAppearance appearance, int point)
    {
        if (!appearance.SetAttachment(point, UUID.Zero, UUID.Zero))
            throw new InvalidOperationException("SetAttachment lifted nothing at " + point);
    }

    static string Capture(string revision)
    {
        var body = new StringBuilder();
        body.Append("# The pin's wide copy and the `appearance_data` row it writes, at Pin10.");
        body.Append("\n");
        body.Append("# Two outfits differing in one wearable layer (SHIRT) and one attachment (point 4);");
        body.Append("\n");
        body.Append("# save, change, change back, every item and asset id compared.");
        body.Append("\n");
        body.Append("# A third reaching its points 6, 4, 8 and lifting 6 and 8, whose records come back 8, 4, 6.");
        body.Append("\n");
        body.Append("# A fourth wearing UNIVERSAL, layer 16, so its copy carries seventeen layers and its row is");
        body.Append("\n");
        body.Append("# the one that takes `wrbls8`: that key ahead of `wearables`, and `Unpack` concatenating the");
        body.Append("\n");
        body.Append("# tail after it rather than placing it at its own index.");
        body.Append("\n");
        body.Append("# Regenerate with `cargo xtask outfit generate`; verify with `cargo xtask outfit verify`.\n");
        body.Append("# pin ").Append(revision).Append('\n');
        body.Append("# columns: see fixtures/outfit/README.md\n");

        // What the default constructor's texture bakes to, which decides whether
        // `Pack` takes its early return at 788-789 and writes no `wearables`.
        AvatarAppearance bare = new AvatarAppearance();
        body.Append("default_layers ").Append(bare.Wearables.Length).Append('\n');
        body.Append("default_bakes ").Append(bare.Texture.GetBakesBytes().Length).Append('\n');
        body.Append("default_serial ").Append(bare.Serial).Append('\n');

        AvatarAppearance outfitA = Outfit(ShirtA, ShirtAssetA, HudA, HudAssetA);
        AvatarAppearance outfitB = Outfit(ShirtB, ShirtAssetB, HudB, HudAssetB);
        AvatarAppearance outfitC = OrderOutfit();
        AvatarAppearance outfitD = UniversalOutfit();

        string saved = Record(body, "save", new AvatarAppearance(outfitA));
        Record(body, "change", new AvatarAppearance(outfitB));
        string back = Record(body, "change-back", new AvatarAppearance(outfitA));
        // The order case and then the wide one, recorded last of the five so the
        // four above them keep the indices the consuming test's vacuity guard
        // names them by.
        Record(body, "order", new AvatarAppearance(outfitC));
        Record(body, "universal", new AvatarAppearance(outfitD));

        // The comparison the brief asks for, made here as well as in Rust: a
        // copy that dropped an id would leave the two blocks apart.
        body.Append("change_back_matches_save ")
            .Append(string.Equals(saved, back, StringComparison.Ordinal) ? "true" : "false")
            .Append('\n');
        if (saved != back)
            throw new InvalidOperationException("the change-back copy is not the save copy");
        return body.ToString();
    }

    /// One case: the wide copy's own state, the LLSD its `Pack` produces, and
    /// the ids a fresh appearance's `Unpack` reads back out of that LLSD.
    static string Record(StringBuilder body, string name, AvatarAppearance copy)
    {
        body.Append("case ").Append(name).Append('\n');
        body.Append("serial ").Append(copy.Serial.ToString(CultureInfo.InvariantCulture)).Append('\n');
        body.Append("height ")
            .Append(copy.AvatarHeight.ToString("R", CultureInfo.InvariantCulture))
            .Append('\n');
        body.Append("aphz ")
            .Append(copy.AvatarPreferencesHoverZ.ToString("R", CultureInfo.InvariantCulture))
            .Append('\n');
        body.Append("visual_params ").Append(copy.VisualParams?.Length ?? 0).Append('\n');

        // The context `BotPersistenceManager` builds, whose default outbound
        // version is 0.8 and so takes `Pack`'s PV8 branch. The key order the
        // pack wrote is in the `xml` line below and not enumerated here,
        // because `OSDMap` carries no key enumerator this program can reach;
        // the serialized document is the witness and the consuming test reads
        // the order out of it.
        OSDMap osd = copy.Pack(new EntityTransferContext());

        body.Append("layers ").Append(copy.Wearables.Length).Append('\n');
        for (int i = 0; i < copy.Wearables.Length; i++)
        {
            AvatarWearable layer = copy.Wearables[i];
            body.Append("layer ").Append(i.ToString(CultureInfo.InvariantCulture));
            for (int j = 0; j < layer.Count; j++)
                body.Append(' ').Append(layer[j].ItemID).Append(':').Append(layer[j].AssetID);
            body.Append('\n');
        }

        List<AvatarAttachment> worn = copy.GetAttachments();
        body.Append("attach ").Append(worn.Count).Append('\n');
        foreach (AvatarAttachment record in worn)
        {
            body.Append("attachpoint ")
                .Append(record.AttachPoint.ToString(CultureInfo.InvariantCulture))
                .Append(' ').Append(record.ItemID).Append(':').Append(record.AssetID)
                .Append('\n');
        }

        // The row itself, in the form `BotPersistenceManager` writes into
        // `persistent_bots.appearance_data` (300-302). One line, because a
        // serialized row carries no newline and a fixture line that does would
        // not survive the compare.
        string xml = OSDParser.SerializeLLSDXmlString(osd);
        if (xml.Contains('\n') || xml.Contains('\r'))
            throw new InvalidOperationException("the serialized row carries a newline");
        body.Append("xml ").Append(xml).Append('\n');

        // The row read back, the way `SpawnBot` reads it (1074-1091).
        OSD parsed = OSDParser.DeserializeLLSDXml(xml);
        if (parsed is not OSDMap map)
            throw new InvalidOperationException("the serialized row is not a map");
        AvatarAppearance read = new AvatarAppearance();
        read.Unpack(map);
        body.Append("unpack_layers ").Append(read.Wearables.Length).Append('\n');
        for (int i = 0; i < read.Wearables.Length; i++)
        {
            AvatarWearable layer = read.Wearables[i];
            body.Append("unpack_layer ").Append(i.ToString(CultureInfo.InvariantCulture));
            for (int j = 0; j < layer.Count; j++)
                body.Append(' ').Append(layer[j].ItemID).Append(':').Append(layer[j].AssetID);
            body.Append('\n');
        }
        List<AvatarAttachment> reread = read.GetAttachments();
        body.Append("unpack_attach ").Append(reread.Count).Append('\n');
        foreach (AvatarAttachment record in reread)
        {
            body.Append("unpack_attachpoint ")
                .Append(record.AttachPoint.ToString(CultureInfo.InvariantCulture))
                .Append(' ').Append(record.ItemID).Append(':').Append(record.AssetID)
                .Append('\n');
        }
        body.Append("unpack_height ")
            .Append(read.AvatarHeight.ToString("R", CultureInfo.InvariantCulture))
            .Append('\n');
        return xml;
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
        {
            File.WriteAllText(path, text);
            return;
        }
        if (!File.Exists(path))
            throw new InvalidOperationException("missing " + path);
        string found = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        if (!string.Equals(found, text, StringComparison.Ordinal))
            throw new InvalidOperationException(path + " does not match this pin");
    }
}