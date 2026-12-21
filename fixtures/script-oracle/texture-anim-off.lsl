string F(float f)
{
    if (f != f) return "nan";
    string s = "+";
    if (f < 0.0)
    {
        s = "-";
        f = -f;
    }
    else if (f == 0.0)
    {
        if (llAtan2(0.0, f) > 1.0) s = "-";
        return s + "0";
    }
    if (f - f != 0.0) return s + "inf";
    integer e = 0;
    while (f >= 2.0)
    {
        f = f / 2.0;
        e = e + 1;
    }
    while (f < 1.0)
    {
        f = f * 2.0;
        e = e - 1;
    }
    return s + (string)((integer)(f * 8388608.0)) + "p" + (string)(e - 23);
}

string V(vector v)
{
    return "<" + F(v.x) + "," + F(v.y) + "," + F(v.z) + ">";
}

string TG(string tex, integer face)
{
    llSetTexture(tex, face);
    return llGetTexture(face);
}

string TS(float u, float v, integer face)
{
    llScaleTexture(u, v, face);
    return V(llGetTextureScale(face));
}

string TO(float u, float v, integer face)
{
    llOffsetTexture(u, v, face);
    return V(llGetTextureOffset(face));
}

string TR(float rot, integer face)
{
    llRotateTexture(rot, face);
    return F(llGetTextureRot(face));
}

string GSC(integer face)
{
    return V(llGetTextureScale(face));
}

string GSR(integer face)
{
    return F(llGetTextureRot(face));
}

string LT(integer link, string tex, integer face)
{
    llSetLinkTexture(link, tex, face);
    return llGetTexture(face);
}

string TA(integer mode, integer face, integer sx, integer sy, float st, float ln, float rt)
{
    llSetTextureAnim(mode, face, sx, sy, st, ln, rt);
    return "done";
}

default
{
    state_entry()
    {
        llSay(0, "on " + TA(ANIM_ON | SMOOTH | LOOP | PING_PONG, ALL_SIDES, 8, 8, 0.5, 2.0, 1.0));
        llSay(0, "off " + TA(0, 0, 0, 0, 0.0, 0.0, 0.0));
    }
}
