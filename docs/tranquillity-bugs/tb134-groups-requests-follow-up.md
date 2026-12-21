# TB134

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB134 | 25 Nov 2026, Q60c1 | `Source/OpenSim.Framework/WebUtil.cs`, `SetupHTTPClients` (211–215, 273–285), and the remote groups connector (Pin8 `c401bceecd`) | Groups requests follow up to ten redirects. .NET clears `Authorization` on redirect but retains `X-OpenSim-Groups-Key`, so a redirect to another host can disclose the shared key. | No viewer dependency known. | Refuses redirects and reports the original HTTP status (D99). | Security issue; report privately. |
