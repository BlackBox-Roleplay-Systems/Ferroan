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
// It writes fixtures/attachments/. Ordinary `cargo xtask check` does not run
// it. See README.md.

using System.Globalization;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework.Console;

static class AttachmentsOracle
{
    const string ConfigFile = "config.txt";
    const string ConfigDigestFile = "config-digest.txt";
    const string ReportFile = "report.txt";
    const string ReportDigestFile = "report-digest.txt";
    const string CommandsFile = "commands.txt";
    const string CommandsDigestFile = "commands-digest.txt";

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
        Publish(scratch, directory);
        Directory.Delete(scratch, true);
        Console.WriteLine(
            "generate: " + ConfigVariants.Length + " config variants, "
            + ReportCases().Count + " report cases and "
            + CommandCases().Count + " command cases over the pinned stack");
    }

    static void Verify(string directory, string revision)
    {
        Compare(directory, ConfigFile, ConfigDigestFile, RenderConfig(revision));
        Compare(directory, ReportFile, ReportDigestFile, RenderReport(revision));
        Compare(directory, CommandsFile, CommandsDigestFile, RenderCommands(revision));
        Console.WriteLine(
            "verify: " + ConfigVariants.Length + " config variants, "
            + ReportCases().Count + " report cases and "
            + CommandCases().Count + " command cases match the pin");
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
    static string RefusalLiteral(string signature, string callPattern, int expected)
    {
        List<string> texts = LiteralsAfter(signature, callPattern, expected);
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
    /// both fail the same way on a pin move.
    static List<string> LiteralsAfter(string signature, string callPattern, int expected)
    {
        string source = ModuleSource();
        (int start, int window) = MethodWindow(signature);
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
    /// both fail the same way on a pin move.
    static (int Start, int Window) MethodWindow(string signature)
    {
        string source = ModuleSource();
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