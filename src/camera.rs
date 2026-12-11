//! Media Foundation capture. All calls are made on one thread per process.

use nokhwa::{
    pixel_format::RgbFormat,
    utils::{
        ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
    },
    Camera,
};

pub const SAMPLE_SIZE: usize = 64 * 48;

pub struct Device {
    pub id: String,
    pub name: String,
}

pub fn devices() -> Result<Vec<Device>, String> {
    nokhwa::query(ApiBackend::MediaFoundation)
        .map_err(|error| format!("List cameras: {error}"))
        .map(|devices| {
            devices
                .into_iter()
                .filter(|device| !device.misc().is_empty())
                .map(|device| Device {
                    id: device.misc().to_owned(),
                    name: device.human_name(),
                })
                .collect()
        })
}

pub struct Capture(Camera);

impl Capture {
    pub fn open(id: &str) -> Result<Self, String> {
        let mut errors = Vec::new();
        for layout in [FrameFormat::NV12, FrameFormat::YUYV, FrameFormat::RAWBGR] {
            let format = CameraFormat::new_from(640, 480, layout, 15);
            let request = RequestedFormat::new::<RgbFormat>(RequestedFormatType::Closest(format));
            let started = Camera::with_backend(
                CameraIndex::String(id.to_owned()),
                request,
                ApiBackend::MediaFoundation,
            )
            .and_then(|mut camera| {
                camera.open_stream()?;
                Ok(camera)
            });
            match started {
                Ok(camera) => return Ok(Self(camera)),
                Err(error) => errors.push(format!("{layout:?}: {error}")),
            }
        }
        Err(format!("Could not open camera. {}", errors.join("; ")))
    }

    pub fn dimensions(&self) -> (u32, u32) {
        let size = self.0.resolution();
        (size.width_x, size.height_y)
    }

    pub fn sample(&mut self) -> Result<[u8; SAMPLE_SIZE], String> {
        let image = self
            .0
            .frame()
            .and_then(|frame| frame.decode_image::<RgbFormat>())
            .map_err(|error| format!("Read camera frames: {error}"))?;
        let (width, height) = image.dimensions();
        if width == 0 || height == 0 {
            return Err("Camera returned an empty image.".to_owned());
        }
        let mut grayscale = [0; SAMPLE_SIZE];
        for (i, pixel) in grayscale.iter_mut().enumerate() {
            let x = (i % 64) as u32 * width / 64;
            let y = (i / 64) as u32 * height / 48;
            let [r, g, b] = image.get_pixel(x, y).0.map(u32::from);
            *pixel = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
        }
        Ok(grayscale)
    }
}
