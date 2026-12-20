### Roots and circuits

Several roots use `ferroan-client` on the configured UDP/HTTP listeners, up to the root-agent bound. A root transition reports the session's region to Presence and its location to GridUser before the arrival packet. Logout of a root that is still the root releases the circuit and seed and reports to both services. A far hop, a demoted child and a fresh child that never became root do not.
