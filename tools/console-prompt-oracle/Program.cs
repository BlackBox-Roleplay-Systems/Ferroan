// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The console's confirm-prompt channel, recorded from the pinned C# console (Q804).
//
// The pin's remote console can put a question to the connected session and block
// until the next `POST /SessionCommand/` answers it: `RemoteConsole.cs` 141-142
// overrides `CanPrompt => true`, `ConsoleBase.Prompt(p, def)` 142-151 calls
// `ReadLine("{p} [{def}]: ", false, true)`, and `RemoteConsole.ReadLine` 260-334
// outputs that line with `isPrompt` set and then blocks on `m_DataEvent.WaitOne()`
// (281) until another `POST /SessionCommand/` feeds `m_InputData` and sets the
// event (552-557). `LandManagementModule.HandleClearCommand` 2718-2735 closes on
// one; the command itself is Q703's and is not here.
//
// What this records is the channel's wire form, from the pin's own code: the
// question line as the session reads it through the poll handler, the answer that
// reaches the handler, the default an empty answer takes, and what an ordinary
// command does while a question is open. The console runs the way the region
// server runs it — `RegionConsoleRunnerService.cs` 74-88 puts the blocking
// `while (true) MainConsole.Instance.Prompt()` loop on a thread-pool thread — and
// the test command is the caller, registered the way
// `LandManagementModule.RegisterCommands` 2698-2716 registers `land clear`.
//
// `Program.cs`, `Driver.cs`, `Scenarios.cs`, `RecordingConsole.cs` and
// `CaptureHttpServer.cs` are new Ferroan code; none of the pin's C# files is
// copied into this repository. The pin is compiled from
// `$(FerroanRef)/OpenSim-Tranquillity` at the revision `docs/REFERENCES.md` pins.

using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Ferroan.ConsolePromptOracle;

return ConsolePromptProgram.Run(args);

static class ConsolePromptProgram
{
    public const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    public static int Run(string[] args)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
        if (args.Length != 4
            || (args[0] != "generate" && args[0] != "verify")
            || args[2] != "--revision")
        {
            Console.Error.WriteLine(
                "usage: ConsolePromptOracle generate|verify <directory> --revision <sha>");
            return 2;
        }
        string action = args[0];
        string directory = Path.GetFullPath(args[1]);
        string revision = args[3];
        if (revision != Pin)
        {
            Console.Error.WriteLine($"revision {revision} is not {Pin}");
            return 2;
        }
        // `cargo xtask` runs with the repository root as the working directory and
        // the oracle's assemblies are beside the executable, as in llraw and
        // terrain-formats. The fixture path is already absolute.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        try
        {
            Fixture fixture = new() { Revision = Pin, Cases = Scenarios.Build() };
            foreach (FixtureCase testCase in fixture.Cases)
            {
                // One console and one loop thread per case: `MainConsole.Instance`
                // is the pin's static the handlers read, so two live consoles would
                // answer to whichever was registered last.
                using Driver driver = new();
                testCase.Drive(driver, testCase);
                testCase.Posts = driver.Posts;
            }
            // The trailing newline is what the other recorded fixtures carry, so
            // `digest.txt` covers the file as it sits in the tree and not as the
            // serializer alone writes it.
            string text = JsonSerializer.Serialize(fixture, JsonOptions) + "\n";
            byte[] bytes = new UTF8Encoding(false).GetBytes(text);
            string digest = Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
            string casesPath = Path.Combine(directory, "observations.json");
            string digestPath = Path.Combine(directory, "digest.txt");
            if (action == "verify")
            {
                if (!File.Exists(casesPath) || !File.Exists(digestPath))
                {
                    Console.Error.WriteLine($"console-prompt fixture is missing under {directory}");
                    return 1;
                }
                byte[] stored = File.ReadAllBytes(casesPath);
                string storedDigest = File.ReadAllText(digestPath).Trim();
                if (!stored.AsSpan().SequenceEqual(bytes) || storedDigest != digest)
                {
                    Console.Error.WriteLine($"console-prompt fixture differs: {digest}");
                    return 1;
                }
            }
            else
            {
                Directory.CreateDirectory(directory);
                File.WriteAllBytes(casesPath, bytes);
                File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
            }
            Console.Out.WriteLine(
                $"console-prompt: {fixture.Cases.Count} cases recorded from the pin's console at {Pin}");
            return 0;
        }
        catch (Exception exception)
        {
            Console.Error.WriteLine(exception);
            return 1;
        }
    }

    static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
    };
}
