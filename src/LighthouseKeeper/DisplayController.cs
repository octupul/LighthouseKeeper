using System;

namespace WebcamWake
{
    internal interface IDisplayOutput : IDisposable
    {
        void Hold(bool keepDisplayOn);
        void Wake();
        void PowerOff();
        void ShowBlackout();
        void HideBlackout();
        void Release();
    }

    internal sealed class WindowsDisplayOutput : IDisplayOutput
    {
        private readonly Blackout blackout = new Blackout();
        public void Hold(bool keepDisplayOn) { Native.HoldDisplay(keepDisplayOn); }
        public void Wake() { Native.Wake(); }
        public void PowerOff() { Native.TurnOffMonitors(); }
        public void ShowBlackout() { blackout.Show(); }
        public void HideBlackout() { blackout.Hide(); }
        public void Release() { Native.Release(); }
        public void Dispose() { blackout.Dispose(); }
    }

    internal sealed class DisplayController : IDisposable
    {
        private readonly IDisplayOutput output;
        private bool monitorOffRequested;

        public DisplayController(IDisplayOutput output) { this.output = output; }

        public void Deactivate(DisplayAction action)
        {
            if (!Enum.IsDefined(typeof(DisplayAction), action))
                throw new ArgumentOutOfRangeException("action");
            output.Hold(action == DisplayAction.Blackout);
            if (action == DisplayAction.Blackout)
                output.ShowBlackout();
            else
            {
                // A failed broadcast may still have powered off some displays.
                monitorOffRequested = true;
                output.PowerOff();
            }
        }

        public void Activate()
        {
            output.HideBlackout();
            output.Wake();
            monitorOffRequested = false;
        }

        public void RefreshBlackout() { output.ShowBlackout(); }

        public void Release()
        {
            try
            {
                if (monitorOffRequested) Activate();
                else output.HideBlackout();
            }
            finally { output.Release(); }
        }

        public void Dispose() { output.Dispose(); }
    }
}
