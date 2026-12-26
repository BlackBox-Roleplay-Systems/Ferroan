default
{
    state_entry()
    {
        list envValues;
        integer envCode;
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 28800]);
        llSay(0, "set-length-inside " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 14399]);
        llSay(0, "set-length-below " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 604801]);
        llSay(0, "set-length-above " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 14400]);
        llSay(0, "set-length-low-edge " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 604800]);
        llSay(0, "set-length-high-edge " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [201, -7200]);
        llSay(0, "set-offset-negative " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [201, 0]);
        llSay(0, "set-offset-zero " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 40000, 201, 1234]);
        llSay(0, "set-both " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200]);
        llSay(0, "set-one-element " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 50000, 201]);
        llSay(0, "set-three-elements " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, []);
        llSay(0, "set-empty " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [999, 1]);
        llSay(0, "set-unknown " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [200, 201]);
        llSay(0, "set-parcel-untouched " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
    }
}
