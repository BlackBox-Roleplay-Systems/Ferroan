default
{
    state_entry()
    {
        llSay(0, "before");
        osVolumeDetect(0);
        llSay(0, "after");
    }
}
