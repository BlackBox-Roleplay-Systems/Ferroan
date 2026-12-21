default
{
    state_entry()
    {
        llParticleSystem([PSYS_SRC_BURST_RATE, llSqrt(-1.0), PSYS_PART_MAX_AGE, 5.0]);
        llSay(0, "particles_nan");
    }
}
