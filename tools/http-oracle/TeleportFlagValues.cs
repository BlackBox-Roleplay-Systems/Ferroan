// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Reflection;
using System.Text.Json;

namespace Ferroan.HttpOracle;

/// <summary>
/// The pin's own teleport-flag values, measured by reflection over the
/// compiled <c>OpenSim.Framework.Constants.TeleportFlags</c>
/// (<c>Constants.cs</c> 109-154) at the pinned revision (Q663).
///
/// The estate handler's two home methods pass the bare literal 16 to
/// <c>SendTeleportStart</c> (<c>EstateRequestHandler.cs</c> 162 and 196), and
/// <c>LLClientView.SendTeleportStart</c> (2299-2307) assigns it to
/// <c>Info.TeleportFlags</c> unchanged - its own comment reads
/// <c>//16; // Teleport via location</c> - so no enum conversion sits on that
/// path and the pre-start packet carries 16 whatever any enum says. This
/// recording is what fixes the value that literal names: the Rust side binds
/// its constants to a measurement of the pin's compiled enum rather than to a
/// comment, so a constant drifting from <c>ViaLocation</c> reddens a test
/// instead of quietly changing the pre-start's flag byte.
///
/// Every member is recorded, not only the mirrored ones, so the member list
/// is complete: a reader can see what the enum does and does not hold, and
/// the Rust side's count guard has something to count.
/// </summary>
static class TeleportFlagValues
{
    public static void Run(string directory, string revision, bool generate)
    {
        Type type = typeof(OpenSim.Framework.Constants.TeleportFlags);
        List<object> members = [];
        foreach (FieldInfo field in type.GetFields(BindingFlags.Public | BindingFlags.Static))
        {
            if (!field.IsLiteral)
            {
                continue;
            }

            // GetRawConstantValue boxes the underlying uint, so the conversion
            // is exact and no enum-to-int narrowing is involved.
            members.Add(new
            {
                name = field.Name,
                value = Convert.ToUInt32(field.GetRawConstantValue()),
            });
        }

        var result = new
        {
            revision,
            @enum = type.FullName,
            underlying_type = Enum.GetUnderlyingType(type).FullName,
            members,
        };
        string json = JsonSerializer.Serialize(
            result,
            new JsonSerializerOptions { WriteIndented = true, NewLine = "\n" }
        ) + "\n";
        string path = Path.Combine(directory, "teleport-flags.json");
        if (generate)
        {
            Directory.CreateDirectory(directory);
            File.WriteAllText(path, json);
        }
        else if (File.ReadAllText(path) != json)
        {
            throw new InvalidOperationException("teleport flags fixture differs");
        }
    }
}