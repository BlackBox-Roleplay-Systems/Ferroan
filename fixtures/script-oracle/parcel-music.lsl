default
{
    state_entry()
    {
        llSay(0, "get-start " + llGetParcelMusicURL());;
        llSetParcelMusicURL("not a url");
        llSay(0, "set-relative " + llGetParcelMusicURL());;
        llSetParcelMusicURL("   ");
        llSay(0, "set-blank " + llGetParcelMusicURL());;
        llSetParcelMusicURL("");
        llSay(0, "set-empty " + llGetParcelMusicURL());;
        llSetParcelMusicURL("http://oracle.invalid/stream");
        llSay(0, "set-stream " + llGetParcelMusicURL());;
        llSay(0, "query-url " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL]), ","));;
        llSay(0, "query-desc " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_DESC]), ","));;
        llSay(0, "query-texture " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TEXTURE]), ","));;
        llSay(0, "query-type " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_TYPE]), ","));;
        llSay(0, "query-size " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_SIZE]), ","));;
        llSay(0, "query-mixed " + llDumpList2String(llParcelMediaQuery([PARCEL_MEDIA_COMMAND_URL, PARCEL_MEDIA_COMMAND_SIZE, PARCEL_MEDIA_COMMAND_TYPE]), ","));;
        llSay(0, "query-brackets " + (string)llParcelMediaQuery([PARCEL_MEDIA_COMMAND_SIZE, PARCEL_MEDIA_COMMAND_URL]));;
        llSay(0, "query-empty " + llDumpList2String(llParcelMediaQuery([]), ","));;
        llSay(0, "query-unsupported " + llDumpList2String(llParcelMediaQuery([13]), ","));;
        llSay(0, "query-negative " + llDumpList2String(llParcelMediaQuery([-1]), ","));;
    }
}
