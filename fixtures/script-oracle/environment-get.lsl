default
{
    state_entry()
    {
        list envValues;
        integer envCode;
        envValues = llGetEnvironment(<12.5,12.5,23>, [200]);
        llSay(0, "get-200 " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [201]);
        llSay(0, "get-201 " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [14]);
        llSay(0, "get-14-sun " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [9]);
        llSay(0, "get-9-moon " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [15]);
        llSay(0, "get-15-tracks " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [0]);
        llSay(0, "get-0-ambient " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [5]);
        llSay(0, "get-5-gamma " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [6]);
        llSay(0, "get-6-glow " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [13]);
        llSay(0, "get-13-stars " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [4]);
        llSay(0, "get-4-dome " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [2]);
        llSay(0, "get-2-clouds " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [200, 201, 14, 9, 15, 0, 5, 6, 13, 4, 2]);
        llSay(0, "get-switch-order " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [999]);
        llSay(0, "get-unknown-one " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [999, 998]);
        llSay(0, "get-unknown-two " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, []);
        llSay(0, "get-empty " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
    }
}
