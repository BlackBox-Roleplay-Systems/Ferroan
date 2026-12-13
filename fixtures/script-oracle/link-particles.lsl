default
{
    state_entry()
    {
        llLinkParticleSystem(LINK_SET, [PSYS_PART_MAX_AGE, 33.0]);
        llSay(0, "link_set_done");
        llLinkParticleSystem(LINK_ALL_OTHERS, [PSYS_PART_MAX_AGE, 11.0]);
        llSay(0, "link_all_others_done");
        llLinkParticleSystem(LINK_THIS, [PSYS_PART_MAX_AGE, 22.0]);
        llSay(0, "link_this_done");
    }
}
