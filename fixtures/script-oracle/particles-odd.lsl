default
{
    state_entry()
    {
        llParticleSystem([999, 1.0, "abc", 2.0, PSYS_PART_MAX_AGE, 4.0, 5.0]);
        llSay(0, "particles_odd");
    }
}
