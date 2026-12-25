//! Test only. Fills a throwaway history for `gnome-extension/tests/shell-smoke.sh`, through the
//! same store code the daemon uses, and prints where the thumbnails of its images are.
//!
//! The history is the one the `XDG_*` variables point to. So that a run by mistake cannot write
//! into a real history, the directory it has to be in is an argument, and a history that already
//! exists is refused.

#[cfg(not(target_os = "macos"))]
mod seed {
    use anyhow::{bail, ensure, Context};
    use clio_core::config::Config;
    use clio_core::paths::Paths;
    use clio_core::store::{Ingest, Store};
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// A gradient with a dark diagonal band. A picture drawn stretched would show it.
    fn png(width: u32, height: u32) -> anyhow::Result<Vec<u8>> {
        let img = image::RgbImage::from_fn(width, height, |x, y| {
            let (x, y, w, h) = (x as f64, y as f64, width as f64, height as f64);
            if (x * h - y * w).abs() < w * h * 0.06 {
                image::Rgb([40, 40, 60])
            } else {
                image::Rgb([(255.0 * x / w) as u8, 180, (255.0 * y / h) as u8])
            }
        });
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut buf, image::ImageFormat::Png)?;
        Ok(buf.into_inner())
    }

    fn inserted(ingest: Ingest) -> anyhow::Result<i64> {
        match ingest {
            Ingest::Inserted(id) => Ok(id),
            other => bail!("the store did not take a seed item: {other:?}"),
        }
    }

    fn text(store: &mut Store, text: &str, at: i64) -> anyhow::Result<i64> {
        inserted(store.ingest_text(text, "text/plain", at)?)
    }

    /// Stores a picture of this size and returns the path of its thumbnail.
    fn image(store: &mut Store, width: u32, height: u32, at: i64) -> anyhow::Result<PathBuf> {
        let bytes = png(width, height)?;
        inserted(store.ingest_image(&bytes, None, "image/png", at)?)?;
        let thumb = store.thumb_path(&Store::hash_bytes(&bytes));
        ensure!(
            thumb.is_file(),
            "no thumbnail was written for {width}x{height}"
        );
        Ok(thumb)
    }

    pub fn run() -> anyhow::Result<()> {
        let root = std::env::args_os()
            .nth(1)
            .context("usage: shell_smoke_seed <directory the history must be in>")?;
        let root = Path::new(&root).canonicalize()?;
        let paths = Paths::resolve();
        let data_dir = std::path::absolute(&paths.data_dir)?;
        ensure!(
            data_dir.starts_with(&root),
            "the history at {} is not inside {}",
            data_dir.display(),
            root.display()
        );
        ensure!(
            !paths.db_file.exists(),
            "{} already exists",
            paths.db_file.display()
        );

        let mut store = Store::open(&paths, Config::default())?;
        // Oldest first. The menu shows ten rows, so the first five are found only by a search.
        let start = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64 - 1000;
        let mut at = start;
        let mut next = || {
            at += 10;
            at
        };
        text(&mut store, "ancient history entry", next())?;
        text(&mut store, "also older than the ten", next())?;
        text(&mut store, "one more that is old", next())?;
        text(&mut store, "note one", next())?;
        text(&mut store, "note two", next())?;
        let pinned = text(&mut store, "Tom & Jerry 100% _done_", next())?;
        text(&mut store, "hello   world\nsecond line", next())?;
        let wide = image(&mut store, 1600, 120, next())?;
        let tall = image(&mut store, 400, 300, next())?;
        let broken = image(&mut store, 640, 200, next())?;
        let missing = image(&mut store, 500, 250, next())?;
        let tiny = image(&mut store, 30, 20, next())?;
        text(&mut store, "note three", next())?;
        text(
            &mut store,
            "The quick brown fox jumps over the lazy dog and then keeps running far away from here",
            next(),
        )?;
        text(&mut store, "newest note", next())?;
        store.set_pinned(pinned, true)?;

        // Two rows that must fall back to their text: a thumbnail that is not a picture, and one
        // that is gone.
        std::fs::write(&broken, "this is not a picture\n")?;
        std::fs::remove_file(&missing)?;

        let manifest = serde_json::json!({
            "wide": wide, "tall": tall, "tiny": tiny, "broken": broken, "missing": missing,
        });
        println!("{manifest}");
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
fn main() -> anyhow::Result<()> {
    seed::run()
}

// The test it belongs to runs a GNOME Shell. On a Mac there is nothing to seed.
#[cfg(target_os = "macos")]
fn main() {}
