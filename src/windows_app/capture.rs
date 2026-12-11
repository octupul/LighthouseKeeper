use lighthouse_keeper::camera::{self, Capture, Device, SAMPLE_SIZE};
use std::{
    io,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

enum Command {
    List,
    Start(u64, String),
    Stop,
    Shutdown,
}

pub enum Event {
    Devices(Result<Vec<Device>, String>),
    Opened(u64, (u32, u32)),
    Failed(u64, String),
}

pub struct Frame {
    pub generation: u64,
    pub time: Instant,
    pub pixels: [u8; SAMPLE_SIZE],
}

pub struct Worker {
    commands: Sender<Command>,
    pub events: Receiver<Event>,
    pub frames: Receiver<Frame>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    pub fn spawn() -> io::Result<Self> {
        let (commands, requests) = mpsc::channel();
        let (reports, events) = mpsc::channel();
        let (samples, frames) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("camera".to_owned())
            .spawn(move || {
                let mut capture: Option<(u64, Capture)> = None;
                let mut next_frame = Instant::now();
                loop {
                    let command = if capture.is_some() {
                        match requests
                            .recv_timeout(next_frame.saturating_duration_since(Instant::now()))
                        {
                            Ok(command) => Some(command),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match requests.recv() {
                            Ok(command) => Some(command),
                            Err(_) => break,
                        }
                    };
                    let report = match command {
                        Some(Command::List) => Some(Event::Devices(camera::devices())),
                        Some(Command::Stop) => {
                            capture = None;
                            None
                        }
                        Some(Command::Shutdown) => break,
                        Some(Command::Start(generation, id)) => {
                            drop(capture.take());
                            Some(match Capture::open(&id) {
                                Ok(device) => {
                                    let size = device.dimensions();
                                    capture = Some((generation, device));
                                    next_frame = Instant::now();
                                    Event::Opened(generation, size)
                                }
                                Err(error) => Event::Failed(generation, error),
                            })
                        }
                        None => {
                            let Some((generation, device)) = &mut capture else {
                                continue;
                            };
                            let generation = *generation;
                            let time = Instant::now();
                            next_frame = time + Duration::from_millis(200);
                            match device.sample() {
                                Ok(pixels) => {
                                    // Only one frame may be pending; never grow a backlog.
                                    let _ = samples.try_send(Frame {
                                        generation,
                                        time,
                                        pixels,
                                    });
                                    None
                                }
                                Err(error) => {
                                    capture = None;
                                    Some(Event::Failed(generation, error))
                                }
                            }
                        }
                    };
                    if report.is_some_and(|report| reports.send(report).is_err()) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            commands,
            events,
            frames,
            thread: Some(thread),
        })
    }

    fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .send(command)
            .map_err(|_| "Camera worker stopped unexpectedly.".to_owned())
    }

    pub fn list(&self) -> Result<(), String> {
        self.send(Command::List)
    }

    pub fn start(&self, generation: u64, id: String) -> Result<(), String> {
        self.send(Command::Start(generation, id))
    }

    pub fn stop(&self) -> Result<(), String> {
        self.send(Command::Stop)
    }

    pub fn event(&self) -> Result<Option<Event>, String> {
        match self.events.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err("Camera worker stopped unexpectedly.".to_owned())
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let deadline = Instant::now() + Duration::from_secs(1);
            while !thread.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            if thread.is_finished() {
                if thread.join().is_err() {
                    super::log("The camera worker panicked.");
                }
            } else {
                super::log("Camera driver did not respond to shutdown before exit.");
            }
        }
    }
}
