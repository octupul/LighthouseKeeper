use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    #[default]
    Blackout,
    MonitorOff,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub camera_id: Option<String>,
    pub timeout_seconds: u64,
    pub motion_percent: f64,
    pub display_mode: DisplayMode,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            camera_id: None,
            timeout_seconds: 120,
            motion_percent: 2.0,
            display_mode: DisplayMode::Blackout,
        }
    }
}

impl Settings {
    fn validate(&self) -> io::Result<()> {
        if !(10..=86_400).contains(&self.timeout_seconds) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Inactivity timeout must be between 10 and 86,400 seconds.",
            ));
        }
        if !(0.1..=100.0).contains(&self.motion_percent) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Motion threshold must be between 0.1% and 100%.",
            ));
        }
        Ok(())
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let settings: Self = serde_json::from_slice(&data)?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        self.validate()?;
        let data = serde_json::to_vec_pretty(self)?;
        if let Some(parent) = path.parent().filter(|path| !path.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, data)?;
        fs::rename(temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_use_blackout_by_default_and_round_trip_monitor_off() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.display_mode, DisplayMode::Blackout);
        settings.display_mode = DisplayMode::MonitorOff;
        settings.camera_id = Some(r"\\?\camera#1".to_owned());
        let data = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&data).unwrap(), settings);
    }

    #[test]
    fn invalid_settings_do_not_silently_select_an_action() {
        assert!(serde_json::from_str::<Settings>(r#"{"display_mode":"unknown"}"#).is_err());
        for data in [
            r#"{"timeout_seconds":9}"#,
            r#"{"timeout_seconds":86401}"#,
            r#"{"motion_percent":0.09}"#,
        ] {
            assert!(serde_json::from_str::<Settings>(data)
                .unwrap()
                .validate()
                .is_err());
        }
    }

    #[test]
    fn saving_again_replaces_old_settings() {
        let dir = std::env::temp_dir().join(format!(
            "lighthouse-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("settings.json");
        let result = (|| -> io::Result<Settings> {
            Settings::default().save(&path)?;
            Settings {
                display_mode: DisplayMode::MonitorOff,
                timeout_seconds: 45,
                ..Settings::default()
            }
            .save(&path)?;
            assert!(!path.with_extension("tmp").exists());
            Settings::load(&path)
        })();
        if path.exists() {
            fs::remove_file(path).unwrap();
        }
        if dir.exists() {
            fs::remove_dir(dir).unwrap();
        }
        let settings = result.unwrap();
        assert_eq!(settings.display_mode, DisplayMode::MonitorOff);
        assert_eq!(settings.timeout_seconds, 45);
    }
}
