use super::{ingest, CopyCmd};
use crate::daemon::AppState;
use clio_core::store::{Kind, Store};
use std::borrow::Cow;
use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const PROTOCOL: &str = "xwayland/arboard polling";

pub struct Backend {
    clipboard: arboard::Clipboard,
    last_text: Option<String>,
    last_image: Option<String>,
    ignore: Option<(String, Instant)>,
}

impl Backend {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            clipboard: arboard::Clipboard::new().map_err(|e| e.to_string())?,
            last_text: None,
            last_image: None,
            ignore: None,
        })
    }

    pub fn poll(&mut self, state: &Arc<AppState>) {
        let paused = state.store.lock().unwrap().is_paused().unwrap_or(false);

        match self.clipboard.get_text() {
            Ok(text) if !text.is_empty() => {
                let hash = Store::hash_bytes(text.as_bytes());
                if self.last_text.as_deref() == Some(hash.as_str()) {
                    return;
                }
                self.last_text = Some(hash.clone());
                self.last_image = None;
                if paused {
                    return;
                }
                if self.ignored(&hash) {
                    crate::trace!("ignored self copy {}", &hash[..12]);
                    return;
                }
                ingest(state, Kind::Text, text.as_bytes(), "text/plain");
                return;
            }
            Ok(_) => {}
            Err(_) => {}
        }

        if let Ok(image) = self.clipboard.get_image() {
            let Some(bytes) = encode_png(&image) else {
                return;
            };
            let hash = Store::hash_bytes(&bytes);
            if self.last_image.as_deref() == Some(hash.as_str()) {
                return;
            }
            self.last_image = Some(hash.clone());
            self.last_text = None;
            if paused {
                return;
            }
            if self.ignored(&hash) {
                crate::trace!("ignored self copy {}", &hash[..12]);
                return;
            }
            ingest(state, Kind::Image, &bytes, "image/png");
        }
    }

    pub fn write(&mut self, cmd: &CopyCmd) -> Result<(), String> {
        let result = match cmd.mime.as_str() {
            "image/png" | "image/jpeg" => set_image(&mut self.clipboard, &cmd.bytes),
            _ => self
                .clipboard
                .set_text(String::from_utf8_lossy(&cmd.bytes).into_owned())
                .map_err(|e| e.to_string()),
        };
        if result.is_ok() {
            self.ignore = Some((cmd.hash.clone(), Instant::now() + Duration::from_secs(2)));
        }
        result
    }

    fn ignored(&self, hash: &str) -> bool {
        self.ignore
            .as_ref()
            .map(|(expected, until)| expected == hash && Instant::now() < *until)
            .unwrap_or(false)
    }
}

fn set_image(clipboard: &mut arboard::Clipboard, bytes: &[u8]) -> Result<(), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: Cow::Owned(rgba.into_raw()),
        })
        .map_err(|e| e.to_string())
}

fn encode_png(image: &arboard::ImageData<'_>) -> Option<Vec<u8>> {
    let expected = image.width.checked_mul(image.height)?.checked_mul(4)?;
    if image.bytes.len() != expected {
        log::warn!(
            "clipboard image has {} bytes, expected {expected}",
            image.bytes.len()
        );
        return None;
    }
    let buffer = image::RgbaImage::from_raw(
        image.width as u32,
        image.height as u32,
        image.bytes.to_vec(),
    )?;
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(buffer)
        .write_to(&mut png, image::ImageFormat::Png)
        .ok()?;
    Some(png.into_inner())
}
