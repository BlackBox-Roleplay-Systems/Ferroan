default
{
    state_entry()
    {
        llParticleSystem([
            PSYS_PART_MAX_AGE, 100.0,
            PSYS_SRC_ACCEL, <200.0, -200.0, 150.0>,
            PSYS_SRC_BURST_RADIUS, 100.0,
            PSYS_PART_START_SCALE, <10.0, -3.0, 0.0>,
            PSYS_SRC_BURST_RATE, 0.01,
            PSYS_PART_END_SCALE, <7.96875, 8.0, 0.0>,
            PSYS_SRC_MAX_AGE, -5.0
        ]);
        llSay(0, "particles_limits");
    }
}
