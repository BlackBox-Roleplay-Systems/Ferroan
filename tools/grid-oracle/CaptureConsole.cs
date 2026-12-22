// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The capturing console the grid service registers its commands on. The pin's
// `GridService` constructor registers six commands when
// `MainConsole.Instance != null` (`GridService.cs` 92–135), and the remote
// console reaches their handlers through `CommandConsole.Resolve`, which calls
// `fn(ci.module, result)` with no try/catch (`CommandConsole.cs` 489–493) and
// lets a handler's exception escape (`RemoteConsole.cs` does not catch either).
// This console records every `Output` call and every registration, and invokes
// the registered delegates the way `Resolve` does for an exactly-spelled
// command: the same array, the same module, the same escape-to-the-caller
// failure shape, which the step recorder catches and names.

#nullable enable

using System.Xml;
using Nini.Config;
using OpenSim.Framework;

/// One registration the service made: the words, the help text and the
/// delegate, in registration order.
sealed record CaptureCommand(
    string Module,
    bool Shared,
    string Command,
    string Help,
    string LongHelp,
    string DescriptiveHelp,
    CommandDelegate Handler);

/// The console the grid service registers onto, in the shape `MockConsole`
/// gives the unit tests and the capture shape the fixture records: every
/// `Output` call as one formatted string, in call order.
sealed class CaptureConsole : ICommandConsole
{
    /// Every `Output` call since the run started, formatted as
    /// `string.Format` would format it (the culture is invariant for the run).
    public List<string> Outputs { get; } = new();

    public event OnOutputDelegate? OnOutput;

    public string DefaultPrompt { get; set; } = "";

    readonly CaptureCommands m_commands = new();

    /// The store as the interface names it.
    public ICommands Commands => m_commands;

    /// The registrations, for `Invoke`.
    public List<CaptureCommand> Registrations => m_commands.Registrations;

    public void Output(string format)
    {
        Outputs.Add(format);
        OnOutput?.Invoke(format);
    }

    public void Output(string format, params object[] components)
    {
        string text = components.Length == 0 ? format : string.Format(format, components);
        Outputs.Add(text);
        OnOutput?.Invoke(text);
    }

    /// Invoke the registration whose command words spell the head of `cmd`,
    /// exactly as `CommandConsole.Resolve` invokes it for an exactly-spelled
    /// command: the whole array and the registration's module. A `cmd` no
    /// registration spells is an oracle bug and throws here.
    public void Invoke(string[] cmd)
    {
        foreach (CaptureCommand registered in Registrations)
        {
            string[] words = registered.Command.Split(' ');
            if (words.Length > cmd.Length)
                continue;
            bool matches = true;
            for (var i = 0; i < words.Length; i++)
            {
                if (!string.Equals(words[i], cmd[i], StringComparison.Ordinal))
                {
                    matches = false;
                    break;
                }
            }
            if (!matches)
                continue;
            // Resolve passes the array with every matched word replaced by the
            // tree's own spelling; an exactly-spelled command normalises to
            // itself, so the array goes as it came.
            registered.Handler(registered.Module, cmd);
            return;
        }
        throw new InvalidOperationException("no registered command spells " + string.Join(' ', cmd));
    }

    public void Prompt() { }

    public void RunCommand(string cmd) { }

    public string ReadLine(string p, bool isCommand, bool e) => "";

    public void WriteLine(string s) { }

    public IScene ConsoleScene { get; set; } = null!;

    public string Prompt(string p) => "";

    public string Prompt(string p, string def) => "";

    public string Prompt(string p, List<char> excludedCharacters) => "";

    public string Prompt(string p, string def, List<char> excludedCharacters, bool echo) => "";

    public string Prompt(string prompt, string defaultresponse, List<string> options) => "";

    public string PasswdPrompt(string p) => "";

    public void ReadConfig(IConfigSource configSource) { }

    public void SetCntrCHandler(OnCntrCCelegate handler) { }
}

/// The command store: records what the service registers and does nothing else.
/// The pin's `CommandConsole` keeps a help tree and resolves through it; the
/// fixture drives the delegates directly (see `CaptureConsole.Invoke`), so the
/// tree, the help text assembly and the tab-completion answers are not part of
/// this recording.
sealed class CaptureCommands : ICommands
{
    /// Every registration, in registration order.
    public List<CaptureCommand> Registrations { get; } = new();

    public void FromXml(XmlElement root, CommandDelegate fn) { }

    public List<string> GetHelp(string[] cmd) => new();

    public void AddCommand(string module, bool shared, string command, string help, string longhelp, CommandDelegate fn)
        => AddCommand(module, shared, command, help, longhelp, string.Empty, fn);

    public void AddCommand(string module, bool shared, string command, string help, string longhelp,
        string descriptivehelp, CommandDelegate fn)
        => Registrations.Add(new CaptureCommand(module, shared, command, help, longhelp, descriptivehelp, fn));

    public string[] FindNextOption(string[] cmd, bool term) => Array.Empty<string>();

    public bool HasCommand(string cmd) => false;

    public string[] Resolve(string[] cmd) => Array.Empty<string>();

    public XmlElement GetXml(XmlDocument doc) => doc.CreateElement("Commands");
}