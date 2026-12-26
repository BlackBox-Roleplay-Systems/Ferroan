// P4.F3.3's handle script: five registrations over the allocation rule,
// the reuse and the freed handle, then the control and the removal
// around three delivered lines. The tool reads and delivers inside
// each llSleep, so the file's order is the run's order.
default
{
    state_entry()
    {
        integer first = llListen(51, "", NULL_KEY, "");
        integer same = llListen(51, "", NULL_KEY, "");
        integer other = llListen(52, "", NULL_KEY, "");
        llSay(0, "reg first " + (string)first);
        llSay(0, "reg same " + (string)same);
        llSay(0, "reg other " + (string)other);
        llSleep(1.0);
        llListenRemove(same);
        integer freed = llListen(53, "", NULL_KEY, "");
        integer next = llListen(54, "", NULL_KEY, "");
        llSay(0, "reg freed " + (string)freed);
        llSay(0, "reg next " + (string)next);
        llSleep(1.0);
        llListenControl(freed, 0);
        llSay(0, "mark off");
        llSleep(1.0);
        llListenControl(freed, 1);
        llSay(0, "mark on");
        llSleep(1.0);
        llListenRemove(next);
        llSay(0, "mark removed");
        llSleep(1.0);
    }
    listen(integer c, string n, key k, string m)
    {
    }
}
