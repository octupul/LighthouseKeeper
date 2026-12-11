using System;
using System.IO;
using System.Xml.Serialization;

namespace WebcamWake
{
    public enum DisplayAction
    {
        Blackout = 0,
        MonitorOff = 1
    }

    public sealed class Settings
    {
        public string CameraId = "";
        public int TimeoutSeconds = 120;
        public double MotionPercent = 2.0;
        public DisplayAction DisplayAction = DisplayAction.Blackout;

        // Retain the original storage location so existing installations keep their settings.
        public static string DirectoryPath
        {
            get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "WebcamWake"); }
        }
        public static string FilePath { get { return Path.Combine(DirectoryPath, "settings.xml"); } }

        public static Settings Load()
        {
            if (!File.Exists(FilePath)) return new Settings();
            using (var stream = File.OpenRead(FilePath)) return Read(stream);
        }

        internal static Settings Read(Stream stream)
        {
            var settings = (Settings)new XmlSerializer(typeof(Settings)).Deserialize(stream);
            settings.Validate();
            return settings;
        }

        private void Validate()
        {
            if (TimeoutSeconds < 10 || TimeoutSeconds > 86400 ||
                Double.IsNaN(MotionPercent) || MotionPercent < 0.1 || MotionPercent > 100 ||
                !Enum.IsDefined(typeof(DisplayAction), DisplayAction))
                throw new InvalidDataException("Settings are outside the allowed range. Correct or remove " + FilePath);
        }

        public void Save()
        {
            Validate();
            Directory.CreateDirectory(DirectoryPath);
            string temporary = FilePath + ".tmp";
            using (var stream = File.Create(temporary))
                new XmlSerializer(typeof(Settings)).Serialize(stream, this);
            if (File.Exists(FilePath)) File.Replace(temporary, FilePath, null);
            else File.Move(temporary, FilePath);
        }
    }
}
