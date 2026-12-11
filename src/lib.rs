//! Platform-independent motion and inactivity logic for Lighthouse Keeper.
#![forbid(unsafe_code)]

use std::time::Duration;

#[cfg(windows)]
pub mod camera;
pub mod settings;

/// Detects motion in consecutive equally sized, nonempty grayscale frames.
pub struct MotionDetector {
    previous: Option<Vec<u8>>,
    threshold_percent: f64,
    consecutive: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSample {
    pub changed_percent: f64,
    pub motion: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionError {
    InvalidThreshold,
    EmptyFrame,
}

impl MotionDetector {
    pub fn new(threshold_percent: f64) -> Result<Self, MotionError> {
        if !threshold_percent.is_finite() || !(0.1..=100.0).contains(&threshold_percent) {
            return Err(MotionError::InvalidThreshold);
        }
        Ok(Self {
            previous: None,
            threshold_percent,
            consecutive: 0,
        })
    }

    pub fn reset(&mut self) {
        self.previous = None;
        self.consecutive = 0;
    }

    pub fn process(&mut self, frame: &[u8]) -> Result<MotionSample, MotionError> {
        if frame.is_empty() {
            return Err(MotionError::EmptyFrame);
        }

        let previous = match self.previous.as_mut() {
            Some(previous) if previous.len() == frame.len() => previous,
            _ => {
                self.previous = Some(frame.to_vec());
                self.consecutive = 0;
                return Ok(MotionSample {
                    changed_percent: 0.0,
                    motion: false,
                });
            }
        };

        let changed = frame
            .iter()
            .zip(previous.iter())
            .filter(|(current, old)| current.abs_diff(**old) >= 22)
            .count();
        previous.copy_from_slice(frame);
        let changed_percent = changed as f64 * 100.0 / frame.len() as f64;
        self.consecutive = if changed_percent >= self.threshold_percent {
            self.consecutive.saturating_add(1)
        } else {
            0
        };
        Ok(MotionSample {
            changed_percent,
            motion: self.consecutive >= 2,
        })
    }
}

/// Tracks inactivity using elapsed monotonic time supplied by the caller.
pub struct ScreenPolicy {
    timeout: Duration,
    last_activity: Duration,
    inactive: bool,
}

impl ScreenPolicy {
    pub fn new(timeout: Duration, now: Duration) -> Self {
        Self {
            timeout,
            last_activity: now,
            inactive: false,
        }
    }

    pub fn activity(&mut self, now: Duration) {
        self.last_activity = now;
        self.inactive = false;
    }

    pub fn should_deactivate(&self, now: Duration) -> bool {
        !self.inactive && now.saturating_sub(self.last_activity) >= self.timeout
    }

    pub fn deactivate(&mut self) {
        self.inactive = true;
    }

    pub fn is_inactive(&self) -> bool {
        self.inactive
    }

    pub fn remaining(&self, now: Duration) -> Duration {
        self.timeout
            .saturating_sub(now.saturating_sub(self.last_activity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_requires_two_consecutive_changed_frames() {
        let mut detector = MotionDetector::new(2.0).unwrap();
        let mut frame = [0; 100];
        assert!(!detector.process(&frame).unwrap().motion);
        frame[0] = 80;
        frame[1] = 80;
        let first = detector.process(&frame).unwrap();
        assert_eq!(first.changed_percent, 2.0);
        assert!(!first.motion);
        frame[0] = 150;
        frame[1] = 150;
        assert!(detector.process(&frame).unwrap().motion);
        assert!(!detector.process(&frame).unwrap().motion);
    }

    #[test]
    fn reset_and_size_changes_clear_the_consecutive_count() {
        let mut detector = MotionDetector::new(2.0).unwrap();
        detector.process(&[0; 100]).unwrap();
        detector.process(&[80; 100]).unwrap();
        assert!(!detector.process(&[150; 50]).unwrap().motion);
        assert!(!detector.process(&[0; 50]).unwrap().motion);
        detector.reset();
        assert!(!detector.process(&[150; 50]).unwrap().motion);
    }

    #[test]
    fn noise_and_invalid_input_do_not_create_motion() {
        for threshold in [f64::NAN, f64::INFINITY, 0.0, 100.1] {
            assert!(matches!(
                MotionDetector::new(threshold),
                Err(MotionError::InvalidThreshold)
            ));
        }
        let mut detector = MotionDetector::new(2.0).unwrap();
        assert_eq!(detector.process(&[]), Err(MotionError::EmptyFrame));
        detector.process(&[0; 100]).unwrap();
        assert!(!detector.process(&[21; 100]).unwrap().motion);
        assert!(!detector.process(&[21; 100]).unwrap().motion);
    }

    #[test]
    fn activity_resets_inactivity_and_countdown() {
        let seconds = Duration::from_secs;
        let mut policy = ScreenPolicy::new(seconds(30), seconds(100));
        assert!(!policy.should_deactivate(seconds(129)));
        assert!(policy.should_deactivate(seconds(130)));
        policy.activity(seconds(129));
        assert!(!policy.should_deactivate(seconds(130)));
        assert!(policy.should_deactivate(seconds(159)));
        policy.deactivate();
        assert!(policy.is_inactive());
        assert!(!policy.should_deactivate(seconds(200)));
        policy.activity(seconds(201));
        assert!(!policy.is_inactive());
        assert_eq!(policy.remaining(seconds(202)), seconds(29));
    }
}
