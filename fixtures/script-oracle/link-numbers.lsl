default
{
    state_entry()
    {
        llSay(0, "get_child_by_2 " + (string)(llGetLinkSitFlags(2)));
        llSetLinkSitFlags(2, 6);
        llSay(0, "get_child_after_2 " + (string)(llGetLinkSitFlags(2)));
        llSay(0, "get_set_by_minus1 " + (string)(llGetLinkSitFlags(-1)));
        llSay(0, "get_others_by_minus2 " + (string)(llGetLinkSitFlags(-2)));
        llSay(0, "get_children_by_minus3 " + (string)(llGetLinkSitFlags(-3)));
        llSay(0, "get_this_by_minus4 " + (string)(llGetLinkSitFlags(-4)));
        llSay(0, "get_none_by_3 " + (string)(llGetLinkSitFlags(3)));
        llSay(0, "get_none_by_minus99 " + (string)(llGetLinkSitFlags(-99)));
        llLinkParticleSystem(2, [PSYS_PART_MAX_AGE, 12.0]);
        llSay(0, "particles_by_2");
        llLinkParticleSystem(-99, [PSYS_PART_MAX_AGE, 7.0]);
        llSay(0, "particles_by_minus99");
    }
}
