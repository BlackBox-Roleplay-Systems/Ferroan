default
{
    state_entry()
    {
        llSay(0, "before");
        osVolumeDetect(1);
        osVolumeDetect(0);
        llSay(0, "after");
    }
}
