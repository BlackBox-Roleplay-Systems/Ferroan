default
{
    state_entry()
    {
        list envValues;
        integer envCode;
        envValues = llGetEnvironment(<12.5,12.5,23>, [200, 201]);
        llSay(0, "split-parcel-day " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<200.5,12.5,23>, [200, 201]);
        llSay(0, "split-region-day " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<300,12.5,23>, [200, 201]);
        llSay(0, "split-outside-day " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [14, 9]);
        llSay(0, "split-parcel-sky " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<200.5,12.5,23>, [14, 9]);
        llSay(0, "split-region-sky " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
    }
}
