# D99

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D99 | Groups service redirects | The region sends membership requests only to the configured endpoint. It refuses redirects and returns the original 3xx status to the caller. | Keeps the shared groups credential at the configured host (TB134). Recorded by Q60c1. |
