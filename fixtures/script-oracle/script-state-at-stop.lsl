integer n;

default
{
    state_entry()
    {
        n = 0;
        llSay(0, "start");
        llSleep(1);
        n = n + 1;
        llSay(0, "n=" + (string)n);
        llSleep(1);
        n = n + 1;
        llSay(0, "n=" + (string)n);
        llSay(0, "done");
    }
}
