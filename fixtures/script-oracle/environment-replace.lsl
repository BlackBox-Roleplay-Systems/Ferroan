default
{
    state_entry()
    {
        list envValues;
        integer envCode;
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, 100, 0);
        llSay(0, "replace-length-low " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, 700000, 0);
        llSay(0, "replace-length-high " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, 30000, -1);
        llSay(0, "replace-length-inside " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, 0, -1);
        llSay(0, "replace-length-zero " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, -1, -1);
        llSay(0, "replace-length-negative " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, -1, 0);
        llSay(0, "replace-offset-zero " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 0, -1, -43200);
        llSay(0, "replace-offset-negative " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "", 2147483647, 34000, -1);
        llSay(0, "replace-track-huge " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<12.5,12.5,23>, "q462-eep-asset", 0, 37000, -1);
        llSay(0, "replace-environment-named " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llReplaceEnvironment(<300,12.5,23>, "", 0, 39000, -1);
        llSay(0, "replace-pos-far " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
    }
}
