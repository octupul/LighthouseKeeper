using System;

namespace WebcamWake
{
    internal sealed class MotionDetector
    {
        private byte[] previous;
        private int consecutive;
        public double ChangedPercent { get; private set; }
        public double ThresholdPercent { get; set; }

        public MotionDetector(double thresholdPercent)
        {
            ThresholdPercent = thresholdPercent;
        }

        public void Reset()
        {
            previous = null;
            consecutive = 0;
            ChangedPercent = 0;
        }

        public bool Process(byte[] grayscale)
        {
            if (previous == null || previous.Length != grayscale.Length)
            {
                previous = (byte[])grayscale.Clone();
                return false;
            }

            int changed = 0;
            for (int i = 0; i < grayscale.Length; i++)
            {
                if (Math.Abs(grayscale[i] - previous[i]) >= 22)
                    changed++;
            }
            Buffer.BlockCopy(grayscale, 0, previous, 0, grayscale.Length);
            ChangedPercent = grayscale.Length == 0 ? 0 : changed * 100.0 / grayscale.Length;
            consecutive = ChangedPercent >= ThresholdPercent ? consecutive + 1 : 0;
            // Two adjacent samples reject isolated camera noise.
            return consecutive >= 2;
        }
    }

    internal sealed class ScreenPolicy
    {
        private double lastActivity;
        public bool IsInactive { get; private set; }
        public double TimeoutSeconds { get; set; }

        public ScreenPolicy(double timeoutSeconds, double now)
        {
            TimeoutSeconds = timeoutSeconds;
            lastActivity = now;
        }

        public void Activity(double now)
        {
            lastActivity = now;
            IsInactive = false;
        }

        public bool ShouldDeactivate(double now)
        {
            return !IsInactive && now - lastActivity >= TimeoutSeconds;
        }

        public void Deactivated()
        {
            IsInactive = true;
        }

        public double Remaining(double now)
        {
            return Math.Max(0, TimeoutSeconds - (now - lastActivity));
        }
    }
}
