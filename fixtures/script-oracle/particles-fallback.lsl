default
{
    state_entry()
    {
        llParticleSystem([
            PSYS_SRC_TEXTURE, "not-a-uuid-key",
            PSYS_SRC_TARGET_KEY, "also-not-a-uuid",
            PSYS_PART_MAX_AGE, 6.0
        ]);
        llSay(0, "particles_fallback");
    }
}
