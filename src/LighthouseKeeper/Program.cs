using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Drawing;
using System.IO;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace WebcamWake
{
    internal static class Log
    {
        public static void Error(Exception error)
        {
            try
            {
                Directory.CreateDirectory(Settings.DirectoryPath);
                string path = Path.Combine(Settings.DirectoryPath, "app.log");
                if (File.Exists(path) && new FileInfo(path).Length > 1024 * 1024)
                    File.Move(path, path + "." + DateTime.Now.ToString("yyyyMMddHHmmssfff"));
                File.AppendAllText(path, DateTime.Now.ToString("s") + " " + error + Environment.NewLine);
            }
            catch (IOException ex) { System.Diagnostics.Trace.WriteLine("Unable to write error log: " + ex); }
            catch (UnauthorizedAccessException ex) { System.Diagnostics.Trace.WriteLine("Unable to write error log: " + ex); }
        }
    }

    internal sealed class SettingsWindow : Form
    {
        private readonly ComboBox cameras = new ComboBox();
        private readonly NumericUpDown timeout = new NumericUpDown();
        private readonly NumericUpDown motion = new NumericUpDown();
        private readonly ComboBox displayAction = new ComboBox();
        private readonly Label actionHelp = new Label();
        private readonly CheckBox startup = new CheckBox();
        private readonly Label status = new Label();
        private readonly Button apply = new Button();
        public event Action<Settings, bool> ApplySettings;

        public SettingsWindow(Settings settings, Icon appIcon)
        {
            Text = "Lighthouse Keeper";
            Icon = appIcon;
            ClientSize = new Size(480, 485);
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            Font = new Font("Segoe UI", 9);
            AutoScaleMode = AutoScaleMode.Dpi;
            AddLabel("Camera", 20, 20, 430, 20);
            cameras.SetBounds(20, 44, 350, 28);
            cameras.DropDownStyle = ComboBoxStyle.DropDownList;
            Controls.Add(cameras);
            var refresh = new Button { Text = "Refresh" };
            refresh.SetBounds(380, 43, 80, 28);
            refresh.Click += delegate { LoadCameras(SelectedCameraId); };
            Controls.Add(refresh);

            AddLabel("Inactivity timeout (seconds)", 20, 89, 320, 22);
            timeout.SetBounds(350, 87, 110, 26);
            timeout.Minimum = 10; timeout.Maximum = 86400; timeout.Value = settings.TimeoutSeconds;
            Controls.Add(timeout);
            AddLabel("Motion threshold (% changed pixels)", 20, 128, 320, 22);
            motion.SetBounds(350, 126, 110, 26);
            motion.DecimalPlaces = 1; motion.Increment = 0.1M; motion.Minimum = 0.1M;
            motion.Maximum = 100; motion.Value = (decimal)settings.MotionPercent;
            Controls.Add(motion);
            AddLabel("Lower % = more sensitive. Motion or keyboard/mouse restores the screens.", 20, 165, 440, 38);
            AddLabel("When inactive", 20, 207, 135, 22);
            displayAction.SetBounds(160, 204, 300, 28);
            displayAction.DropDownStyle = ComboBoxStyle.DropDownList;
            displayAction.Items.Add("Black out screens (recommended)");
            displayAction.Items.Add("Turn off monitors");
            actionHelp.SetBounds(20, 244, 440, 60);
            displayAction.SelectedIndexChanged += delegate
            {
                actionHelp.Text = displayAction.SelectedIndex == (int)DisplayAction.MonitorOff
                    ? "Warning: monitor-off can stop the camera, especially on Modern Standby PCs. If frames stop, monitoring pauses and the app attempts to wake the display. Use blackout on affected PCs."
                    : "Black overlays keep the screens powered so the camera can keep watching. This is not a screen lock and does not save display power.";
            };
            displayAction.SelectedIndex = (int)settings.DisplayAction;
            Controls.Add(displayAction);
            Controls.Add(actionHelp);
            startup.Text = "Start in the tray when I sign in to Windows";
            startup.SetBounds(20, 319, 440, 26);
            startup.Checked = Startup.Enabled;
            Controls.Add(startup);
            status.SetBounds(20, 355, 440, 75);
            status.Text = "Starting...";
            Controls.Add(status);
            apply.Text = "Save && apply";
            apply.SetBounds(235, 441, 115, 30);
            apply.Click += delegate
            {
                if (cameras.SelectedItem == null)
                {
                    MessageBox.Show(this, "Select a camera first. If none are listed, connect one and click Refresh.",
                        Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                    return;
                }
                if (ApplySettings != null)
                    ApplySettings(new Settings {
                        CameraId = SelectedCameraId, TimeoutSeconds = (int)timeout.Value,
                        MotionPercent = (double)motion.Value,
                        DisplayAction = (DisplayAction)displayAction.SelectedIndex
                    }, startup.Checked);
            };
            Controls.Add(apply);
            var hide = new Button { Text = "Hide to tray" };
            hide.SetBounds(360, 441, 100, 30);
            hide.Click += delegate { Hide(); };
            Controls.Add(hide);
            LoadCameras(settings.CameraId);
        }

        private string SelectedCameraId
        {
            get { return cameras.SelectedItem == null ? "" : ((CameraDevice)cameras.SelectedItem).Id; }
        }

        private void AddLabel(string text, int x, int y, int width, int height)
        {
            Controls.Add(new Label { Text = text, Left = x, Top = y, Width = width, Height = height });
        }

        public void LoadCameras(string selectedId)
        {
            try
            {
                List<CameraDevice> devices = CameraCapture.Devices();
                cameras.Items.Clear();
                foreach (CameraDevice device in devices)
                    cameras.Items.Add(device);
                for (int i = 0; i < cameras.Items.Count; i++)
                    if (((CameraDevice)cameras.Items[i]).Id == selectedId) cameras.SelectedIndex = i;
                // Never silently switch away from a saved camera.
                if (cameras.SelectedIndex < 0 && String.IsNullOrEmpty(selectedId) && cameras.Items.Count > 0)
                    cameras.SelectedIndex = 0;
            }
            catch (Exception ex)
            {
                Log.Error(ex);
                MessageBox.Show(this, "Unable to list cameras: " + ex.Message, Text,
                    MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        public void SetStatus(string text) { status.Text = text; }
        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            if (e.CloseReason == CloseReason.UserClosing)
            {
                e.Cancel = true;
                Hide();
            }
            base.OnFormClosing(e);
        }
    }

    internal static class Startup
    {
        private const string Key = @"Software\Microsoft\Windows\CurrentVersion\Run";
        public static bool Enabled
        {
            get
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(Key))
                    return key != null && key.GetValue("WebcamWake") != null;
            }
        }
        public static void Set(bool enabled)
        {
            using (RegistryKey key = Registry.CurrentUser.CreateSubKey(Key))
            {
                if (enabled) key.SetValue("WebcamWake", "\"" + Application.ExecutablePath + "\" --tray");
                else key.DeleteValue("WebcamWake", false);
            }
        }
    }

    internal sealed class TrayApp : ApplicationContext
    {
        private Settings settings;
        private readonly SettingsWindow window;
        private readonly Icon appIcon = new Icon(typeof(Program), "LighthouseKeeper.ico");
        private readonly NotifyIcon tray;
        private readonly ToolStripMenuItem toggle;
        private readonly ToolStripMenuItem off;
        private readonly System.Windows.Forms.Timer timer;
        private readonly object dispatchLock = new object();
        private readonly DisplayController display = new DisplayController(new WindowsDisplayOutput());
        private readonly ScreenSaverGuard screenSaver = new ScreenSaverGuard();
        private CameraCapture camera;
        private ScreenPolicy policy;
        private bool desired = true, suspended, exiting, ready, cleanedUp;
        private uint lastInput;
        private string streamInfo = "";
        private string errorStatus;

        public TrayApp(Settings initial, bool showSettings)
        {
            settings = initial;
            window = new SettingsWindow(settings, appIcon);
            // Create the UI handle before the capture thread posts status updates.
            IntPtr handle = window.Handle;
            window.ApplySettings += Apply;
            var menu = new ContextMenuStrip();
            menu.Items.Add("Settings...", null, delegate { ShowSettings(); });
            toggle = new ToolStripMenuItem("Pause monitoring", null, delegate
            {
                desired = !desired;
                errorStatus = null;
                if (desired) StartCamera();
                else StopCamera();
                UpdateStatus();
            });
            menu.Items.Add(toggle);
            off = new ToolStripMenuItem("Black out screens now", null, delegate
            {
                try { DeactivateDisplay(); }
                catch (Exception ex) { Fail(ex); }
            });
            menu.Items.Add(off);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("Exit", null, delegate { ExitThread(); });
            tray = new NotifyIcon {
                Text = "Lighthouse Keeper - starting", Icon = appIcon,
                ContextMenuStrip = menu, Visible = true
            };
            tray.DoubleClick += delegate { ShowSettings(); };
            timer = new System.Windows.Forms.Timer { Interval = 250 };
            timer.Tick += Tick;
            SystemEvents.PowerModeChanged += PowerChanged;
            SystemEvents.DisplaySettingsChanged += DisplaysChanged;
            timer.Start();
            window.BeginInvoke(new Action(delegate
            {
                StartCamera();
                if (showSettings) ShowSettings();
            }));
        }

        private void ShowSettings()
        {
            window.Show();
            window.WindowState = FormWindowState.Normal;
            window.Activate();
        }

        private void Apply(Settings next, bool startup)
        {
            try
            {
                Startup.Set(startup);
                next.Save();
                settings = next;
                desired = true;
                errorStatus = null;
                StopCamera();
                if (camera == null) StartCamera();
            }
            catch (Exception ex)
            {
                Log.Error(ex);
                MessageBox.Show(window, "Unable to apply settings: " + ex.Message,
                    "Lighthouse Keeper", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private void Post(Action action)
        {
            lock (dispatchLock)
            {
                if (!exiting) window.BeginInvoke(new Action(delegate { if (!exiting) action(); }));
            }
        }

        private void StartCamera()
        {
            if (camera != null || !desired || suspended || exiting) return;
            try
            {
                List<CameraDevice> devices = CameraCapture.Devices();
                CameraDevice selected = devices.Find(d => d.Id == settings.CameraId);
                if (selected == null && String.IsNullOrEmpty(settings.CameraId) && devices.Count > 0)
                {
                    selected = devices[0];
                    settings.CameraId = selected.Id;
                    settings.Save();
                }
                if (selected == null)
                    throw new InvalidOperationException("The selected camera is unavailable. Open Settings, refresh the list and choose a camera.");
                ready = false;
                policy = new ScreenPolicy(settings.TimeoutSeconds, CameraCapture.Now);
                lastInput = Native.InputTime();
                var capture = new CameraCapture(selected.Id, settings.MotionPercent);
                capture.Started += info => Post(delegate { streamInfo = info; UpdateStatus(); });
                capture.Stopped += error => Post(delegate
                {
                    camera = null;
                    ready = false;
                    if (error != null) Fail(error);
                    else if (desired && !suspended) StartCamera();
                    UpdateStatus();
                });
                camera = capture;
                capture.Start();
                UpdateStatus();
            }
            catch (Exception ex) { Fail(ex); }
        }

        private void StopCamera()
        {
            ready = false;
            if (camera != null) camera.RequestStop();
            try { display.Release(); }
            finally
            {
                try { screenSaver.Dispose(); }
                finally { policy = null; }
            }
        }

        private void Fail(Exception error)
        {
            Log.Error(error);
            desired = false;
            errorStatus = error.Message;
            if (settings.DisplayAction == DisplayAction.MonitorOff)
                errorStatus += " If the camera powers down with the display, choose Black out screens in Settings.";
            try { StopCamera(); }
            catch (Exception cleanupError) { Log.Error(cleanupError); errorStatus += " " + cleanupError.Message; }
            UpdateStatus();
            tray.ShowBalloonTip(10000, "Lighthouse Keeper paused", errorStatus +
                "\nOpen Settings to retry. Details are in %LOCALAPPDATA%\\WebcamWake\\app.log.",
                ToolTipIcon.Error);
        }

        private void Tick(object sender, EventArgs args)
        {
            try
            {
                if (desired && !suspended && camera != null && policy != null)
                {
                    double now = CameraCapture.Now;
                    if (!ready && camera.FrameCount > 0)
                    {
                        ready = true;
                        policy.Activity(now);
                        screenSaver.Hold();
                        display.Activate();
                    }
                    if (ready)
                    {
                        screenSaver.Hold();
                        uint input = Native.InputTime();
                        long motion = camera.TakeMotion();
                        if (input != lastInput || motion != 0)
                        {
                            lastInput = input;
                            bool wasInactive = policy.IsInactive;
                            policy.Activity(now);
                            if (wasInactive)
                            {
                                display.Activate();
                                camera.Rebaseline(3);
                            }
                        }
                        if (policy.ShouldDeactivate(now)) DeactivateDisplay();
                    }
                }
                UpdateStatus();
            }
            catch (Exception ex) { Fail(ex); }
        }

        private void DeactivateDisplay()
        {
            if (!ready || policy == null || camera == null) return;
            camera.Rebaseline(3);
            lastInput = Native.InputTime();
            display.Deactivate(settings.DisplayAction);
            policy.Deactivated();
            UpdateStatus();
        }

        private void UpdateStatus()
        {
            toggle.Text = desired ? "Pause monitoring" : "Resume monitoring";
            bool monitorOff = settings.DisplayAction == DisplayAction.MonitorOff;
            off.Text = monitorOff ? "Turn off monitors now" : "Black out screens now";
            off.Enabled = ready && desired && !suspended;
            string text;
            if (errorStatus != null) text = "Paused: " + errorStatus;
            else if (suspended) text = "Paused while Windows is sleeping.";
            else if (!desired) text = "Paused. Camera released; Windows controls screen power.";
            else if (!ready) text = "Starting camera...";
            else text = (policy.IsInactive
                ? (monitorOff ? "Monitor-off requested - watching for motion." : "Screens black - watching for motion.")
                : "Watching - " + (monitorOff ? "monitor-off" : "blackout") + " in " +
                    Math.Ceiling(policy.Remaining(CameraCapture.Now)) + " seconds.") +
                "\n" + streamInfo + " | Changed pixels: " + camera.ChangedPercent.ToString("F1") + "%" +
                "\nIdle sleep and screen saver suppressed (AC + battery).";
            window.SetStatus(text);
            string tooltip = "Lighthouse Keeper - " + (errorStatus != null ? "error (open Settings)" :
                (!desired ? "paused" : (!ready ? "starting" :
                    (policy.IsInactive ? (monitorOff ? "monitor-off requested" : "screens black") : "watching"))));
            tray.Text = tooltip;
            tray.Icon = errorStatus != null ? SystemIcons.Warning : appIcon;
        }

        private void DisplaysChanged(object sender, EventArgs args)
        {
            Post(delegate
            {
                try
                {
                    if (policy != null && policy.IsInactive && settings.DisplayAction == DisplayAction.Blackout)
                    {
                        display.RefreshBlackout();
                        if (camera != null) camera.Rebaseline(3);
                    }
                }
                catch (Exception ex) { Fail(ex); }
            });
        }

        private void PowerChanged(object sender, PowerModeChangedEventArgs args)
        {
            Post(delegate
            {
                try
                {
                    if (args.Mode == PowerModes.Suspend)
                    {
                        suspended = true;
                        StopCamera();
                    }
                    else if (args.Mode == PowerModes.Resume)
                    {
                        suspended = false;
                        StartCamera();
                    }
                    UpdateStatus();
                }
                catch (Exception ex) { Fail(ex); }
            });
        }

        protected override void ExitThreadCore()
        {
            Cleanup();
            base.ExitThreadCore();
        }

        private void Cleanup()
        {
            if (cleanedUp) return;
            cleanedUp = true;
            lock (dispatchLock) { exiting = true; }
            desired = false;
            timer.Stop();
            SystemEvents.PowerModeChanged -= PowerChanged;
            SystemEvents.DisplaySettingsChanged -= DisplaysChanged;
            try { StopCamera(); }
            catch (Exception ex) { Log.Error(ex); }
            if (camera != null) camera.WaitForStop(4000);
            tray.Visible = false;
            tray.Dispose();
            timer.Dispose();
            display.Dispose();
            window.Dispose();
            appIcon.Dispose();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) Cleanup();
            base.Dispose(disposing);
        }
    }

    internal static class Program
    {
        [STAThread]
        private static void Main(string[] args)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            bool created;
            using (var mutex = new Mutex(true, @"Local\WebcamWake", out created))
            {
                if (!created)
                {
                    MessageBox.Show("Lighthouse Keeper is already running. Open its icon in the system tray (or the hidden icons menu).", "Lighthouse Keeper");
                    return;
                }
                Application.SetUnhandledExceptionMode(UnhandledExceptionMode.ThrowException);
                try
                {
                    bool firstRun = !File.Exists(Settings.FilePath);
                    Settings settings = Settings.Load();
                    if (Startup.Enabled) Startup.Set(true);
                    using (var app = new TrayApp(settings, firstRun || Array.IndexOf(args, "--tray") < 0))
                        Application.Run(app);
                }
                catch (Exception ex)
                {
                    Log.Error(ex);
                    try { Native.Release(); }
                    catch (Win32Exception powerError) { Log.Error(powerError); }
                    MessageBox.Show(ex.Message + "\n\nDetails: " + Path.Combine(Settings.DirectoryPath, "app.log"),
                        "Lighthouse Keeper", MessageBoxButtons.OK, MessageBoxIcon.Error);
                }
            }
        }
    }
}
