default
{
    state_entry()
    {
        list envValues;
        integer envCode;
        envValues = llGetEnvironment(<200.5,12.5,23>, [200, 201]);
        llSay(0, "refuse-region-before " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envCode = llSetEnvironment(<40,60,23>, [200, 55555]);
        llSay(0, "refuse-set " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<40,60,23>, "", 0, 55555, 0);
        llSay(0, "refuse-replace " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<40,60,23>, "", 0, -5, -5);
        llSay(0, "refuse-replace-negative " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envValues = llGetEnvironment(<200.5,12.5,23>, [200, 201]);
        llSay(0, "refuse-region-after " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [200, 201]);
        llSay(0, "read-parcel " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<200.5,12.5,23>, [200, 201]);
        llSay(0, "read-region " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
    }
}
