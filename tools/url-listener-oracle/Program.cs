// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The URL listener oracle's command line (P4.33e, Q925): record the fixture, or
// check that a fresh recording of the pin's listener is the fixture byte for
// byte. Both actions start the listener; verification is a recording compared
// with what was recorded before, not a reading of a stored answer.

using System.Text;

namespace Ferroan.UrlListenerOracle;

internal static class Program
{
    /// <summary>The one file the recording lives in.</summary>
    private const string FixtureFile = "answers.txt";

    private static int Main(string[] args)
    {
        string action = null;
        string directory = null;
        string revision = null;
        int httpPort = 0;
        int httpsPort = 0;

        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--revision":
                    if (!Take(args, ref i, out revision, "--revision"))
                        return 2;
                    break;
                case "--port":
                    if (!TakeNumber(args, ref i, ref httpPort, "--port"))
                        return 2;
                    break;
                case "--secure-port":
                    if (!TakeNumber(args, ref i, ref httpsPort, "--secure-port"))
                        return 2;
                    break;
                default:
                    if (action is null)
                        action = args[i];
                    else if (directory is null)
                        directory = args[i];
                    else
                    {
                        Fail("unexpected argument " + args[i]);
                        return 2;
                    }

                    break;
            }
        }

        if (action is not ("generate" or "verify"))
        {
            Fail("the action must be generate or verify, not " + (action ?? "nothing"));
            return 2;
        }

        if (directory is null || revision is null)
        {
            Fail("a fixture directory and --revision are needed");
            return 2;
        }

        if (httpPort <= 0 || httpsPort <= 0)
        {
            Fail("--port and --secure-port are both needed: the recording covers the pin's plain and TLS listeners");
            return 2;
        }

        // The pin's answers format the region's position and rotation through
        // string.Format, and its Date header through the current culture, so a
        // recording taken under another one is a recording of something else.
        Environment.SetEnvironmentVariable("TZ", "Europe/Berlin");
        var culture = new CultureInfo("en-US", false);
        CultureInfo.DefaultThreadCurrentCulture = culture;
        CultureInfo.CurrentCulture = culture;

        // SceneHelpers loads the simulator service assemblies relative to the working directory.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        try
        {
            using var recorder = new Recorder(httpPort, httpsPort);
            string text = new Tokens(httpPort, httpsPort).Apply(recorder.Fixture(revision));
            byte[] recorded = Encoding.UTF8.GetBytes(text);
            string path = Path.Combine(directory, FixtureFile);

            if (action == "generate")
            {
                Directory.CreateDirectory(directory);
                File.WriteAllBytes(path, recorded);
                Console.WriteLine(
                    "url listener oracle: wrote " + path + " — " + recorded.Length
                    + " bytes, " + CountCases(text) + " cases");
                return 0;
            }

            return Verify(path, recorded, revision);
        }
        catch (Exception e)
        {
            Fail(e.ToString());
            return 1;
        }
    }

    /// <summary>
    /// Compare a fresh recording with the fixture, byte for byte. The comparison
    /// is on bytes and not on text: a one-byte change anywhere — an answer, a
    /// header, a token, a comment — is a change the run must refuse, and a text
    /// comparison would let a change that decodes the same way through.
    /// </summary>
    private static int Verify(string path, byte[] recorded, string revision)
    {
        if (!File.Exists(path))
        {
            Fail(path + " is missing; run cargo xtask url-listener generate");
            return 1;
        }

        byte[] fixture = File.ReadAllBytes(path);
        if (fixture.AsSpan().SequenceEqual(recorded))
        {
            Console.WriteLine(
                "url listener oracle: " + path + " matches a fresh recording — "
                + recorded.Length + " bytes, " + CountCases(Encoding.UTF8.GetString(recorded)) + " cases");
            return 0;
        }

        // A fixture recorded at another revision is a different question, and
        // saying so beats reporting a wall of differences that are all the pin.
        string pin = RecordedPin(path);
        if (pin is not null && pin != revision)
        {
            Fail(path + " was recorded at " + pin + " and this run is at " + revision);
            return 1;
        }

        string[] have = Encoding.UTF8.GetString(fixture).Split('\n');
        string[] want = Encoding.UTF8.GetString(recorded).Split('\n');
        Console.Error.WriteLine("url listener oracle: " + path + " is not what the pin answers now");
        for (int i = 0; i < Math.Max(have.Length, want.Length); i++)
        {
            string left = i < have.Length ? have[i] : "<no such line>";
            string right = i < want.Length ? want[i] : "<no such line>";
            if (left == right)
                continue;

            Console.Error.WriteLine(Difference(i + 1, left, right));
            break;
        }

        return 1;
    }

    /// <summary>The revision the fixture says it was recorded at, or null if it says none.</summary>
    private static string RecordedPin(string path)
    {
        foreach (string line in File.ReadAllLines(path))
        {
            if (!line.StartsWith("env ", StringComparison.Ordinal) || !line.Contains("pin=", StringComparison.Ordinal))
                continue;

            int from = line.IndexOf("pin=", StringComparison.Ordinal) + "pin=".Length;
            int to = line.IndexOf(' ', from);
            return to < 0 ? line[from..] : line[from..to];
        }

        return null;
    }

    private static int CountCases(string text)
    {
        int cases = 0;
        foreach (string line in text.Split('\n'))
            if (line.StartsWith("case ", StringComparison.Ordinal))
                cases++;

        return cases;
    }

    /// <summary>
    /// The one line that differs, with a window of both sides around the character
    /// they part at. The window is centred on the difference and not cut at a fixed
    /// width from the start of the line, because the longest recorded answer is 625
    /// characters and the difference a one-byte change makes is usually past any
    /// fixed cut. Measured, not reasoned: with the cut at 400 characters, one byte
    /// changed at offset 607 of a 629-character line made `verify` refuse the
    /// recording and print **no** difference at all, the two lines it compared both
    /// being the first 400 characters and both of those equal, so the run said the
    /// fixture was wrong and said nothing about how. A refusal that names nothing
    /// is not a diagnosis, and the mutation this was found by is in
    /// `docs/found/Q925.md`.
    /// </summary>
    private static string Difference(int number, string fixtureLine, string recordedLine)
    {
        int shared = 0;
        while (shared < fixtureLine.Length && shared < recordedLine.Length
               && fixtureLine[shared] == recordedLine[shared])
        {
            shared++;
        }

        const int Window = 60;
        int from = Math.Max(0, shared - Window);
        string Cut(string line) =>
            line.Length <= from
                ? "<the line ends before character " + shared + ">"
                : (from > 0 ? "…" : string.Empty)
                  + line[from..Math.Min(line.Length, from + Window * 2)]
                  + (from + Window * 2 < line.Length ? "…" : string.Empty);

        return "  line " + number + " of the fixture differs at character " + shared
             + "; it is " + fixtureLine.Length + " characters and the fresh line is "
             + recordedLine.Length
             + "\n    fixture: " + Cut(fixtureLine)
             + "\n    recorded now: " + Cut(recordedLine);
    }

    private static bool Take(string[] args, ref int i, out string value, string name)
    {
        if (i + 1 >= args.Length)
        {
            Fail(name + " needs a value");
            value = null;
            return false;
        }

        value = args[++i];
        return true;
    }

    private static bool TakeNumber(string[] args, ref int i, ref int value, string name)
    {
        if (i + 1 >= args.Length)
        {
            Fail(name + " needs a value");
            return false;
        }

        string next = args[++i];
        if (!int.TryParse(next, NumberStyles.Integer, CultureInfo.InvariantCulture, out int parsed) || parsed <= 0)
        {
            Fail(name + " is not a port number: " + next);
            return false;
        }

        value = parsed;
        return true;
    }

    private static void Fail(string message) => Console.Error.WriteLine("url listener oracle: " + message);
}