# D53

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D53 | A null region-settings cell keeps the fresh default | At `c401bceecd`, a null covenant, or another cell the settings load casts with no null check, stops scene startup (TB70). A viewer does not need the region to stay down. Ferroan uses the zero id or the fresh numeric default and continues. A null cache id stays absent, which is the same fresh id the handshake already has. The successful dump stores explicit ids. There is no live handshake compare for this load | Recorded by Q56 |
