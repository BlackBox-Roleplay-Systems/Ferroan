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
// `Unpack` (939-1069), so the column carries the same pair in the same LLSD
// shape and the shape is decided by the context, whose default outbound version
// is 0.8 (`EntityTransferContext.cs` 34-40, `VersionInfo.cs` 79) and therefore
// takes `Pack`'s `sendPV8` branch (781-845): `te8` rather than the `textures`
// face list, and `wrbls8` past `MAXWEARABLE_PV7`.
//
// The recording is two outfits that differ in exactly one wearable layer and
// one attachment record, run through save, change and change back, with every
// item and asset id compared: the wide copy of each, the LLSD its `Pack`
// produces, and the ids a fresh appearance's `Unpack` reads back out of it. The
// change-back case is compared against the save case by this program and by the
// consuming test, so a copy that loses an id reddens here and not only in Rust.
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
        if (!appearance.SetAttachment(HudPointA, hudItem, hudAsset))
            throw new InvalidOperationException("SetAttachment refused at " + HudPointA);
        if (!appearance.SetAttachment(HudPointB, FixedAsset, FixedItem))
            throw new InvalidOperationException("SetAttachment refused at " + HudPointB);
        return appearance;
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

        string saved = Record(body, "save", new AvatarAppearance(outfitA));
        Record(body, "change", new AvatarAppearance(outfitB));
        string back = Record(body, "change-back", new AvatarAppearance(outfitA));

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