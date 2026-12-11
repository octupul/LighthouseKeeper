using System;
using System.Collections.Generic;
using System.Drawing;
using System.Windows.Forms;

namespace WebcamWake
{
    internal sealed class Blackout : IDisposable
    {
        private readonly List<Form> covers = new List<Form>();
        private bool cursorHidden;

        private sealed class Cover : Form
        {
            public Cover(Rectangle bounds)
            {
                FormBorderStyle = FormBorderStyle.None;
                ShowInTaskbar = false;
                TopMost = true;
                BackColor = Color.Black;
                AutoScaleMode = AutoScaleMode.None;
                StartPosition = FormStartPosition.Manual;
                Bounds = bounds;
            }

            protected override bool ShowWithoutActivation { get { return true; } }
            protected override CreateParams CreateParams
            {
                get
                {
                    CreateParams parameters = base.CreateParams;
                    parameters.ExStyle |= 0x08000000 | 0x00000080; // No activation or Alt+Tab entry.
                    return parameters;
                }
            }
        }

        public void Show()
        {
            Hide();
            try
            {
                foreach (Screen screen in Screen.AllScreens)
                {
                    var cover = new Cover(screen.Bounds);
                    covers.Add(cover);
                    cover.Show();
                }
                Cursor.Hide();
                cursorHidden = true;
            }
            catch
            {
                Hide();
                throw;
            }
        }

        public void Hide()
        {
            if (cursorHidden)
            {
                Cursor.Show();
                cursorHidden = false;
            }
            foreach (Form cover in covers) cover.Dispose();
            covers.Clear();
        }

        public void Dispose() { Hide(); }
    }
}
