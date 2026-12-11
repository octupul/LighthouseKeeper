using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using System.Xml.Serialization;

namespace WebcamWake
{
    internal static class Tests
    {
        private static int assertions;
        private static void Check(bool condition, string message)
        {
            assertions++;
            if (!condition) throw new Exception("FAIL: " + message);
        }

        private static byte[] Frame(byte value, int changed)
        {
            var frame = new byte[100];
            for (int i = 0; i < changed; i++) frame[i] = value;
            return frame;
        }

        private static void MotionTests()
        {
            var detector = new MotionDetector(2);
            Check(!detector.Process(Frame(0, 100)), "first frame is calibration");
            Check(!detector.Process(Frame(15, 100)), "small pixel changes are noise");
            Check(!detector.Process(Frame(15, 100)), "stationary frames do not trigger");
            Check(!detector.Process(Frame(80, 2)), "one changed frame is insufficient");
            Check(detector.Process(Frame(150, 2)), "two consecutive changes at threshold trigger");
            Check(!detector.Process(Frame(150, 2)), "motion stops on stationary frame");
            detector.Reset();
            Check(!detector.Process(Frame(255, 100)), "reset rebaselines lighting changes");
            detector.ThresholdPercent = 50;
            Check(!detector.Process(Frame(0, 2)), "higher threshold rejects small movement");
            Check(!detector.Process(Frame(255, 2)), "repeated small movement still below threshold");
            detector.Reset();
            Check(!detector.Process(new byte[64 * 48]), "new frame size calibrates");
            Check(!detector.Process(new byte[0]), "empty frame cannot trigger");
        }

        private static void PolicyTests()
        {
            var policy = new ScreenPolicy(30, 100);
            Check(!policy.ShouldDeactivate(129.9), "wait for complete timeout");
            Check(policy.ShouldDeactivate(130), "deactivate exactly at timeout");
            policy.Activity(129);
            Check(!policy.ShouldDeactivate(130), "activity extends timeout");
            Check(policy.ShouldDeactivate(159), "new deadline is used");
            policy.Deactivated();
            Check(!policy.ShouldDeactivate(200), "do not repeatedly deactivate");
            Check(policy.IsInactive, "remember inactive display");
            policy.Activity(201);
            Check(!policy.IsInactive, "motion restores active display");
            Check(policy.Remaining(202) == 29, "countdown after wake");
        }

        private sealed class FakeDisplay : IDisplayOutput
        {
            public readonly List<string> Calls = new List<string>();
            public bool FailPowerOff, FailWake, FailHide;
            public void Hold(bool keepDisplayOn) { Calls.Add(keepDisplayOn ? "hold-display" : "hold-system"); }
            public void Wake()
            {
                Calls.Add("wake");
                if (FailWake) throw new InvalidOperationException("Simulated wake failure");
            }
            public void PowerOff()
            {
                Calls.Add("power-off");
                if (FailPowerOff) throw new InvalidOperationException("Simulated power-off failure");
            }
            public void ShowBlackout() { Calls.Add("blackout"); }
            public void HideBlackout()
            {
                Calls.Add("clear-blackout");
                if (FailHide) throw new InvalidOperationException("Simulated overlay failure");
            }
            public void Release() { Calls.Add("release"); }
            public void Dispose() { }
            public string Sequence { get { return String.Join(",", Calls); } }
        }

        private static void DisplayTests()
        {
            var output = new FakeDisplay();
            using (var display = new DisplayController(output))
            {
                display.Deactivate(DisplayAction.Blackout);
                Check(output.Sequence == "hold-display,blackout", "blackout retains display power and does not request monitor-off");
                output.Calls.Clear();
                display.Activate();
                Check(output.Sequence == "clear-blackout,wake", "activity removes blackout and holds display awake");
                output.Calls.Clear();
                display.Deactivate(DisplayAction.MonitorOff);
                Check(output.Sequence == "hold-system,power-off", "monitor-off drops display request but retains system-awake request");
                output.Calls.Clear();
                display.Activate();
                Check(output.Sequence == "clear-blackout,wake", "motion wakes powered-off monitors");
                output.Calls.Clear();
                display.Release();
                Check(output.Sequence == "clear-blackout,release", "pause releases requests without unnecessary wake");
                output.Calls.Clear();
                display.Deactivate(DisplayAction.MonitorOff);
                output.Calls.Clear();
                display.Release();
                Check(output.Sequence == "clear-blackout,wake,release", "pause/error restores powered-off monitors before releasing requests");
                output.Calls.Clear();
                output.FailPowerOff = true;
                bool failed = false;
                try { display.Deactivate(DisplayAction.MonitorOff); }
                catch (InvalidOperationException) { failed = true; }
                Check(failed, "power-off failures propagate to the tray error handler");
                output.Calls.Clear();
                display.Release();
                Check(output.Sequence == "clear-blackout,wake,release", "partially failed power-off still attempts recovery");
                output.FailPowerOff = false;
                display.Deactivate(DisplayAction.MonitorOff);
                output.Calls.Clear();
                output.FailWake = true;
                failed = false;
                try { display.Release(); }
                catch (InvalidOperationException) { failed = true; }
                Check(failed && output.Sequence == "clear-blackout,wake,release", "wake failure is surfaced and power requests still released");
                output.FailWake = false;
                display.Activate();
                output.Calls.Clear();
                output.FailHide = true;
                failed = false;
                try { display.Release(); }
                catch (InvalidOperationException) { failed = true; }
                Check(failed && output.Sequence == "clear-blackout,release", "overlay failure does not leak power requests");
                output.FailHide = false;
                output.Calls.Clear();
                failed = false;
                try { display.Deactivate((DisplayAction)99); }
                catch (ArgumentOutOfRangeException) { failed = true; }
                Check(failed && output.Calls.Count == 0, "invalid mode cannot cause a display action");
            }
        }

        private static Settings ReadSettings(string xml)
        {
            using (var stream = new MemoryStream(Encoding.UTF8.GetBytes(xml)))
                return Settings.Read(stream);
        }

        private static void SettingsTests()
        {
            Settings legacy = ReadSettings("<Settings><CameraId>test-camera</CameraId><TimeoutSeconds>90</TimeoutSeconds><MotionPercent>3.5</MotionPercent></Settings>");
            Check(legacy.DisplayAction == DisplayAction.Blackout, "existing settings without mode retain blackout");
            Check(legacy.CameraId == "test-camera" && legacy.TimeoutSeconds == 90 && legacy.MotionPercent == 3.5,
                "migration preserves existing camera, timeout and sensitivity");
            foreach (DisplayAction action in new[] { DisplayAction.Blackout, DisplayAction.MonitorOff })
            {
                using (var stream = new MemoryStream())
                {
                    new XmlSerializer(typeof(Settings)).Serialize(stream,
                        new Settings { DisplayAction = action, TimeoutSeconds = 45 });
                    stream.Position = 0;
                    Settings roundTrip = Settings.Read(stream);
                    Check(roundTrip.DisplayAction == action && roundTrip.TimeoutSeconds == 45,
                        "saved mode survives restart: " + action);
                }
            }
            bool failed = false;
            try { ReadSettings("<Settings><DisplayAction>Unsupported</DisplayAction></Settings>"); }
            catch (InvalidOperationException) { failed = true; }
            Check(failed, "unknown saved mode is rejected instead of silently choosing a power action");
        }

        private static void BufferTests()
        {
            Check(Marshal.SizeOf(typeof(BitmapInfoHeader)) == 40, "BITMAPINFOHEADER native layout");
            Check(Marshal.SizeOf(typeof(VideoInfoHeader)) == 88, "VIDEOINFOHEADER native layout");
        }

        private static void ScreenSaverTest()
        {
            bool original = ScreenSaverGuard.IsActive();
            using (var guard = new ScreenSaverGuard())
            {
                guard.Hold();
                Check(!ScreenSaverGuard.IsActive(), "screen saver suppressed while monitoring");
                guard.Hold();
                Check(!ScreenSaverGuard.IsActive(), "repeated hold preserves suppression");
            }
            Check(ScreenSaverGuard.IsActive() == original, "original screen saver state restored");
            Console.WriteLine("PASS: screen saver suppression and restoration.");
        }

        private static void CameraTest(bool testBlackout)
        {
            var devices = CameraCapture.Devices();
            Check(devices.Count > 0, "a DirectShow camera is available");
            foreach (CameraDevice device in devices)
                Console.WriteLine("Camera: " + device.Name);
            var stopped = new ManualResetEvent(false);
            Exception failure = null;
            var capture = new CameraCapture(devices[0].Id, 2);
            capture.Started += info => Console.WriteLine("Connected: " + info);
            capture.Stopped += error => { failure = error; stopped.Set(); };
            capture.Start();
            try
            {
                double deadline = CameraCapture.Now + 18;
                while (capture.FrameCount < 15 && failure == null && CameraCapture.Now < deadline)
                    Thread.Sleep(100);
                Check(failure == null, "camera capture: " + failure);
                Check(capture.FrameCount >= 15, "received 15 downsampled frames");
                Console.WriteLine("Received " + capture.FrameCount + " frames; changed pixels: " +
                    capture.ChangedPercent.ToString("F1") + "%. No frames saved.");
                capture.Rebaseline(1);
                Check(capture.TakeMotion() == 0, "rebaseline clears pending motion");
                if (testBlackout)
                {
                    using (var blackout = new Blackout())
                    {
                        Native.HoldDisplay(true);
                        try
                        {
                            long before = capture.FrameCount;
                            blackout.Show();
                            double until = CameraCapture.Now + 15;
                            while (CameraCapture.Now < until && failure == null)
                            {
                                Application.DoEvents();
                                Thread.Sleep(50);
                            }
                            Check(failure == null, "capture continues through blackout: " + failure);
                            Check(capture.FrameCount - before >= 45, "camera continues streaming throughout 15-second blackout");
                            Console.WriteLine("PASS: " + (capture.FrameCount - before) + " frames during black overlay.");
                        }
                        finally { blackout.Hide(); Native.Release(); }
                    }
                }
            }
            finally
            {
                capture.RequestStop();
                Check(stopped.WaitOne(8000), "camera shuts down cleanly");
                capture.WaitForStop(1000);
                stopped.Dispose();
            }
            Check(failure == null, "no capture or cleanup error: " + failure);
        }

        [STAThread]
        private static int Main(string[] args)
        {
            try
            {
                MotionTests();
                PolicyTests();
                DisplayTests();
                SettingsTests();
                BufferTests();
                if (Array.IndexOf(args, "--screensaver") >= 0) ScreenSaverTest();
                bool blackout = Array.IndexOf(args, "--blackout") >= 0;
                if (Array.IndexOf(args, "--camera") >= 0 || blackout)
                {
                    CameraTest(blackout);
                    CameraTest(false);
                }
                Console.WriteLine("PASS: " + assertions + " assertions.");
                return 0;
            }
            catch (Exception ex) { Console.Error.WriteLine(ex); return 1; }
        }
    }
}
