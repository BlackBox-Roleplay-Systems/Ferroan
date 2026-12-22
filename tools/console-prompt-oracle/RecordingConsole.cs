// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned console with its protected state readable (Q804).
//
// Every method here is the pin's: `RemoteConsole` and `ConsoleBase` are
// compiled from `$(FerroanRef)/OpenSim-Tranquillity` at the revision
// `docs/REFERENCES.md` pins, and this class adds only accessors, so the oracle
// can read the state the wire forms are produced from. Nothing is reimplemented.

using System.Collections.Generic;
using OpenSim.Framework.Console;

namespace Ferroan.ConsolePromptOracle;

/// One scrollback entry as the session reads it: the `<Line>` element
/// `GetEvents` (`RemoteConsole.cs` 683-712) writes, with its `Number` attribute
/// and its text node.
sealed record LineRecord(
    long Number,
    string Level,
    bool Prompt,
    bool Command,
    bool Input,
    string Text);

sealed class RecordingConsole : RemoteConsole
{
    public RecordingConsole(string defaultPrompt)
        : base(defaultPrompt)
    {
    }

    /// The two `[Network]` keys `ReadConfig` (156-177) copies into the protected
    /// fields, assigned directly: `ReadConfig` only reads them, and the
    /// comparison `HandleHttpStartSession` (399-409) makes is the pin's either
    /// way. `ConsoleAllowedOrigin` is left empty, so `CheckOrigin` (337-343)
    /// adds no header, as it does with the key unset.
    public void SetCredentials(string user, string pass)
    {
        m_UserName = user;
        m_Password = pass;
    }

    /// `m_lineNumber` (99), the counter `Output` pre-increments at 229.
    public long LineNumber => m_lineNumber;

    /// `m_expectingInput` (105): true from `ReadLine` 275 until the answer is
    /// taken at 304, or the wait finds the queue empty at 288-295. The pin's other
    /// two console-state fields get no accessor here because no case reads one:
    /// `m_expectingCommand` (106) is read only by `GetEvents`' new-connection
    /// branch (698-703), which a session whose first poll was drained never takes,
    /// and `m_lastPromptUsed` (107) reaches the recording only through the
    /// `<Prompt>` element of the `/StartSession/` reply (447-450), which the case
    /// records as a body and asserts nothing on. Both are named in
    /// `docs/found/Q804.md`.
    public bool ExpectingInput => m_expectingInput;

    /// The scrollback entries above `from` and up to `to`, in line order, under
    /// the same lock `Output` appends them under (243).
    public List<LineRecord> WindowLines(long from, long to)
    {
        List<LineRecord> lines = new();
        lock (m_Scrollback)
        {
            foreach (ScrollbackEntry entry in m_Scrollback)
            {
                if (entry.lineNumber > from && entry.lineNumber <= to)
                {
                    lines.Add(
                        new LineRecord(
                            entry.lineNumber,
                            entry.level,
                            entry.isPrompt,
                            entry.isCommand,
                            entry.isInput,
                            entry.text));
                }
            }
        }
        return lines;
    }

    /// Whether the scrollback holds `text` anywhere. A case asserts with it that a
    /// line the pin would have written was not written.
    public bool Holds(string text)
    {
        lock (m_Scrollback)
        {
            foreach (ScrollbackEntry entry in m_Scrollback)
            {
                if (entry.text == text)
                    return true;
            }
        }
        return false;
    }
}
