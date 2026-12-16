# D19

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D19 | Invalid circuit timing inputs | P2.0a3 uses measured server-ping RTTs; a completion received before any server ping leaves the initial estimate unchanged. Timer configuration must be positive and fit signed 32-bit milliseconds; zero RTO values retain C#'s documented default-selection behavior | At `8583218`, C# otherwise subtracts a zero-initialized timestamp for an unsolicited completion and accepts signed timer values that can be negative or overflow. These cases do not describe a measured round trip or valid timeout. Ferroan rejects invalid configuration and ignores the unavailable RTT sample. Valid sent-ping filtering, timer defaults/units and inactivity behavior remain source-derived; packet and INI formats do not change. Tests and the region guide make this boundary explicit |
