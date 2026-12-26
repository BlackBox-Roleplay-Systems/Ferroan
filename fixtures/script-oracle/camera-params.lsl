default
{
    state_entry()
    {
        llSetCameraParams([0, 1000, 1, 1001, 2, 1002, 3, 1003, 4, 1004, 5, 1005, 6, 1006, 7, 1007, 8, 1008, 9, 1009, 10, 1010, 11, 1011, 12, 1012, 13, 1013, 14, 1014, 15, 1015, 16, 1016, 17, 1017, 18, 1018, 19, 1019, 20, 1020, 21, 1021, 22, 1022]);
        llSetCameraParams([9, <1.5, -2.25, 3.125>]);
        llSetCameraParams([13, <4.5, -5.25, 6.125>]);
        llSetCameraParams([17, <7.5, -8.25, 9.125>]);
        llSetCameraParams([1, <10.5, -11.25, 12.125>]);
        llSetCameraParams([0, "NaN"]);
        llSetCameraParams([1, "Infinity"]);
        llSetCameraParams([2, "-Infinity"]);
        llSetCameraParams([3, "abc"]);
        llSetCameraParams([4, 1, 5]);
        llSetCameraParams([99, 7]);
        llSetCameraParams([-1, 8]);
        llSetCameraParams([]);
        llSetCameraParams(["x", 9]);
        llSetCameraParams([6, "1,024"]);
        llSetCameraParams([7, 1, 7, 2]);
        llSetCameraParams([10, 1, 9, <5.5, 6.5, 7.5>]);
        llClearCameraParams();
        llSay(0, "done");
    }
}
