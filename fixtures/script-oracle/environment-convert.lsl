default
{
    state_entry()
    {
        list envValues;
        integer envCode;
        envValues = llGetEnvironment(<12.5,12.5,23>, [14400.5]);
        llSay(0, "conv-half-even-low " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [14401.5]);
        llSay(0, "conv-half-even-high " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [200.9]);
        llSay(0, "conv-float-is-param " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [1.0e30]);
        llSay(0, "conv-float-overflow " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, ["200"]);
        llSay(0, "conv-string-number " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, ["0x1F"]);
        llSay(0, "conv-string-hex " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, ["abc"]);
        llSay(0, "conv-string-text " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [""]);
        llSay(0, "conv-string-empty " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, ["2147483648"]);
        llSay(0, "conv-string-overflow " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, ["-2147483648"]);
        llSay(0, "conv-string-negative " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [llBase64ToString("CzIwMA==")]);
        llSay(0, "conv-string-vertical-tab " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [llBase64ToString("MjAwCw==")]);
        llSay(0, "conv-string-vertical-tab-trail " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [llBase64ToString("woUyMDA=")]);
        llSay(0, "conv-string-nel " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [<1,2,3>]);
        llSay(0, "conv-vector " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [<1,2,3,0>]);
        llSay(0, "conv-rotation " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envValues = llGetEnvironment(<12.5,12.5,23>, [14400.5, 200, "0x1F", 201]);
        llSay(0, "conv-mixed " + (string)llGetListLength(envValues) + " " + llDumpList2String(envValues, "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 14400.5]);
        llSay(0, "conv-value-half-low " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 14401.5]);
        llSay(0, "conv-value-half-high " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, "28800"]);
        llSay(0, "conv-value-string " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, "0x1F"]);
        llSay(0, "conv-value-hex " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, 1.0e30]);
        llSay(0, "conv-value-overflow " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, <1,2,3>]);
        llSay(0, "conv-value-vector " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
        envCode = llSetEnvironment(<12.5,12.5,23>, [200, llBase64ToString("CzE0NDAw")]);
        llSay(0, "conv-value-vertical-tab " + (string)envCode + " " + llDumpList2String(llGetEnvironment(<200.5,12.5,23>, [200, 201]), "|"));
    }
}
