string LSN()
{
    return (string)llGetListLength(llGetObjectAnimationNames()) + "/" + llDumpList2String(llGetObjectAnimationNames(), ",");
}

string START(string n)
{
    llStartObjectAnimation(n);
    return LSN();
}

string STOP(string n)
{
    llStopObjectAnimation(n);
    return LSN();
}

default
{
    state_entry()
    {
        llSay(0, "empty0 " + LSN());
        llSay(0, "start_sit " + START("Q477ChildSit"));
        llSay(0, "start_run " + START("Q477ChildRun"));
        llSay(0, "stop_sit " + STOP("Q477ChildSit"));
        llSay(0, "stop_root_name " + STOP("Q477RootWalk"));
        llSay(0, "stop_missing " + STOP("Q477Nope"));
    }
}
