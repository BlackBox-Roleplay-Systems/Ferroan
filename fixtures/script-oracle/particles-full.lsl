default
{
    state_entry()
    {
        llParticleSystem([
            PSYS_PART_FLAGS, 0x103,
            PSYS_PART_START_COLOR, <0.25, 0.5, 0.75>,
            PSYS_PART_START_ALPHA, 0.125,
            PSYS_PART_END_COLOR, <1.0, 0.5, 0.0>,
            PSYS_PART_END_ALPHA, 0.875,
            PSYS_PART_START_SCALE, <0.5, 0.25, 0.0>,
            PSYS_PART_END_SCALE, <1.0, 0.75, 0.0>,
            PSYS_PART_MAX_AGE, 12.5,
            PSYS_SRC_ACCEL, <1.5, -2.25, 0.125>,
            PSYS_SRC_PATTERN, PSYS_SRC_PATTERN_ANGLE_CONE,
            PSYS_SRC_INNERANGLE, 0.375,
            PSYS_SRC_OUTERANGLE, 0.625,
            PSYS_SRC_TEXTURE, "00000000-0000-0000-0000-000000005065",
            PSYS_SRC_BURST_RATE, 0.25,
            PSYS_SRC_BURST_PART_COUNT, "3",
            PSYS_SRC_BURST_RADIUS, 2.5,
            PSYS_SRC_BURST_SPEED_MIN, 1.25,
            PSYS_SRC_BURST_SPEED_MAX, 3.75,
            PSYS_SRC_MAX_AGE, 30.0,
            PSYS_SRC_TARGET_KEY, "00000000-0000-0000-0000-000000005066",
            PSYS_SRC_OMEGA, <0.125, -0.25, 0.5>,
            PSYS_SRC_ANGLE_BEGIN, 0.5,
            PSYS_SRC_ANGLE_END, 1.5,
            PSYS_PART_START_GLOW, 0.75,
            PSYS_PART_END_GLOW, 0.25,
            PSYS_PART_BLEND_FUNC_SOURCE, PSYS_PART_BF_SOURCE_COLOR,
            PSYS_PART_BLEND_FUNC_DEST, PSYS_PART_BF_ONE_MINUS_DEST_COLOR
        ]);
        llSay(0, "particles_full");
    }
}
