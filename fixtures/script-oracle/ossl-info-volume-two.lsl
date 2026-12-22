default
{
    state_entry()
    {
        llSay(0, "before");
        osVolumeDetect(2);
        llSay(0, "after");
    }
}
