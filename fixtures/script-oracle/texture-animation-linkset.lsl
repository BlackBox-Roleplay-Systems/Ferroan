string TA(integer link, integer mode, integer face, integer sx, integer sy, float st, float ln, float rt)
{
    llSetLinkTextureAnim(link, mode, face, sx, sy, st, ln, rt);
    return "done";
}

default
{
    state_entry()
    {
        llSay(0, "child " + TA(2, ANIM_ON | ROTATE, 1, 300, -1, 1.5, -0.5, 0.25));
        llSay(0, "root " + TA(1, ANIM_ON | REVERSE, 0, 4, 6, -1.5, 0.25, 3.0));
        llSay(0, "past " + TA(9, ANIM_ON | LOOP | PING_PONG, 3, 1, 2, 9.0, 9.0, 9.0));
    }
}
