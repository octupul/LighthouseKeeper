using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace WebcamWake
{
    internal sealed class ScreenSaverGuard : IDisposable
    {
        private bool? original;

        [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW", SetLastError = true)]
        private static extern bool GetParameter(uint action, uint parameter,
            [MarshalAs(UnmanagedType.Bool)] ref bool value, uint flags);
        [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW", SetLastError = true)]
        private static extern bool SetParameter(uint action, uint parameter, IntPtr value, uint flags);

        internal static bool IsActive()
        {
            bool active = false;
            if (!GetParameter(0x0010, 0, ref active, 0))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Unable to read the screen saver setting.");
            return active;
        }

        private static void SetActive(bool active)
        {
            // No UPDATEINIFILE: the saved Windows preference must remain unchanged.
            if (!SetParameter(0x0011, active ? 1U : 0U, IntPtr.Zero, 0))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Unable to change the session's screen saver state.");
            if (IsActive() != active)
                throw new InvalidOperationException("Windows policy prevents control of the screen saver. Monitoring was paused.");
        }

        public void Hold()
        {
            bool active = IsActive();
            if (!original.HasValue) original = active;
            if (active) SetActive(false);
        }

        public void Dispose()
        {
            if (!original.HasValue) return;
            bool restore = original.Value;
            SetActive(restore);
            original = null;
        }
    }
}
