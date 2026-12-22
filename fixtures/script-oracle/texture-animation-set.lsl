string TA(integer link, integer mode, integer face, integer sx, integer sy, float st, float ln, float rt)
{
    llSetLinkTextureAnim(link, mode, face, sx, sy, st, ln, rt);
    return "done";
}

default
{
    state_entry()
    {
        llSay(0, "set " + TA(LINK_SET, ANIM_ON | LOOP | PING_PONG, 2, 2, 3, 7.5, -2.25, 0.125));
    }
}
