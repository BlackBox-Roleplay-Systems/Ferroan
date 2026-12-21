default
{
    state_entry()
    {
        llSay(0, "q-after-write-url " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL]), ","));;
        llSay(0, "q-after-write-size " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_SIZE]), ","));;
        llSay(0, "q-after-write-texture " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TEXTURE]), ","));;
        llSay(0, "q-after-write-type " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TYPE]), ","));;
        llSay(0, "q-after-write-desc " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_DESC]), ","));;
        llSay(0, "q-order " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_DESC, PARCEL_MEDIA_COMMAND_URL, PARCEL_MEDIA_COMMAND_SIZE, PARCEL_MEDIA_COMMAND_TYPE, PARCEL_MEDIA_COMMAND_TEXTURE]), ","));;
        llSay(0, "q-unsupported-mixed " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL, 99]), ","));;
        llSay(0, "q-empty " + llDumpList2String(llParcelMediaQuery([]), ","));;
        llSay(0, "q-named-stop " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_STOP]), ","));;
        llSay(0, "q-named-pause " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_PAUSE]), ","));;
        llSay(0, "q-named-play " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_PLAY]), ","));;
        llSay(0, "q-named-loop " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_LOOP]), ","));;
        llSay(0, "q-named-time " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TIME]), ","));;
        llSay(0, "q-named-agent " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_AGENT]), ","));;
        llSay(0, "q-named-unload " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_UNLOAD]), ","));;
        llSay(0, "q-named-auto-align " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_AUTO_ALIGN]), ","));;
        llSay(0, "q-code-hex " + llDumpList2String(llParcelMediaQuery(["0x1F"]), ","));;
        llSay(0, "q-code-overflow " + llDumpList2String(llParcelMediaQuery(["2147483648"]), ","));;
        llSay(0, "q-code-uint-cast " + llDumpList2String(llParcelMediaQuery(["0xFFFFFFFF"]), ","));;
        llSay(0, "q-code-text " + llDumpList2String(llParcelMediaQuery(["abc"]), ","));;
        llSay(0, "q-code-empty " + llDumpList2String(llParcelMediaQuery([""]), ","));;
        llSay(0, "q-code-trailing " + llDumpList2String(llParcelMediaQuery(["7x"]), ","));;
        llSay(0, "q-code-tab " + llDumpList2String(llParcelMediaQuery(["	7"]), ","));;
        llSay(0, "q-code-neg-min " + llDumpList2String(llParcelMediaQuery(["-2147483648"]), ","));;
        llSay(0, "q-code-hex-sign-bit " + llDumpList2String(llParcelMediaQuery(["0x80000000"]), ","));;
        llSay(0, "q-code-float-overflow " + llDumpList2String(llParcelMediaQuery([3.0e9]), ","));;
        llSay(0, "q-code-hex-high-value " + llDumpList2String(llParcelMediaQuery(["0x89ABCDEF"]), ","));;
        llSay(0, "q-code-hex-leading-zeros " + llDumpList2String(llParcelMediaQuery(["0x0000000080000000"]), ","));;
        llSay(0, "q-code-hex-overflow " + llDumpList2String(llParcelMediaQuery(["0x100000000"]), ","));;
    }
}
