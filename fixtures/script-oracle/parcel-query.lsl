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
    }
}
