default
{
    state_entry()
    {
        list envValues;
        integer envCode;
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, 0, -1);
        llSay(0, "skip-both " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "q462-eep-asset", 0, -1, -1);
        llSay(0, "skip-both-named " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
    }
}
