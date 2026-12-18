string TA(integer link, integer mode, integer face, integer sx, integer sy, float st, float ln, float rt)
{
    llSetLinkTextureAnim(link, mode, face, sx, sy, st, ln, rt);
    return "done";
}

default
{
    state_entry()
    {
        llSay(0, "on " + TA(LINK_ROOT, ANIM_ON | SMOOTH | LOOP | PING_PONG, ALL_SIDES, 8, 8, 0.5, 2.0, 1.0));
        llSay(0, "off " + TA(LINK_ROOT, 0, 0, 0, 0, 0.0, 0.0, 0.0));
    }
}
