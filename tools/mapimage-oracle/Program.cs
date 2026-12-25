// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned map image service (Q30) over HTTP and directly.
//
// The three public connectors of OpenSim.Server.Handlers (add, get, remove) run
// on a loopback BaseHttpServer against a real MapImageService loaded through
// LocalServiceModule, and the service itself is also called directly for the
// values the wire does not show: the GetMapTile format out-parameter and the
// static WaterJPEG bytes. The grid-check branches run against the pin's own
// GridService over the shared NullRegionData instance.
//
// What is recorded is the wire exchange (status, content type, selected
// headers, reply bytes), the service's reason and format strings, the water
// JPEG, and a name-to-SHA-256 manifest of every tile file the service wrote,
// after each phase. Ferroan replays the same requests and the same inputs.

using Nini.Config;

const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

if (args.Length != 6 || (args[0] != "generate" && args[0] != "verify")
    || args[2] != "--revision" || args[4] != "--port"
    || !ushort.TryParse(args[5], out var port) || port == 0)
{
    Console.Error.WriteLine("usage: MapImageOracle generate|verify <directory> --revision <sha> --port <n>");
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

try
{
    return MapImageCases.Run(action, revision, port, directory);
}
catch (Exception error)
{
    Console.Error.WriteLine("map image oracle: " + error.GetType().Name + ": " + error.Message);
    return 1;
}