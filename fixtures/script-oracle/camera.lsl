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

default
{
    state_entry()
    {
        llSay(0, "before take");
        llTakeCamera("01234567-89ab-cdef-0123-456789abcdef");
        llSay(0, "after take");
        llSay(0, "before release");
        llReleaseCamera("fedcba98-7654-3210-fedc-ba9876543210");
        llSay(0, "after release");
        llSay(0, "aspect " + F(llGetCameraAspect()));
        llSay(0, "fov " + F(llGetCameraFOV()));
    }
}
