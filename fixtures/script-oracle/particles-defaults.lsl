default
{
    state_entry()
    {
        llParticleSystem([PSYS_PART_MAX_AGE, 5.0]);
        llSay(0, "particles_defaults");
    }
}
