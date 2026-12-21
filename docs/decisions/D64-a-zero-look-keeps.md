# D64

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D64 | A zero look keeps unit X, unit Y and unit Z | At `c401bceecd`, a look whose X and Y are both zero stores unit Z as the at axis and keeps the up axis `CopyTo` already stored in `CameraUpAxis` (TB79). A viewer does not need that at axis. Ferroan stores unit X as the at axis, unit Y as left, and unit Z as up. A horizontal length squared that is not above 1e-6 is the same zero look, and the normalisation does not divide. A longer horizontal look is normalised the same way on both sides. `live compare region` does not read look axes, so the report allow-list stays empty | Recorded by QR20 |
