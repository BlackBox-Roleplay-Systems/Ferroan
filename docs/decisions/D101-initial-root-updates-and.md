# D101

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D101 | Initial root updates and Task callback timing | Omit the identical full update, and the identical compressed resend of those cachable roots, that Pin8 queues when it first recomputes a restored linkset's permission masks (TB138). Keep the negotiated Task rate and wake the circuit at the bucket and queue-empty deadlines. | A viewer already has every root field. Prim-compressed run 28064-3107174 packets 56–58 are that compressed resend, and Ferroan omits it. Prim-probes packets 52–54 are the same resend before the cache-miss request, and Ferroan omits those as well. Pin8's 15 ms idle poll and 20 ms minimum callback interval gave about 30 ms between packet pairs in the 500-part load. Ferroan woke about every 20 ms. This cadence difference is acceptable at the same requested rate, including Q65c3a's 9 ms to finish after Task restoration on Ferroan and 18 ms on Pin8. Approved for Q65d2. |
