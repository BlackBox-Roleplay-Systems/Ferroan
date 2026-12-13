default
{
    state_entry()
    {
        llParticleSystem([
            PSYS_SRC_TEXTURE, "11f8aa9c-b071-4242-836b-13b7abe0d489",
            PSYS_SRC_TARGET_KEY, "01020304-0506-0708-090a-0b0c0d0e0f10",
            PSYS_PART_START_GLOW, -1.0,
            PSYS_PART_END_GLOW, 1.0,
            PSYS_PART_MAX_AGE, 5.0
        ]);
        llSay(0, "particles_pack");
    }
}
