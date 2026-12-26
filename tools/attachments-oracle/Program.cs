// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Attachments oracle for Q571b (P2.13b): the `[Attachments]` config verdicts,
// the attachments report formats and the four console commands' verdicts.
//
// The row's config half reads the section the way `AttachmentsModule.Initialise`
// (AttachmentsModule.cs 64-76) reads it: `source.Configs["Attachments"]`, then
// `GetBoolean("Enabled", true)` and `GetBoolean("WearReplacesAll", true)` when
// the section exists, and `Enabled = true` (the else branch, 74) when it does
// not. This oracle runs the pin's own Nini 0.9.2.16 over every variant and
// records what those two reads answer, or the exception they throw, including
// the `[Attachments]` block extracted from the pin's shipped
// `RegionServerDefaults.ini` and the whole file, so the stock region resolves
// from the pin's own bytes. The shipped `[Modules] InventoryAccessModule` key —
// the gate's input, `BasicInventoryAccessModule.Initialise` (InventoryAccessModule.cs
// 76-91) comparing it to the module's `Name` — is recorded from the pin's
// shipped `Standalone.ini` and master the same way.
//
// The report half records the formats `GetAttachmentsReport` (AttachmentsModule.cs
// 223-251) writes: the `AttachmentPoint` enum names and its out-of-range text,
// the pinned OpenMetaverse `UUID.ToString` and `Vector3.ToString` for the
// fixture values, the pinned `ConsoleDisplayList` (compiled from the pin) for
// the row sets both branches build, and the assembled report text for the
// command's cases. The assembly itself — the row order, the Temporary/From Item
// branch and the total line before the table — is transcribed here from the
// cited lines over the doubled fixture; every text it writes is read out of
// the embedded source instead, and every format primitive it uses is the pin's.
// `HandleShowAttachmentsCommand` (179-221) is transcribed the same way around
// its own texts — the usage refusal and the all-avatars header are read out of
// its body — including the empty output a named miss still sends.
//
// The command round records the row's other three console commands —
// `set auto_grant_attach_perms` on the region console, `debug attachments log`
// and `debug attachments status` — and all four registrations: the help
// strings verbatim from their call sites, and every verdict the handlers give
// over the fixture scene, including the debug level each case leaves behind
// and the extra setting each stores. Those handler bodies are transcriptions
// of the cited lines (the pin's own cannot compile here without the scene's
// whole dependency web); their texts are not: the three refusals and the four
// interpolated success outputs are read out of the bodies' own literals, the
// interpolated ones as templates whose holes the handler's state fills by
// name, and the only pinned primitive the bodies run is `int.TryParse`.
// The config round additionally records the gate's warning text, which
// `RegionLoaded` (119) logs when the scene holds no inventory-access module.
//
// The crossing round records Q571i's two directions of `CopyAttachments`
// (AttachmentsModule.cs 315-345 sender, 347-397 receiver) over two real test
// scenes: a source that wears the dress, and a destination whose scene carries
// the pin's own `EntityTransferModule` so the landing runs the pin's whole
// chain `IncomingAttechments` (Scene.cs 3217-3230) →
// `HandleIncomingAttachments` (EntityTransferModule.cs 3147-3172) →
// `AddSceneObject` (Scene.cs 3240+) → `AttachObject` and not a transcription
// of it. Between the two sides the wire is the pin's own `AgentData.Pack`
// (ChildAgentDataUpdate.cs 437, attachment leg 574-598) →
// `OSDParser.SerializeJsonString` → `DeserializeJson` → `Unpack` (619,
// attachment leg 892-908), so the receiver consumes bytes the sender wrote;
// the two owner-filter cases fabricate their batch the way the pin's own
// `ForeignObjectExperienceLinkTests` (283-293) does, because the sender only
// ever copies the wearer's own dress, and still run it through the same wire.
//
// It writes fixtures/attachments/. Ordinary `cargo xtask check` does not run
// it. See README.md.

using System.Collections.Concurrent;
using System.Globalization;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.StructuredData;
using OpenSim.Framework.Console;
// The detach round's test-scene stack (Q571d). `OpenSim.Framework` is
// deliberately not imported: it holds a nested `Console` namespace, which
// would collide with `System.Console` at every one of this file's call sites,
// so the types the rounds need from it — `IClientAPI`, `TaskInventoryItem`,
// `AvatarAttachment`, and for the crossing round `AgentData`,
// `EntityTransferContext`, `Util` and `FireAndForgetMethod` — are written out
// in full.
using OpenSim.Region.CoreModules.Avatar.Attachments;
using OpenSim.Region.CoreModules.Avatar.AvatarFactory;
using OpenSim.Region.CoreModules.Framework.EntityTransfer;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

static class AttachmentsOracle
{
    const string ConfigFile = "config.txt";
    const string ConfigDigestFile = "config-digest.txt";
    const string ReportFile = "report.txt";
    const string ReportDigestFile = "report-digest.txt";
    const string CommandsFile = "commands.txt";
    const string CommandsDigestFile = "commands-digest.txt";
    const string DetachFile = "detach.txt";
    const string DetachDigestFile = "detach-digest.txt";
    const string AttachFile = "attach.txt";
    const string AttachDigestFile = "attach-digest.txt";
    const string ExitFile = "exit.txt";
    const string ExitDigestFile = "exit-digest.txt";
    const string CrossingFile = "crossing.txt";
    const string CrossingDigestFile = "crossing-digest.txt";

    static int Main(string[] args)
    {
        if (args.Length != 4 || (args[0] != "generate" && args[0] != "verify")
            || args[2] != "--revision")
        {
            Console.Error.WriteLine("usage: AttachmentsOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        string revision = args[3];
        if (revision.Length != 40 || revision.Any(ch => !Uri.IsHexDigit(ch)))
        {
            Console.Error.WriteLine("revision must be 40 hex characters");
            return 1;
        }
        try
        {
            if (args[0] == "generate")
                Generate(directory, revision);
            else
                Verify(directory, revision);
        }
        catch (Exception exception)
        {
            Console.Error.WriteLine(exception);
            return 1;
        }
        return 0;
    }

    static void Generate(string directory, string revision)
    {
        string config = RenderConfig(revision);
        string report = RenderReport(revision);
        string commands = RenderCommands(revision);
        string detach = RenderDetach(revision);
        string attach = RenderAttach(revision);
        string exit = RenderExit(revision);
        string crossing = RenderCrossing(revision);
        string scratch = directory + ".partial";
        if (Directory.Exists(scratch))
            Directory.Delete(scratch, true);
        Directory.CreateDirectory(scratch);
        File.WriteAllText(Path.Combine(scratch, ConfigFile), config);
        File.WriteAllText(Path.Combine(scratch, ConfigDigestFile), Sha256Line(config));
        File.WriteAllText(Path.Combine(scratch, ReportFile), report);
        File.WriteAllText(Path.Combine(scratch, ReportDigestFile), Sha256Line(report));
        File.WriteAllText(Path.Combine(scratch, CommandsFile), commands);
        File.WriteAllText(Path.Combine(scratch, CommandsDigestFile), Sha256Line(commands));
        File.WriteAllText(Path.Combine(scratch, DetachFile), detach);
        File.WriteAllText(Path.Combine(scratch, DetachDigestFile), Sha256Line(detach));
        File.WriteAllText(Path.Combine(scratch, AttachFile), attach);
        File.WriteAllText(Path.Combine(scratch, AttachDigestFile), Sha256Line(attach));
        File.WriteAllText(Path.Combine(scratch, ExitFile), exit);
        File.WriteAllText(Path.Combine(scratch, ExitDigestFile), Sha256Line(exit));
        File.WriteAllText(Path.Combine(scratch, CrossingFile), crossing);
        File.WriteAllText(Path.Combine(scratch, CrossingDigestFile), Sha256Line(crossing));
        Publish(scratch, directory);
        Directory.Delete(scratch, true);
        Console.WriteLine(
            "generate: " + ConfigVariants.Length + " config variants, "
            + ReportCases().Count + " report cases, "
            + CommandCases().Count + " command cases, "
            + DetachCases().Count + " detach cases, "
            + AttachCases().Count + " attach cases, "
            + ExitCases().Count + " exit cases and "
            + CrossingCases().Count + " crossing cases over the pinned stack");
    }

    static void Verify(string directory, string revision)
    {
        Compare(directory, ConfigFile, ConfigDigestFile, RenderConfig(revision));
        Compare(directory, ReportFile, ReportDigestFile, RenderReport(revision));
        Compare(directory, CommandsFile, CommandsDigestFile, RenderCommands(revision));
        Compare(directory, DetachFile, DetachDigestFile, RenderDetach(revision));
        Compare(directory, AttachFile, AttachDigestFile, RenderAttach(revision));
        Compare(directory, ExitFile, ExitDigestFile, RenderExit(revision));
        Compare(directory, CrossingFile, CrossingDigestFile, RenderCrossing(revision));
        Console.WriteLine(
            "verify: " + ConfigVariants.Length + " config variants, "
            + ReportCases().Count + " report cases, "
            + CommandCases().Count + " command cases, "
            + DetachCases().Count + " detach cases, "
            + AttachCases().Count + " attach cases, "
            + ExitCases().Count + " exit cases and "
            + CrossingCases().Count + " crossing cases match the pin");
    }

    static void Compare(string directory, string file, string digestFile, string expected)
    {
        string actual = File.ReadAllText(Path.Combine(directory, file));
        if (expected != actual)
        {
            string[] left = expected.Split('\n');
            string[] right = actual.Split('\n');
            for (int index = 0; index < Math.Min(left.Length, right.Length); index++)
            {
                if (left[index] != right[index])
                {
                    throw new InvalidOperationException(
                        $"{file} line {index + 1} differs\ncommitted: {left[index]}\nrecorded:  {right[index]}");
                }
            }
            throw new InvalidOperationException($"{file} length differs");
        }
        string digest = File.ReadAllText(Path.Combine(directory, digestFile));
        if (digest != Sha256Line(actual))
            throw new InvalidOperationException($"{digestFile} does not match {file}");
    }

    static void Publish(string scratch, string directory)
    {
        Directory.CreateDirectory(directory);
        foreach (
            string name in new[]
            {
                ConfigFile,
                ConfigDigestFile,
                ReportFile,
                ReportDigestFile,
                CommandsFile,
                CommandsDigestFile,
                DetachFile,
                DetachDigestFile,
                AttachFile,
                AttachDigestFile,
                ExitFile,
                ExitDigestFile,
                CrossingFile,
                CrossingDigestFile,
            }
        )
        {
            string from = Path.Combine(scratch, name);
            string to = Path.Combine(directory, name);
            if (File.Exists(to))
                File.Delete(to);
            File.Move(from, to);
        }
    }

    static string Sha256Line(string text)
    {
        byte[] hash = SHA256.HashData(Encoding.UTF8.GetBytes(text));
        return Convert.ToHexString(hash).ToLowerInvariant() + "\n";
    }

    // --- the config round ----------------------------------------------------

    /// <summary>
    /// One `[Attachments]` variant and the section text fed to the pin's Nini.
    /// The two shipped variants carry no section text of their own: the first
    /// ran the `[Attachments]` block extracted from the embedded master, the
    /// second the whole embedded file, the way the npc oracle's shipped pair
    /// runs.
    /// </summary>
    sealed record ConfigVariant(string Id, string Section);

    static readonly ConfigVariant[] ConfigVariants =
    {
        new("bare", "[Attachments]\n"),
        new("missing", "[Terrain]\n    InitialTerrain = \"pinhead-island\"\n"),
        new("enabled-false", "[Attachments]\n    Enabled = false\n"),
        new("enabled-true", "[Attachments]\n    Enabled = true\n"),
        new("enabled-garbage", "[Attachments]\n    Enabled = maybe\n"),
        new("enabled-empty", "[Attachments]\n    Enabled =\n"),
        new("enabled-padded-case", "[Attachments]\n    Enabled =  TRUE \n"),
        new("enabled-quoted", "[Attachments]\n    Enabled = \"true\"\n"),
        new("lower-key-miss", "[Attachments]\n    enabled = false\n"),
        new("section-lower-miss", "[attachments]\n    Enabled = false\n"),
        new("wear-false", "[Attachments]\n    WearReplacesAll = false\n"),
        new("wear-garbage", "[Attachments]\n    WearReplacesAll = maybe\n"),
        new("wear-missing-key-default", "[Attachments]\n    Enabled = true\n"),
        // The Attachments reads differ from the NPC module's: both keys are
        // read whenever the section exists, so a disabled module still reads
        // WearReplacesAll (AttachmentsModule.cs 69-70 sit together in the
        // section-present branch, with no `Enabled` gate between them).
        new("disabled-reads-wear", "[Attachments]\n    Enabled = false\n    WearReplacesAll = false\n"),
    };

    static string RenderConfig(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini ").Append(NiniVersion()).Append('\n');
        text.Append("openmetaverse ").Append(OpenMetaverseVersion()).Append('\n');
        text.Append("env culture=").Append(CultureInfo.CurrentCulture.Name).Append('\n');
        text.Append("source Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs (Initialise 64-76)\n");
        text.Append("source Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs (Initialise 76-91)\n");
        text.Append("sender AttachmentsModule.Initialise reads Configs[\"Attachments\"], GetBoolean(\"Enabled\", true), GetBoolean(\"WearReplacesAll\", true)\n");
        text.Append("shipped-section RegionServerDefaults.ini [Attachments], Enabled = true uncommented, WearReplacesAll commented (1128-1137)\n");
        text.Append("shipped-master whole RegionServerDefaults.ini, the loader's inimaster\n");
        text.Append("shipped-modules-key Standalone.ini [Modules] InventoryAccessModule, quoted in the file (22)\n");

        foreach (ConfigVariant variant in ConfigVariants)
        {
            text.Append("variant ").Append(variant.Id).Append('\n');
            text.Append("section ").Append(Escape(variant.Section)).Append('\n');
            AppendInitialiseReads(text, variant.Section);
        }

        // The stock region: the `[Attachments]` block extracted from the
        // embedded master and the whole file, so the Rust resolver runs on the
        // pin's own bytes and not on a transcription.
        string shipped = ShippedResource("RegionServerDefaults.ini");
        if (shipped == null)
            throw new InvalidOperationException("the pin's RegionServerDefaults.ini is not embedded");
        string block = ExtractSection(shipped, "Attachments");
        text.Append("variant shipped-section\n");
        text.Append("section ").Append(Escape(block)).Append('\n');
        AppendInitialiseReads(text, block);
        text.Append("variant shipped-master\n");
        text.Append("section <the pin's RegionServerDefaults.ini, embedded>\n");
        AppendInitialiseReads(text, shipped);

        // The gate's input: the shipped `[Modules] InventoryAccessModule` key
        // as the pin's Nini reads it, from the standalone include that sets it
        // and from the master that does not. `BasicInventoryAccessModule
        // .Initialise` compares the read to its own `Name` (71)
        // (InventoryAccessModule.cs 81-84) and enables on the match (84); its
        // `AddRegion` (107-117) then registers the interface only while
        // enabled, and `AttachmentsModule.RegionLoaded` (111-121) disables
        // the attachments module when the scene holds no such interface.
        string standalone = ShippedResource("Standalone.ini");
        if (standalone == null)
            throw new InvalidOperationException("the pin's Standalone.ini is not embedded");
        // A read that answers the empty string (the master sets no such key)
        // leaves the value off the line; no value means the empty string.
        AppendInventoryAccess(text, "shipped-standalone", ReadModulesKey(standalone));
        AppendInventoryAccess(text, "shipped-master", ReadModulesKey(shipped));

        // The gate's own text, read out of the pin's source and not typed
        // here: the `LogWarning` literal in `RegionLoaded`'s gate (119). The
        // typo "unvailable" is the pin's; a move that edits, moves or
        // multiplies the literal fails this run instead of recording a stale
        // string.
        text.Append("gate-warning ").Append(GateWarningLiteral(ModuleSource())).Append('\n');
        return text.ToString();
    }

    static string ReadModulesKey(string ini)
    {
        IConfigSource source = new IniConfigSource(new StringReader(ini));
        IConfig modules = source.Configs["Modules"];
        return modules == null ? "" : modules.GetString("InventoryAccessModule", string.Empty);
    }

    /// The `LogWarning` literal inside `RegionLoaded`'s body — the gate's
    /// text at 119. The window runs from the signature to the next member
    /// of the class; zero or several `LogWarning` calls inside it throw
    /// instead of guessing, and the literal must close at a `)` so an
    /// escaped quote cannot slip through unexamined.
    static string GateWarningLiteral(string source)
    {
        const string signature = "public void RegionLoaded(Scene scene)";
        int start = source.IndexOf(signature, StringComparison.Ordinal);
        if (start < 0)
            throw new InvalidOperationException("the pin's RegionLoaded is not at its cited signature");
        int window = source.Length;
        foreach (string member in new[] { "\n    public ", "\n    private ", "\n    internal ", "\n    protected " })
        {
            int at = source.IndexOf(member, start + signature.Length, StringComparison.Ordinal);
            if (at >= 0 && at < window)
                window = at;
        }
        string body = source.Substring(start, window - start);
        const string call = "LogWarning(\"";
        int first = body.IndexOf(call, StringComparison.Ordinal);
        if (first < 0 || body.IndexOf(call, first + call.Length, StringComparison.Ordinal) >= 0)
            throw new InvalidOperationException("RegionLoaded's body does not hold exactly one LogWarning");
        int open = first + call.Length;
        int close = body.IndexOf('"', open);
        if (close < 0 || close + 1 >= body.Length || body[close + 1] != ')')
            throw new InvalidOperationException("the gate's LogWarning literal is not a plain quoted text");
        return body.Substring(open, close - open);
    }

    static string _moduleSource;
    static string _factorySource;
    static string _logUsage;
    static string _showUsage;
    static string _showPrefix;
    static string _parameterError;
    static string _reportPrefix;
    static string _totalFormat;
    static string[] _reportLabels;
    static OutputTemplate _logSuccess;
    static List<OutputTemplate> _statusOutputs;
    static OutputTemplate _setSuccess;
    static string _flushLost;
    static string _saveDropped;

    /// The pin's `AttachmentsModule.cs`, read once from its embedded resource.
    /// The gate's warning literal (119), the four registrations' strings
    /// (`RegionLoaded` 123-150), the three refusal texts the handlers send, the
    /// report's own strings (`GetAttachmentsReport` 223-251) and the
    /// all-avatars header (`HandleShowAttachmentsCommand` 214) are read out of
    /// its own bytes, as are the four interpolated success outputs' templates,
    /// so a pin move that edits, moves or multiplies any of them fails the run
    /// instead of recording a stale transcription. The handler bodies around
    /// the texts stay transcriptions, being control flow; the report's row
    /// order, its Temporary branch and the total line's place before the table
    /// are transcriptions too.
    static string ModuleSource()
    {
        if (_moduleSource == null)
        {
            _moduleSource = ShippedResource("AttachmentsModule.cs");
            if (_moduleSource == null)
                throw new InvalidOperationException("the pin's AttachmentsModule.cs is not embedded");
        }
        return _moduleSource;
    }

    /// The pin's `AvatarFactoryModule.cs`, read once from its embedded
    /// resource. The save queue's two close-outcome warnings — the one
    /// `FlushAppearanceSaveOnClose` (129-149) logs when the presence is gone
    /// and the one `SaveAppearance` (884-932) logs when the save fires with no
    /// presence — are plain literals read out of its own bytes by the same
    /// reader the attachments module's texts use, so a pin move that edits,
    /// moves or renames either fails the run instead of recording a stale
    /// transcription (Q571d).
    static string FactorySource()
    {
        if (_factorySource == null)
        {
            _factorySource = ShippedResource("AvatarFactoryModule.cs");
            if (_factorySource == null)
                throw new InvalidOperationException("the pin's AvatarFactoryModule.cs is not embedded");
        }
        return _factorySource;
    }

    /// <summary>
    /// The two save-queue close-outcome warning templates, verbatim from the
    /// pin's own bytes including the one structured hole each carries
    /// (`{AgentId}`): `FlushAppearanceSaveOnClose`'s "could not be flushed on
    /// close - no presence. The change is lost." and `SaveAppearance`'s
    /// "dropping queued appearance save ... The change is lost.". Neither is
    /// typed into the program, and neither is filled here — the fixture records
    /// the template the pin would log, hole and all, because the oracle
    /// captures no log output.
    /// </summary>
    static string FlushLostTemplate() =>
        _flushLost ??= RefusalLiteral(
            "FlushAppearanceSaveOnClose(UUID agentId)", "m_log.LogWarning(", 1, FactorySource());

    static string SaveDroppedTemplate() =>
        _saveDropped ??= RefusalLiteral(
            "SaveAppearance(List<UUID> ids)", "m_log.LogWarning(", 1, FactorySource());

    /// The log handler's refusal (164): its one plain `Output` literal, the
    /// interpolated success output beside it read by [`LogSuccess`].
    static string LogUsage() =>
        _logUsage ??= RefusalLiteral("HandleDebugAttachmentsLog(", "MainConsole.Instance.Output(", 1);

    /// The show handler's refusal (183): its one plain `Output` literal; the
    /// report itself leaves through `Output(sb.ToString())`, a variable.
    static string ShowUsage() =>
        _showUsage ??= RefusalLiteral("HandleShowAttachmentsCommand(", "MainConsole.Instance.Output(", 1);

    /// The show handler's all-avatars header (214): its one plain `sb.Append`
    /// literal, read out of the same body the refusal comes from. The region
    /// name the pin appends after it (`scene.Name`, 215) is the fixture's own,
    /// and the per-presence walk beside it is `GetAttachmentsReport`'s.
    static string ShowPrefix() =>
        _showPrefix ??= LiteralsAfter("HandleShowAttachmentsCommand(", "sb.Append(", 1)[0];

    /// The set handler's pair of equal refusals (268, 275); its interpolated
    /// success reply (281) is read by [`SetSuccess`], which takes the one
    /// `$`-prefixed argument and passes the plain pair by.
    static string ParameterError() =>
        _parameterError ??= RefusalLiteral("HandleSetAutoGrantAttachPerms(", "SendConsoleOutput(agentID, ", 2);

    /// The log handler's success output (169): its one interpolated `Output`
    /// template, read out of the body beside the plain refusal.
    static OutputTemplate LogSuccess() =>
        _logSuccess ??= InterpolatedOutputs("HandleDebugAttachmentsLog(", "MainConsole.Instance.Output(", 1)[0];

    /// The status handler's two outputs (175-176), in source order: the
    /// settings line and the level line.
    static List<OutputTemplate> StatusOutputs() =>
        _statusOutputs ??= InterpolatedOutputs("HandleDebugAttachmentsStatus(", "MainConsole.Instance.Output(", 2);

    /// The set handler's success reply (281): its one interpolated
    /// `SendConsoleOutput` template, the equal plain refusal pair passing over.
    static OutputTemplate SetSuccess() =>
        _setSuccess ??= InterpolatedOutputs("HandleSetAutoGrantAttachPerms(", "SendConsoleOutput(agentID, ", 1)[0];

    /// The definition, not a call site. `HandleShowAttachmentsCommand`
    /// (179-221) calls the report builder above its own text, so the bare
    /// name would find the caller's window first and read the wrong literals.
    const string ReportSignature = "static void GetAttachmentsReport(";

    /// `GetAttachmentsReport`'s (223-251) three plain texts, read out of the
    /// embedded source the way the refusals are: the `Append` prefix, the
    /// `AppendFormat` total template and the eight `AddRow` keys in source
    /// order, each anchor's occurrence count checked and the keys mapped
    /// positionally the way the registrations' five strings are. What stays
    /// transcribed is the control flow around them — the row order, the
    /// Temporary branch, the total line's place before the table — which is
    /// no text and cannot be read out of a literal.
    static string ReportPrefix() =>
        _reportPrefix ??= LiteralsAfter(ReportSignature, "sb.Append(", 1)[0];

    static string TotalFormat() =>
        _totalFormat ??= LiteralsAfter(ReportSignature, "sb.AppendFormat(", 1)[0];

    static string[] ReportLabels() =>
        _reportLabels ??= LiteralsAfter(ReportSignature, "ct.AddRow(", 8).ToArray();

    /// One argument of an `AddCommand` call: the text of a string literal
    /// with its escapes decoded and `+`-joined pieces concatenated, the
    /// value of a `true`/`false` flag, or neither — `this` and the handler
    /// identifiers carry no text.
    sealed class CallArgument
    {
        public string Text;
        public bool? Flag;
    }

    /// One `AddCommand` registration as the fixture's `register` line
    /// records it: the module/category label, the shared flag, the words the
    /// user types and the three help strings.
    sealed class Registration
    {
        public string Module;
        public string Shared;
        public string Words;
        public string ShortHelp;
        public string LongHelp;
        public string Description;
    }

    /// The four registrations in their source order, read out of
    /// `RegionLoaded`: the region console's (123), the two scene ones
    /// (126-134, 136-142) and the main console's (145-150). The strings map
    /// positionally — first the module, then the words, shorthelp, longhelp
    /// and, where the call carries one, the descriptive help. The region
    /// console's and the main console's carry the shared flag as an
    /// argument; the scene calls carry no flag — the module is an
    /// INonSharedRegionModule and the SceneBase overload's default is false
    /// (531-593), the one field inferred rather than read off this file.
    static List<Registration> Registrations(string source)
    {
        var registrations = new List<Registration>();
        registrations.Add(RegistrationFrom(source, "m_regionConsole?.AddCommand(", 1, 0, false));
        registrations.Add(RegistrationFrom(source, "scene.AddCommand(", 2, 0, true));
        registrations.Add(RegistrationFrom(source, "scene.AddCommand(", 2, 1, true));
        registrations.Add(RegistrationFrom(source, "MainConsole.Instance.Commands.AddCommand(", 1, 0, false));
        return registrations;
    }

    static Registration RegistrationFrom(string source, string anchor, int total, int occurrence, bool sceneShape)
    {
        int count = 0;
        int probe = source.IndexOf(anchor, StringComparison.Ordinal);
        while (probe >= 0)
        {
            count++;
            probe = source.IndexOf(anchor, probe + anchor.Length, StringComparison.Ordinal);
        }
        if (count != total)
            throw new InvalidOperationException($"{anchor} occurs {count} times, expected {total}");
        var strings = new List<string>();
        string shared = null;
        foreach (CallArgument argument in CallArguments(source, anchor, occurrence))
        {
            if (argument.Flag.HasValue)
            {
                if (shared != null)
                    throw new InvalidOperationException($"{anchor} carries two flags");
                shared = argument.Flag.Value ? "true" : "false";
            }
            if (argument.Text != null)
                strings.Add(argument.Text);
        }
        if (sceneShape)
        {
            if (shared != null)
                throw new InvalidOperationException("a scene registration carries a flag");
            shared = "false";
        }
        else if (shared == null)
            throw new InvalidOperationException($"{anchor} carries no flag");
        if (strings.Count != 4 && strings.Count != 5)
            throw new InvalidOperationException($"{anchor} carries {strings.Count} strings, expected four or five");
        return new Registration
        {
            Module = strings[0],
            Words = strings[1],
            ShortHelp = strings[2],
            LongHelp = strings[3],
            Description = strings.Count == 5 ? strings[4] : "",
            Shared = shared,
        };
    }

    /// The arguments of the `occurrence`th (0-based) call of `anchor`, in
    /// order. The anchor must carry its opening parenthesis.
    static List<CallArgument> CallArguments(string source, string anchor, int occurrence)
    {
        int at = source.IndexOf(anchor, StringComparison.Ordinal);
        for (int seen = 0; at >= 0 && seen < occurrence; seen++)
            at = source.IndexOf(anchor, at + anchor.Length, StringComparison.Ordinal);
        if (at < 0)
            throw new InvalidOperationException($"the pin's source lost {anchor}");
        var arguments = new List<CallArgument>();
        CallArgument current = null;
        int i = at + anchor.Length;
        while (i < source.Length)
        {
            char c = source[i];
            if (c == '"')
            {
                string text = ReadLiteral(source, ref i);
                int end;
                while (true)
                {
                    end = i;
                    while (end < source.Length && char.IsWhiteSpace(source[end]))
                        end++;
                    if (end >= source.Length || source[end] != '+')
                        break;
                    end++;
                    while (end < source.Length && char.IsWhiteSpace(source[end]))
                        end++;
                    if (end >= source.Length || source[end] != '"')
                        throw new InvalidOperationException("a '+'-joined piece is not a string literal");
                    i = end;
                    text += ReadLiteral(source, ref i);
                }
                i = end;
                current ??= new CallArgument();
                current.Text = current.Text == null ? text : current.Text + text;
                continue;
            }
            if (c == ')')
                break;
            if (c == ',')
            {
                arguments.Add(current ?? new CallArgument());
                current = null;
                i++;
                continue;
            }
            if (MatchWord(source, ref i, "true"))
            {
                current ??= new CallArgument();
                current.Flag = true;
                continue;
            }
            if (MatchWord(source, ref i, "false"))
            {
                current ??= new CallArgument();
                current.Flag = false;
                continue;
            }
            if (char.IsWhiteSpace(c))
            {
                i++;
                continue;
            }
            current ??= new CallArgument();
            while (i < source.Length && !char.IsWhiteSpace(source[i]) && source[i] != ',' && source[i] != ')')
                i++;
        }
        if (current != null)
            arguments.Add(current);
        return arguments;
    }

    /// Matches a whole identifier: `word` at the index, not followed by a
    /// letter, digit or underscore, consuming it.
    static bool MatchWord(string source, ref int i, string word)
    {
        if (source.IndexOf(word, i, StringComparison.Ordinal) != i)
            return false;
        int after = i + word.Length;
        if (after < source.Length && (char.IsLetterOrDigit(source[after]) || source[after] == '_'))
            return false;
        i = after;
        return true;
    }

    /// Reads one plain string literal from its opening quote: the escapes
    /// `\\`, `\"`, `\n`, `\r`, `\t` and `\0` decoded through `AppendEscape`.
    /// Verbatim (`@`) and interpolated (`$`) literals throw: the interpolated
    /// ones are [`ReadInterpolated`]'s to read, and a verbatim one a pin move
    /// introduces fails the run instead of recording a wrong text.
    static string ReadLiteral(string source, ref int i)
    {
        if (i >= source.Length || source[i] != '"')
            throw new InvalidOperationException("expected a string literal");
        int before = i - 1;
        while (before >= 0 && char.IsWhiteSpace(source[before]))
            before--;
        if (before >= 0 && (source[before] == '@' || source[before] == '$'))
            throw new InvalidOperationException("a verbatim or interpolated literal");
        i++;
        var text = new StringBuilder();
        while (i < source.Length)
        {
            char c = source[i];
            if (c == '"')
            {
                i++;
                return text.ToString();
            }
            if (c == '\\')
            {
                AppendEscape(source, ref i, text);
                continue;
            }
            text.Append(c);
            i++;
        }
        throw new InvalidOperationException("an unterminated string literal");
    }

    /// Decodes one escape sequence at `i` — `\\`, `\"`, `\n`, `\r`, `\t` and
    /// `\0`, the six both literal readers accept — appending its character to
    /// `text` and stepping `i` past it. An unknown escape throws, as in
    /// `ReadLiteral`, so a pin move that introduces one fails the run.
    static void AppendEscape(string source, ref int i, StringBuilder text)
    {
        if (i + 1 >= source.Length)
            throw new InvalidOperationException("an unterminated string literal");
        switch (source[i + 1])
        {
            case '\\': text.Append('\\'); break;
            case '"': text.Append('"'); break;
            case 'n': text.Append('\n'); break;
            case 'r': text.Append('\r'); break;
            case 't': text.Append('\t'); break;
            case '0': text.Append('\0'); break;
            default: throw new InvalidOperationException($"the literal's escape \\{source[i + 1]} is unknown");
        }
        i += 2;
    }

    /// Steps the window scan over one string literal — plain, verbatim or
    /// interpolated alike — leaving the index past its closing quote. The
    /// window scan only needs to step over literals; the interpolated braces
    /// inside them must not end it early.
    static void SkipLiteral(string source, ref int i)
    {
        i++;
        while (i < source.Length)
        {
            char c = source[i];
            if (c == '\\')
            {
                i += 2;
                continue;
            }
            if (c == '"')
            {
                i++;
                return;
            }
            i++;
        }
        throw new InvalidOperationException("an unterminated string literal");
    }

    /// Steps the window scan over one character literal.
    static void SkipChar(string source, ref int i)
    {
        i++;
        while (i < source.Length)
        {
            char c = source[i];
            if (c == '\\')
            {
                i += 2;
                continue;
            }
            if (c == '\'')
            {
                i++;
                return;
            }
            i++;
        }
        throw new InvalidOperationException("an unterminated character literal");
    }

    /// The refusal text a handler sends, read out of its body: every
    /// occurrence of `callPattern` inside the handler's window contributes
    /// one plain string literal — an occurrence whose argument is a variable
    /// or an interpolated literal passes over, since those format at
    /// runtime. All the texts must be equal, so a pair that disagrees fails
    /// the run.
    static string RefusalLiteral(string signature, string callPattern, int expected, string source = null)
    {
        List<string> texts = LiteralsAfter(signature, callPattern, expected, source);
        foreach (string text in texts)
            if (text != texts[0])
                throw new InvalidOperationException($"{signature}'s refusal literals disagree");
        return texts[0];
    }

    /// Every plain string literal directly following one occurrence of
    /// `callPattern` inside the method whose declaration holds `signature`,
    /// in source order, with the count checked against `expected`. An
    /// occurrence whose argument is a variable or an interpolated literal
    /// passes over, the interpolated ones being [`InterpolatedOutputs`]'s. The
    /// report's strings and the refusals are read through this one reader, so
    /// both fail the same way on a pin move. `source` names the embedded pin
    /// file to read — the attachments module by default, the avatar factory
    /// for the save queue's two close-outcome warnings (Q571d) — so the same
    /// reader serves both and neither stales the other.
    static List<string> LiteralsAfter(string signature, string callPattern, int expected, string source = null)
    {
        source ??= ModuleSource();
        (int start, int window) = MethodWindow(signature, source);
        var texts = new List<string>();
        int at = source.IndexOf(callPattern, start, StringComparison.Ordinal);
        while (at >= 0 && at < window)
        {
            int j = at + callPattern.Length;
            while (j < source.Length && char.IsWhiteSpace(source[j]))
                j++;
            if (j < source.Length && source[j] == '"')
                texts.Add(ReadLiteral(source, ref j));
            at = source.IndexOf(callPattern, at + callPattern.Length, StringComparison.Ordinal);
        }
        if (texts.Count != expected)
            throw new InvalidOperationException(
                $"{signature} sends {texts.Count} literals after {callPattern}, expected {expected}");
        return texts;
    }

    /// The method whose declaration holds `signature`: where it starts and
    /// where its body closes. The scan steps over string and character
    /// literals so interpolated braces inside them do not end it early. The
    /// plain and the interpolated readers both take their window from here, so
    /// both fail the same way on a pin move. `source` names the embedded pin
    /// file to scan, defaulting to the attachments module.
    static (int Start, int Window) MethodWindow(string signature, string source = null)
    {
        source ??= ModuleSource();
        int start = source.IndexOf(signature, StringComparison.Ordinal);
        if (start < 0)
            throw new InvalidOperationException($"the pin's source lost {signature}");
        int i = source.IndexOf('{', start);
        if (i < 0)
            throw new InvalidOperationException($"{signature} has no body");
        int depth = 0;
        while (i < source.Length)
        {
            char c = source[i];
            if (c == '/' && i + 1 < source.Length && (source[i + 1] == '/' || source[i + 1] == '*'))
            {
                SkipComment(source, ref i);
                continue;
            }
            if (c == '"')
            {
                SkipLiteral(source, ref i);
                continue;
            }
            if (c == '\'')
            {
                SkipChar(source, ref i);
                continue;
            }
            if (c == '{')
                depth++;
            else if (c == '}')
            {
                depth--;
                if (depth == 0)
                    return (start, i);
            }
            i++;
        }
        throw new InvalidOperationException($"{signature}'s body never closes");
    }

    /// <summary>
    /// Steps the window scan over one comment — a `//` line or a `/* … */`
    /// block — leaving the index past it. The pin's own comments hold
    /// apostrophes and braces and neither may start a literal or move the
    /// brace depth: `AvatarFactoryModule.SaveAppearance`'s body (884-932)
    /// carries "THIS region's inventory view" and "a child presence's", and
    /// the scan that reads its drop warning out has to step over both or it
    /// reads the apostrophe as the start of a character literal that never
    /// closes (Q571d). A `//` inside a string literal is not reached here:
    /// [`SkipLiteral`] has already stepped over it.
    /// </summary>
    static void SkipComment(string source, ref int i)
    {
        if (source[i + 1] == '/')
        {
            while (i < source.Length && source[i] != '\n')
                i++;
            return;
        }
        i += 2;
        while (i < source.Length)
        {
            if (source[i] == '*' && i + 1 < source.Length && source[i + 1] == '/')
            {
                i += 2;
                return;
            }
            i++;
        }
        throw new InvalidOperationException("an unterminated block comment");
    }

    /// One interpolated output the pin's handler sends: its `$"..."` literal
    /// converted to an indexed format template — every hole `{n}` in source
    /// order, its expression's alignment and format suffix carried into the
    /// template — with the hole expressions recorded beside it in the same
    /// order. [`Format`] fills the holes from the handler's own runtime state,
    /// by name, so a pin move that edits the static text or renames a hole
    /// fails the run instead of recording a stale text.
    sealed record OutputTemplate(string Format, string[] Holes);

    /// Every interpolated output template a handler sends, in source order:
    /// each `callPattern` occurrence inside the method whose declaration holds
    /// `signature` whose argument is a `$"..."` literal contributes one
    /// template, and the count is checked against `expected`. An occurrence
    /// whose argument is a plain literal or a variable passes over, the way
    /// [`LiteralsAfter`] does, so a handler's refusals and its success outputs
    /// are read by their own readers and neither stales the other.
    static List<OutputTemplate> InterpolatedOutputs(string signature, string callPattern, int expected)
    {
        string source = ModuleSource();
        (int start, int window) = MethodWindow(signature);
        var templates = new List<OutputTemplate>();
        int at = source.IndexOf(callPattern, start, StringComparison.Ordinal);
        while (at >= 0 && at < window)
        {
            int j = at + callPattern.Length;
            while (j < source.Length && char.IsWhiteSpace(source[j]))
                j++;
            if (j < source.Length && source[j] == '$')
                templates.Add(ReadInterpolated(source, ref j));
            at = source.IndexOf(callPattern, at + callPattern.Length, StringComparison.Ordinal);
        }
        if (templates.Count != expected)
            throw new InvalidOperationException(
                $"{signature} sends {templates.Count} interpolated templates after {callPattern}, expected {expected}");
        return templates;
    }

    /// Reads one interpolated (`$`-prefixed) string literal from its `$` and
    /// converts it to an indexed format template. The static text passes
    /// through with the escapes `AppendEscape` decodes and `{{`/`}}` kept as
    /// the format string's own escapes; each hole becomes `{n}` in source
    /// order through [`ReadHole`], which records its expression. A `}` outside
    /// a hole or an unterminated literal throws, as in `ReadLiteral`.
    static OutputTemplate ReadInterpolated(string source, ref int i)
    {
        if (i >= source.Length || source[i] != '$'
            || i + 1 >= source.Length || source[i + 1] != '"')
            throw new InvalidOperationException("expected an interpolated string literal");
        i += 2;
        var format = new StringBuilder();
        var holes = new List<string>();
        while (i < source.Length)
        {
            char c = source[i];
            if (c == '"')
            {
                i++;
                return new OutputTemplate(format.ToString(), holes.ToArray());
            }
            if (c == '\\')
            {
                AppendEscape(source, ref i, format);
                continue;
            }
            if (c == '{')
            {
                if (i + 1 < source.Length && source[i + 1] == '{')
                {
                    format.Append("{{");
                    i += 2;
                    continue;
                }
                ReadHole(source, ref i, format, holes);
                continue;
            }
            if (c == '}')
            {
                if (i + 1 < source.Length && source[i + 1] == '}')
                {
                    format.Append("}}");
                    i += 2;
                    continue;
                }
                throw new InvalidOperationException("a '}' outside a hole in an interpolated literal");
            }
            format.Append(c);
            i++;
        }
        throw new InvalidOperationException("an unterminated string literal");
    }

    /// Reads one hole of an interpolated literal, from its `{` to its matching
    /// `}`: the expression is the text up to the first top-level `,` or `:` —
    /// the alignment and format separator — and the suffix runs from there to
    /// the closing brace, carried into the template beside the hole's index.
    /// Nested literals, brackets and braces are stepped over, so a hole
    /// holding a conditional or a nested interpolation is read whole. An
    /// empty expression, an unbalanced bracket or a hole that never closes
    /// throws.
    static void ReadHole(string source, ref int i, StringBuilder format, List<string> holes)
    {
        int index = holes.Count;
        i++;
        int expressionStart = i;
        int separator = -1;
        int depth = 0;
        while (i < source.Length)
        {
            char c = source[i];
            if (c == '"')
            {
                SkipLiteral(source, ref i);
                continue;
            }
            if (c == '\'')
            {
                SkipChar(source, ref i);
                continue;
            }
            if (c == '{' || c == '(' || c == '[')
            {
                depth++;
                i++;
                continue;
            }
            if (c == '}' || c == ')' || c == ']')
            {
                if (depth == 0)
                {
                    if (c != '}')
                        throw new InvalidOperationException(
                            $"an interpolated literal's hole holds an unbalanced {c}");
                    int expressionEnd = separator < 0 ? i : separator;
                    string expression = source.Substring(expressionStart, expressionEnd - expressionStart).Trim();
                    if (expression.Length == 0)
                        throw new InvalidOperationException("an interpolated literal carries an empty hole");
                    string suffix = separator < 0 ? string.Empty : source.Substring(separator, i - separator);
                    format.Append('{').Append(index).Append(suffix).Append('}');
                    holes.Add(expression);
                    i++;
                    return;
                }
                depth--;
                i++;
                continue;
            }
            if (depth == 0 && separator < 0 && (c == ',' || c == ':'))
                separator = i;
            i++;
        }
        throw new InvalidOperationException("an interpolated literal's hole never closes");
    }

    /// Renders one extracted template: every hole's expression must be one the
    /// caller supplies a value for, looked up by name, so a pin move that
    /// renames a hole fails the run instead of recording a wrong text, and a
    /// reordered pair of holes still renders in the pin's own order. The values
    /// format the way the pin's interpolation would — `string.Format` over the
    /// recording host's culture, the BCL's, not a transcription.
    static string Format(OutputTemplate template, string what, params (string Name, object Value)[] supplied)
    {
        object[] arguments = new object[template.Holes.Length];
        for (int index = 0; index < template.Holes.Length; index++)
        {
            string hole = template.Holes[index];
            int match = Array.FindIndex(supplied, pair => pair.Name == hole);
            if (match < 0)
                throw new InvalidOperationException(
                    $"the pin's {what} template uses hole {hole}, which the handler's state supplies no value for");
            arguments[index] = supplied[match].Value;
        }
        return string.Format(template.Format, arguments);
    }

    static void AppendInventoryAccess(StringBuilder text, string variant, string value)
    {
        text.Append("inventory-access ").Append(variant);
        if (value.Length > 0)
            text.Append(' ').Append(Escape(value));
        text.Append('\n');
    }

    /// <summary>
    /// The two reads `Initialise` (64-76) makes, in its own order: the section
    /// absent records both reads as `section-absent` (the else branch, 74, sets
    /// `Enabled = true` without reading a key), a read that throws records the
    /// second read as `not-read` (the exception leaves `Initialise` before it),
    /// and each surviving read records its value or its exception with the
    /// message.
    /// </summary>
    static void AppendInitialiseReads(StringBuilder text, string section)
    {
        IConfigSource source = new IniConfigSource(new StringReader(section));
        IConfig config = source.Configs["Attachments"];
        if (config is null)
        {
            text.Append("read enabled section-absent\n");
            text.Append("read wear-replaces-all section-absent\n");
            return;
        }
        bool enabled;
        try
        {
            enabled = config.GetBoolean("Enabled", true);
        }
        catch (Exception exception)
        {
            text.Append("read enabled threw ").Append(exception.GetType().Name).Append('\n');
            if (exception.Message != null)
                text.Append("message ").Append(Escape(exception.Message)).Append('\n');
            text.Append("read wear-replaces-all not-read\n");
            return;
        }
        text.Append("read enabled ").Append(enabled ? "true" : "false").Append('\n');
        try
        {
            bool wear = config.GetBoolean("WearReplacesAll", true);
            text.Append("read wear-replaces-all ").Append(wear ? "true" : "false").Append('\n');
        }
        catch (Exception exception)
        {
            text.Append("read wear-replaces-all threw ").Append(exception.GetType().Name).Append('\n');
            if (exception.Message != null)
                text.Append("message ").Append(Escape(exception.Message)).Append('\n');
        }
    }

    // --- the report round ----------------------------------------------------

    static string RenderReport(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("openmetaverse ").Append(OpenMetaverseVersion()).Append('\n');
        text.Append("env culture=").Append(CultureInfo.CurrentCulture.Name).Append('\n');
        text.Append("source Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs (HandleShowAttachmentsCommand 179-221, GetAttachmentsReport 223-251)\n");
        text.Append("source Source/OpenSim.Framework.Console/ConsoleDisplayList.cs (the table layout)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (Name 1202)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs (GetScenePresence 1027-1037, ForEachRootScenePresence 1449-1466)\n");
        text.Append("sender the pin's Nini-free types: AttachmentPoint, UUID, Vector3, ConsoleDisplayList\n");

        // The enum table: every defined value and the text an out-of-range
        // value answers, which is its number.
        foreach (AttachmentPoint point in Enum.GetValues<AttachmentPoint>())
        {
            text.Append("enum ").Append((int)point).Append(' ')
                .Append(point).Append('\n');
        }
        foreach (int value in new[] { 100, 200, 255, 256, 300 })
        {
            text.Append("enum-overflow ").Append(value).Append(' ')
                .Append(((AttachmentPoint)value).ToString()).Append('\n');
        }

        // The value formats the rows print: the pinned `UUID.ToString` for the
        // fixture ids and the pinned `Vector3.ToString` for the fixture
        // positions, each followed by the components so a reader can tell the
        // rows apart.
        text.Append("uuid zero ").Append(UUID.Zero.ToString()).Append('\n');
        foreach (FixtureAttachment attachment in FixtureAttachments())
        {
            text.Append("uuid ").Append(attachment.ItemId).Append(' ')
                .Append(attachment.ItemId.ToString()).Append('\n');
            if (!attachment.FromItemId.IsZero())
                text.Append("uuid ").Append(attachment.FromItemId).Append(' ')
                    .Append(attachment.FromItemId.ToString()).Append('\n');
            text.Append("vec3 ").Append(FormatVector(attachment.Pos)).Append(' ')
                .Append(attachment.Pos.ToString()).Append('\n');
        }

        // The table layout both branches build, over the real
        // ConsoleDisplayList: the Temporary branch's rows and the From Item
        // branch's rows, each at the fixture's own values.
        text.Append("cdl-temporary ").Append(Escape(TableFor(FixtureAttachments()[0]))).Append('\n');
        text.Append("cdl-from-item ").Append(Escape(TableFor(FixtureAttachments()[1]))).Append('\n');

        // The command's cases, assembled over the doubled fixture.
        foreach (ReportCase report in ReportCases())
        {
            text.Append("case ").Append(report.Id).Append('\n');
            // The parsed command array, space-joined: no fixture word carries
            // a space of its own, so the Rust side splits the line back.
            text.Append("cmd ").Append(Escape(string.Join(" ", report.Command))).Append('\n');
            text.Append("output ").Append(Escape(report.Output)).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>
    /// One assembled report: the command line as the console parsed it (the
    /// words after none — the full array, as `Resolve` hands it) and the text
    /// `MainConsole.Instance.Output` received. A named miss still sends the
    /// empty string; the usage line is its own output.
    /// </summary>
    sealed record ReportCase(string Id, string[] Command, string Output);

    static List<ReportCase> ReportCases()
    {
        var cases = new List<ReportCase>();
        cases.Add(new ReportCase(
            "all-avatars",
            new[] { "attachments", "show" },
            ShowAttachments(FixturePresences(), new[] { "attachments", "show" })));
        cases.Add(new ReportCase(
            "named-lower-case",
            new[] { "attachments", "show", "ann", "ADMISSIONS" },
            ShowAttachments(FixturePresences(), new[] { "attachments", "show", "ann", "ADMISSIONS" })));
        cases.Add(new ReportCase(
            "named-bob",
            new[] { "attachments", "show", "Bob", "Builder" },
            ShowAttachments(FixturePresences(), new[] { "attachments", "show", "Bob", "Builder" })));
        cases.Add(new ReportCase(
            "named-miss",
            new[] { "attachments", "show", "Nobody", "Here" },
            ShowAttachments(FixturePresences(), new[] { "attachments", "show", "Nobody", "Here" })));
        cases.Add(new ReportCase(
            "named-child",
            new[] { "attachments", "show", "Cal", "Child" },
            ShowAttachments(FixturePresences(), new[] { "attachments", "show", "Cal", "Child" })));
        cases.Add(new ReportCase(
            "usage-one-name",
            new[] { "attachments", "show", "Ann" },
            ShowAttachments(FixturePresences(), new[] { "attachments", "show", "Ann" })));
        cases.Add(new ReportCase(
            "usage-extras-ignored",
            new[] { "attachments", "show", "Ann", "Admissions", "extra" },
            ShowAttachments(FixturePresences(), new[] { "attachments", "show", "Ann", "Admissions", "extra" })));
        return cases;
    }

    // The doubled fixture. The agent ids sort as their arrival order, so the
    // report's presence order — the pin's scene-graph dictionary order, which
    // is not guaranteed — is reproducible here and in Ferroan's sorted walk.
    const string RegionName = "Ferroan Test";

    static List<FixturePresence> FixturePresences() => new()
    {
        new FixturePresence(
            new UUID("0f0f0000-0000-4000-8000-000000000001"), "Ann", "Admissions", false,
            FixtureAttachments()[0], FixtureAttachments()[1]),
        new FixturePresence(
            new UUID("1e1e0000-0000-4000-8000-000000000002"), "Bob", "Builder", false,
            FixtureAttachments()[2], FixtureAttachments()[3]),
        new FixturePresence(
            new UUID("2d2d0000-0000-4000-8000-000000000003"), "Cal", "Child", true),
        new FixturePresence(
            new UUID("3c3c0000-0000-4000-8000-000000000004"), "Dee", "Nobody", false),
    };

    static List<FixtureAttachment> FixtureAttachments() => new()
    {
        // Ann's Box: the Temporary branch, a two-prim linkset, point 4.
        new FixtureAttachment(
            "Box", 101,
            new UUID("11111111-2222-4333-8444-555555555555"),
            UUID.Zero,
            4, 2,
            new Vector3(1.5f, 2.25f, 30f)),
        // Ann's Shirt: the From Item branch, point 0.
        new FixtureAttachment(
            "Shirt", 102,
            new UUID("66666666-7777-4888-8999-aaaaaaaaaaaa"),
            new UUID("dddddddd-eeee-4fff-8aaa-bbbbbbbbbbbb"),
            0, 1,
            new Vector3(0f, 0f, 0f)),
        // Bob's Hat: the Temporary branch, point 4's neighbour — the enum's
        // second value — one prim.
        new FixtureAttachment(
            "Hat", 103,
            new UUID("bbbbbbbb-cccc-4ddd-8eee-ffffffffffff"),
            UUID.Zero,
            1, 1,
            new Vector3(10f, 20f, 30f)),
        // Bob's Glasses: a point above the enum's range, whose text is its
        // number, and a negative position.
        new FixtureAttachment(
            "Glasses", 104,
            new UUID("99999999-8888-4777-8666-777777777777"),
            UUID.Zero,
            200, 1,
            new Vector3(-10.5f, 20.25f, -30.75f)),
    };

    sealed class FixtureAttachment
    {
        public readonly string Name;
        public readonly uint LocalId;
        public readonly UUID ItemId;
        public readonly UUID FromItemId;
        public readonly uint Point;
        public readonly int Prims;
        public readonly Vector3 Pos;

        public FixtureAttachment(
            string name, uint localId, UUID itemId, UUID fromItemId,
            uint point, int prims, Vector3 pos)
        {
            Name = name;
            LocalId = localId;
            ItemId = itemId;
            FromItemId = fromItemId;
            Point = point;
            Prims = prims;
            Pos = pos;
        }
    }

    sealed class FixturePresence
    {
        public readonly UUID Agent;
        public readonly string FirstName;
        public readonly string LastName;
        public readonly bool IsChildAgent;
        public readonly List<FixtureAttachment> Attachments = new();

        public string Name => string.Format("{0} {1}", FirstName, LastName);

        public FixturePresence(UUID agent, string firstName, string lastName, bool isChild,
            params FixtureAttachment[] attachments)
        {
            Agent = agent;
            FirstName = firstName;
            LastName = lastName;
            IsChildAgent = isChild;
            Attachments.AddRange(attachments);
        }
    }

    /// <summary>
    /// `HandleShowAttachmentsCommand` (179-221) over the doubled fixture: the
    /// single selected scene is the fixture region, the name lookup is
    /// `SceneGraph.GetScenePresence` (1027-1037)'s culture-insensitive
    /// equality over the presence list, the all-avatars walk skips child and
    /// deleted presences as `ForEachRootScenePresence` (1449-1466) does, and
    /// the output is what `MainConsole.Instance.Output` received — including
    /// the empty string a named miss still sends. The handler's two texts, the
    /// usage refusal and the all-avatars header, are read out of its body; the
    /// report the walk assembles is [`GetAttachmentsReport`]'s, whose own texts
    /// are read the same way.
    /// </summary>
    static string ShowAttachments(List<FixturePresence> presences, string[] cmd)
    {
        if (cmd.Length != 2 && cmd.Length < 4)
            // `Output` writes the text as one entry, with no trailing newline
            // of its own; the text is the pin handler's own literal (183),
            // read out of its body.
            return ShowUsage();

        bool targetNameSupplied = false;
        string optionalTargetFirstName = null;
        string optionalTargetLastName = null;

        if (cmd.Length >= 4)
        {
            targetNameSupplied = true;
            optionalTargetFirstName = cmd[2];
            optionalTargetLastName = cmd[3];
        }

        StringBuilder sb = new();
        // `sm.ForEachSelectedScene`: the one selected scene is the region.
        if (targetNameSupplied)
        {
            FixturePresence sp = presences.FirstOrDefault(p =>
                string.Equals(p.FirstName, optionalTargetFirstName, StringComparison.CurrentCultureIgnoreCase)
                && string.Equals(p.LastName, optionalTargetLastName, StringComparison.CurrentCultureIgnoreCase));
            if (sp is not null && !sp.IsChildAgent)
                GetAttachmentsReport(sp, sb);
        }
        else
        {
            // The header is the pin's own literal (214), read out of the
            // handler's body; the region name after it is the fixture's.
            sb.Append(ShowPrefix());
            sb.AppendLine(RegionName);
            foreach (FixturePresence sp in presences
                         .Where(p => !p.IsChildAgent)
                         .OrderBy(p => p.Agent.ToString(), StringComparer.Ordinal))
                GetAttachmentsReport(sp, sb);
        }

        return sb.ToString();
    }

    /// <summary>
    /// `GetAttachmentsReport` (223-251) over one doubled presence: the header,
    /// the rows every attachment contributes to one list in insertion order,
    /// the total line — which the pin appends before the table — and the
    /// table itself, laid out by the pin's own `ConsoleDisplayList`. The
    /// header's prefix, the eight row keys and the total template are the
    /// pin's own literals read out of the embedded source; what is
    /// transcribed is the order and the branches around them.
    /// </summary>
    static void GetAttachmentsReport(FixturePresence sp, StringBuilder sb)
    {
        string[] labels = ReportLabels();
        sb.Append(ReportPrefix());
        sb.AppendLine(sp.Name);

        ConsoleDisplayList ct = new();

        int totalprims = 0;
        List<FixtureAttachment> attachmentObjects = sp.Attachments;
        for (int i = 0; i < attachmentObjects.Count; ++i)
        {
            FixtureAttachment attachmentObject = attachmentObjects[i];
            ct.Indent = 2;
            ct.AddRow(labels[0], attachmentObject.Name);
            ct.AddRow(labels[1], attachmentObject.LocalId);
            ct.AddRow(labels[2], attachmentObject.ItemId);
            if (attachmentObject.FromItemId.IsZero())
                ct.AddRow(labels[3], "");
            else
                ct.AddRow(labels[4], attachmentObject.FromItemId);
            ct.AddRow(labels[5], (AttachmentPoint)attachmentObject.Point);
            ct.AddRow(labels[6], attachmentObject.Prims);
            ct.AddRow(labels[7], attachmentObject.Pos + "\n");
            totalprims += attachmentObject.Prims;
        }
        sb.AppendFormat(TotalFormat(), sp.Name, totalprims);

        ct.AddToStringBuilder(sb);
    }

    /// <summary>
    /// The table one attachment's rows lay out to, over the real
    /// `ConsoleDisplayList` at the real indent.
    /// </summary>
    static string TableFor(FixtureAttachment attachment)
    {
        string[] labels = ReportLabels();
        ConsoleDisplayList ct = new();
        ct.Indent = 2;
        ct.AddRow(labels[0], attachment.Name);
        ct.AddRow(labels[1], attachment.LocalId);
        ct.AddRow(labels[2], attachment.ItemId);
        if (attachment.FromItemId.IsZero())
            ct.AddRow(labels[3], "");
        else
            ct.AddRow(labels[4], attachment.FromItemId);
        ct.AddRow(labels[5], (AttachmentPoint)attachment.Point);
        ct.AddRow(labels[6], attachment.Prims);
        ct.AddRow(labels[7], attachment.Pos + "\n");
        StringBuilder sb = new();
        ct.AddToStringBuilder(sb);
        return sb.ToString();
    }

    static string FormatVector(Vector3 vector) =>
        vector.X.ToString(CultureInfo.CurrentCulture) + ","
        + vector.Y.ToString(CultureInfo.CurrentCulture) + ","
        + vector.Z.ToString(CultureInfo.CurrentCulture);

    // --- the command round ----------------------------------------------------

    /// <summary>
    /// The three handlers the report round does not cover, run over one
    /// session's state: the debug level, the extra settings and the console
    /// output entries. `attachments show` is the report round's; its
    /// registration is recorded here because the four registrations belong
    /// together.
    /// </summary>
    sealed class CommandSession
    {
        public int DebugLevel;
        public readonly Dictionary<string, string> ExtraSettings = new();
        public readonly List<string> Output = new();

        public void Run(string[] cmd)
        {
            Output.Clear();
            if (cmd.Length >= 3 && cmd[0] == "debug" && cmd[1] == "attachments" && cmd[2] == "log")
                DebugAttachmentsLog(cmd[3..]);
            else if (cmd.Length >= 3 && cmd[0] == "debug" && cmd[1] == "attachments" && cmd[2] == "status")
                DebugAttachmentsStatus();
            else if (cmd.Length >= 2 && cmd[0] == "set" && cmd[1] == "auto_grant_attach_perms")
                SetAutoGrantAttachPerms(cmd[2..]);
            else
                throw new InvalidOperationException(
                    "the command tree routes no handler for " + string.Join(" ", cmd));
        }

        /// <summary>
        /// HandleDebugAttachmentsLog (160-171). The pin receives the full
        /// parsed array, so its `args.Length == 4` check counts the three
        /// command words together with the level; the registered words are
        /// rebuilt here so the check stays the pin's own. `int.TryParse` is
        /// the BCL's, not a transcription. The success output's text is the
        /// pin's own interpolated template (169), read out of the handler's
        /// body, its two holes filled from the session's level and the fixture
        /// scene name by name.
        /// </summary>
        void DebugAttachmentsLog(string[] rest)
        {
            string[] args = new string[3 + rest.Length];
            args[0] = "debug";
            args[1] = "attachments";
            args[2] = "log";
            Array.Copy(rest, 0, args, 3, rest.Length);
            if (!(args.Length == 4 && int.TryParse(args[3], out int debugLevel)))
            {
                Output.Add(LogUsage());
            }
            else
            {
                DebugLevel = debugLevel;
                Output.Add(Format(
                    LogSuccess(),
                    "log handler's success output",
                    ("DebugLevel", (object)DebugLevel),
                    ("m_scene.Name", (object)RegionName)));
            }
        }

        /// <summary>
        /// HandleDebugAttachmentsStatus (173-177): two `Output` calls and no
        /// argument check — the handler answers any invocation. The remote
        /// console shows one scroll entry per command, so the Ferroan side
        /// joins the two lines with a newline; both are recorded as sent.
        /// Their texts are the pin's own interpolated templates (175-176),
        /// read out of the handler's body in source order, each filled from
        /// the session's state and the fixture scene name by name.
        /// </summary>
        void DebugAttachmentsStatus()
        {
            List<OutputTemplate> status = StatusOutputs();
            Output.Add(Format(status[0], "status handler's settings line",
                ("m_scene.Name", (object)RegionName)));
            Output.Add(Format(status[1], "status handler's level line",
                ("DebugLevel", (object)DebugLevel)));
        }

        /// <summary>
        /// HandleSetAutoGrantAttachPerms (261-282). The pin's parms carry the
        /// parsed words plus the invoker UUID last (`RegionConsoleModule
        /// .RunCommand` 125-126); it drops that element (263-264) and requires
        /// three (266), so the value is `parms[2]` (272) and the exact-case
        /// check is the pin's (273). The remote console has no
        /// invoker: the two command words plus the remainder stand in for the
        /// pin's array, and the length and value verdicts are the pin's. The
        /// reply goes to the invoking agent's console at the pin (281 via
        /// `SendConsoleOutput` 253-259) and to the console scroll in Ferroan;
        /// its text is the pin's own interpolated template (281), read out of
        /// the handler's body, its hole filled from the validated value.
        /// </summary>
        void SetAutoGrantAttachPerms(string[] rest)
        {
            string[] parms = new string[2 + rest.Length];
            parms[0] = "set";
            parms[1] = "auto_grant_attach_perms";
            Array.Copy(rest, 0, parms, 2, rest.Length);
            if (parms.Length != 3)
            {
                Output.Add(ParameterError());
                return;
            }
            string val = parms[2];
            if (val != "true" && val != "false")
            {
                Output.Add(ParameterError());
                return;
            }
            StoreExtraSetting("auto_grant_attach_perms", val);
            Output.Add(Format(SetSuccess(), "set handler's success reply",
                ("val", (object)val)));
        }

        /// <summary>
        /// `Scene.StoreExtraSetting` (Scene.cs 6776-6792) without its
        /// persistence and event halves: a same-value store is skipped. The
        /// region-extra write and the change trigger are deferred — the pin's
        /// trigger has no subscribers at this revision.
        /// </summary>
        void StoreExtraSetting(string name, string val)
        {
            if (ExtraSettings.TryGetValue(name, out string oldVal) && oldVal == val)
                return;
            ExtraSettings[name] = val;
        }
    }

    static List<(string Id, string[] Cmd)> CommandCases() => new()
    {
        ("status-default", new[] { "debug", "attachments", "status" }),
        ("log-one", new[] { "debug", "attachments", "log", "1" }),
        ("log-two", new[] { "debug", "attachments", "log", "1", "2" }),
        ("log-garbage", new[] { "debug", "attachments", "log", "maybe" }),
        ("log-negative", new[] { "debug", "attachments", "log", "-1" }),
        ("log-plus", new[] { "debug", "attachments", "log", "+1" }),
        ("log-zero", new[] { "debug", "attachments", "log", "0" }),
        ("log-no-arg", new[] { "debug", "attachments", "log" }),
        ("status-extra", new[] { "debug", "attachments", "status", "ignore", "me" }),
        ("set-true", new[] { "set", "auto_grant_attach_perms", "true" }),
        ("set-false", new[] { "set", "auto_grant_attach_perms", "false" }),
        ("set-same", new[] { "set", "auto_grant_attach_perms", "false" }),
        ("set-garbage", new[] { "set", "auto_grant_attach_perms", "maybe" }),
        ("set-noval", new[] { "set", "auto_grant_attach_perms" }),
        ("set-case", new[] { "set", "auto_grant_attach_perms", "TRUE" }),
        ("set-extra", new[] { "set", "auto_grant_attach_perms", "true", "extra" }),
    };

    static string RenderCommands(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("env culture=").Append(CultureInfo.CurrentCulture.Name).Append('\n');
        text.Append("source Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs (RegionLoaded 106-151, HandleDebugAttachmentsLog 160-171, HandleDebugAttachmentsStatus 173-177, SendConsoleOutput 253-259, HandleSetAutoGrantAttachPerms 261-282)\n");
        text.Append("source Source/OpenSim.Region.ClientStack.LindenCaps/RegionConsoleModule.cs (SendConsoleOutput 110-120, RunCommand 122-132, AddCommand 151-154)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/SceneBase.cs (AddCommand overloads 531-593)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/Scene.cs (StoreExtraSetting 6776-6792)\n");
        text.Append("sender handler bodies transcribed over the fixture scene name; the three refusals and the four success outputs' texts are read out of the pin's handler bodies — the interpolated ones as templates whose holes the session's state fills by name — and the only pinned runtime primitive is int.TryParse\n");
        text.Append("invoker the region console appends the invoker UUID to the parsed words (RunCommand 125-126) and the handler drops it (263-264); the Ferroan remote console has no invoker, so each verdict is over the words after the registered ones\n");
        text.Append("scene ").Append(Escape(RegionName)).Append('\n');

        // The four registrations, read out of the pin's source: the console
        // module/category label, its shared flag, the words the user types and
        // the three help strings. `descriptivehelp` is empty where the call
        // takes no sixth string: the SceneBase overload passes string.Empty
        // (553) and the region console's AddCommand has no descriptive help
        // at all (RegionConsoleModule 151-154). The two scene registrations
        // carry no flag argument — the module is an INonSharedRegionModule
        // and the overload's default is false (SceneBase.cs 531-593) — the
        // one field inferred rather than read; the region console's and the
        // MainConsole's flags are arguments of their calls.
        foreach (Registration registration in Registrations(ModuleSource()))
            text.Append("register ").Append(Escape(registration.Module))
                .Append(" shared=").Append(registration.Shared)
                .Append(" words=").Append(Escape(registration.Words))
                .Append(" shorthelp=").Append(Escape(registration.ShortHelp))
                .Append(" longhelp=").Append(Escape(registration.LongHelp))
                .Append(" descriptivehelp=").Append(Escape(registration.Description))
                .Append('\n');

        var session = new CommandSession();
        foreach ((string id, string[] cmd) in CommandCases())
        {
            session.Run(cmd);
            text.Append("case ").Append(id).Append('\n');
            // The input as typed, space-joined; no word carries a space of
            // its own, so the Rust side splits the line back.
            text.Append("cmd ").Append(Escape(string.Join(" ", cmd))).Append('\n');
            foreach (string line in session.Output)
                text.Append("out ").Append(Escape(line)).Append('\n');
            text.Append("level ").Append(session.DebugLevel).Append('\n');
            if (session.ExtraSettings.Count == 0)
                text.Append("extra-absent\n");
            foreach (KeyValuePair<string, string> extra in session.ExtraSettings)
                text.Append("extra ").Append(Escape(extra.Key)).Append(' ').Append(Escape(extra.Value)).Append('\n');
        }
        return text.ToString();
    }

    // --- the detach round ----------------------------------------------------

    /// <summary>
    /// The detach outcomes (P2.13d, Q571d): what the pin's
    /// `DetachSingleAttachmentToGround` leaves behind on a genuinely worn
    /// linkset — the unpositioned form at 818-824 and the body both forms run
    /// at 826-904 — and what `AvatarFactoryModule`'s save queue does when a
    /// close or a fired save meets a presence that is gone.
    ///
    /// Every case runs the pin's own modules over a real test scene, the setup
    /// the pin's own `AttachmentCameraTests` (55-80) uses, one fresh
    /// `SceneHelpers` and `Scene` per case so nothing leaks between them, and
    /// reads every line back off the pin's own objects after the call. Nothing
    /// here is transcribed: the wear is `AttachmentsModule.AttachObject`
    /// (594-601) over `AttachObjectInternal` (613-746), the detach is the
    /// pin's own method, and the appearance record is populated by the pin's
    /// own `AddSceneObjectAsNewAttachmentInInv` (1189-1208) and
    /// `ShowAttachInUserInventory` (1391-1423). The reflection is only where
    /// the pin keeps what the oracle must observe private: the save queue and
    /// the update timer (`AvatarFactoryModule` 55-57), the two close-out paths
    /// (129 and 884), `AttachmentsModule.Enabled`'s private setter (59) and
    /// the scene's two cached services (`Scene.cs` 337 and 346).
    ///
    /// One object in the round is not the pin's: the test scene registers no
    /// avatar-service module, so `Scene.AvatarService` (749-756) answers null
    /// and the factory's write dies on it. A recording `IAvatarService` stands
    /// in for it, which is what lets `write` report the avatar-service write
    /// rather than the invoked method's return — both of `FlushAppearanceSaveOnClose`'s
    /// and `SaveAppearance`'s loss legs return normally (136-142 and 891-901),
    /// so a return-based key would read `completed` on all three factory cases.
    ///
    /// What is **not** recorded is everything the pin's own copy path
    /// generates at random. `InventoryAccessModule.CreateItemForObject` gives
    /// the new attachment's inventory item `UUID.Random()` and a wall-clock
    /// creation date (879-886), so `FromItemID` — and with it the appearance
    /// entry's item id (1414), the delete's argument (891) and the send's
    /// (892) — differs on every run. Those are recorded by role and by the
    /// facts that tie them together, which is all a port can match: that the
    /// wear set it (1205), that the appearance entry carries the same one,
    /// that the delete and the send carry the same one, and that the tail
    /// zeroed it (866).
    /// </summary>

    /// The fixed ids, placements and shapes the round runs on. None is
    /// generated: the region, the two agents, the script item and its asset
    /// are literals, and the group's two part UUIDs are the ones
    /// `SceneHelpers.CreateSceneObject` (718-735) derives from the tail the
    /// round passes — the root `...000000000010` and the child
    /// `...000000000011`.
    static readonly UUID DetachRegion = new("7c7c0000-0000-4000-8000-0000000000d3");
    static readonly UUID DetachAgent = new("5a5a0000-0000-4000-8000-0000000000d1");
    static readonly UUID DetachOtherAgent = new("6b6b0000-0000-4000-8000-0000000000d2");
    static readonly UUID DetachScriptItem = new("8d8d0000-0000-4000-8000-0000000000d4");
    static readonly UUID DetachScriptAsset = new("9e9e0000-0000-4000-8000-0000000000d5");
    /// The positioned form's drop point. It sits inside the region:
    /// `Scene.PositionIsInCurrentRegion` (3074-3085) bounds X and Y by
    /// `RegionInfo.RegionSizeX/Y`, which is `Constants.RegionSize` whatever
    /// handle the scene was built with, and `SceneObjectGroup.AbsolutePosition`'s
    /// setter (931-1004) takes the crossing branch and writes nothing when the
    /// point is outside it.
    static readonly Vector3 DetachDropPosition = new(200f, 100f, 30f);
    /// A half turn about Z, which is exact in the pinned `Quaternion`'s four
    /// floats: the rotation the positioned form writes (877) and the one the
    /// fixture records are then the same bits, where a quarter turn derived
    /// from a trigonometric call would not be.
    static readonly Quaternion DetachDropTurn = new(0f, 0f, 1f, 0f);

    /// <summary>
    /// The instant the harness leaves `RootPart.Rezzed` at before the call. The
    /// pin stamps it unconditionally — `rootPart.Rezzed = DateTime.Now;` (884)
    /// sits in the locked tail with no branch around it — so a case that ran
    /// inside one clock tick could not tell "stamped" from "not stamped" by
    /// comparing two `DateTime.Now` readings. A fixed past instant can: the
    /// value after the call is either past it or it is not, and no wall clock
    /// enters the file either way.
    /// </summary>
    static readonly DateTime DetachFixedRezzed = new(2001, 1, 1, 0, 0, 0, DateTimeKind.Utc);

    /// The linkset's prim count, the uuid tail `SceneHelpers.AddSceneObject`
    /// gives it, the offset the unknown-group case adds to the worn group's own
    /// local id, and the region the round names.
    const int DetachParts = 2;
    const int DetachUuidTail = 0x10;
    const uint DetachLocalIdMiss = 1000;
    const string DetachRegionName = "Ferroan Detach";

    /// <summary>
    /// One detach case: the wear it sets up, the call it makes and the state
    /// the pin is in before that call. `Wear` is `worn` (the pin's own recipe,
    /// `addToInventory: true`), `temp` (the same call with `addToInventory:
    /// false`, which leaves `FromItemID` nil — the shape the Linden-spec
    /// comment at 844 names) or `unworn` (the object is added to the scene and
    /// never worn). `Call` is the unpositioned ground form (818), the
    /// positioned one (826), or one of the three save-queue close-out paths,
    /// which are the avatar factory's and not the module's. `Point` is the wear
    /// point and every detach case leaves it null, which is Chest (2059); the
    /// exit round's HUD case is the one that sets it, because
    /// `HasPrivateAttachmentPoint` (467–474) is the third conjunct of 3039–3041
    /// and no detach case turns on it.
    /// </summary>
    sealed record DetachCase(
        string Id,
        string Wear,
        string Call,
        bool LocalIdMiss,
        string Actor,
        bool DenyRez,
        string Enabled,
        Vector3? Position,
        Quaternion? Rotation,
        uint? Point = null);

    static List<DetachCase> DetachCases() => new()
    {
        new DetachCase("ground-no-position", "worn", "detach-ground", false, "wearer", false, "on", null, null),
        new DetachCase(
            "ground-positioned-identity", "worn", "detach-positioned", false, "wearer", false, "on",
            DetachDropPosition, Quaternion.Identity),
        new DetachCase(
            "ground-positioned-turn", "worn", "detach-positioned", false, "wearer", false, "on",
            DetachDropPosition, DetachDropTurn),
        // The config route the brief names: `[Attachments] Enabled = false`
        // reaches Initialise (64-76), so AddRegion (78-93) never registers the
        // module and the wear itself is refused at 597-598. The gate at 828 is the
        // first statement of the body, so this case and the next one together
        // are what prove it: an unattached object would also answer nothing at
        // 835, and only a genuinely worn one distinguishes the two.
        new DetachCase("refusal-disabled", "unworn", "detach-ground", false, "wearer", false, "off", null, null),
        new DetachCase("refusal-disabled-worn", "worn", "detach-ground", false, "wearer", false, "flipped-off", null, null),
        new DetachCase("refusal-unknown-group", "worn", "detach-ground", true, "wearer", false, "on", null, null),
        new DetachCase("refusal-mismatch", "worn", "detach-ground", false, "other", false, "on", null, null),
        new DetachCase("refusal-temp", "temp", "detach-ground", false, "wearer", false, "on", null, null),
        new DetachCase("refusal-cannot-rez", "worn", "detach-ground", false, "wearer", true, "on", null, null),
        new DetachCase("save-queue-flushed", "worn", "flush-close", false, "wearer", false, "on", null, null),
        new DetachCase("save-queue-lost", "worn", "lost-close", false, "wearer", false, "on", null, null),
        new DetachCase("save-queue-fires-with-no-presence", "worn", "save-appearance", false, "wearer", false, "on", null, null),
    };

    /// <summary>
    /// One appearance record entry, reduced to what a port can match: the
    /// point it sits at, and whether its item id is the group's own
    /// `FromItemID` and its asset id is zero. The item id is the random one the
    /// pin's copy path generated (see the round's summary) and the asset id is
    /// the asset service's, so neither is a fixture value.
    /// </summary>
    sealed record AppearanceEntry(int Point, bool FromItem, bool ZeroAsset);

    /// <summary>
    /// One side of a case, read off the pin's own objects: the group's absolute
    /// position and rotation, its attachment shape, the presence's attachment
    /// list and appearance record, the script item's permissions, the save
    /// queue's entry for the agent and the group's changed flag.
    /// </summary>
    sealed record DetachState(
        Vector3 Position,
        Quaternion Rotation,
        bool IsAttachment,
        List<(string Part, int State)> ShapeStates,
        byte LastAttachPoint,
        bool FromItemIdSet,
        UUID AttachedAvatar,
        int AttachmentCount,
        List<AppearanceEntry> Appearance,
        int PermsMask,
        UUID PermsGranter,
        bool SaveQueued,
        long DeadlineSeconds,
        bool GroupChanged);

    /// <summary>
    /// The two sends the detach tail makes, in order: `SendRemoveInventoryItem`
    /// (892) and `SendClearFollowCamProperties` (913, reached from 899). The
    /// pin's `TestClient` records the second into `ReceivedClearFollowCams`
    /// (48, 1254-1257) but its first (818-820) is an empty body, so the proxy
    /// records both and forwards everything else to the `TestClient` it wraps.
    /// </summary>
    public sealed class ClientSendLog
    {
        public readonly List<(string Kind, UUID Item)> Entries = new();
    }

    /// <summary>
    /// The inventory deletes the detach tail makes (891), with the agent and
    /// the item ids each carried.
    /// </summary>
    public sealed class InventoryDeleteLog
    {
        public readonly List<(UUID Agent, List<UUID> Items)> Entries = new();
    }

    /// <summary>
    /// A recording proxy over the presence's `TestClient`. Everything forwards
    /// to the wrapped client, so the pin's own behaviour is unchanged; only the
    /// two sends the detach tail makes are also written down, in order. The
    /// shape is the land-buy oracle's `ClientProxy` (`For` and `Invoke`, Program.cs 1740-1794): `Create` through
    /// `object`, and a `TargetInvocationException` unwrapped to the pin's own
    /// exception rather than the reflection wrapper's.
    /// </summary>
    public class ClientProxy : DispatchProxy
    {
        public object Target;
        public ClientSendLog Log;

        public static OpenSim.Framework.IClientAPI For(OpenSim.Framework.IClientAPI target, ClientSendLog log)
        {
            ClientProxy proxy = (ClientProxy)(object)Create<OpenSim.Framework.IClientAPI, ClientProxy>();
            proxy.Target = target;
            proxy.Log = log;
            return (OpenSim.Framework.IClientAPI)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            if (method.Name == "SendRemoveInventoryItem")
                Log.Entries.Add(("remove-inventory-item", (UUID)args[0]));
            else if (method.Name == "SendClearFollowCamProperties")
                Log.Entries.Add(("clear-follow-cams", (UUID)args[0]));
            try
            {
                return method.Invoke(Target, args);
            }
            catch (TargetInvocationException wrapped) when (wrapped.InnerException is not null)
            {
                throw wrapped.InnerException;
            }
        }
    }

    /// <summary>
    /// A recording proxy over the scene's inventory service. The detach tail's
    /// `DeleteItems` (891) is the only call this round records; everything else
    /// — the folder read the wear's copy path makes (1198-1202), the item read
    /// `ShowAttachInUserInventory` makes (1409) — forwards to the pin's own
    /// `LocalInventoryServicesConnector`, which is what makes the wear genuine.
    /// </summary>
    public class InventoryProxy : DispatchProxy
    {
        public object Target;
        public InventoryDeleteLog Log;

        public static IInventoryService For(IInventoryService target, InventoryDeleteLog log)
        {
            InventoryProxy proxy = (InventoryProxy)(object)Create<IInventoryService, InventoryProxy>();
            proxy.Target = target;
            proxy.Log = log;
            return (IInventoryService)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            if (method.Name == "DeleteItems")
                Log.Entries.Add(((UUID)args[0], (List<UUID>)args[1]));
            try
            {
                return method.Invoke(Target, args);
            }
            catch (TargetInvocationException wrapped) when (wrapped.InnerException is not null)
            {
                throw wrapped.InnerException;
            }
        }
    }

    /// <summary>
    /// The avatar-service writes the round observes. `SaveAppearance` reaches
    /// `Scene.AvatarService.SetAppearance` (923) only past both of its presence
    /// guards — the null one at 891-901 and the child one at 902-913 — so a
    /// recorded call is the positive evidence that the write ran and an empty
    /// log is the evidence that it did not. That is the distinction `write`
    /// reports, and `presence-gone` alone only implies it.
    /// </summary>
    public sealed class AvatarWriteLog
    {
        public readonly List<UUID> Agents = new();
    }

    /// <summary>
    /// A recording `IAvatarService`, installed where the test scene has none:
    /// `Scene.AvatarService` (749-756) resolves through `RequestModuleInterface`
    /// and answers null with no module registered, so the pin's own write died
    /// on it and every case that reached the write recorded the same
    /// `NullReferenceException` whatever leg it took. Nothing forwards here —
    /// there is no target to forward to — and every member answers `default`,
    /// which is unobserved at this pin: `SaveAppearance` calls `SetAppearance`
    /// and ignores its answer (923-924).
    /// </summary>
    public class AvatarProxy : DispatchProxy
    {
        public AvatarWriteLog Log;

        public static IAvatarService For(AvatarWriteLog log)
        {
            AvatarProxy proxy = (AvatarProxy)(object)Create<IAvatarService, AvatarProxy>();
            proxy.Log = log;
            return (IAvatarService)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            if (method.Name == "SetAppearance")
                Log.Agents.Add((UUID)args[0]);
            return method.ReturnType.IsValueType ? Activator.CreateInstance(method.ReturnType) : null;
        }
    }

    /// <summary>
    /// One case's scene, its wear and its recordings. Built fresh per case, so
    /// no case sees another's presence, group, queue or timer.
    /// </summary>
    sealed class DetachRig
    {
        /// PERMISSION_TAKE_CONTROLS and PERMISSION_CONTROL_CAMERA — the two the
        /// detach tail's own comment (898) names — and the mask the script item
        /// is worn with.
        public const int TakeControls = 4;
        public const int ControlCamera = 2048;
        public const int ScriptPerms = TakeControls | ControlCamera;

        public readonly DetachCase Case;
        public readonly Scene Scene;
        public readonly ScenePresence Wearer;
        public readonly ScenePresence Other;
        public readonly SceneObjectGroup Group;
        public readonly OpenSim.Framework.TaskInventoryItem ScriptItem;
        public readonly AttachmentsModule Module;
        public readonly AvatarFactoryModule Factory;
        public readonly ClientSendLog Sends = new();
        public readonly InventoryDeleteLog Deletes = new();
        public readonly AvatarWriteLog AvatarWrites = new();
        public readonly ConcurrentDictionary<UUID, long> SaveQueue;
        public readonly System.Timers.Timer UpdateTimer;
        public bool Attached;
        public bool PresenceGone;
        public string Invokes = "";
        public string EntryRemovedBy = "";
        public string Threw = "";
        public string WriteOutcome = "";
        public string WriteMessage = "";
        public UUID FromItemIdBefore = UUID.Zero;

        /// <param name="c">The case the rig sets up.</param>
        /// <param name="withEntityTransfer">
        /// The crossing round's destination scenes carry the pin's own
        /// `EntityTransferModule`: `IncomingAttechments` (Scene.cs 3217-3230)
        /// does not null-check `Scene.EntityTransferModule` (777), and the
        /// property is only ever assigned from `SetModuleInterfaces` (1704), so
        /// a landing without it dies on a null reference. The module's
        /// `Initialise` (EntityTransferModule.cs 337-349) enables itself only
        /// under its own config key, whose value is its `Name` (332-335). The
        /// detach and attach rounds pass nothing and see no change: the default
        /// keeps their scenes exactly as they were.
        /// </param>
        /// <param name="uuidTail">
        /// The uuid tail the rig's own group takes. The crossing round's
        /// destination must not hold a group under the uuid an incoming clone
        /// carries, or "landed" would read true for the rig's own object; the
        /// default keeps every earlier round's group at `0x10`.
        /// </param>
        public DetachRig(DetachCase c, bool withEntityTransfer = false, int uuidTail = DetachUuidTail)
        {
            Case = c;

            // SceneHelpers loads the simulator service assemblies relative to
            // the working directory (the sit-pose oracle's note applies here
            // too), and prints a line per scene it sets up. The fixture is
            // written to files, so that console noise stays out of it.
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene(DetachRegionName, DetachRegion, 1024, 1024);

            var config = new IniConfigSource();
            // One `"Modules"` section holds both keys: `AddConfig` throws on a
            // name it already holds, and the crossing destination is the first
            // rig to set the entity-transfer key beside the inventory-access
            // one. The detach and attach rounds set only the first, so their
            // scenes are unchanged.
            var moduleConfig = config.AddConfig("Modules");
            moduleConfig.Set("InventoryAccessModule", "BasicInventoryAccessModule");
            EntityTransferModule entityTransfer = withEntityTransfer ? new EntityTransferModule() : null;
            if (entityTransfer is not null)
                moduleConfig.Set("EntityTransferModule", entityTransfer.Name);
            if (c.Enabled == "off")
                config.AddConfig("Attachments").Set("Enabled", "false");

            Module = new AttachmentsModule();
            Factory = new AvatarFactoryModule();
            object[] modules = entityTransfer is null
                ? new object[] { Module, new BasicInventoryAccessModule(), Factory }
                : new object[] { Module, new BasicInventoryAccessModule(), Factory, entityTransfer };
            SceneHelpers.SetupSceneModules(Scene, config, modules);

            // The factory's update timer (55, its 500 ms interval from
            // m_checkTime 54, armed by RegionLoaded 151-157) would fire HandleAppearanceUpdateTimer (830-882) while
            // the oracle is still reading, and once a deadline passes it runs
            // SaveAppearance on a thread-pool thread. Disarm it here so every
            // observation is synchronous and no queued save fires behind the
            // fixture's back; QueueAppearanceSave's Start (404) then restarts a
            // timer that cannot come due during the run.
            UpdateTimer = (System.Timers.Timer)PrivateField(
                typeof(AvatarFactoryModule), "m_updateTimer", BindingFlags.Instance | BindingFlags.NonPublic)
                .GetValue(Factory);
            UpdateTimer.Stop();
            UpdateTimer.Interval = int.MaxValue;
            SaveQueue = (ConcurrentDictionary<UUID, long>)PrivateField(
                typeof(AvatarFactoryModule), "m_savequeue", BindingFlags.Instance | BindingFlags.NonPublic)
                .GetValue(Factory);

            Wearer = SceneHelpers.AddScenePresence(Scene, DetachAgent);
            if (c.Actor == "other")
                Other = SceneHelpers.AddScenePresence(Scene, DetachOtherAgent);

            // The wearer's inventory, seeded the way the pin's own test helper
            // seeds one: `UserAccountHelpers.CreateUserWithInventory` (150-157)
            // calls `InventoryService.CreateUserInventory`, and
            // `XInventoryService.CreateUserInventoryLocked` (146-213) makes the
            // root and every system folder including Objects. Without it the
            // wear's copy path reads a null folder at 1200 and dies there — the
            // test scene's presence never logs in through the account service,
            // which is the production path that creates it (UserAccountService
            // 829). The pin's own AttachmentCameraTests does not need it because
            // its wear passes addToInventory false (76-77), which skips
            // UpdateUserInventoryWithAttachment (753) altogether.
            Scene.InventoryService.CreateUserInventory(DetachAgent);

            // The script item the pin's own test wears (AttachmentCameraTests
            // 66-88): one fixed LSL item in the root part's inventory, granted
            // to the wearer with both permissions the detach tail strips.
            Group = SceneHelpers.AddSceneObject(Scene, DetachParts, DetachAgent, "hud", uuidTail);
            ScriptItem = new OpenSim.Framework.TaskInventoryItem
            {
                Name = "script",
                ItemID = DetachScriptItem,
                AssetID = DetachScriptAsset,
                Type = (int)AssetType.LSLText,
                InvType = (int)InventoryType.LSL,
                PermsGranter = DetachAgent,
                PermsMask = ScriptPerms,
            };
            Group.RootPart.Inventory.AddInventoryItem(ScriptItem, true);

            // The recording proxies go on before any call the round records.
            Wearer.ControllingClient = ClientProxy.For(Wearer.ControllingClient, Sends);
            if (Other is not null)
                Other.ControllingClient = ClientProxy.For(Other.ControllingClient, Sends);
            IInventoryService connector = Scene.InventoryService;
            PrivateField(typeof(Scene), "m_InventoryService", BindingFlags.Instance | BindingFlags.NonPublic)
                .SetValue(Scene, InventoryProxy.For(connector, Deletes));
            // The scene has no avatar-service module, so `Scene.AvatarService`
            // (749-756) would answer null and the factory's write would die on
            // it; this stands in for it so the write is observed. It goes on
            // after the presence exists, because the presence's own login
            // resolves services before the round records anything.
            PrivateField(typeof(Scene), "m_AvatarService", BindingFlags.Instance | BindingFlags.NonPublic)
                .SetValue(Scene, AvatarProxy.For(AvatarWrites));

            if (c.Wear != "unworn")
            {
                // The pin's own wear: silent, addToInventory per the case, not
                // appended, no experience. `temp` passes false, which skips
                // UpdateUserInventoryWithAttachment (753) and leaves
                // FromItemID nil — the shape the gate at 845 refuses.
                Attached = Module.AttachObject(
                    Wearer,
                    Group,
                    c.Point ?? (uint)AttachmentPoint.Chest,
                    true,
                    c.Wear == "worn",
                    false,
                    UUID.Zero);
                FromItemIdBefore = Group.FromItemID;
            }

            if (c.Enabled == "flipped-off")
            {
                // The module was set up enabled and the object genuinely worn;
                // `Enabled`'s setter is private (59), so the gate at 828 is
                // reached on a worn object and not only on an unattached one.
                typeof(AttachmentsModule).GetProperty("Enabled")
                    .GetSetMethod(nonPublic: true).Invoke(Module, new object[] { false });
            }

            if (c.DenyRez)
            {
                // Scene.Permissions.CanRezObject (251-263) answers true with no
                // handler subscribed, so the gate at 854 passes by default;
                // this subscribes the one handler that answers false.
                Scene.Permissions.OnRezObject += (int count, UUID owner, Vector3 position) => false;
            }

            // The fixed past instant the `rezzed` line is measured against, set
            // after the wear so nothing the wear does to the field survives it.
            Group.RootPart.Rezzed = DetachFixedRezzed;
        }

        /// <summary>
        /// The case's call, and the two sides read around it. The detach cases
        /// drain the save queue first: the presence's own login queues an entry
        /// (AvatarFactoryModule 267, from the client-event handler
        /// `SubscribeToClientEvents` arms) and the wear queues another (1421), so
        /// without the drain an entry present after the call would not show
        /// whether the tail's re-queue at 861 ran. The three factory cases keep
        /// the entry — it is the thing they are about — and the reference the
        /// deadline is measured from is the instant immediately before the call.
        /// </summary>
        public (DetachState Before, DetachState After) Run()
        {
            if (Case.Call.StartsWith("detach-", StringComparison.Ordinal))
                SaveQueue.TryRemove(DetachAgent, out _);
            // Whatever the wear wrote through the avatar service is not the call
            // under test's, so the log starts empty here and `write` reads off
            // what the call itself recorded.
            AvatarWrites.Agents.Clear();
            DetachState before = Snapshot(DateTime.Now.Ticks);
            long referenceTicks = DateTime.Now.Ticks;
            ScenePresence actor = Case.Actor == "other" ? Other : Wearer;
            uint localId = Group.LocalId + (Case.LocalIdMiss ? DetachLocalIdMiss : 0);
            switch (Case.Call)
            {
                case "detach-ground":
                    Module.DetachSingleAttachmentToGround(actor, localId);
                    break;
                case "detach-positioned":
                    Module.DetachSingleAttachmentToGround(
                        actor, localId, Case.Position.Value, Case.Rotation.Value);
                    break;
                case "flush-close":
                    // The presence is still here, so the close reaches
                    // SaveAppearance (148) and the write is the pin's own.
                    Invokes = "flush-appearance-save-on-close";
                    EntryRemovedBy = "the-close";
                    PresenceGone = Scene.GetScenePresence(DetachAgent) is null;
                    CatchWrite(() => Invoke(Case.Call, new object[] { DetachAgent }));
                    break;
                case "lost-close":
                    // The presence goes first, by the scene graph's own removal
                    // (SceneGraph.RemoveScenePresence 758-800), which raises
                    // nothing: Scene.RemoveClient (4009) would raise
                    // OnRemovePresence and run the very path this case drives by
                    // hand. Then the close.
                    DropPresence();
                    Invokes = "flush-appearance-save-on-close";
                    EntryRemovedBy = "the-close";
                    PresenceGone = Scene.GetScenePresence(DetachAgent) is null;
                    CatchWrite(() => Invoke(Case.Call, new object[] { DetachAgent }));
                    break;
                case "save-appearance":
                    // The timer takes the entry out before it saves (859), so
                    // the case mirrors that and then fires the save itself.
                    DropPresence();
                    SaveQueue.TryRemove(DetachAgent, out _);
                    Invokes = "save-appearance";
                    EntryRemovedBy = "the-harness";
                    PresenceGone = Scene.GetScenePresence(DetachAgent) is null;
                    CatchWrite(() => Invoke(Case.Call, new object[] { new List<UUID> { DetachAgent } }));
                    break;
                default:
                    throw new InvalidOperationException($"the detach round knows no call {Case.Call}");
            }
            // The outcome is read off the recorded write rather than off the
            // invoked method's return, so a loss leg cannot report a completion
            // and a detach case cannot report the field's default.
            WriteOutcome = Threw.Length == 0 ? "completed" : Threw;
            if (AvatarWrites.Agents.Count == 0)
                WriteOutcome = "not-attempted";
            return (before, Snapshot(referenceTicks));
        }

        /// <summary>
        /// Reads one side off the pin's own objects. `referenceTicks` is the
        /// instant the save deadline is measured from; the entry is the pin's
        /// `DateTime.Now.Ticks + m_savetime * 1000 * 10000` (403-404) with
        /// `m_savetime = 5` (51), so the fixture records a whole number of
        /// seconds and never an absolute time.
        /// </summary>
        public DetachState Snapshot(long referenceTicks)
        {
            var appearance = new List<AppearanceEntry>();
            foreach (OpenSim.Framework.AvatarAttachment attachment in Wearer.Appearance.GetAttachments())
                appearance.Add(new AppearanceEntry(
                    attachment.AttachPoint,
                    attachment.ItemID.Equals(FromItemIdBefore) && !FromItemIdBefore.IsZero(),
                    attachment.AssetID.IsZero()));
            // GetAttachments walks a dictionary of points, so the order is not
            // guaranteed; the fixture sorts it by point and, within a point, by
            // the item's role, so two renders agree.
            appearance.Sort((left, right) => left.Point.CompareTo(right.Point));

            bool queued = SaveQueue.TryGetValue(DetachAgent, out long deadline);
            return new DetachState(
                Group.AbsolutePosition,
                Group.GroupRotation,
                Group.IsAttachment,
                // The parts' shape states, keyed by the part's own id and
                // sorted by it: `Parts` is the link order, but a sort makes the
                // recording's order the ids' and not an array's.
                PartShapeStates(Group),
                Group.RootPart.Shape.LastAttachPoint,
                !Group.FromItemID.IsZero(),
                Group.AttachedAvatar,
                Wearer.GetAttachments().Count,
                appearance,
                ScriptItem.PermsMask,
                ScriptItem.PermsGranter,
                queued,
                queued ? (long)Math.Round((deadline - referenceTicks) / 10000000d, MidpointRounding.AwayFromZero) : 0,
                Group.HasGroupChanged);
        }

        /// <summary>
        /// Every part's shape state, keyed by the part's own id and sorted by
        /// it. `AttachmentPoint`'s setter (445-458) writes the root part only,
        /// while `ClearPartAttachmentData` (476-490) writes all of them, so the
        /// two sides of a detach differ per part and the recording carries each
        /// part rather than the linkset's order.
        /// </summary>
        static List<(string Part, int State)> PartShapeStates(SceneObjectGroup group)
        {
            var states = new List<(string, int)>();
            foreach (SceneObjectPart part in group.Parts)
                states.Add((part.UUID.ToString(), part.Shape.State));
            states.Sort((left, right) => string.CompareOrdinal(left.Item1, right.Item1));
            return states;
        }

        /// <summary>
        /// The factory's write, caught and named by what it reached. `write`
        /// reports the avatar-service write and not the invoked method's return:
        /// `FlushAppearanceSaveOnClose` (129-149) returns normally on its own
        /// loss leg (136-142), so "completed" would read the same on a case that
        /// wrote nothing as on one that did, and the two no-presence cases would
        /// be told apart only by the keys beside them. `Run` clears the log
        /// before the call, so what it holds is the call under test and nothing
        /// the wear queued, and reads the outcome off it for every case —
        /// including the detach ones, which never reach the factory at all.
        /// </summary>
        void CatchWrite(Action write)
        {
            try
            {
                write();
            }
            catch (Exception exception)
            {
                // The pin's own exception, not the reflection wrapper's: the
                // close-out paths are reached through MethodInfo.Invoke.
                Exception actual = exception is TargetInvocationException wrapped
                    && wrapped.InnerException is not null
                    ? wrapped.InnerException
                    : exception;
                WriteMessage = actual.Message ?? "";
                Threw = "threw " + actual.GetType().Name;
            }
        }

        void DropPresence()
        {
            object graph = PrivateField(typeof(Scene), "m_sceneGraph", BindingFlags.Instance | BindingFlags.NonPublic)
                .GetValue(Scene);
            PrivateMethod(graph.GetType(), "RemoveScenePresence").Invoke(graph, new object[] { DetachAgent });
        }

        /// <summary>
        /// The factory's two close-out paths, both private:
        /// `FlushAppearanceSaveOnClose(UUID)` (129) for the two close cases and
        /// `SaveAppearance(List&lt;UUID&gt;)` (884) for the fired save.
        /// </summary>
        void Invoke(string call, object[] arguments)
        {
            string name = call is "flush-close" or "lost-close"
                ? "FlushAppearanceSaveOnClose"
                : "SaveAppearance";
            PrivateMethod(typeof(AvatarFactoryModule), name).Invoke(Factory, arguments);
        }

        static FieldInfo PrivateField(Type owner, string name, BindingFlags flags)
        {
            FieldInfo field = owner.GetField(name, flags);
            if (field is null)
                throw new InvalidOperationException($"{owner.Name} lost its {name} field");
            return field;
        }

        internal static MethodInfo PrivateMethod(Type owner, string name)
        {
            MethodInfo method = owner.GetMethod(
                name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
            if (method is null)
                throw new InvalidOperationException($"{owner.Name} lost its {name} method");
            return method;
        }
    }

    static string RenderDetach(string revision)
    {
        // SceneHelpers loads the simulator service assemblies by bare name
        // through Assembly.LoadFrom (ServerUtils.cs 240), which resolves
        // against the working directory rather than the assembly's own — the
        // sit-pose oracle's note applies here too, and without this the
        // inventory connector's plugin load answers null and Initialise throws
        // "make sure your ini files in config-include are updated". It also
        // prints a line per scene it sets up; the fixture goes to files, so
        // that console noise stays out of it. The directory argument is
        // already absolute by the time this runs.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("openmetaverse ").Append(OpenMetaverseVersion()).Append('\n');
        text.Append("env culture=").Append(CultureInfo.CurrentCulture.Name).Append('\n');
        text.Append("source Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs (Initialise 64-76, AddRegion 78-93, RegionLoaded 106-151, AttachObject 594-601, AttachObjectInternal 613-746, UpdateUserInventoryWithAttachment 748-756, DetachSingleAttachmentToGround 818-824 and 826-904, ClearScriptedCamera 911-914, AddSceneObjectAsNewAttachmentInInv 1189-1208, ShowAttachInUserInventory 1391-1423)\n");
        text.Append("source Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs (m_savetime 51, m_updateTimer 55, m_savequeue 56, m_sendqueue 57, AddRegion 78-86, RegionLoaded 151-157, Close 159-161, QueueAppearanceSave 387-406, HandleAppearanceUpdateTimer 830-882, FlushAppearanceSaveOnClose 129-149, SaveAppearance 884-932, SetAppearanceAssets 940)\n");
        text.Append("source Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs (SetupScene 138-212, StartInventoryService 255-268, SetupSceneModules 391-422, AddScenePresence 486-489 and 543-561, AddSceneObject 647-655, CreateSceneObject 718-735)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/Scene.cs (m_InventoryService 337, InventoryService 636-652, m_AvatarService 346, AvatarService 749-756, AttachmentsModule 776, AvatarFactory 781-784, GetScenePresence 5725-5728), SceneGraph.cs (m_scenePresenceMap 70, GetScenePresence 995-1019, RemoveScenePresence 758-800), Scene.Permissions.cs (OnRezObject 123, CanRezObject 251-263), SceneBase.cs (Permissions 169)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs (IsAttachment 319, Parts 695-699, AttachmentPoint 445-458, ClearPartAttachmentData 476-490, GroupRotation 634-638, AbsolutePosition 931-1004, LocalId 2026, FromItemID 2192, UpdateGroupRotationR 5973-5976), SceneObjectPart.cs (RotationOffset 997-1043, UpdateRotation 5188-5199, Rezzed 847), ScenePresence.cs (Appearance 481-489, ControllingClient 769, GetAttachments 5882-5886, RemoveAttachment 5991-5997, AbsolutePosition 784-850)\n");
        text.Append("source Source/OpenSim.Framework/AvatarAppearance.cs (GetAttachments 568-580, SetAttachment 634, DetachAttachment 724-745), AvatarAttachment.cs (AttachPoint 35, ItemID 36, AssetID 37), TaskInventoryItem.cs (Type 105, InvType 106, ItemID 107, Name 111, PermsGranter 123, PermsMask 124)\n");
        text.Append("source Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs (CopyToInventory 442-483, CopyBundleToInventory 496-650, CreateItemForObject 722-889)\n");
        text.Append("sender the pin's own methods run over a real test scene: AttachmentsModule.AttachObject and DetachSingleAttachmentToGround, AvatarFactoryModule's queue and both close-out paths, Scene, ScenePresence, SceneObjectGroup, AvatarAppearance, LocalInventoryServicesConnector and TestClient\n");
        text.Append("harness one fresh SceneHelpers and Scene per case; the modules are the pin's own AttachmentsModule, BasicInventoryAccessModule and AvatarFactoryModule set up by SceneHelpers.SetupSceneModules the way AttachmentCameraTests 60-61 does, plus the factory so Scene.AvatarFactory is not null\n");
        text.Append("harness the wear is AttachmentsModule.AttachObject(sp, group, Chest, silent true, addToInventory, append false, experience Zero) (594-601) over a two-prim linkset with one fixed LSL script item, admitted by SceneHelpers.AddSceneObject and AddInventoryItem exactly as AttachmentCameraTests' AttachScriptedObject (66-80) does\n");
        text.Append("harness the recording client is a DispatchProxy over the presence's TestClient (ScenePresence.ControllingClient 769) and the recording inventory service a DispatchProxy over the scene's LocalInventoryServicesConnector, cached back into Scene.m_InventoryService (337) so the tail's DeleteItems (891) is caught; every other call forwards to the pin's own object\n");
        text.Append("harness the factory's update timer (55, its 500 ms interval from m_checkTime 54) is disarmed at once — stopped and its interval raised — and no queued save fires asynchronously, so every queue observation is synchronous and the deadline is read rather than awaited\n");
        text.Append("harness FlushAppearanceSaveOnClose (129) and SaveAppearance (884) are private and are invoked by reflection (BindingFlags.NonPublic | BindingFlags.Instance); for the two no-presence cases the presence is removed first by SceneGraph.RemoveScenePresence (758-800), which raises nothing, so GetScenePresence (995) answers null\n");
        text.Append("harness the scene registers no avatar-service module, so Scene.AvatarService (749-756) answers null and the pin's write dies on it wherever a case reaches it; the harness installs a recording IAvatarService in its place, so SaveAppearance's SetAppearance (923) is observed and write says not-attempted exactly when the call never reached it. The proxy forwards to nothing — there is no target to forward to — and answers default, which the pin does not read at that call site\n");
        text.Append("harness the wear's own inventory item is generated by the pin's copy path with UUID.Random() and a wall-clock date (InventoryAccessModule 879-886), so FromItemID and everything derived from it is recorded by role — set or zero, from-item or other — and never as a value\n");
        text.Append("harness no absolute time, no UUID.Random and no dictionary order reaches the file: the ids, the region, the positions and the rotations are fixed, the save deadline is a whole number of seconds from the instant before the call, Rezzed is recorded as stamped or not-stamped against a fixed past instant rather than as a time, appearance entries are sorted by point and floats are invariant R\n");
        text.Append("harness the wearer's inventory is seeded with InventoryService.CreateUserInventory before the wear, the call the pin's own UserAccountHelpers.CreateUserWithInventory (150-157) makes: the test scene's presence never logs in through the account service, which is the production path that creates the root and the system folders (UserAccountService 829, XInventoryService.CreateUserInventoryLocked 146-213), and without the seeding the wear's copy path reads a null folder at 1200. The pin's own AttachmentCameraTests does not need it because its wear passes addToInventory false (76-77)\n");
        text.Append("harness the detach cases drain the save queue before the call: the presence's login (AvatarFactoryModule 267) and the wear (1421) each queue an entry, so only a drained queue makes an entry present after the call evidence of the tail's own re-queue at 861. The three factory cases keep the entry, which is what they are about\n");
        text.Append("harness the scene's local ids are not values: its constructor seeds the allocation counter from Random.Shared (Scene.cs 870) and SceneBase.AllocateLocalId (290-293) increments it, so the fixture records whether the id asked for is the group's own or an offset past it (asked-local-id own|miss)\n");
        text.Append("harness the three factory cases carry the group's identity lines (group, prim-count, worn-point, asked-local-id) but no group state lines: their subject is the queue, and the two no-presence cases remove the presence the worn group hangs off before the call, so the group's own position then reads as something other than what it held\n");
        text.Append("harness write reports the avatar-service write and not the invoked method's return: FlushAppearanceSaveOnClose returns normally on its own loss leg (136-142) and SaveAppearance on its own (891-901), so both no-presence cases would read write completed if write reported the return; the four keys invokes, presence-gone, entry-removed-by and warning-witness name which leg each took and which header warning witnesses it\n");
        text.Append("harness RootPart.Rezzed is left at a fixed past instant (2001-01-01) before the call rather than read as it arrived: the pin stamps it unconditionally (884), so a case inside one clock tick could not tell stamped from not stamped by comparing two DateTime.Now readings, and a fixed instant cannot leak a wall clock into the file\n");
        text.Append("warning flush-lost ").Append(Escape(FlushLostTemplate())).Append('\n');
        text.Append("warning save-dropped ").Append(Escape(SaveDroppedTemplate())).Append('\n');
        foreach (DetachCase c in DetachCases())
            text.Append(RenderDetachCase(c));
        return text.ToString();
    }

    static string RenderDetachCase(DetachCase c)
    {
        DetachRig rig = new(c);
        var text = new StringBuilder();
        text.Append("case ").Append(c.Id).Append('\n');
        text.Append("wear ").Append(c.Wear).Append('\n');
        text.Append("call ").Append(c.Call).Append('\n');
        text.Append("enabled ").Append(rig.Module.Enabled ? "true" : "false").Append('\n');
        text.Append("attached ").Append(rig.Attached ? "true" : "false").Append('\n');
        text.Append("group ").Append(rig.Group.UUID.ToString()).Append('\n');
        text.Append("prim-count ").Append(rig.Group.PrimCount).Append('\n');
        text.Append("worn-point ").Append((int)(c.Point ?? (uint)AttachmentPoint.Chest)).Append('\n');
        // The scene's local ids are not fixture values: its constructor seeds the
        // allocation counter from Random.Shared (Scene.cs 870) and
        // SceneBase.AllocateLocalId (290-293) increments it, so the worn group's
        // id differs on every run. What the two local-id cases turn on is
        // whether the id asked for is the group's own or an offset past it, so
        // that is what is recorded.
        text.Append("asked-local-id ").Append(c.LocalIdMiss ? "miss" : "own").Append('\n');
        if (c.Actor == "other")
            text.Append("actor ").Append(DetachOtherAgent.ToString()).Append('\n');
        if (c.DenyRez)
            text.Append("rez-handler false\n");
        // A nullable pattern unwraps, so `position` and `rotation` are the
        // values themselves rather than optionals over them.
        if (c.Position is Vector3 position)
            text.Append("drop-position ").Append(Vector(position)).Append('\n');
        if (c.Rotation is Quaternion rotation)
            text.Append("drop-rotation ").Append(QuaternionText(rotation)).Append('\n');

        // Run reads the before side itself, after the drain the detach cases
        // need, and the after side once the call has returned; the deadline is
        // measured from the instant Run took immediately before the call.
        (DetachState before, DetachState after) = rig.Run();
        AppendState(text, "before", before, rig, false);
        AppendState(text, "after", after, rig, true);
        return text.ToString();
    }

    /// <summary>
    /// One side's lines. `final` is the side read after the call: only it
    /// carries the save deadline, whether `Rezzed` advanced, the sends, the
    /// deletes and the factory's write, because none of those has an outcome
    /// before the call runs. The three factory cases carry no group lines at
    /// all: their subject is the queue, and the two no-presence cases remove
    /// the presence the worn group hangs off before the call, which leaves the
    /// group's own position reading as something other than what it held.
    /// </summary>
    static void AppendState(StringBuilder text, string side, DetachState state, DetachRig rig, bool final)
    {
        if (!FactoryCall(rig.Case))
        {
            text.Append(side).Append(" position ").Append(Vector(state.Position)).Append('\n');
            text.Append(side).Append(" rotation ").Append(QuaternionText(state.Rotation)).Append('\n');
            text.Append(side).Append(" is-attachment ").Append(state.IsAttachment ? "true" : "false").Append('\n');
            foreach ((string part, int value) in state.ShapeStates)
                text.Append(side).Append(" shape-state ").Append(part).Append(' ').Append(value).Append('\n');
            text.Append(side).Append(" last-attach-point ").Append(state.LastAttachPoint).Append('\n');
            text.Append(side).Append(" from-item-id ").Append(state.FromItemIdSet ? "set" : "zero").Append('\n');
            text.Append(side).Append(" attached-avatar ").Append(state.AttachedAvatar.ToString()).Append('\n');
            text.Append(side).Append(" attachment-count ").Append(state.AttachmentCount).Append('\n');
            text.Append(side).Append(" appearance ").Append(state.Appearance.Count).Append('\n');
            foreach (AppearanceEntry entry in state.Appearance)
                text.Append(side).Append(" appearance-entry ").Append(entry.Point)
                    .Append(' ').Append(entry.FromItem ? "from-item" : "other")
                    .Append(' ').Append(entry.ZeroAsset ? "asset-zero" : "asset-set").Append('\n');
            text.Append(side).Append(" perms-mask ").Append(state.PermsMask).Append('\n');
            text.Append(side).Append(" perms-granter ").Append(state.PermsGranter.ToString()).Append('\n');
            text.Append(side).Append(" group-changed ").Append(state.GroupChanged ? "true" : "false").Append('\n');
        }
        text.Append(side).Append(" save-queue ").Append(state.SaveQueued ? "present" : "absent").Append('\n');

        if (!final)
            return;
        if (state.SaveQueued)
            text.Append("save-deadline-seconds ").Append(state.DeadlineSeconds).Append('\n');
        if (FactoryCall(rig.Case))
        {
            // What the case actually called, what the queue and the presence
            // looked like when it called, and which of the two header warnings
            // is the witness for the branch that state forces. The two
            // no-presence cases are told apart by `invokes` and
            // `entry-removed-by`; both report `write not-attempted`, which the
            // recording avatar service measures rather than assumes, because
            // neither leg reaches SetAppearance (923).
            text.Append("invokes ").Append(rig.Invokes).Append('\n');
            text.Append("presence-gone ").Append(rig.PresenceGone ? "true" : "false").Append('\n');
            text.Append("entry-removed-by ").Append(rig.EntryRemovedBy).Append('\n');
            text.Append("warning-witness ").Append(WarningWitness(rig)).Append('\n');
        }
        else
        {
            text.Append("rezzed ").Append(rig.Group.RootPart.Rezzed > DetachFixedRezzed ? "stamped" : "not-stamped").Append('\n');
        }
        text.Append("sends ").Append(rig.Sends.Entries.Count).Append('\n');
        int index = 1;
        foreach ((string kind, UUID item) in rig.Sends.Entries)
            text.Append("send ").Append(index++).Append(' ').Append(kind).Append(' ')
                .Append(SendRole(kind, item, rig)).Append('\n');
        text.Append("deletes ").Append(rig.Deletes.Entries.Count).Append('\n');
        index = 1;
        foreach ((UUID agent, List<UUID> items) in rig.Deletes.Entries)
        {
            bool allFromItem = items.Count > 0 && items.TrueForAll(id => id.Equals(rig.FromItemIdBefore));
            text.Append("delete ").Append(index++).Append(" agent ").Append(agent.ToString())
                .Append(" items ").Append(items.Count)
                .Append(" items-are-from-item ").Append(allFromItem ? "true" : "false").Append('\n');
        }
        text.Append("write ").Append(rig.WriteOutcome).Append('\n');
        if (rig.WriteMessage.Length > 0)
            text.Append("message ").Append(Escape(rig.WriteMessage)).Append('\n');
    }

    /// <summary>
    /// The three cases whose subject is the avatar factory's save queue rather
    /// than the detach: the two close-out paths and the fired save.
    /// </summary>
    static bool FactoryCall(DetachCase c) =>
        c.Call is "flush-close" or "lost-close" or "save-appearance";

    /// <summary>
    /// Which of the two header warning templates is the witness for a factory
    /// case, named by the branch the case's own recorded state forces: a
    /// `FlushAppearanceSaveOnClose` that finds no presence logs the one at
    /// 138-140 and returns at 141, and a `SaveAppearance` that finds none logs
    /// the one at 897-899 and continues. With the presence there, no warning is
    /// due and the write's own outcome is the evidence. The oracle captures no
    /// log output, so this names the template rather than quoting a call.
    /// </summary>
    static string WarningWitness(DetachRig rig)
    {
        if (!rig.PresenceGone)
            return "none";
        return rig.Invokes == "save-appearance" ? "save-dropped" : "flush-lost";
    }

    /// <summary>
    /// A sent id, by role, because the two sends carry different kinds of id
    /// and neither is a fixture value. `SendRemoveInventoryItem` (892) carries
    /// the inventory item the tail deleted, which is the random one the wear's
    /// copy path generated; `SendClearFollowCamProperties` (913) carries the
    /// group's own UUID, which is fixed. `zero` is the tail's `UUID.Zero` and
    /// `other` is a value this recording cannot name.
    /// </summary>
    static string SendRole(string kind, UUID item, DetachRig rig)
    {
        if (kind == "clear-follow-cams")
            return item.Equals(rig.Group.UUID) ? "group" : "other";
        if (item.IsZero())
            return "zero";
        return item.Equals(rig.FromItemIdBefore) ? "from-item" : "other";
    }

    static string Vector(Vector3 value) =>
        value.X.ToString("R", CultureInfo.InvariantCulture) + " "
        + value.Y.ToString("R", CultureInfo.InvariantCulture) + " "
        + value.Z.ToString("R", CultureInfo.InvariantCulture);

    static string QuaternionText(Quaternion value) =>
        value.X.ToString("R", CultureInfo.InvariantCulture) + " "
        + value.Y.ToString("R", CultureInfo.InvariantCulture) + " "
        + value.Z.ToString("R", CultureInfo.InvariantCulture) + " "
        + value.W.ToString("R", CultureInfo.InvariantCulture);

    // --- the attach round (Q571c) --------------------------------------------

    /// <summary>
    /// The attach outcomes (P2.13c, Q571c): what the pin's
    /// `Client_OnObjectAttach` (1454–1503) leaves behind when a viewer asks to
    /// wear an object — the point-resolution chain (632–675), the refusals and
    /// the one alert a refusal sends, wear against add, the kill a private HUD
    /// makes to every other client, the inventory add and the appearance write,
    /// and the shape of the `Constants.MaxAgentAttachments` bound (703) at the
    /// three counts the row names.
    ///
    /// Every case runs the pin's own module over a real test scene on the
    /// detach round's stack, one fresh `SceneHelpers` and `Scene` per case, and
    /// reads every line back off the pin's own objects after the call. The
    /// call under test is the pin's own private `Client_OnObjectAttach`, reached
    /// by reflection, so the append split (1485–1486), the take refusal and its
    /// alert (1479–1483) and the save queue (1496) are the pin's and not a
    /// transcription of them; the wear a case sets up is `AttachObject`
    /// (594–601), the same entry the detach round's rig uses.
    ///
    /// The bound's fourth case — a second attach arriving while the first is
    /// still in flight — is not here. What the pin does in that window is a
    /// race between the count it reads at 677 and the lock it takes at 714, and
    /// it has no reference value to match; Ferroan's in-lock re-test refuses it
    /// and the row says so, so the case is asserted against Ferroan's bound in
    /// `crates/ferroan-scene/src/frame/tests/attach.rs` and not recorded.
    /// </summary>

    /// The fixed ids and the uuid tail the extra groups take. The detach round's
    /// tail is `0x10`; the pre-worn groups count up from `0x20` so no case's
    /// group collides with another's, and every other value is the detach
    /// round's own.
    const int AttachUuidTail = 0x20;
    const uint AttachLocalIdMiss = 1000;

    /// <summary>
    /// One attach case: the state it sets up, the call it makes and the point
    /// the packet asks for. `Wear` is the group under test's own setup — `worn`
    /// (the pin's recipe with `addToInventory: true`, which is the shape that
    /// carries a `FromItemID`), `temp` (the same with `addToInventory: false`,
    /// the nil-item shape 720's guard skips) or `unworn`. `Pre` is what runs
    /// after that setup and before the call: `none`, or `detach-ground`, which
    /// leaves the group at its stored point with `LastAttachPoint` saved and
    /// `Shape.State` zeroed — the shape 657–661's fallback reads. `PreWorn`
    /// groups are worn at `PrePoint` before the call, `append: true` so nothing
    /// replaces anything, and `PreFromInventory` decides whether they carry an
    /// item id, which is what 720 tests.
    /// </summary>
    sealed record AttachCase(
        string Id,
        string Wear,
        string Actor,
        string Enabled,
        string Pre,
        uint AskedPoint,
        int PreWorn,
        uint PrePoint,
        bool PreFromInventory,
        bool Miss,
        string WearReplacesAll);

    static List<AttachCase> AttachCases() => new()
    {
        // The plain wear: an unworn group the wearer owns, asked at Chest.
        new AttachCase("attach-chest", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 0, 0, false, false, "on"),
        // 664–669: a group with no stored point and no last point lands on the
        // left hand with a zero offset.
        new AttachCase("attach-zero-left-hand", "unworn", "wearer", "on", "none",
            0, 0, 0, false, false, "on"),
        // 657–661: the ground detach saved the worn point as `LastAttachPoint`
        // and zeroed `Shape.State`, so asking 0 falls back to the saved point
        // and restores its `AttachedPos`.
        new AttachCase("attach-zero-restores-last-point", "worn", "wearer", "on", "detach-ground",
            0, 0, 0, false, false, "on"),
        // 637–640: a group whose stored point the ground detach zeroed, asked at
        // a point that is neither Default nor that stored one, so the offset is
        // zeroed and the group lands on the asked point. The ground detach is
        // what puts it in this shape: worn and then dropped leaves `State` 0 and
        // `LastAttachPoint` the point it wore, and out of the list, so 684's
        // duplicate test has nothing to match and the point chain runs.
        new AttachCase("attach-different-point-zeroes-offset", "worn", "wearer", "on", "detach-ground",
            (uint)AttachmentPoint.Skull, 0, 0, false, false, "on"),
        // 644–647: the same point as the saved one restores the stored position.
        new AttachCase("attach-same-point-restores-offset", "worn", "wearer", "on", "detach-ground",
            (uint)AttachmentPoint.Chest, 0, 0, false, false, "on"),
        // 1485–1486 and 679: the append bit splits off and `doRemCheck` goes
        // false, so the group already at the point stays and both are worn. The
        // group at the point is a pre-worn one and not the group under test:
        // wearing the group under test first would put it in the list itself,
        // and 684 would refuse the second ask before 679 was ever read.
        new AttachCase("attach-append-two-at-one-point", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest | 0x80, 1, (uint)AttachmentPoint.Chest, false, false, "on"),
        // 692–700 with the option on: both groups at the point leave. They carry
        // an item id, because 720 lifts only a group whose `FromItemID` is not
        // zero and a temp one would leave both worn and answer the same 3 the
        // option-off case does.
        new AttachCase("attach-wear-replaces-all-on", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 2, (uint)AttachmentPoint.Chest, true, false, "on"),
        // 697–698 with the option off: the check stops at the first, so one
        // group at the point leaves and the other stays.
        new AttachCase("attach-wear-replaces-all-off", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 2, (uint)AttachmentPoint.Chest, true, false, "off"),
        // 1456–1457: the module's gate, before anything else runs.
        new AttachCase("attach-refusal-disabled", "unworn", "wearer", "off", "none",
            (uint)AttachmentPoint.Chest, 0, 0, false, false, "on"),
        // The harness's answer to 1479, which is not the region's. This case
        // asks a stranger for the wearer's own group and records what the pin's
        // test stack does with it: the group is worn, by the stranger.
        // `ScenePermissions.CanTakeObject` (323–340) is an event fan-out that
        // answers true with no handler subscribed, and `PermissionsModule`'s own
        // gate at 1968 returns `m_bypassPermissionsValue` while
        // `m_bypassPermissions` stands at the field's own default of true, which
        // `SceneHelpers` leaves alone because it never reads the region's
        // `serverside_object_permissions` (158). So neither the refusal nor the
        // alert at 1481 is recordable through this stack, and
        // `frame/tests/attach.rs` carries that refusal from the source instead.
        // What the case does record is the stranger's leg and nothing of the
        // wearer's: the group's state is the asked point, 710's own `IsAttachment`
        // write, while the wearer's list stays at zero and the four writes
        // `AttachToAgent` makes never land. The rig seeds an inventory only for
        // the wearer (`CreateUserInventory(DetachAgent)`), so 725–726's copy leg
        // has no object folder to copy into for the stranger and this case does
        // not settle what 1499's catch does about it. 1479's refusal and the
        // alert at 1481 are carried by `frame/tests/attach.rs`.
        new AttachCase("attach-actor-other-wears-the-group", "unworn", "other", "on", "none",
            (uint)AttachmentPoint.Chest, 0, 0, false, false, "on"),
        // 684: the group under test is the one already worn, so the duplicate
        // test answers false and nothing lands — no packet, no alert, the group
        // still worn. This is the refusal the client path actually reaches for
        // an already-worn group, because the harness's `CanTakeObject` answers
        // true and never reaches 1973–1975's `IsAttachment` arm.
        new AttachCase("attach-refusal-duplicate-worn-group", "worn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 0, 0, false, false, "on"),
        // 1473–1475: an id the scene holds no part for, which logs nothing.
        new AttachCase("attach-refusal-missing-object", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 0, 0, false, true, "on"),
        // 703 at the count the row names: 37 worn at another point, so the
        // wear-replace set is empty and 37 - 0 is under the bound. The 38th is
        // admitted.
        new AttachCase("attach-bound-37-admits-38", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 37, (uint)AttachmentPoint.Skull, false, false, "on"),
        // 703 at 38: what would remain already reaches the count, so the 39th
        // is refused and nothing lands.
        new AttachCase("attach-bound-38-refuses-39", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 38, (uint)AttachmentPoint.Skull, false, false, "on"),
        // 703 with the wear-replace set emptying it: 38 worn at the asked point,
        // all of them carrying an item id, so 38 - 38 is under the bound and
        // every one of them leaves. The slot is freed and the new group is the
        // only one left.
        new AttachCase("attach-bound-wear-replace-frees-a-slot", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 38, (uint)AttachmentPoint.Chest, true, false, "on"),
        // The same shape with every one of the 38 a temp group, which is the
        // case 703 and 720 disagree about. The wear-replace set collects all 38
        // because they are all at the asked point, so 703 reads 38 - 38 and lets
        // the call through; 720 then lifts none of them, because a temp group
        // carries no item id, and `sp.AddAttachment` at 1152 makes the wearer's
        // list 39 — one past `Constants.MaxAgentAttachments`. This case records
        // the reference exceeding its own bound, and it is the case the
        // `region.attachments` re-test at the append turns into a refusal.
        new AttachCase("attach-bound-temp-at-point-exceeds-38", "unworn", "wearer", "on", "none",
            (uint)AttachmentPoint.Chest, 38, (uint)AttachmentPoint.Chest, false, false, "on"),
        // There is no private-HUD case here, and its absence is this round's own
        // finding. 1164's kill goes out through `Scene.ForEachClient`, which is
        // `m_clientManager.ForEach` (`Scene.cs` 5957–5960), and the manager holds
        // the client `SceneHelpers.IntroduceClientToScene` registered during the
        // emulated login; the rig's recording proxies are wrapped onto
        // `presence.ControllingClient` afterwards, so the object the loop yields
        // is the pin's original test client and neither proxy sees the send. A
        // case at `HUDCenter2` recorded `kills 0` and witnessed nothing, so the
        // kill is carried by `frame/tests/attach.rs`'s
        // `a_private_hud_is_killed_for_every_client_but_the_wearer` instead, over
        // every viewer the scene holds and not only the wearer. `docs/found/Q571c.md`
        // records the reason.
    };

    /// <summary>
    /// One side of an attach case, read off the pin's own objects: the group's
    /// attachment state and its four writes, the wearer's list count, the
    /// appearance record, and the three things the round sends or queues.
    /// </summary>
    sealed record AttachSide(
        bool IsAttachment,
        int ShapeState,
        int LastAttachPoint,
        Vector3 AttachedPos,
        string ParentRole,
        Vector3 GroupPosition,
        int AttachmentCount,
        List<AppearanceEntry> Appearance,
        bool FromItemSet,
        bool SaveQueued);

    /// <summary>
    /// The attach round's rig. It holds a [`DetachRig`] for the scene, the
    /// modules, the two presences, the recording proxies and the disarmed
    /// update timer — the whole setup the detach round needs and the attach
    /// round needs unchanged — and adds the pre-worn groups, the call and the
    /// attach side's own reads.
    /// </summary>
    sealed class AttachRig
    {
        public readonly AttachCase Case;
        public readonly DetachRig Rig;
        public readonly Scene Scene;
        public readonly ScenePresence Wearer;
        public readonly ScenePresence Other;
        public readonly AttachmentsModule Module;
        public readonly SceneObjectGroup Group;
        public readonly ClientSendLog Sends;
        public readonly List<string> Alerts = new();
        public readonly List<uint> Kills = new();

        public AttachRig(AttachCase c)
        {
            Case = c;
            // `Actor == "other"` is what makes the rig create the second
            // presence, which the private-HUD case needs while still acting as
            // the wearer; the attach round picks the actor itself.
            Rig = new DetachRig(
                new DetachCase(
                    c.Id,
                    c.Wear,
                    "detach-ground",
                    c.Miss,
                    c.Actor,
                    false,
                    c.Enabled,
                    null,
                    null));
            Scene = Rig.Scene;
            Wearer = Rig.Wearer;
            Module = Rig.Module;
            Group = Rig.Group;
            Sends = Rig.Sends;
            Other = Rig.Other;

            if (c.WearReplacesAll == "off")
            {
                // `DetachRig` builds the module at 1984 and hands it to
                // `SceneHelpers.SetupSceneModules` at 1986, which calls
                // `Initialise` (SceneHelpers.cs 398), so 70's read does run — on
                // the config 1979–1982 builds, whose `[Attachments]` section
                // carries `Enabled` and never `WearReplacesAll`. That shape is
                // recorded as its own variant, `wear-missing-key-default` (240),
                // and answers `GetBoolean`'s default `true`: the value 54's field
                // initial already holds, in every case this rig runs. The key
                // present is recorded separately (`wear-false` 238,
                // `disabled-reads-wear` 245, both read at 1097). 697 is the
                // field's only consumer — the pin names it at 54, 70 and 697 and
                // nowhere else — and nothing re-reads the section after the load,
                // so setting the field here hands 697 what a `WearReplacesAll =
                // false` section would have handed it: the same read for 697,
                // reached without building a second module. What the flip does not
                // add is 70's read with the key off, and that is the section
                // variant's witness rather than this rig's.
                typeof(AttachmentsModule)
                    .GetField("m_wearReplacesAllOption", BindingFlags.Instance | BindingFlags.NonPublic)!
                    .SetValue(Module, false);
            }

            // The pre-worn groups, each worn at its own point with `append:
            // true` so nothing replaces anything, and each a linkset the scene
            // admits the way the group under test is.
            for (int index = 0; index < c.PreWorn; index++)
            {
                SceneObjectGroup extra = SceneHelpers.AddSceneObject(
                    Scene, 2, Wearer.UUID, "pre", AttachUuidTail + index);
                bool attached = Module.AttachObject(
                    Wearer, extra, c.PrePoint, true, c.PreFromInventory, true, UUID.Zero);
                if (!attached)
                    throw new InvalidOperationException(
                        $"the pin refused pre-worn group {index} at point {c.PrePoint}");
            }

            // The recording proxies the attach round needs carry three sends the
            // detach round's do not: the kill a private HUD makes (1164–1168)
            // and the alert a take refusal sends (1481).
            Wearer.ControllingClient = AttachClientProxy.For(Wearer.ControllingClient, Sends, Alerts, Kills);
            if (Other is not null)
                Other.ControllingClient = AttachClientProxy.For(Other.ControllingClient, Sends, Alerts, Kills);

            if (c.Pre == "detach-ground")
            {
                // The ground detach the 657–661 fallback reads: it saves the
                // worn point as `LastAttachPoint` (863), zeroes the state byte
                // and rezzes the group on the ground.
                Module.DetachSingleAttachmentToGround(Wearer, Group.LocalId);
            }
        }

        /// <summary>
        /// Runs the case and reads both sides. The call is the pin's own
        /// `Client_OnObjectAttach` (1454–1503), reached by reflection because
        /// the module keeps it private; `Miss` asks for an id the scene holds no
        /// part for, which is what 1473–1475 refuses.
        /// </summary>
        public (AttachSide Before, AttachSide After) Run()
        {
            Rig.AvatarWrites.Agents.Clear();
            // The pre-worn groups went through `AttachObject`, so the wearer's
            // save deadline is already armed before the call under test. Clear
            // it, or the reading below witnesses the fixture and not the call.
            Rig.SaveQueue.TryRemove(Wearer.UUID, out _);
            AttachSide before = Snapshot();
            ScenePresence actor = Case.Actor == "other" ? Other : Wearer;
            uint localId = Group.LocalId + (Case.Miss ? AttachLocalIdMiss : 0);
            // The handler takes the `IClientAPI`, not the presence, and reads
            // its `SceneAgent` back off it (1465), so the actor's own recording
            // client is the argument and the alert lands in the proxy's log.
            DetachRig.PrivateMethod(typeof(AttachmentsModule), "Client_OnObjectAttach").Invoke(
                Module,
                new object[] { actor.ControllingClient, localId, Case.AskedPoint, false });
            return (before, Snapshot());
        }

        /// <summary>
        /// Reads one side off the pin's own objects. The group under test is
        /// named by its uuid, because a pre-worn case leaves several groups in
        /// the scene and the list order is the pin's own.
        /// </summary>
        public AttachSide Snapshot()
        {
            var appearance = new List<AppearanceEntry>();
            foreach (OpenSim.Framework.AvatarAttachment entry in Wearer.Appearance.GetAttachments())
                appearance.Add(
                    new AppearanceEntry(
                        entry.AttachPoint,
                        entry.ItemID.Equals(Group.FromItemID) && !entry.ItemID.Equals(UUID.Zero),
                        entry.AssetID.IsZero()));
            appearance.Sort((left, right) => left.Point.CompareTo(right.Point));
            // 1144's write, by role and not by value. The local id comes off a
            // counter `Scene.cs` 870 seeds from `Random.Shared`, so the number is
            // a different one on every run and the digest would change on every
            // regeneration; `own` is the wearer's own id, which is what 1144
            // gives the root, and `other` a presence the wear did not name. The
            // detach round records the same fact the same way, as `asked-local-id`.
            uint parent = Group.RootPart.ParentID;
            string parentRole =
                parent == 0 ? "zero" : parent == Wearer.LocalId ? "own" : "other";
            return new AttachSide(
                Group.IsAttachment,
                Group.RootPart.Shape.State,
                Group.RootPart.Shape.LastAttachPoint,
                Group.RootPart.AttachedPos,
                parentRole,
                Group.RootPart.GroupPosition,
                Wearer.GetAttachmentsCount(),
                appearance,
                !Group.FromItemID.IsZero(),
                Rig.SaveQueue.ContainsKey(Wearer.UUID));
        }
    }

    /// <summary>
    /// A recording proxy over the attach round's three sends. The base class
    /// records the two the detach tail makes and forwards everything else; this
    /// adds the kill (1164–1168, whose argument is the local id list) and the
    /// alert (1481, whose argument is the text) beside them, and still forwards
    /// everything to the pin's own client. It cannot be `sealed`:
    /// `DispatchProxy.Create` generates a type that derives from it.
    /// </summary>
    public class AttachClientProxy : ClientProxy
    {
        public List<string> Alerts = new();
        public List<uint> Kills = new();

        public new static OpenSim.Framework.IClientAPI For(
            OpenSim.Framework.IClientAPI target,
            ClientSendLog log,
            List<string> alerts,
            List<uint> kills)
        {
            AttachClientProxy proxy =
                (AttachClientProxy)(object)Create<OpenSim.Framework.IClientAPI, AttachClientProxy>();
            proxy.Target = target;
            proxy.Log = log;
            proxy.Alerts = alerts;
            proxy.Kills = kills;
            return (OpenSim.Framework.IClientAPI)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            if (method.Name == "SendKillObject" && args[0] is System.Collections.IEnumerable ids)
                foreach (uint id in ids)
                    Kills.Add(id);
            else if (method.Name == "SendAgentAlertMessage" && args[0] is string text)
                Alerts.Add(text);
            return base.Invoke(method, args);
        }
    }

    static string RenderAttach(string revision)
    {
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("openmetaverse ").Append(OpenMetaverseVersion()).Append('\n');
        text.Append("env culture=").Append(CultureInfo.CurrentCulture.Name).Append('\n');
        text.Append("source Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs (Client_OnObjectAttach 1454-1503, AttachObject 594-601, AttachObjectInternal 613-746, UpdateUserInventoryWithAttachment 748-756, AttachToAgent 1122-1181, AddSceneObjectAsNewAttachmentInInv 1189-1208, ShowAttachInUserInventory 1391-1423, DetachSingleAttachmentToInv 916-977)\n");
        text.Append("source Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (HandleObjectAttach 9414-9422, SendAgentAlertMessage 3232-3243)\n");
        text.Append("source Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs (CanTakeObject 1964-2003), Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs (CanTakeObject 323-340)\n");
        text.Append("source Source/OpenSim.Framework/Constants.cs (MaxAgentAttachments 33), Source/OpenSim.Framework/AvatarAppearance.cs (SetAttachment 634-690, GetAttachments 568-580)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs (AttachmentPoint 445-458, HasPrivateAttachmentPoint 467-473, GetSittingAvatarsCount 6777-6781), ScenePresence.cs (AddAttachment 5858-5871, GetAttachmentsCount 5873-5876, GetAttachments 5882-5886)\n");
        text.Append("sender the pin's own methods run over a real test scene: AttachmentsModule.Client_OnObjectAttach by reflection, AttachObject, DetachSingleAttachmentToGround, Scene, ScenePresence, SceneObjectGroup, AvatarAppearance, LocalInventoryServicesConnector and TestClient\n");
        text.Append("harness one fresh SceneHelpers and Scene per case on the detach round's stack; the modules are the pin's own AttachmentsModule, BasicInventoryAccessModule and AvatarFactoryModule set up by SceneHelpers.SetupSceneModules the way AttachmentCameraTests 60-61 does\n");
        text.Append("harness the call under test is Client_OnObjectAttach (1454-1503), the module's own private handler, so the point chain (632-675), the duplicate refusal (684-691), the append split (1485-1486), the wear-replace lift (716-723), the bound (703) and the save queue (1496) are the pin's and not a transcription of them\n");
        text.Append("harness the pre-worn groups are worn by AttachObject (594-601) with append true so nothing replaces anything, at the point the case names, and with or without an inventory item, which is what 720's IsNotZero guard tests\n");
        text.Append("harness the take refusal and its alert (1479-1483) are not recordable on this stack: ScenePermissions.CanTakeObject (Scene.Permissions.cs 323-340) is an event fan-out that answers true with no handler subscribed, SetupSceneModules installs no permissions module, and PermissionsModule's own CanTakeObject (1964-2003) with its IsAttachment arm (1973-1975) is therefore never reached, so an already-worn group meets 684 and the case named for it says so\n");
        text.Append("harness neither the private-HUD kill (1164-1168) nor any alert is witnessed through the proxy: ForEachClient is m_clientManager.ForEach (Scene.cs 5957-5960) and the manager holds the client IntroduceClientToScene registered during the emulated login, while the proxy is wrapped onto presence.ControllingClient afterwards, so the loop yields the pin's original test client; a case at HUDCenter2 recorded zero kills and was dropped, and frame/tests/attach.rs carries the kill over every viewer the scene holds\n");
        text.Append("harness no local id is a fixture value: the scene seeds its allocation counter from Random.Shared (Scene.cs 870), so the missing-object case records whether the id asked for is the group's own or an offset past it (asked-local-id own|miss), the parent 1144 writes is recorded by role (zero|own|other) and the kill lines by ordinal\n");
        text.Append("harness no absolute time, no UUID.Random and no dictionary order reaches the file: the ids and the region are the detach round's fixed ones, the extra groups' uuid tails count up from 0x20, appearance entries are sorted by point and floats are invariant R\n");
        foreach (AttachCase c in AttachCases())
            text.Append(RenderAttachCase(c));
        return text.ToString();
    }

    static string RenderAttachCase(AttachCase c)
    {
        AttachRig rig = new(c);
        var text = new StringBuilder();
        text.Append("case ").Append(c.Id).Append('\n');
        text.Append("wear ").Append(c.Wear).Append('\n');
        text.Append("call attach\n");
        text.Append("enabled ").Append(rig.Module.Enabled ? "true" : "false").Append('\n');
        text.Append("actor ").Append((c.Actor == "other" ? DetachOtherAgent : DetachAgent).ToString()).Append('\n');
        text.Append("pre ").Append(c.Pre).Append('\n');
        text.Append("asked-point ").Append(c.AskedPoint).Append('\n');
        text.Append("append ").Append((c.AskedPoint & 0x80) != 0 ? "true" : "false").Append('\n');
        text.Append("pre-worn ").Append(c.PreWorn).Append(" at ").Append(c.PrePoint)
            .Append(c.PreFromInventory ? " from-inventory" : " temp").Append('\n');
        text.Append("wear-replaces-all ").Append(c.WearReplacesAll).Append('\n');
        text.Append("asked-local-id ").Append(c.Miss ? "miss" : "own").Append('\n');
        text.Append("group ").Append(rig.Group.UUID.ToString()).Append('\n');
        text.Append("prim-count ").Append(rig.Group.PrimCount).Append('\n');

        (AttachSide before, AttachSide after) = rig.Run();
        AppendAttachSide(text, "before", before);
        AppendAttachSide(text, "after", after);
        text.Append("alerts ").Append(rig.Alerts.Count).Append('\n');
        foreach (string alert in rig.Alerts)
            text.Append("alert ").Append(Escape(alert)).Append('\n');
        text.Append("kills ").Append(rig.Kills.Count).Append('\n');
        // Ordinals and not local ids, for the reason `parent-id` gives: the ids
        // come off a counter `Scene.cs` 870 seeds from `Random.Shared`, so they
        // would change the digest on every regeneration.
        for (int index = 0; index < rig.Kills.Count; index++)
            text.Append("kill ").Append(index).Append('\n');
        text.Append("deletes ").Append(rig.Rig.Deletes.Entries.Count).Append('\n');
        return text.ToString();
    }

    static void AppendAttachSide(StringBuilder text, string side, AttachSide state)
    {
        text.Append(side).Append(" is-attachment ").Append(state.IsAttachment ? "true" : "false").Append('\n');
        text.Append(side).Append(" shape-state ").Append(state.ShapeState).Append('\n');
        text.Append(side).Append(" last-attach-point ").Append(state.LastAttachPoint).Append('\n');
        text.Append(side).Append(" attached-pos ").Append(Vector(state.AttachedPos)).Append('\n');
        text.Append(side).Append(" parent-id ").Append(state.ParentRole).Append('\n');
        text.Append(side).Append(" group-position ").Append(Vector(state.GroupPosition)).Append('\n');
        text.Append(side).Append(" attachment-count ").Append(state.AttachmentCount).Append('\n');
        text.Append(side).Append(" from-item-id ").Append(state.FromItemSet ? "set" : "zero").Append('\n');
        text.Append(side).Append(" appearance ").Append(state.Appearance.Count).Append('\n');
        foreach (AppearanceEntry entry in state.Appearance)
            text.Append(side).Append(" appearance-entry ").Append(entry.Point)
                .Append(' ').Append(entry.FromItem ? "from-item" : "other")
                .Append(' ').Append(entry.ZeroAsset ? "asset-zero" : "asset-set").Append('\n');
        text.Append(side).Append(" save-queue ").Append(state.SaveQueued ? "present" : "absent").Append('\n');
    }

    // --- the exit round (Q571h) ------------------------------------------------

    /// <summary>
    /// One exit case: the wear it sets up, the point it wears at and the pin's
    /// call. The four calls are the four ways a worn attachment leaves a scene:
    /// `DeRezAttachments` (546–574), which `Scene.RemoveClient` raises at 4083;
    /// `DetachSingleAttachmentToInv` (916–977), whose temp branch stops at 945
    /// and whose real one reaches `UpdateDetachedObject` at 975; and the two
    /// arms of `ScenePresence.HasMovedAway` (7586–7628), which raise
    /// `DeleteAttachmentsFromScene` (576–592) at 7590 and at 7626. `Hide` is the
    /// near arm's 7592 gate, and `Point` the wear point the detach rig reads off
    /// the case it is handed.
    /// </summary>
    sealed record ExitCase(string Id, string Wear, string Call, string Point, bool Hide);

    static List<ExitCase> ExitCases() => new()
    {
        // The logout derez at a body point, where 3039–3041's third conjunct is
        // false and so 3044 and 3046 reach every presence in the scene.
        new ExitCase("logout-body-point", "worn", "logout-derez", "chest", false),
        // The same exit at a HUD point, where `HasPrivateAttachmentPoint`
        // (467–474) is true and 3040 spares every viewer but the wearer.
        new ExitCase("logout-private-hud", "worn", "logout-derez", "hud", false),
        // The inventory detach's real branch, which reaches 975's
        // `UpdateDetachedObject` and so the write set below.
        new ExitCase("detach-inventory-body-point", "worn", "detach-inventory", "chest", false),
        // ... and its temp branch, which stops at 945 and so writes nothing.
        new ExitCase("detach-inventory-temp", "temp", "detach-inventory", "chest", false),
        // `HasMovedAway(false)`: 7621's list, 7623's return kill, then 7626's
        // silent delete, in that order.
        new ExitCase("moved-away-far", "worn", "moved-away-far", "chest", false),
        // `HasMovedAway(true)` past 7592's gate: 7590's delete first, then 7603's
        // list, which `SendKillTo` (7632–7642) builds from the other presence's
        // worn roots and its own local id, so 7590's `ClearAttachments` on the
        // leaver does not empty it.
        new ExitCase("moved-away-near-hidden", "worn", "moved-away-near", "chest", true),
    };

    /// <summary>
    /// One presence's side of the exit round. Three sends are recorded and kept
    /// apart because the pin makes them from three places: 3044's
    /// `SendKillObject`, 3046's `SendEntityUpdate` carrying
    /// `PrimUpdateFlags.Kill` — the delayed half, which `LLClientView`
    /// coalesces into `m_killRecord` (5055–5060) and flushes at the end of the
    /// same pump pass (5788–5793) — and 1106's
    /// `SendInventoryItemCreateUpdate`. `SendKillTo` (7632–7642) sends the first
    /// alone, so the two are not a pair everywhere.
    /// </summary>
    public sealed class ExitClientLog
    {
        public readonly List<uint> Kills = new();
        public readonly List<string> EntityUpdates = new();
        public readonly List<string> InventoryUpdates = new();
    }

    /// <summary>
    /// A recording proxy over the exit round's three sends, on top of the detach
    /// round's two. It cannot be `sealed`: `DispatchProxy.Create` generates a
    /// type that derives from it.
    /// </summary>
    public class ExitClientProxy : ClientProxy
    {
        /// <summary>
        /// Not `Log`: the base class already has a `ClientSendLog` of that name,
        /// and hiding it would drop the two sends it records. The base field is
        /// given a fresh log here so 1857 and 1859 have somewhere to write.
        /// </summary>
        public ExitClientLog Exit = new();
        public SceneObjectGroup Root;

        public new static OpenSim.Framework.IClientAPI For(
            OpenSim.Framework.IClientAPI target,
            ExitClientLog log,
            SceneObjectGroup root)
        {
            ExitClientProxy proxy = (ExitClientProxy)(object)Create<OpenSim.Framework.IClientAPI, ExitClientProxy>();
            proxy.Target = target;
            proxy.Log = new ClientSendLog();
            proxy.Exit = log;
            proxy.Root = root;
            return (OpenSim.Framework.IClientAPI)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            switch (method.Name)
            {
                case "SendKillObject" when args[0] is System.Collections.IEnumerable ids:
                    foreach (uint id in ids)
                        Exit.Kills.Add(id);
                    break;
                case "SendEntityUpdate" when args[0] is OpenSim.Framework.ISceneEntity entity:
                    Exit.EntityUpdates.Add(EntityUpdateText(entity, args[1]));
                    break;
                case "SendInventoryItemCreateUpdate"
                    when args[0] is OpenSim.Framework.InventoryItemBase item:
                    Exit.InventoryUpdates.Add(ItemText(item));
                    break;
            }
            return base.Invoke(method, args);
        }

        /// <summary>
        /// The flag's own name and which part of the linkset it names. 3037
        /// restricts both halves of the broadcast to the root, so a recording
        /// that named the part's random local id would record nothing portable.
        /// </summary>
        static string EntityUpdateText(OpenSim.Framework.ISceneEntity entity, object flags) =>
            entity is SceneObjectPart part && ReferenceEquals(part.ParentGroup?.RootPart, part)
                ? $"{flags} root"
                : $"{flags} part";
    }

    /// <summary>
    /// The inventory writes `UpdateKnownItem`'s half makes, by role. `GetItem`
    /// (1058) is asked for the group's own `FromItemID`, which the wear generated
    /// with `UUID.Random()`, so the answer is recorded as found or missing and by
    /// whose name it is; the item itself is recorded by the fields 1070–1103
    /// write and not by its ids.
    /// </summary>
    public sealed class ExitWriteLog
    {
        public readonly List<string> Gets = new();
        public readonly List<string> Updates = new();
    }

    /// <summary>
    /// A recording proxy over the scene's inventory service for the exit round.
    /// It is wrapped over the one `DetachRig` already installed, so the detach
    /// round's own recording still runs, and it forwards everything to that.
    /// </summary>
    public class ExitInventoryProxy : DispatchProxy
    {
        public object Target;
        public ExitWriteLog Log;
        public UUID FromItemId;
        public UUID Wearer;

        public static IInventoryService For(IInventoryService target, ExitWriteLog log, UUID fromItemId, UUID wearer)
        {
            ExitInventoryProxy proxy = (ExitInventoryProxy)(object)Create<IInventoryService, ExitInventoryProxy>();
            proxy.Target = target;
            proxy.Log = log;
            proxy.FromItemId = fromItemId;
            proxy.Wearer = wearer;
            return (IInventoryService)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            // The answer is recorded, so the call is made first here and not in
            // the base class's record-then-forward order.
            object result;
            try
            {
                result = method.Invoke(Target, args);
            }
            catch (TargetInvocationException wrapped) when (wrapped.InnerException is not null)
            {
                throw wrapped.InnerException;
            }
            switch (method.Name)
            {
                case "GetItem" when args.Length >= 2 && args[1] is UUID asked:
                    Log.Gets.Add(GetText(asked, result));
                    break;
                case "UpdateItem" when args[0] is OpenSim.Framework.InventoryItemBase item:
                    Log.Updates.Add(ItemText(item));
                    break;
            }
            return result;
        }

        string GetText(UUID asked, object result)
        {
            var text = new StringBuilder();
            text.Append("asked ").Append(asked.Equals(FromItemId) ? "from-item" : "other");
            if (result is null)
                text.Append(" found missing");
            else if (result is OpenSim.Framework.InventoryItemBase item)
                text.Append(" found ").Append(item.Owner.Equals(Wearer) ? "owner-wearer" : "owner-other");
            else
                text.Append(" found ").Append(result.GetType().Name);
            return text.ToString();
        }
    }

    /// <summary>
    /// The assets `UpdateInventoryItemAsset` stores. 1105's call is the write
    /// set's last step and the only one whose answer 1106 reads, so a case that
    /// stored nothing is told apart from one that stored an item by this log and
    /// not by the update alone.
    /// </summary>
    public sealed class AssetStoreLog
    {
        public readonly List<string> Entries = new();
    }

    /// <summary>
    /// A recording `IAssetService`, installed where the test scene has none:
    /// `Scene.AssetService` (Scene.cs 609–623) throws "No IAssetService
    /// available." with no module registered, and 431's `Store` is the first
    /// thing `BasicInventoryAccessModule.UpdateInventoryItemAsset` does, so
    /// without this the write dies there and 1105 never answers. Nothing
    /// forwards — there is no target — and every member answers `default`, which
    /// the pin does not read at that call site: 431 ignores `Store`'s string.
    /// </summary>
    public class AssetProxy : DispatchProxy
    {
        public AssetStoreLog Log;
        public UUID Wearer;

        public static IAssetService For(AssetStoreLog log, UUID wearer)
        {
            AssetProxy proxy = (AssetProxy)(object)Create<IAssetService, AssetProxy>();
            proxy.Log = log;
            proxy.Wearer = wearer;
            return (IAssetService)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            if (method.Name == "Store" && args[0] is OpenSim.Framework.AssetBase asset)
                Log.Entries.Add(AssetText(asset, Wearer));
            return method.ReturnType.IsValueType ? Activator.CreateInstance(method.ReturnType) : null;
        }
    }

    /// <summary>
    /// What `Scene.CreateAsset` (Scene.Inventory.cs 1650–1657) built. Its id is
    /// a `UUID.Random()`, so it is recorded by role and never as a value; its
    /// `CreatorID` is the wearer's uuid as a string (1653), which is what makes
    /// the creator witnessable at all.
    /// </summary>
    static string AssetText(OpenSim.Framework.AssetBase asset, UUID wearer)
    {
        var text = new StringBuilder();
        text.Append("type ").Append((int)asset.Type)
            .Append(" name ").Append(asset.Name)
            .Append(" desc ").Append(Escape(asset.Description))
            .Append(" creator ").Append(asset.CreatorID.Equals(wearer.ToString()) ? "wearer" : "other")
            .Append(" data ").Append(DataText(asset.Data));
        return text.ToString();
    }

    /// <summary>
    /// What 1093's asset carries. Its byte length is not a fixture value: the
    /// serializer names every part by the local id the scene allocated from
    /// `Random.Shared` (Scene.cs 870), so the length moves between two runs of
    /// the same rig and the digest would never verify. The group element and the
    /// part count are stable, and they are what tells a stored linkset from a
    /// stored single prim and from no data at all.
    /// </summary>
    static string DataText(byte[] data)
    {
        if (data is null)
            return "none";
        string xml = Encoding.UTF8.GetString(data);
        int parts = 0;
        for (int at = xml.IndexOf("<SceneObjectPart", StringComparison.Ordinal); at >= 0;
            at = xml.IndexOf("<SceneObjectPart", at + 1, StringComparison.Ordinal))
            parts++;
        return (xml.Contains("<SceneObjectGroup", StringComparison.Ordinal) ? "group" : "not-group")
            + " parts " + parts;
    }

    /// <summary>
    /// The fields 1070–1103 write, in the order it writes them. The asset id is
    /// the pin's own random one from `CreateAsset`, so it is recorded by role
    /// and never as a value, for the reason the local ids are.
    /// </summary>
    static string ItemText(OpenSim.Framework.InventoryItemBase item)
    {
        var text = new StringBuilder();
        text.Append("flags ").Append(item.Flags)
            .Append(" base-perms ").Append(item.BasePermissions)
            .Append(" current-perms ").Append(item.CurrentPermissions)
            .Append(" next-perms ").Append(item.NextPermissions)
            .Append(" everyone-perms ").Append(item.EveryOnePermissions)
            .Append(" groupperms ").Append(item.GroupPermissions)
            .Append(" name ").Append(Escape(item.Name))
            .Append(" desc ").Append(Escape(item.Description))
            .Append(" asset ").Append(item.AssetID.IsZero() ? "zero" : "set")
            .Append(" asset-type ").Append(item.AssetType)
            .Append(" inv-type ").Append(item.InvType);
        return text.ToString();
    }

    /// <summary>
    /// One exit case's scene, its wear and its recordings. It wraps the detach
    /// round's `DetachRig`, which builds the stack, seeds the wearer's inventory,
    /// adds the two-prim linkset with its script item and wears it; what this
    /// round adds on top is the second presence's client, the two service
    /// recordings `UpdateKnownItem`'s write set needs, and the client proxy that
    /// tells the immediate kill, the delayed one and the inventory update apart.
    /// </summary>
    sealed class ExitRig
    {
        public readonly ExitCase Case;
        public readonly DetachRig Rig;
        public readonly Scene Scene;
        public readonly ScenePresence Wearer;
        public readonly ScenePresence Other;
        public readonly SceneObjectGroup Group;
        public readonly AttachmentsModule Module;
        public readonly ExitClientLog WearerSends = new();
        public readonly ExitClientLog OtherSends = new();
        public readonly ExitWriteLog Writes = new();
        public readonly AssetStoreLog Assets = new();

        /// The three local ids, taken before the call: every exit disposes the
        /// group, and the ids are what the kill lines are told apart by.
        public readonly uint RootLocalId;
        public readonly uint WearerLocalId;
        public readonly uint OtherLocalId;
        public string Threw = "";

        public ExitRig(ExitCase c)
        {
            Case = c;
            // `Actor == "other"` is what makes the detach rig seat the second
            // presence, which this round always needs: 3029's
            // `ForEachScenePresence` and 7618's loop both reach it, and
            // `SendKillTo` (7641) has no null guard on the recipient's client.
            Rig = new DetachRig(
                new DetachCase(
                    c.Id,
                    c.Wear,
                    "detach-ground",
                    false,
                    "other",
                    false,
                    "on",
                    null,
                    null,
                    c.Point == "hud" ? (uint)AttachmentPoint.HUDCenter2 : (uint)AttachmentPoint.Chest));
            Scene = Rig.Scene;
            Wearer = Rig.Wearer;
            Other = Rig.Other;
            Module = Rig.Module;
            Group = Rig.Group;
            RootLocalId = Group.RootPart.LocalId;
            WearerLocalId = Wearer.LocalId;
            OtherLocalId = Other.LocalId;

            // The recording proxies go on after the wear, which the detach rig
            // has already run, and before the call under test.
            Wearer.ControllingClient = ExitClientProxy.For(Wearer.ControllingClient, WearerSends, Group);
            Other.ControllingClient = ExitClientProxy.For(Other.ControllingClient, OtherSends, Group);
            IInventoryService connector = Scene.InventoryService;
            PrivateField(typeof(Scene), "m_InventoryService")
                .SetValue(Scene, ExitInventoryProxy.For(connector, Writes, Group.FromItemID, Wearer.UUID));
            PrivateField(typeof(Scene), "m_AssetService")
                .SetValue(Scene, AssetProxy.For(Assets, Wearer.UUID));

            if (c.Hide)
            {
                // 7592's gate. `ParcelHideThisAvatar` (275–281) is get-only and
                // its backing field is written only from a land parcel's
                // `SeeAVs` (224 and 2430), so the field is set here the way the
                // detach rig reaches the factory's private queue: without it the
                // near arm returns at 7593 and 7603's list — the thing this case
                // is about — is never reached.
                FieldInfo hide = typeof(ScenePresence).GetField(
                    "m_currentParcelHide", BindingFlags.Instance | BindingFlags.NonPublic);
                if (hide is null)
                    throw new InvalidOperationException("ScenePresence lost its m_currentParcelHide field");
                hide.SetValue(Wearer, true);
                // 7601's gate, and the second reason this case exists. The two
                // logins do not leave the presences on one parcel, so the gate
                // withholds 7603's list and the case records nothing about it;
                // the wearer's parcel is therefore copied onto the other
                // presence's field. The property (203–230) is not used for it:
                // its setter clears `m_currentParcelHide` back to what the land
                // says and fires `ParcelCrossCheck` (7415), which sends kills of
                // its own into the recording this case is about.
                FieldInfo parcel = typeof(ScenePresence).GetField(
                    "m_currentParcelUUID", BindingFlags.Instance | BindingFlags.NonPublic);
                if (parcel is null)
                    throw new InvalidOperationException("ScenePresence lost its m_currentParcelUUID field");
                parcel.SetValue(Other, Wearer.currentParcelUUID);
            }
        }

        /// <summary>
        /// The case's call, caught so a leg that throws is recorded as one
        /// rather than ending the run. The save queue is drained first for the
        /// reason `DetachRig.Run` gives: the presence's login (267) and the wear
        /// (1421) each queue an entry, and none of the four exits posts to the
        /// factory, so an entry left standing would report the wear and not the
        /// exit.
        /// </summary>
        public void Run()
        {
            Rig.SaveQueue.TryRemove(Wearer.UUID, out _);
            Writes.Gets.Clear();
            Writes.Updates.Clear();
            Assets.Entries.Clear();
            try
            {
                switch (Case.Call)
                {
                    case "logout-derez":
                        // `Scene.RemoveClient` (4009) raises it at 4083 inside
                        // `lock (m_removeClientPrivLock)`, and 4085–4091 then
                        // kills the avatar alone. The presence is still in the
                        // scene here, which is what makes the two kills distinct.
                        Module.DeRezAttachments(Wearer);
                        break;
                    case "detach-inventory":
                        Module.DetachSingleAttachmentToInv(Wearer, Group);
                        break;
                    case "moved-away-far":
                        Wearer.HasMovedAway(false);
                        break;
                    case "moved-away-near":
                        Wearer.HasMovedAway(true);
                        break;
                    default:
                        throw new InvalidOperationException($"the exit round knows no call {Case.Call}");
                }
            }
            catch (Exception exception)
            {
                Threw = "threw " + exception.GetType().Name + ": " + (exception.Message ?? "");
            }
        }

        static FieldInfo PrivateField(Type owner, string name)
        {
            FieldInfo field = owner.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic);
            if (field is null)
                throw new InvalidOperationException($"{owner.Name} lost its {name} field");
            return field;
        }

        /// <summary>
        /// A local id told apart by role, for the reason `EntityUpdateText`
        /// gives: the scene seeds its allocation counter from `Random.Shared`
        /// (Scene.cs 870), so the ids are not fixture values.
        /// </summary>
        public string Role(uint localId) => localId == RootLocalId
            ? "root"
            : localId == WearerLocalId ? "wearer" : localId == OtherLocalId ? "other" : "unknown";
    }

    static string RenderExit(string revision)
    {
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("openmetaverse ").Append(OpenMetaverseVersion()).Append('\n');
        text.Append("env culture=").Append(CultureInfo.CurrentCulture.Name).Append('\n');
        text.Append("source Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs (DeRezAttachments 546-574, DeleteAttachmentsFromScene 576-592, DetachSingleAttachmentToInv 916-977, UpdateDetachedObject 1242-1277, UpdateKnownItem 1028-1108)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs (AttachmentPoint 445-458, HasPrivateAttachmentPoint 467-474, DeleteGroupFromScene 3014-3052), ScenePresence.cs (HasMovedAway 7586-7628, SendKillTo 7632-7642, GetAttachments 5882-5886, RemoveAttachment 5991-5997, ClearAttachments 5999-6008)\n");
        text.Append("source Source/OpenSim.Region.Framework/Scenes/Scene.cs (m_AssetService 335, AssetService 609-623, DeleteSceneObject 2923-2926 and 2934-2983, RemoveClient 4009-4112 with its derez block 4081-4092 and its kill 4085-4091, SendKillObject 4156-4169, GetScenePresences 5778, GetSceneObjectGroup 5823), Scene.Inventory.cs (CreateAsset 1650-1657)\n");
        text.Append("source Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (SendEntityUpdate 4900-4919, ProcessEntityUpdates 5055-5060, the m_killRecord flush 5788-5793), Source/OpenSim.Region.Framework/Scenes/GodController.cs (HasMovedAway 248-256), Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs (BasicInventoryAccessModule.UpdateInventoryItemAsset 422-440)\n");
        text.Append("sender the pin's own methods run over a real test scene: AttachmentsModule.DeRezAttachments, DetachSingleAttachmentToInv, DeleteAttachmentsFromScene and UpdateKnownItem, ScenePresence.HasMovedAway and SendKillTo, Scene, SceneObjectGroup.DeleteGroupFromScene, SceneObjectSerializer, LocalInventoryServicesConnector and TestClient\n");
        text.Append("harness one fresh SceneHelpers and Scene per case on the detach round's stack, with the detach round's wear and its two-prim linkset; the second presence is seated in every case, because 3029's ForEachScenePresence and 7618's loop both reach it and SendKillTo (7641) has no null guard on the recipient's client\n");
        text.Append("harness the fixture's four call values are three of the pin's own methods and none is a transcription of them: DeRezAttachments (546) is what RemoveClient 4083 raises, DetachSingleAttachmentToInv (916) is what packets 113 and 397 reach on both the worn and the temp case, and HasMovedAway (7586) is what the entity transfer raises on both hop arms, deleting at 7590 and 7626\n");
        text.Append("harness the near arm's 7592 gate is reached by setting ScenePresence's private m_currentParcelHide: ParcelHideThisAvatar (275-281) is get-only and its field is written only from a land parcel's SeeAVs (224 and 2430), so without that the near arm returns at 7593 and 7603's list is never reached\n");
        text.Append("harness the same case copies the wearer's private m_currentParcelUUID onto the second presence, because 7601 compares the two presences' parcels and the property setter (203-230) both clears the hide flag back to what the land says and fires ParcelCrossCheck (7415), whose own kills would land in the recording; parcel-match reports the two after that copy\n");
        text.Append("harness the scene registers no asset-service module, so Scene.AssetService (609-623) throws with none; the harness installs a recording IAssetService in its place, because UpdateInventoryItemAsset's first act (431) is AssetService.Store and 1105's answer is what 1106 reads. The proxy forwards to nothing and answers default, which the pin does not read at that call site\n");
        text.Append("harness no local id, no asset id and no item id is a fixture value: the scene seeds its allocation counter from Random.Shared (Scene.cs 870), CreateAsset makes the asset with UUID.Random() (Scene.Inventory.cs 1652) and the wear's copy path makes the item with UUID.Random(), so kills and entity updates are recorded by role (root|wearer|other|unknown), the item's asset by set|zero, the inventory update's answer by found|missing and the stored asset's xml by its group element and its part count rather than by its length, which the same counter moves between two runs of one rig\n");
        text.Append("harness the exit disposes the group — 1276 and 947 on the two module paths, 2981 on the delete path's removeScripts true — so the after side reads IsDeleted, the scene's own lookup, the attachment list and the appearance record, and never a disposed part\n");
        text.Append("harness the save queue is drained before the call: the presence's login (AvatarFactoryModule 267) and the wear (1421) each queue an entry and none of the four exits posts to the factory, so an entry left standing would report the wear rather than the exit\n");
        text.Append("harness no absolute time reaches the file: Rezzed is not read, the save deadline is not rendered and floats are invariant R\n");
        foreach (ExitCase c in ExitCases())
            text.Append(RenderExitCase(c));
        return text.ToString();
    }

    static string RenderExitCase(ExitCase c)
    {
        ExitRig rig = new(c);
        var text = new StringBuilder();
        text.Append("case ").Append(c.Id).Append('\n');
        text.Append("wear ").Append(c.Wear).Append('\n');
        text.Append("call ").Append(c.Call).Append('\n');
        text.Append("point ").Append(c.Point == "hud" ? (int)AttachmentPoint.HUDCenter2 : (int)AttachmentPoint.Chest).Append('\n');
        text.Append("hide ").Append(c.Hide ? "true" : "false").Append('\n');
        text.Append("enabled ").Append(rig.Module.Enabled ? "true" : "false").Append('\n');
        text.Append("attached ").Append(rig.Rig.Attached ? "true" : "false").Append('\n');
        text.Append("group ").Append(rig.Group.UUID.ToString()).Append('\n');
        text.Append("prim-count ").Append(rig.Group.PrimCount).Append('\n');
        text.Append("witnesses ").Append(1).Append('\n');
        text.Append("before is-attachment ").Append(rig.Group.IsAttachment ? "true" : "false").Append('\n');
        text.Append("before attached-avatar ").Append(AvatarRole(rig.Group.AttachedAvatar, rig.Wearer.UUID, rig.Other.UUID)).Append('\n');
        text.Append("before attachment-count ").Append(rig.Wearer.GetAttachments().Count).Append('\n');
        text.Append("before from-item-id ").Append(rig.Group.FromItemID.IsZero() ? "zero" : "set").Append('\n');
        text.Append("before group-changed ").Append(rig.Group.HasGroupChanged ? "true" : "false").Append('\n');
        text.Append("before save-queue ").Append(rig.Rig.SaveQueue.ContainsKey(rig.Wearer.UUID) ? "present" : "absent").Append('\n');
        if (c.Call == "moved-away-near")
            text.Append("parcel-match ").Append(
                rig.Other.currentParcelUUID.Equals(rig.Wearer.currentParcelUUID) ? "true" : "false").Append('\n');

        rig.Run();

        text.Append("threw ").Append(rig.Threw.Length == 0 ? "none" : Escape(rig.Threw)).Append('\n');
        text.Append("after is-deleted ").Append(rig.Group.IsDeleted ? "true" : "false").Append('\n');
        text.Append("after group-gone ").Append(rig.Scene.GetSceneObjectGroup(rig.Group.UUID) is null ? "true" : "false").Append('\n');
        text.Append("after is-attachment ").Append(rig.Group.IsAttachment ? "true" : "false").Append('\n');
        text.Append("after attached-avatar ").Append(AvatarRole(rig.Group.AttachedAvatar, rig.Wearer.UUID, rig.Other.UUID)).Append('\n');
        text.Append("after attachment-count ").Append(rig.Wearer.GetAttachments().Count).Append('\n');
        var appearance = new List<AppearanceEntry>();
        foreach (OpenSim.Framework.AvatarAttachment entry in rig.Wearer.Appearance.GetAttachments())
            appearance.Add(new AppearanceEntry(
                entry.AttachPoint,
                entry.ItemID.Equals(rig.Group.FromItemID) && !rig.Group.FromItemID.IsZero(),
                entry.AssetID.IsZero()));
        appearance.Sort((left, right) => left.Point.CompareTo(right.Point));
        text.Append("after appearance ").Append(appearance.Count).Append('\n');
        foreach (AppearanceEntry entry in appearance)
            text.Append("after appearance-entry ").Append(entry.Point)
                .Append(' ').Append(entry.FromItem ? "from-item" : "other")
                .Append(' ').Append(entry.ZeroAsset ? "asset-zero" : "asset-set").Append('\n');
        text.Append("after group-changed ").Append(rig.Group.HasGroupChanged ? "true" : "false").Append('\n');
        text.Append("after save-queue ").Append(rig.Rig.SaveQueue.ContainsKey(rig.Wearer.UUID) ? "present" : "absent").Append('\n');

        AppendExitClient(text, "wearer", rig.WearerSends, rig);
        AppendExitClient(text, "other", rig.OtherSends, rig);
        text.Append("get-item ").Append(rig.Writes.Gets.Count).Append('\n');
        int index = 1;
        foreach (string entry in rig.Writes.Gets)
            text.Append("get-item-entry ").Append(index++).Append(' ').Append(entry).Append('\n');
        text.Append("asset-store ").Append(rig.Assets.Entries.Count).Append('\n');
        index = 1;
        foreach (string entry in rig.Assets.Entries)
            text.Append("asset-store-entry ").Append(index++).Append(' ').Append(entry).Append('\n');
        text.Append("update-item ").Append(rig.Writes.Updates.Count).Append('\n');
        index = 1;
        foreach (string entry in rig.Writes.Updates)
            text.Append("update-item-entry ").Append(index++).Append(' ').Append(entry).Append('\n');
        return text.ToString();
    }

    static void AppendExitClient(StringBuilder text, string side, ExitClientLog log, ExitRig rig)
    {
        text.Append(side).Append(" kills ").Append(log.Kills.Count).Append('\n');
        int index = 1;
        foreach (uint localId in log.Kills)
            text.Append(side).Append(" kill-entry ").Append(index++).Append(' ').Append(rig.Role(localId)).Append('\n');
        text.Append(side).Append(" entity-updates ").Append(log.EntityUpdates.Count).Append('\n');
        index = 1;
        foreach (string entry in log.EntityUpdates)
            text.Append(side).Append(" entity-update-entry ").Append(index++).Append(' ').Append(entry).Append('\n');
        text.Append(side).Append(" inventory-updates ").Append(log.InventoryUpdates.Count).Append('\n');
        index = 1;
        foreach (string entry in log.InventoryUpdates)
            text.Append(side).Append(" inventory-update-entry ").Append(index++).Append(' ').Append(entry).Append('\n');
    }

    static string AvatarRole(UUID avatar, UUID wearer, UUID other) => avatar.IsZero()
        ? "zero"
        : avatar.Equals(wearer) ? "wearer" : avatar.Equals(other) ? "other" : "unknown";

    // --- the crossing round (Q571i) -------------------------------------------

    /// <summary>
    /// The crossing outcomes (P2.13f2, Q571i): what the pin's
    /// `CopyAttachments` puts into an agent data on the sending side
    /// (AttachmentsModule.cs 315-345) and what it lands on the receiving side
    /// (347-397), over two real test scenes — a source that wears the dress and
    /// a destination whose scene carries the pin's own `EntityTransferModule`,
    /// so the landing runs the pin's whole chain `IncomingAttechments`
    /// (Scene.cs 3217-3230) → `HandleIncomingAttachments`
    /// (EntityTransferModule.cs 3147-3172) → `AddSceneObject` (Scene.cs 3240+)
    /// → `AttachObject` and not a transcription of it. Between the two sides
    /// the wire is the pin's own `AgentData.Pack`
    /// (ChildAgentDataUpdate.cs 437, attachment leg 574-598) →
    /// `OSDParser.SerializeJsonString` → `DeserializeJson` → `Unpack` (619,
    /// attachment leg 892-908), so every receiver case consumes bytes the
    /// sender wrote; the two owner-filter cases fabricate their batch the way
    /// the pin's own `ForeignObjectExperienceLinkTests` (283-293) does, because
    /// the sender only ever copies the wearer's own dress, and still run it
    /// through the same wire.
    ///
    /// The bound cases — a peer's size, count and depth limits, a bad object
    /// refused alone — are not here: the pin's sender cannot produce them and
    /// its receiver bounds nothing, so what a port refuses the pin never sees.
    /// `crates/ferroan-region/src/simulation.rs` carries those against the
    /// wire the pin does write, and the undecodable case below records the one
    /// divergence they turn on: the pin throws the whole batch at its caller
    /// where a port refuses that one object alone.
    /// </summary>

    /// <summary>
    /// The uuid tails the crossing round adds. `0x18` is the destination rig's
    /// own group — the detach round's `0x10` belongs to the source's scripted
    /// group, and the destination scene must not hold a group under the uuid an
    /// incoming clone carries, or "landed" would read true for the rig's own
    /// object. `0x30` the old group the replaces case wears, `0x40` the plain
    /// second group and `0x50` the other-owner group the filter cases
    /// fabricate.
    /// </summary>
    const int CrossingDestTail = 0x18;
    const int CrossingOldTail = 0x30;
    const int CrossingPlainTail = 0x40;
    const int CrossingOtherTail = 0x50;

    /// <summary>
    /// The offset the harness writes into every group's `AttachedPos` and
    /// `GroupPosition` after its wear. The wear path (AttachmentsModule.cs
    /// 1147-1148) writes the attach point chain's resolved offset into both
    /// fields, and on this stack that resolves to zero in every case — the
    /// attach round's README records it — so without the write the sender's
    /// `clone.RootPart.GroupPosition = sog.RootPart.AttachedPos` (330) would
    /// carry nothing a port could tell apart from a default.
    /// </summary>
    static readonly Vector3 CrossingAttachOffset = new(1.5f, -0.5f, 2.25f);

    /// <summary>
    /// The state the script stand-in answers `GetXMLState` with. The snapshot
    /// (SceneObjectGroup.Inventory.cs 486-527) parses it and imports its
    /// `<State>` root into `<ScriptData><ScriptStates>`; `SetState` (529-604)
    /// reads each `<State>` child's `UUID` attribute, so the fixture state
    /// carries the script item's own uuid the way a real engine's does.
    /// </summary>
    static readonly string CrossingScriptState =
        "<State UUID=\"" + DetachScriptItem + "\"><Var value=\"42\" name=\"crossed\" /></State>";

    /// <summary>
    /// One crossing case: the two sender cases and the five receiver cases, in
    /// the order the round renders them. The receiver cases consume the wire
    /// the `sender-two-worn` case wrote.
    /// </summary>
    sealed record CrossingCase(string Id, string Side);

    static List<CrossingCase> CrossingCases() => new()
    {
        new CrossingCase("sender-empty", "sender"),
        new CrossingCase("sender-two-worn", "sender"),
        new CrossingCase("receiver-clean", "receiver"),
        new CrossingCase("receiver-replaces", "receiver"),
        new CrossingCase("receiver-other-owner", "receiver"),
        new CrossingCase("receiver-all-refused", "receiver"),
        new CrossingCase("receiver-undecodable", "receiver"),
    };

    /// <summary>
    /// A stand-in `IScriptModule` on the source scene, registered the way the
    /// pin's own `ForeignObjectExperienceLinkTests` registers its stand-ins
    /// (`Scene.RegisterModuleInterface`, SceneBase.cs 407-420):
    /// `GetScriptStates` (SceneObjectPartInventory.cs 1943-1985) asks every
    /// registered engine for each script item's state, and a scene with no
    /// engine answers the empty snapshot — the rig's scripted group would cross
    /// with no `state` at all. Only `GetXMLState` and the engine name answer
    /// anything; nothing else on this stack calls the interface, and the rest
    /// answer default the way `AvatarProxy` answers default.
    /// </summary>
    public class ScriptStandIn : DispatchProxy
    {
        public static IScriptModule For()
        {
            ScriptStandIn proxy = (ScriptStandIn)(object)Create<IScriptModule, ScriptStandIn>();
            return (IScriptModule)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            // DispatchProxy unboxes every `out`/`ref` slot back into the caller
            // once `Invoke` returns, and a value-type slot left null throws that
            // unbox — so give each one its default first. The pin reaches this
            // through `HasScript(itemID, out bool running)` (IScriptModule.cs 94),
            // asked at SceneObjectPartInventory.cs 323 while the sender's
            // `CloneForNewScene` copies a scripted part whose scene holds this
            // stand-in; leaving the slot null is what turned the first crossing
            // sender case into a NullReferenceException.
            ParameterInfo[] ps = method.GetParameters();
            for (int i = 0; i < ps.Length && i < args.Length; i++)
            {
                if (args[i] != null || !(ps[i].IsOut || ps[i].ParameterType.IsByRef))
                    continue;
                Type t = ps[i].ParameterType.IsByRef
                    ? ps[i].ParameterType.GetElementType()
                    : ps[i].ParameterType;
                if (t.IsValueType)
                    args[i] = Activator.CreateInstance(t);
            }
            if (method.Name == "GetXMLState")
                return args.Length > 0 && args[0] is UUID item && item.Equals(DetachScriptItem)
                    ? CrossingScriptState
                    : "";
            if (method.Name == "get_ScriptEngineName")
                return "FerroanStandin";
            return method.ReturnType.IsValueType ? Activator.CreateInstance(method.ReturnType) : null;
        }
    }

    /// <summary>
    /// One crossing round's two scenes. The source rig is built once and wears
    /// the dress through the pin's own `AttachObject`; each receiver case builds
    /// its own destination rig on the same stack plus the pin's own
    /// `EntityTransferModule`. `Incoming` collects the uuids the destination's
    /// `OnIncomingSceneObject` event fires with — `IncomingAttechments` raises
    /// it once per collected group (Scene.cs 3226-3228), so the count tells the
    /// landing branch (390) from the `GotAttachmentsData`-only branch (394-396)
    /// without the fixture guessing either.
    /// </summary>
    sealed class CrossingRig
    {
        public readonly DetachRig Source;
        public DetachRig Dest;
        public readonly SceneObjectGroup Scripted;
        public readonly SceneObjectGroup Plain;
        public readonly SceneObjectGroup OtherOwned;
        public SceneObjectGroup OldOnDest;
        public string Wire = "";
        public readonly List<UUID> Incoming = new();

        public CrossingRig()
        {
            Source = new DetachRig(
                new DetachCase("crossing", "unworn", "detach-ground", false, "wearer", false, "on", null, null));
            Scripted = Source.Group;
            // The stand-in engine goes on before anything asks for a state.
            // `m_scripts` is already filled: AddInventoryItem
            // (SceneObjectPartInventory.cs 1088-1092) collects LSL items as
            // they are added, and the rig's scripted group carries one.
            Source.Scene.RegisterModuleInterface(ScriptStandIn.For());
            Plain = SceneHelpers.AddSceneObject(
                Source.Scene, DetachParts, DetachAgent, "cross", CrossingPlainTail);
            // The other-owner group the filter cases fabricate: owned by an
            // avatar this scene holds no presence for, because the sender only
            // ever copies the wearer's own dress and the owner filter (366) is
            // what the case is about.
            OtherOwned = SceneHelpers.AddSceneObject(
                Source.Scene, DetachParts, DetachOtherAgent, "other", CrossingOtherTail);
            WriteAttachOffset(OtherOwned);
        }

        /// <summary>
        /// Wears the dress with the pin's own recipe the detach and attach
        /// rounds use — silent, `addToInventory` so the copy path stamps a
        /// `FromItemID` the wire's `extra` carries, appended so the second group
        /// does not lift the first, no experience — and then writes the fixture
        /// offset and the changed flags the sender reads.
        /// </summary>
        public void WearTheDress()
        {
            if (!Source.Module.AttachObject(
                    Source.Wearer, Scripted, (uint)AttachmentPoint.Chest, true, true, true, UUID.Zero))
                throw new InvalidOperationException("the pin refused the scripted group");
            if (!Source.Module.AttachObject(
                    Source.Wearer, Plain, (uint)AttachmentPoint.Chest, true, true, true, UUID.Zero))
                throw new InvalidOperationException("the pin refused the plain group");
            WriteAttachOffset(Scripted);
            WriteAttachOffset(Plain);
            // HasGroupChanged decides which entries carry the wire's `modified`
            // key once the serializer drops the false: the scripted group true,
            // the four-key entry; the plain group false, the two-key one.
            Scripted.HasGroupChanged = true;
            Plain.HasGroupChanged = false;
        }

        /// <summary>
        /// Builds the destination rig for one receiver case: the same stack plus
        /// the pin's own `EntityTransferModule` under its config key, the save
        /// queue drained the way the detach round's `Run` drains it, and the
        /// incoming event subscribed. `wearOld` puts an old group on the
        /// destination presence first — the thing the delete-first leg (357) is
        /// about.
        /// </summary>
        public void NewDest(string id, bool wearOld)
        {
            Dest = new DetachRig(
                new DetachCase(id, "unworn", "detach-ground", false, "wearer", false, "on", null, null),
                withEntityTransfer: true,
                uuidTail: CrossingDestTail);
            Dest.SaveQueue.TryRemove(DetachAgent, out _);
            Incoming.Clear();
            Dest.Scene.EventManager.OnIncomingSceneObject += group => Incoming.Add(group.UUID);
            OldOnDest = null;
            if (wearOld)
            {
                OldOnDest = SceneHelpers.AddSceneObject(
                    Dest.Scene, DetachParts, DetachAgent, "old", CrossingOldTail);
                if (!Dest.Module.AttachObject(
                        Dest.Wearer, OldOnDest, (uint)AttachmentPoint.Chest, true, true, true, UUID.Zero))
                    throw new InvalidOperationException("the pin refused the old group");
            }
        }

        /// <summary>
        /// The hand-built batch the two owner-filter cases consume: the sender's
        /// own three clone writes (327-331) over the clone the pin's
        /// `CloneForNewScene` (6816) makes. The mixed batch carries the wearer's
        /// scripted group and — second — the other-owner group, so the filter
        /// (366) lands the first and refuses the second; the all-refused batch
        /// carries the other-owner group alone, so every entry is refused and
        /// the receiver ends on its `GotAttachmentsData`-only leg (395). The
        /// states are empty: the cases are about the filter, and `SetState`'s
        /// empty-state return (536-538) is already witnessed by the plain
        /// group's landing.
        /// </summary>
        public OpenSim.Framework.AgentData HandBuilt(string id)
        {
            var ad = new OpenSim.Framework.AgentData
            {
                AttachmentObjects = new List<OpenSim.Framework.ISceneObject>(),
                AttachmentObjectStates = new List<string>(),
            };
            if (id == "receiver-all-refused")
            {
                ad.AttachmentObjects.Add(SenderStyleClone(OtherOwned));
                ad.AttachmentObjectStates.Add("");
            }
            else
            {
                ad.AttachmentObjects.Add(SenderStyleClone(Scripted));
                ad.AttachmentObjectStates.Add("");
                if (id == "receiver-other-owner")
                {
                    ad.AttachmentObjects.Add(SenderStyleClone(OtherOwned));
                    ad.AttachmentObjectStates.Add("");
                }
            }
            return ad;
        }

        static SceneObjectGroup SenderStyleClone(SceneObjectGroup sog)
        {
            SceneObjectGroup clone = (SceneObjectGroup)sog.CloneForNewScene();
            clone.RootPart.GroupPosition = sog.RootPart.AttachedPos;
            clone.IsAttachment = false;
            return clone;
        }

        static void WriteAttachOffset(SceneObjectGroup group)
        {
            group.RootPart.AttachedPos = CrossingAttachOffset;
            group.RootPart.GroupPosition = CrossingAttachOffset;
        }
    }

    static string RenderCrossing(string revision)
    {
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        // The landing path reaches SceneGraph code that can defer work to the
        // thread pool; the pin's own crossing tests force everything onto one
        // thread for the same reason (SceneObjectCrossingTests 46-58), and the
        // round restores the default afterwards so no other round sees it.
        OpenSim.Framework.FireAndForgetMethod previous = OpenSim.Framework.Util.FireAndForgetMethod;
        OpenSim.Framework.Util.FireAndForgetMethod = OpenSim.Framework.FireAndForgetMethod.RegressionTest;
        try
        {
            var text = new StringBuilder();
            text.Append("pin ").Append(revision).Append('\n');
            text.Append("openmetaverse ").Append(OpenMetaverseVersion()).Append('\n');
            text.Append("env culture=").Append(CultureInfo.CurrentCulture.Name).Append('\n');
            text.Append("source Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs (CopyAttachments sender 315-345, CopyAttachments receiver 347-397, DeleteAttachmentsFromScene 576-593, AttachObject 594-601, AttachToAgent 1122-1181)\n");
            text.Append("source Source/OpenSim.Framework/ChildAgentDataUpdate.cs (AgentData 327, AttachmentObjects and AttachmentObjectStates 412-413, Pack 437 attachment leg 574-598, Unpack 619 attachment leg 892-908), EntityTransferContext.cs (32)\n");
            text.Append("source Source/OpenSim.Region.Framework/Scenes/Scene.cs (IncomingAttechments 3217-3230, AddSceneObject 3240+, DeserializeObject 6144, EntityTransferModule property 777, SetModuleInterfaces 1704), ScenePresence.cs (CopyTo 5204 sender call 5269, CopyFrom receiver call 5363, GotAttachmentsData 88, InTransitScriptStates 496), SceneObjectGroup.cs (HasGroupChanged 232, IsAttachment 319, IsTemporary 524-527, CloneForNewScene 6816, Copy 3398), SceneObjectGroup.Inventory.cs (GetStateSnapshot 486-527, SetState 529-604), SceneObjectPartInventory.cs (AddInventoryItem 1032-1107, GetScriptStates 1943-1985)\n");
            text.Append("source Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs (Name 332-335, Initialise 337-349, AddRegion 465+, RegionLoaded 568-574, HandleIncomingAttachments 3147-3172)\n");
            text.Append("sender the pin's own methods run over two real test scenes on the detach round's stack: CopyAttachments in both directions over a default AgentData — the data ScenePresence.CopyTo (5204) fills and calls it over at 5269 — and the whole landing chain IncomingAttechments, HandleIncomingAttachments, AddSceneObject and AttachObject, with DeleteAttachmentsFromScene ahead of them\n");
            text.Append("harness the source rig wears the dress with AttachObject (594-601) — silent, addToInventory, appended — and the destination rig carries the pin's own EntityTransferModule under its config key, because IncomingAttechments does not null-check Scene.EntityTransferModule and the property is only assigned from SetModuleInterfaces\n");
            text.Append("harness a stand-in IScriptModule is registered on the source scene the way the pin's own ForeignObjectExperienceLinkTests register stand-ins (RegisterModuleInterface, SceneBase.cs 407), so GetStateSnapshot sees a state and the wire's `state` key carries one; the destination holds no engine, so SetState's no-engine return (540-556) is what the recording witnesses and `dest-engines` measures it\n");
            text.Append("harness the wear writes the point chain's resolved offset into AttachedPos and GroupPosition (1147-1148), zero in every case on this stack; the harness writes a fixture offset into both fields of every group that crosses, and HasGroupChanged the scripted group's true and the plain group's false, so the wire's `modified` and `group-position` are fixture values\n");
            text.Append("harness the two owner-filter cases fabricate their batch the way ForeignObjectExperienceLinkTests 283-293 does — the sender only ever copies the wearer's own dress — with the sender's own three clone writes (327-331), and still run it through Pack, JSON and Unpack so every receiver case consumes wire bytes\n");
            text.Append("harness the undecodable case corrupts the first entry's `sog` in the parsed wire and lets Unpack meet it: the pin throws the whole batch at its caller where a port refuses that one object alone, and the case records the exception's type\n");
            text.Append("harness no local id is a fixture value (Scene.cs 870 seeds the counter from Random.Shared): the parent a landing writes is recorded by role (zero|own|other) and the FromItemID the copy path stamps by presence (set|zero) plus whether the landed group carries the one Unpack restored\n");
            text.Append("harness no absolute time, no UUID.Random and no dictionary order reaches the file: the pack key lists are the pin's own write order, the wire key lists sorted ordinal, floats invariant R, the uuids the fixed tails 0x10 0x18 0x30 0x40 0x50 and the script state the fixture's\n");
            CrossingRig rig = new();
            foreach (CrossingCase c in CrossingCases())
                text.Append(c.Side == "sender" ? RenderSenderCase(rig, c) : RenderReceiverCase(rig, c));
            return text.ToString();
        }
        finally
        {
            OpenSim.Framework.Util.FireAndForgetMethod = previous;
        }
    }

    static string RenderSenderCase(CrossingRig rig, CrossingCase c)
    {
        var text = new StringBuilder();
        text.Append("case ").Append(c.Id).Append('\n');
        if (c.Id == "sender-two-worn")
            rig.WearTheDress();
        text.Append("worn ").Append(rig.Source.Wearer.GetAttachmentsCount()).Append('\n');
        var ad = new OpenSim.Framework.AgentData();
        rig.Source.Module.CopyAttachments(rig.Source.Wearer, ad);
        text.Append("objects ")
            .Append(ad.AttachmentObjects is null ? "null" : ad.AttachmentObjects.Count.ToString(CultureInfo.InvariantCulture))
            .Append('\n');
        if (ad.AttachmentObjects is not null)
        {
            for (int index = 0; index < ad.AttachmentObjects.Count; index++)
            {
                SceneObjectGroup clone = (SceneObjectGroup)ad.AttachmentObjects[index];
                string state = ad.AttachmentObjectStates[index];
                text.Append("object ").Append(index).Append(" uuid ").Append(clone.UUID)
                    .Append(" owner ").Append(clone.OwnerID.Equals(DetachOtherAgent) ? "other" : "wearer")
                    .Append(" is-attachment ").Append(clone.IsAttachment)
                    .Append(" group-position ").Append(Vector(clone.RootPart.GroupPosition))
                    .Append(" from-item ").Append(clone.FromItemID.IsZero() ? "zero" : "set")
                    .Append(" state ").Append(StateShape(state))
                    .Append(" state-length ").Append(state.Length)
                    .Append('\n');
            }
            text.Append("originals-intact ")
                .Append(rig.Scripted.IsAttachment && rig.Plain.IsAttachment)
                .Append('\n');
            text.Append("in-transit ").Append(rig.Source.Wearer.InTransitScriptStates.Count).Append('\n');
        }
        OSDMap packed = ad.Pack(new OpenSim.Framework.EntityTransferContext());
        text.Append("pack-keys ").Append(string.Join(" ", packed.Keys)).Append('\n');
        text.Append("pack-attach-objects ")
            .Append(packed.TryGetValue("attach_objects", out OSD slot) && slot is OSDArray array
                ? ((OSDArray)array).Count.ToString(CultureInfo.InvariantCulture)
                : "absent")
            .Append('\n');
        if (packed.TryGetValue("attach_objects", out OSD entriesSlot) && entriesSlot is OSDArray entries)
        {
            for (int index = 0; index < entries.Count; index++)
            {
                OSDMap entry = (OSDMap)entries[index];
                SceneObjectGroup clone = (SceneObjectGroup)ad.AttachmentObjects[index];
                string sog = entry["sog"].AsString();
                string extra = entry["extra"].AsString();
                string carried = FromItemIn(extra);
                text.Append("pack entry ").Append(index).Append(" uuid ").Append(clone.UUID)
                    .Append(" keys ").Append(string.Join(" ", entry.Keys))
                    .Append(" modified ").Append(entry["modified"].AsBoolean())
                    .Append(" state ").Append(StateShape(entry["state"].AsString()))
                    .Append(" state-length ").Append(entry["state"].AsString().Length)
                    .Append(" sog-length ").Append(sog.Length)
                    .Append(" sog-marks-uuid ").Append(sog.Contains(clone.UUID.ToString(), StringComparison.Ordinal))
                    .Append(" extra-from-item ").Append(carried.Length == 0 ? "zero" : "set")
                    .Append(" extra-matches-from-item ").Append(carried.Equals(clone.FromItemID.ToString(), StringComparison.Ordinal))
                    .Append('\n');
            }
        }
        string wire = OSDParser.SerializeJsonString(packed);
        OSDMap parsed = (OSDMap)OSDParser.DeserializeJson(wire);
        text.Append("wire-keys ").Append(SortedKeys(parsed)).Append('\n');
        if (parsed.TryGetValue("attach_objects", out OSD wireSlot) && wireSlot is OSDArray wireEntries)
        {
            for (int index = 0; index < wireEntries.Count; index++)
            {
                OSDMap entry = (OSDMap)wireEntries[index];
                text.Append("wire entry ").Append(index).Append(" keys ").Append(SortedKeys(entry))
                    .Append(" modified ").Append(entry.ContainsKey("modified") ? "true" : "absent")
                    .Append(" state ").Append(entry.ContainsKey("state") ? "present" : "absent")
                    .Append('\n');
            }
        }
        text.Append("wire-bytes ").Append(wire.Length).Append('\n');
        if (c.Id == "sender-two-worn")
            rig.Wire = wire;
        return text.ToString();
    }

    static string RenderReceiverCase(CrossingRig rig, CrossingCase c)
    {
        var text = new StringBuilder();
        text.Append("case ").Append(c.Id).Append('\n');
        bool hand = c.Id is "receiver-other-owner" or "receiver-all-refused";
        rig.NewDest(c.Id, c.Id == "receiver-replaces");
        DetachRig dest = rig.Dest;
        Scene scene = dest.Scene;

        text.Append("dest-worn ").Append(dest.Wearer.GetAttachmentsCount()).Append('\n');
        text.Append("dest-engines ").Append(scene.RequestModuleInterfaces<IScriptModule>().Length).Append('\n');
        if (rig.OldOnDest is not null)
            text.Append("old-group ").Append(rig.OldOnDest.UUID).Append('\n');

        OSDMap map;
        if (hand)
        {
            OpenSim.Framework.AgentData built = rig.HandBuilt(c.Id);
            map = (OSDMap)OSDParser.DeserializeJson(
                OSDParser.SerializeJsonString(built.Pack(new OpenSim.Framework.EntityTransferContext())));
        }
        else
            map = (OSDMap)OSDParser.DeserializeJson(rig.Wire);
        if (c.Id == "receiver-undecodable")
        {
            // The first entry's sog becomes garbage XML: the pin's Unpack reads
            // it through Scene.DeserializeObject (6144) with no guard and throws
            // the whole batch at its caller.
            OSDArray entries = (OSDArray)map["attach_objects"];
            ((OSDMap)entries[0])["sog"] = OSD.FromString("<SceneObjectGroup><broken");
        }

        var ad = new OpenSim.Framework.AgentData();
        string threw = "";
        try
        {
            ad.Unpack(map, scene, new OpenSim.Framework.EntityTransferContext());
        }
        catch (Exception exception)
        {
            threw = exception.GetType().Name;
        }
        text.Append(threw.Length == 0 ? "unpack ok" : "unpack threw " + threw).Append('\n');

        // What Unpack restored, read before CopyAttachments nulls the lists
        // (392-393): the uuid each entry deserialized to and the FromItemID its
        // `extra` carried back.
        var unpackedFromItems = new Dictionary<UUID, UUID>();
        if (threw.Length == 0 && ad.AttachmentObjects is not null)
        {
            for (int index = 0; index < ad.AttachmentObjects.Count; index++)
            {
                SceneObjectGroup group = (SceneObjectGroup)ad.AttachmentObjects[index];
                unpackedFromItems[group.UUID] = group.FromItemID;
                text.Append("unpacked ").Append(index).Append(" uuid ").Append(group.UUID)
                    .Append(" from-item ").Append(group.FromItemID.IsZero() ? "zero" : "set")
                    .Append('\n');
            }
        }

        // The delete-first leg's own sends, cleared so the count is the call's
        // and not the fixture's — the detach round's Run clears the same logs.
        dest.Sends.Entries.Clear();
        dest.Deletes.Entries.Clear();
        dest.Module.CopyAttachments(ad, dest.Wearer);

        if (rig.OldOnDest is not null)
            text.Append("old-removed ").Append(scene.GetSceneObjectGroup(rig.OldOnDest.UUID) is null).Append('\n');
        text.Append("sends ").Append(dest.Sends.Entries.Count).Append('\n');
        for (int index = 0; index < dest.Sends.Entries.Count; index++)
            text.Append("send ").Append(index).Append(' ').Append(dest.Sends.Entries[index].Kind).Append('\n');
        text.Append("delete-inventory ").Append(dest.Deletes.Entries.Count).Append('\n');
        text.Append("save-queue ").Append(dest.SaveQueue.ContainsKey(DetachAgent) ? "present" : "absent").Append('\n');
        text.Append("incoming-count ").Append(rig.Incoming.Count).Append('\n');
        for (int index = 0; index < rig.Incoming.Count; index++)
            text.Append("incoming ").Append(index).Append(' ').Append(rig.Incoming[index]).Append('\n');
        text.Append("got-attachments-data ").Append(dest.Wearer.GotAttachmentsData).Append('\n');
        text.Append("attachment-count ").Append(dest.Wearer.GetAttachmentsCount()).Append('\n');

        // One landed line per group the case's own batch carries, in batch
        // order: the two wire cases and the undecodable case read the sender's
        // two clones — the undecodable one's are the failed hop's, where
        // neither may land and nothing may double — the mixed filter case the
        // scripted clone and the other-owner clone, and the all-refused case
        // the other-owner clone alone.
        int landed = 0;
        if (c.Id is "receiver-clean" or "receiver-replaces" or "receiver-undecodable")
        {
            AppendLanded(text, landed++, dest, rig.Scripted, "wearer", unpackedFromItems);
            AppendLanded(text, landed++, dest, rig.Plain, "wearer", unpackedFromItems);
        }
        else if (c.Id == "receiver-other-owner")
        {
            AppendLanded(text, landed++, dest, rig.Scripted, "wearer", unpackedFromItems);
            AppendLanded(text, landed++, dest, rig.OtherOwned, "other", unpackedFromItems);
        }
        else
        {
            AppendLanded(text, landed++, dest, rig.OtherOwned, "other", unpackedFromItems);
        }
        return text.ToString();
    }

    /// <summary>
    /// One fixture group's landing on the destination: whether the scene holds
    /// it under its uuid at all, and — when it does — what the landing chain
    /// left on it. The parent is by role and the FromItemID by presence for the
    /// reason the attach round gives: the local id comes off a counter Scene.cs
    /// 870 seeds from Random.Shared, and the item id is the copy path's random
    /// one; `from-item-matches-unpacked` is the witness that the uuid the
    /// `extra` restored survived the landing.
    /// </summary>
    static void AppendLanded(
        StringBuilder text, int index, DetachRig dest, SceneObjectGroup source,
        string ownerRole, Dictionary<UUID, UUID> unpackedFromItems)
    {
        SceneObjectGroup landed = dest.Scene.GetSceneObjectGroup(source.UUID);
        text.Append("landed ").Append(index).Append(" uuid ").Append(source.UUID)
            .Append(" owner ").Append(ownerRole)
            .Append(" present ").Append(landed is not null)
            .Append('\n');
        if (landed is null)
            return;
        string parentRole =
            landed.RootPart.ParentID == 0 ? "zero"
            : landed.RootPart.ParentID == dest.Wearer.LocalId ? "own"
            : "other";
        bool matches = unpackedFromItems.TryGetValue(source.UUID, out UUID carried)
            && carried.Equals(landed.FromItemID);
        text.Append("landed-detail ").Append(index)
            .Append(" is-attachment ").Append(landed.IsAttachment)
            .Append(" point ").Append(landed.RootPart.Shape.LastAttachPoint)
            .Append(" attached-pos ").Append(Vector(landed.RootPart.AttachedPos))
            .Append(" group-position ").Append(Vector(landed.RootPart.GroupPosition))
            .Append(" parent ").Append(parentRole)
            .Append(" temp ").Append(landed.IsTemporary)
            .Append(" from-item ").Append(landed.FromItemID.IsZero() ? "zero" : "set")
            .Append(" from-item-matches-unpacked ").Append(matches)
            .Append('\n');
    }

    static string StateShape(string state) =>
        state.Length == 0
            ? "empty"
            : state.StartsWith("<ScriptData>", StringComparison.Ordinal) ? "script-data" : "other";

    static string SortedKeys(OSDMap map)
    {
        var keys = new List<string>(map.Keys);
        keys.Sort(StringComparer.Ordinal);
        return string.Join(" ", keys);
    }

    /// <summary>
    /// The item id an entry's `extra` carries, or "" — the pin's
    /// `ExtraToXmlString` (SceneObjectGroup.cs 6828) writes exactly this shape.
    /// </summary>
    static string FromItemIn(string extra)
    {
        const string open = "<ExtraFromItemID>";
        int start = extra.IndexOf(open, StringComparison.Ordinal);
        if (start < 0)
            return "";
        start += open.Length;
        int end = extra.IndexOf("</ExtraFromItemID>", start, StringComparison.Ordinal);
        return end < 0 ? "" : extra.Substring(start, end - start);
    }

    // --- the shared helpers --------------------------------------------------

    static string NiniVersion()
    {
        AssemblyName name = typeof(IConfigSource).Assembly.GetName();
        return name.Version?.ToString() ?? "0.0.0.0";
    }

    static string OpenMetaverseVersion()
    {
        AssemblyName name = typeof(UUID).Assembly.GetName();
        return name.Version?.ToString() ?? "0.0.0.0";
    }

    static string ShippedResource(string fileName)
    {
        Assembly assembly = Assembly.GetExecutingAssembly();
        string name = Array.Find(
            assembly.GetManifestResourceNames(),
            candidate => candidate.EndsWith(fileName, StringComparison.Ordinal));
        if (name == null)
            return null;
        using Stream stream = assembly.GetManifestResourceStream(name);
        using var reader = new StreamReader(stream, Encoding.UTF8);
        return reader.ReadToEnd();
    }

    static string ExtractSection(string ini, string name)
    {
        string[] lines = ini.Replace("\r\n", "\n").Split('\n');
        var section = new StringBuilder();
        bool inside = false;
        foreach (string line in lines)
        {
            string trimmed = line.TrimStart();
            if (!inside)
            {
                if (trimmed.StartsWith("[" + name + "]", StringComparison.Ordinal))
                    inside = true;
                else
                    continue;
            }
            else if (trimmed.StartsWith("[", StringComparison.Ordinal))
            {
                break;
            }
            section.Append(line).Append('\n');
        }
        return section.ToString();
    }

    public static string Escape(string text)
    {
        if (text == null)
            return "";
        var builder = new StringBuilder(text.Length);
        foreach (char ch in text)
        {
            switch (ch)
            {
                case '\\': builder.Append("\\\\"); break;
                case '\n': builder.Append("\\n"); break;
                case '\r': builder.Append("\\r"); break;
                case '\t': builder.Append("\\t"); break;
                default: builder.Append(ch); break;
            }
        }
        return builder.ToString();
    }
}