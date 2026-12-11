using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace WebcamWake
{
    internal static class Native
    {
        private const uint Continuous = 0x80000000, SystemRequired = 1, DisplayRequired = 2;
        [StructLayout(LayoutKind.Sequential)]
        private struct LastInputInfo { public uint Size, Time; }
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern uint SetThreadExecutionState(uint flags);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool GetLastInputInfo(ref LastInputInfo info);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern IntPtr SendMessageTimeout(IntPtr window, uint message, IntPtr wParam,
            IntPtr lParam, uint flags, uint timeout, out IntPtr result);

        public static void HoldDisplay(bool keepDisplayOn)
        {
            if (SetThreadExecutionState(Continuous | SystemRequired | (keepDisplayOn ? DisplayRequired : 0)) == 0)
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Unable to keep the PC awake.");
        }
        public static void Release()
        {
            if (SetThreadExecutionState(Continuous) == 0)
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Unable to release the display power request.");
        }
        public static void Wake()
        {
            HoldDisplay(true);
            // A non-continuous display request resets Windows' display idle timer.
            if (SetThreadExecutionState(DisplayRequired) == 0)
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Unable to wake the display.");
        }
        public static void TurnOffMonitors()
        {
            IntPtr result;
            if (SendMessageTimeout(new IntPtr(0xffff), 0x0112, new IntPtr(0xF170),
                new IntPtr(2), 0x22, 1000, out result) == IntPtr.Zero)
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Windows did not acknowledge the monitor-off request.");
        }
        public static uint InputTime()
        {
            var input = new LastInputInfo { Size = (uint)Marshal.SizeOf(typeof(LastInputInfo)) };
            if (!GetLastInputInfo(ref input)) throw new Win32Exception(Marshal.GetLastWin32Error());
            return input.Time;
        }
    }
}
