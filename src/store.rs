use crate::config::Config;
use crate::paths::Paths;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Image,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Image => "image",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "image" => Kind::Image,
            _ => Kind::Text,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Item {
    pub id: i64,
    pub hash: String,
    pub kind: Kind,
    pub mime: String,
    pub text: Option<String>,
    pub blob_path: Option<PathBuf>,
    pub thumb_path: Option<PathBuf>,
    pub bytes: i64,
    pub created_at: i64,
    pub last_seen: i64,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ingest {
    Inserted(i64),
    Duplicate(i64),
    Skipped(&'static str),
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub items: i64,
    pub pinned: i64,
    pub bytes: i64,
    pub paused: bool,
    pub last_capture_at: i64,
    pub last_capture_kind: String,
}

struct Victim {
    hash: String,
    ext: Option<String>,
}

pub struct Store {
    conn: Connection,
    config: Config,
    blobs_dir: PathBuf,
    thumbs_dir: PathBuf,
}

impl Store {
    pub fn open(paths: &Paths, config: Config) -> anyhow::Result<Self> {
        paths.ensure()?;
        let conn = Connection::open(&paths.db_file)?;
        let _: String = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version == 0 {
            conn.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    hash TEXT NOT NULL UNIQUE,
                    kind TEXT NOT NULL,
                    mime TEXT NOT NULL,
                    text TEXT,
                    blob_ext TEXT,
                    bytes INTEGER NOT NULL,
                    created_at INTEGER NOT NULL,
                    last_seen INTEGER NOT NULL,
                    pinned INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX IF NOT EXISTS idx_items_order
                    ON items(pinned DESC, last_seen DESC, id DESC);
                CREATE TABLE IF NOT EXISTS meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                PRAGMA user_version = 1;
                ",
            )?;
        } else if version > 1 {
            anyhow::bail!("history database version {version} is newer than this build");
        }
        Ok(Self {
            conn,
            config,
            blobs_dir: paths.blobs_dir.clone(),
            thumbs_dir: paths.thumbs_dir.clone(),
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn hash_bytes(bytes: &[u8]) -> String {
        blake3::hash(bytes).to_hex().to_string()
    }

    pub fn blob_path(&self, hash: &str, ext: &str) -> PathBuf {
        self.blobs_dir.join(format!("{hash}.{ext}"))
    }

    pub fn thumb_path(&self, hash: &str) -> PathBuf {
        self.thumbs_dir.join(format!("{hash}.png"))
    }

    pub fn ingest_text(&mut self, text: &str, mime: &str, now: i64) -> anyhow::Result<Ingest> {
        let bytes = text.as_bytes();
        if bytes.len() > self.config.max_text_bytes {
            return Ok(Ingest::Skipped("text over item cap"));
        }
        if text.is_empty() {
            return Ok(Ingest::Skipped("empty text"));
        }
        let hash = Self::hash_bytes(bytes);
        self.ingest_common(
            &hash,
            Kind::Text,
            mime,
            None,
            bytes.len() as i64,
            Some(text),
            now,
        )
    }

    /// Whether `ingest_image` would store this image, and so need a thumbnail for it.
    pub fn needs_thumbnail(&self, bytes: &[u8]) -> anyhow::Result<bool> {
        if bytes.len() > self.config.max_image_bytes || self.is_paused()? {
            return Ok(false);
        }
        let known: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM items WHERE hash = ?1)",
            params![Self::hash_bytes(bytes)],
            |row| row.get(0),
        )?;
        Ok(!known)
    }

    /// Pass the result of `make_thumbnail` to keep that slow step away from the store's lock;
    /// without it, the thumbnail is made here.
    pub fn ingest_image(
        &mut self,
        bytes: &[u8],
        thumbnail: Option<Vec<u8>>,
        mime: &str,
        now: i64,
    ) -> anyhow::Result<Ingest> {
        if bytes.len() > self.config.max_image_bytes {
            return Ok(Ingest::Skipped("image over item cap"));
        }
        let ext = match mime {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            _ => return Ok(Ingest::Skipped("unsupported image type")),
        };
        let hash = Self::hash_bytes(bytes);
        if let Some(id) = self.dedupe(&hash, now)? {
            return Ok(Ingest::Duplicate(id));
        }

        let blob = self.blob_path(&hash, ext);
        if let Err(err) = write_atomic(&blob, bytes) {
            return Err(err.into());
        }
        let thumb = self.thumb_path(&hash);
        let written = thumbnail
            .map_or_else(|| make_thumbnail(bytes), Ok)
            .and_then(|png| Ok(write_atomic(&thumb, &png)?));
        if let Err(err) = written {
            log::warn!("thumbnail failed for {hash}: {err}");
        }

        match self.ingest_common(
            &hash,
            Kind::Image,
            mime,
            Some(ext.to_string()),
            bytes.len() as i64,
            None,
            now,
        ) {
            Ok(Ingest::Inserted(id)) => Ok(Ingest::Inserted(id)),
            Ok(Ingest::Duplicate(id)) => {
                let _ = fs::remove_file(&blob);
                let _ = fs::remove_file(&thumb);
                Ok(Ingest::Duplicate(id))
            }
            Ok(Ingest::Skipped(reason)) => {
                let _ = fs::remove_file(&blob);
                let _ = fs::remove_file(&thumb);
                Ok(Ingest::Skipped(reason))
            }
            Err(err) => {
                let _ = fs::remove_file(&blob);
                let _ = fs::remove_file(&thumb);
                Err(err)
            }
        }
    }

    fn dedupe(&self, hash: &str, now: i64) -> anyhow::Result<Option<i64>> {
        let id: Option<i64> = self
            .conn
            .query_row("SELECT id FROM items WHERE hash = ?1", params![hash], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(id) = id {
            self.conn.execute(
                "UPDATE items SET last_seen = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            Ok(Some(id))
        } else {
            Ok(None)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ingest_common(
        &mut self,
        hash: &str,
        kind: Kind,
        mime: &str,
        ext: Option<String>,
        bytes: i64,
        text: Option<&str>,
        now: i64,
    ) -> anyhow::Result<Ingest> {
        if let Some(id) = self.dedupe(hash, now)? {
            return Ok(Ingest::Duplicate(id));
        }

        let tx = self.conn.transaction()?;
        let victims = sweep_tx(&tx, &self.config, now, bytes, 1)?;
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))?;
        let total: i64 = tx.query_row("SELECT COALESCE(SUM(bytes), 0) FROM items", [], |r| {
            r.get(0)
        })?;
        let over_count = self.config.max_items > 0 && count + 1 > self.config.max_items as i64;
        let over_bytes =
            self.config.max_total_bytes > 0 && total + bytes > self.config.max_total_bytes as i64;
        if over_count || over_bytes {
            tx.rollback()?;
            unlink_victims(&self.blobs_dir, &self.thumbs_dir, &victims);
            return Ok(Ingest::Skipped("history full"));
        }

        tx.execute(
            "INSERT INTO items
                (hash, kind, mime, text, blob_ext, bytes, created_at, last_seen, pinned)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 0)",
            params![hash, kind.as_str(), mime, text, ext, bytes, now],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('last_capture_at', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![now.to_string()],
        )?;
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('last_capture_kind', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![kind.as_str()],
        )?;
        tx.commit()?;
        unlink_victims(&self.blobs_dir, &self.thumbs_dir, &victims);
        Ok(Ingest::Inserted(id))
    }

    /// The newest items, pinned ones first. A `query` keeps the texts that contain its words in
    /// that order, whatever is between them, so a text that spans lines is found too.
    pub fn list(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Item>> {
        let pattern = like_pattern(query);
        let limit = limit.clamp(1, 1000) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT id, hash, kind, mime, text, blob_ext, bytes, created_at, last_seen, pinned
             FROM items
             WHERE (?1 = '' OR (kind = 'text' AND text LIKE ?1 ESCAPE '\\'))
             ORDER BY pinned DESC, last_seen DESC, id DESC
             LIMIT ?2",
        )?;
        let blobs = self.blobs_dir.clone();
        let thumbs = self.thumbs_dir.clone();
        let rows = stmt.query_map(params![pattern, limit], |row| {
            row_to_item(row, &blobs, &thumbs)
        })?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn get(&self, id: i64) -> anyhow::Result<Option<Item>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, hash, kind, mime, text, blob_ext, bytes, created_at, last_seen, pinned
             FROM items WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        Ok(Some(row_to_item(row, &self.blobs_dir, &self.thumbs_dir)?))
    }

    pub fn set_pinned(&mut self, id: i64, pinned: bool) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE items SET pinned = ?1 WHERE id = ?2",
            params![pinned as i64, id],
        )?;
        Ok(())
    }

    pub fn delete(&mut self, id: i64) -> anyhow::Result<bool> {
        let victim: Option<(String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT hash, blob_ext FROM items WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((hash, ext)) = victim else {
            return Ok(false);
        };
        self.conn
            .execute("DELETE FROM items WHERE id = ?1", params![id])?;
        if let Some(ext) = ext {
            let _ = fs::remove_file(self.blob_path(&hash, &ext));
            let _ = fs::remove_file(self.thumb_path(&hash));
        }
        Ok(true)
    }

    pub fn clear_all(&mut self) -> anyhow::Result<usize> {
        let mut stmt = self
            .conn
            .prepare("SELECT hash, blob_ext FROM items WHERE blob_ext IS NOT NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut victims = Vec::new();
        for row in rows {
            let (hash, ext) = row?;
            victims.push(Victim {
                hash,
                ext: Some(ext),
            });
        }
        drop(stmt);
        let removed = self.conn.execute("DELETE FROM items", [])?;
        unlink_victims(&self.blobs_dir, &self.thumbs_dir, &victims);
        Ok(removed)
    }

    pub fn sweep(&mut self, now: i64) -> anyhow::Result<usize> {
        let tx = self.conn.transaction()?;
        let victims = sweep_tx(&tx, &self.config, now, 0, 0)?;
        let removed = victims.len();
        tx.commit()?;
        unlink_victims(&self.blobs_dir, &self.thumbs_dir, &victims);
        Ok(removed)
    }

    pub fn stats(&self) -> anyhow::Result<Stats> {
        let items: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))?;
        let pinned: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM items WHERE pinned = 1", [], |r| {
                    r.get(0)
                })?;
        let bytes: i64 =
            self.conn
                .query_row("SELECT COALESCE(SUM(bytes), 0) FROM items", [], |r| {
                    r.get(0)
                })?;
        let paused = self.is_paused()?;
        let last_capture_at = self
            .meta("last_capture_at")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let last_capture_kind = self.meta("last_capture_kind")?.unwrap_or_default();
        Ok(Stats {
            items,
            pinned,
            bytes,
            paused,
            last_capture_at,
            last_capture_kind,
        })
    }

    pub fn is_paused(&self) -> anyhow::Result<bool> {
        Ok(self.meta("paused")?.as_deref() == Some("1"))
    }

    pub fn set_paused(&mut self, paused: bool) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES ('paused', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![if paused { "1" } else { "0" }],
        )?;
        Ok(())
    }

    fn meta(&self, key: &str) -> anyhow::Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }
}

fn row_to_item(row: &Row<'_>, blobs: &Path, thumbs: &Path) -> rusqlite::Result<Item> {
    let kind_s: String = row.get(2)?;
    let kind = Kind::from_str(&kind_s);
    let hash: String = row.get(1)?;
    let blob_ext: Option<String> = row.get(5)?;
    Ok(Item {
        id: row.get(0)?,
        hash: hash.clone(),
        kind,
        mime: row.get(3)?,
        text: row.get(4)?,
        blob_path: blob_ext.map(|ext| blobs.join(format!("{hash}.{ext}"))),
        thumb_path: if kind == Kind::Image {
            Some(thumbs.join(format!("{hash}.png")))
        } else {
            None
        },
        bytes: row.get(6)?,
        created_at: row.get(7)?,
        last_seen: row.get(8)?,
        pinned: row.get::<_, i64>(9)? != 0,
    })
}

fn sweep_tx(
    tx: &rusqlite::Transaction<'_>,
    config: &Config,
    now: i64,
    incoming_bytes: i64,
    incoming_count: i64,
) -> rusqlite::Result<Vec<Victim>> {
    let mut victims = Vec::new();
    if config.retention_days > 0 {
        let cutoff = now - (config.retention_days as i64) * 86_400;
        let mut stmt =
            tx.prepare("SELECT hash, blob_ext FROM items WHERE pinned = 0 AND created_at < ?1")?;
        let rows = stmt.query_map(params![cutoff], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        for row in rows {
            let (hash, ext) = row?;
            victims.push(Victim { hash, ext });
        }
        drop(stmt);
        tx.execute(
            "DELETE FROM items WHERE pinned = 0 AND created_at < ?1",
            params![cutoff],
        )?;
    }

    let mut count: i64 = tx.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))?;
    let mut total: i64 = tx.query_row("SELECT COALESCE(SUM(bytes), 0) FROM items", [], |r| {
        r.get(0)
    })?;
    loop {
        let over_count = config.max_items > 0 && count + incoming_count > config.max_items as i64;
        let over_bytes =
            config.max_total_bytes > 0 && total + incoming_bytes > config.max_total_bytes as i64;
        if !over_count && !over_bytes {
            break;
        }
        let oldest: Option<(i64, String, Option<String>, i64)> = tx
            .query_row(
                "SELECT id, hash, blob_ext, bytes FROM items
                 WHERE pinned = 0 ORDER BY last_seen ASC, id ASC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((id, hash, ext, bytes)) = oldest else {
            break;
        };
        tx.execute("DELETE FROM items WHERE id = ?1", params![id])?;
        victims.push(Victim { hash, ext });
        count -= 1;
        total -= bytes;
    }
    Ok(victims)
}

fn unlink_victims(blobs_dir: &Path, thumbs_dir: &Path, victims: &[Victim]) {
    for v in victims {
        if let Some(ext) = &v.ext {
            let _ = fs::remove_file(blobs_dir.join(format!("{}.{}", v.hash, ext)));
            let _ = fs::remove_file(thumbs_dir.join(format!("{}.png", v.hash)));
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    {
        use std::io::Write;
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Empty when there is nothing to search for.
fn like_pattern(query: &str) -> String {
    let mut pattern = String::new();
    for word in query.split_whitespace() {
        pattern.push('%');
        for ch in word.chars() {
            if matches!(ch, '%' | '_' | '\\') {
                pattern.push('\\');
            }
            pattern.push(ch);
        }
    }
    if !pattern.is_empty() {
        pattern.push('%');
    }
    pattern
}

/// A small file can describe an enormous picture, and decoding it takes 3 or 4 bytes per pixel.
/// An 8K screenshot has 33 million.
pub const MAX_PIXELS: u64 = 100_000_000;

/// Pixels. Twice the size of a macOS menu preview, so it is sharp on a Retina display.
const THUMB_MAX: (u32, u32) = (680, 80);

/// A small PNG of the image. Slow for large images, because it has to decode them.
pub fn make_thumbnail(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    let reader = || image::ImageReader::new(Cursor::new(bytes)).with_guessed_format();
    let (width, height) = reader()?.into_dimensions()?;
    anyhow::ensure!(
        u64::from(width) * u64::from(height) <= MAX_PIXELS,
        "{width}x{height} is too large to decode"
    );
    let img = reader()?.decode()?;
    let (max_width, max_height) = THUMB_MAX;
    let thumb = if img.width() > max_width || img.height() > max_height {
        img.thumbnail(max_width, max_height)
    } else {
        img
    };
    let mut buf = Cursor::new(Vec::new());
    thumb.write_to(&mut buf, image::ImageFormat::Png)?;
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use tempfile::tempdir;

    fn store(config: Config) -> (tempfile::TempDir, Store) {
        let dir = tempdir().unwrap();
        let paths = Paths::for_root(dir.path());
        let store = Store::open(&paths, config).unwrap();
        (dir, store)
    }

    fn png_bytes() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 100, 50, 255]));
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn dedupe_updates_recency_not_creation() {
        let (_dir, mut s) = store(Config::default());
        let a = s.ingest_text("alpha", "text/plain", 100).unwrap();
        assert!(matches!(a, Ingest::Inserted(_)));
        let b = s.ingest_text("alpha", "text/plain", 200).unwrap();
        assert!(matches!(b, Ingest::Duplicate(_)));
        let rows = s.list("", 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].created_at, 100);
        assert_eq!(rows[0].last_seen, 200);
    }

    #[test]
    fn retention_expires_by_creation_time_even_if_recopied() {
        let cfg = Config {
            retention_days: 1,
            ..Config::default()
        };
        let (_dir, mut s) = store(cfg);
        s.ingest_text("secret", "text/plain", 1_000).unwrap();
        // recopy on day 5 updates last_seen but not created_at
        s.ingest_text("secret", "text/plain", 5 * 86_400).unwrap();
        s.sweep(5 * 86_400 + 1).unwrap();
        assert!(s.list("", 10).unwrap().is_empty());
    }

    #[test]
    fn pins_survive_retention_and_eviction() {
        let cfg = Config {
            retention_days: 1,
            max_items: 1,
            ..Config::default()
        };
        let (_dir, mut s) = store(cfg);
        let pinned = match s.ingest_text("keep", "text/plain", 1_000).unwrap() {
            Ingest::Inserted(id) => id,
            _ => panic!(),
        };
        s.set_pinned(pinned, true).unwrap();
        s.sweep(100 * 86_400).unwrap();
        assert_eq!(s.list("", 10).unwrap().len(), 1);
        let second = s.ingest_text("new", "text/plain", 100 * 86_400).unwrap();
        assert!(matches!(second, Ingest::Skipped(_)));
    }

    #[test]
    fn count_cap_evicts_oldest_unpinned() {
        let cfg = Config {
            max_items: 2,
            retention_days: 0,
            ..Config::default()
        };
        let (_dir, mut s) = store(cfg);
        s.ingest_text("one", "text/plain", 1).unwrap();
        s.ingest_text("two", "text/plain", 2).unwrap();
        s.ingest_text("three", "text/plain", 3).unwrap();
        let rows = s.list("", 10).unwrap();
        let texts: Vec<&str> = rows.iter().filter_map(|i| i.text.as_deref()).collect();
        assert_eq!(texts, vec!["three", "two"]);
    }

    #[test]
    fn search_matches_substring_and_skips_images() {
        let (_dir, mut s) = store(Config::default());
        s.ingest_text("hello world", "text/plain", 1).unwrap();
        s.ingest_image(&png_bytes(), None, "image/png", 2).unwrap();
        assert_eq!(s.list("world", 10).unwrap().len(), 1);
        assert_eq!(s.list("", 10).unwrap().len(), 2);
        assert_eq!(s.list("image", 10).unwrap().len(), 0);
    }

    #[test]
    fn image_blob_and_thumb_are_written_and_deleted() {
        let (dir, mut s) = store(Config::default());
        let bytes = png_bytes();
        let id = match s.ingest_image(&bytes, None, "image/png", 10).unwrap() {
            Ingest::Inserted(id) => id,
            _ => panic!(),
        };
        let item = s.get(id).unwrap().unwrap();
        assert!(item.blob_path.as_ref().unwrap().exists());
        assert!(item.thumb_path.as_ref().unwrap().exists());
        assert!(s.delete(id).unwrap());
        assert!(!item.blob_path.unwrap().exists());
        assert!(!item.thumb_path.unwrap().exists());
        drop(dir);
    }

    #[test]
    fn thumbnails_fit_the_preview_and_are_never_enlarged() {
        let (_dir, mut s) = store(Config::default());
        for (size, expected) in [
            ((1360, 160), (680, 80)),
            ((400, 800), (40, 80)),
            ((30, 20), (30, 20)),
        ] {
            let mut png = Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(size.0, size.1)
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            // Made in advance, as the clipboard thread does.
            assert!(s.needs_thumbnail(png.get_ref()).unwrap());
            let thumb = make_thumbnail(png.get_ref()).unwrap();
            s.ingest_image(png.get_ref(), Some(thumb), "image/png", 1)
                .unwrap();
            assert!(!s.needs_thumbnail(png.get_ref()).unwrap());
            let thumb = s.thumb_path(&Store::hash_bytes(png.get_ref()));
            assert_eq!(image::image_dimensions(thumb).unwrap(), expected);
        }
    }

    #[test]
    fn an_enormous_picture_is_kept_but_not_decoded() {
        // The start of a PNG that claims to be 20000 by 20000 pixels.
        let png = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\
                    \x49\x48\x44\x52\x00\x00\x4e\x20\x00\x00\x4e\x20\x08\x02\x00\x00\x00\
                    \x6c\x12\xd1\x6e\x00\x00\x00\x08\
                    \x49\x44\x41\x54\x78\x9c\x03\x00\x00\x00\x00\x01\x48\x06\x89\xd2";
        let err = make_thumbnail(png).unwrap_err().to_string();
        assert!(err.contains("too large"), "{err}");

        let (_dir, mut s) = store(Config::default());
        s.ingest_image(png, None, "image/png", 1).unwrap();
        let rows = s.list("", 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(!s.thumb_path(&rows[0].hash).exists());
    }

    #[test]
    fn search_matches_what_the_user_typed() {
        let (_dir, mut s) = store(Config::default());
        for (now, text) in [
            (1, "git rebase\n    --onto main"),
            (2, "100% done"),
            (3, "1000 done"),
            (4, "snake_case"),
            (5, "snakeXcase"),
            (6, r"C:\temp"),
        ] {
            s.ingest_text(text, "text/plain", now).unwrap();
        }
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        s.ingest_image(png.get_ref(), None, "image/png", 7).unwrap();

        let found = |query: &str| -> Vec<String> {
            let rows = s.list(query, 10).unwrap();
            rows.into_iter().filter_map(|row| row.text).collect()
        };
        assert_eq!(found("REBASE --onto"), ["git rebase\n    --onto main"]);
        assert_eq!(found("100%"), ["100% done"]);
        assert_eq!(found("e_c"), ["snake_case"]);
        assert_eq!(found(r"c:\t"), [r"C:\temp"]);
        assert_eq!(found("done "), ["1000 done", "100% done"]);
        assert!(found("missing").is_empty());
        // A blank search is no search: images are listed again.
        assert_eq!(s.list("  ", 10).unwrap().len(), 7);
        assert!(s
            .list("done", 10)
            .unwrap()
            .iter()
            .all(|row| row.kind == Kind::Text));
    }

    #[test]
    fn text_over_item_cap_is_skipped() {
        let cfg = Config {
            max_text_bytes: 4,
            ..Config::default()
        };
        let (_dir, mut s) = store(cfg);
        assert_eq!(
            s.ingest_text("12345", "text/plain", 1).unwrap(),
            Ingest::Skipped("text over item cap")
        );
    }

    #[test]
    fn pause_state_persists() {
        let (_dir, mut s) = store(Config::default());
        assert!(!s.is_paused().unwrap());
        s.set_paused(true).unwrap();
        assert!(s.stats().unwrap().paused);
        s.set_paused(false).unwrap();
        assert!(!s.is_paused().unwrap());
    }
}
