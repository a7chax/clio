//! What the clio GNOME Shell extension asks of the daemon. The extension only draws the menu, so
//! the rows and their labels are made here. This module is not compiled for macOS.

use crate::daemon::AppState;
use crate::ipc::Response;
use serde_json::{json, Value};
use std::io::{BufReader, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// One connected extension. While any exists the tray icon is hidden, or not made if it was not
/// there yet, so there is one clio icon.
pub struct Attachment {
    state: Arc<AppState>,
}

impl Attachment {
    pub fn new(state: Arc<AppState>) -> Self {
        state.attached.fetch_add(1, Ordering::SeqCst);
        crate::tray::sync_async(&state);
        Self { state }
    }
}

impl Drop for Attachment {
    fn drop(&mut self) {
        self.state.attached.fetch_sub(1, Ordering::SeqCst);
        crate::tray::sync_async(&self.state);
    }
}

/// Serves an `attach` request: answers, then stays attached until the client closes the
/// connection or sends anything. `reader` reads from `stream`.
pub fn attach(
    id: u64,
    mut stream: UnixStream,
    mut reader: BufReader<UnixStream>,
    state: Arc<AppState>,
) -> anyhow::Result<()> {
    // Dropped on every way out, so the tray icon returns however the connection ends.
    let _attachment = Attachment::new(state);
    let response = Response {
        id,
        ok: true,
        data: Some(Value::Null),
        error: None,
    };
    // The extension stays connected for as long as it is enabled. The request's timeout would
    // end that after five seconds. It is cleared before the reply goes out, so that whoever has
    // read the reply can rely on it.
    stream.set_read_timeout(None)?;
    let mut payload = serde_json::to_vec(&response)?;
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;

    let mut byte = [0u8; 1];
    while matches!(reader.read(&mut byte), Err(err) if err.kind() == ErrorKind::Interrupted) {}
    Ok(())
}

/// Everything the extension's menu shows: the rows that match `query`, and the state of the rows
/// below them. Fields may be added; the extension that is running can be older than the daemon.
pub fn menu(state: &Arc<AppState>, query: &str) -> anyhow::Result<Value> {
    let (rows, paused) = {
        let store = state.store.lock().unwrap();
        (
            store.list(query, crate::tray::MENU_ITEMS)?,
            store.is_paused().unwrap_or(false),
        )
    };
    let items: Vec<Value> = rows
        .iter()
        .map(|item| {
            // The Shell would read a relative path from its own directory. The file may be
            // missing; the extension then shows the label.
            let thumb = (item.thumb_path.as_deref())
                .and_then(|path| std::path::absolute(path).ok())
                .and_then(|path| path.to_str().map(str::to_string));
            json!({
                "id": item.id,
                "kind": item.kind.as_str(),
                "label": crate::tray::row_label(item),
                "pinned": item.pinned,
                "thumb": thumb,
            })
        })
        .collect();
    Ok(json!({
        "items": items,
        "paused": paused,
        "autostart": crate::autostart::is_enabled(&state.paths.autostart_file),
        "warning": state.watcher.last_error.lock().unwrap().clone(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::{handle_connection, handle_request};
    use crate::ipc::Request;
    use crate::tray::MainCmd;
    use clio_core::store::{Ingest, Store};
    use clio_core::{config::Config, paths::Paths};
    use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::time::Duration;

    fn state() -> (tempfile::TempDir, Arc<AppState>) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_root(dir.path());
        let store = Store::open(&paths, Config::default()).unwrap();
        (dir, Arc::new(AppState::new(paths, store)))
    }

    fn png() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(6, 4, image::Rgba([200, 100, 50, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    fn add_text(state: &AppState, text: &str, now: i64) -> i64 {
        match (state.store.lock().unwrap()).ingest_text(text, "text/plain", now) {
            Ok(Ingest::Inserted(id)) => id,
            other => panic!("{text:?} was not stored: {other:?}"),
        }
    }

    /// A text and a newer image, with the text pinned. Returns their ids.
    fn text_and_image(state: &AppState) -> (i64, i64) {
        let text = add_text(state, "a\n  b", 1);
        let mut store = state.store.lock().unwrap();
        let image = match store.ingest_image(&png(), None, "image/png", 2) {
            Ok(Ingest::Inserted(id)) => id,
            other => panic!("the image was not stored: {other:?}"),
        };
        store.set_pinned(text, true).unwrap();
        (text, image)
    }

    fn request(op: &str, arg: Option<&str>) -> Request {
        Request {
            id: 7,
            op: op.into(),
            arg: arg.map(str::to_string),
            token: None,
        }
    }

    #[test]
    fn menu_lists_pinned_first_with_labels_and_thumbs() {
        let (_dir, state) = state();
        let (text, image) = text_and_image(&state);

        let reply = menu(&state, "").unwrap();
        let items = reply["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);

        assert_eq!(
            items[0],
            json!({"id": text, "kind": "text", "label": "a b", "pinned": true, "thumb": null})
        );

        assert_eq!(items[1]["id"], json!(image));
        assert_eq!(items[1]["kind"], "image");
        assert_eq!(items[1]["pinned"], false);
        let label = items[1]["label"].as_str().unwrap();
        assert!(label.starts_with("Image  ·  "), "{label}");
        let thumb = Path::new(items[1]["thumb"].as_str().unwrap());
        assert!(thumb.is_absolute(), "{}", thumb.display());
        assert_eq!(thumb.extension().unwrap(), "png");
        assert!(thumb.exists());

        assert_eq!(reply["paused"], false);
        assert_eq!(reply["autostart"], false);
        assert_eq!(reply["warning"], Value::Null);
    }

    #[test]
    fn menu_search_filters_text_only() {
        let (_dir, state) = state();
        let (text, _image) = text_and_image(&state);

        let reply = menu(&state, "b").unwrap();
        let items = reply["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], json!(text));

        assert_eq!(menu(&state, "zzz").unwrap()["items"], json!([]));
    }

    #[test]
    fn menu_search_treats_special_characters_literally() {
        let (_dir, state) = state();
        add_text(&state, "plain", 1);
        let special = add_text(&state, "100% _done_ \\ \"q\" 🙂", 2);

        for query in ["%", "_done_", "\\", "\"", "🙂"] {
            let reply = menu(&state, query).unwrap();
            let ids: Vec<&Value> = (reply["items"].as_array().unwrap().iter())
                .map(|item| &item["id"])
                .collect();
            assert_eq!(ids, [&json!(special)], "query {query:?}");
        }

        // A pasted newline is a space between two words, not an error.
        let reply = menu(&state, "a\nb").unwrap();
        assert_eq!(reply["items"], json!([]));
        let reply = menu(&state, "100%\n🙂").unwrap();
        assert_eq!(reply["items"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn menu_reports_paused_and_warning() {
        let (_dir, state) = state();
        state
            .set_paused(&mut state.store.lock().unwrap(), true)
            .unwrap();
        *state.watcher.last_error.lock().unwrap() = Some("no clipboard".into());

        let reply = menu(&state, "").unwrap();
        assert_eq!(reply["paused"], true);
        assert_eq!(reply["warning"], "no clipboard");
        assert_eq!(reply["items"], json!([]));
    }

    #[test]
    fn menu_keeps_at_most_ten_rows() {
        let (_dir, state) = state();
        for n in 1..=12 {
            add_text(&state, &format!("text {n}"), n);
        }

        let reply = menu(&state, "").unwrap();
        let items = reply["items"].as_array().unwrap();
        assert_eq!(items.len(), 10);
        assert_eq!(items[0]["label"], "text 12");
        assert_eq!(items[9]["label"], "text 3");
        let reply = menu(&state, "text").unwrap();
        assert_eq!(reply["items"].as_array().unwrap().len(), 10);
    }

    #[test]
    fn requests_reach_the_new_operations() {
        let (_dir, state) = state();
        add_text(&state, "hello world", 1);
        add_text(&state, "other", 2);

        let reply = handle_request(request("menu", None), &state);
        assert!(reply.ok, "{:?}", reply.error);
        assert_eq!(reply.id, 7);
        assert_eq!(reply.data.unwrap()["items"].as_array().unwrap().len(), 2);

        let reply = handle_request(request("menu", Some("hello")), &state);
        let data = reply.data.unwrap();
        assert_eq!(data["items"].as_array().unwrap().len(), 1);
        assert_eq!(data["items"][0]["label"], "hello world");

        // The autostart file is under the temporary root.
        let reply = handle_request(request("autostart", None), &state);
        assert_eq!(reply.data, Some(json!(true)), "{:?}", reply.error);
        assert!(state.paths.autostart_file.exists());
        assert_eq!(menu(&state, "").unwrap()["autostart"], true);
        let reply = handle_request(request("autostart", None), &state);
        assert_eq!(reply.data, Some(json!(false)), "{:?}", reply.error);
        assert!(!state.paths.autostart_file.exists());
    }

    fn attached(state: &AppState) -> usize {
        state.attached.load(Ordering::SeqCst)
    }

    #[test]
    fn attachments_are_counted() {
        let (_dir, state) = state();
        let (tx, rx) = mpsc::channel();
        *state.main_tx.lock().unwrap() = Some(tx);
        // Each change asks the main thread once to show or hide the tray icon.
        let refreshes = || {
            let asked: Vec<MainCmd> = rx.try_iter().collect();
            assert!(asked.iter().all(|cmd| matches!(cmd, MainCmd::Refresh)));
            asked.len()
        };

        let first = Attachment::new(state.clone());
        assert_eq!((attached(&state), refreshes()), (1, 1));
        let second = Attachment::new(state.clone());
        assert_eq!((attached(&state), refreshes()), (2, 1));
        drop(first);
        assert_eq!((attached(&state), refreshes()), (1, 1));
        drop(second);
        assert_eq!((attached(&state), refreshes()), (0, 1));
    }

    /// Sends `attach` to a connection handler on its own thread, and reads the reply.
    fn attach_over_a_socket(
        state: &Arc<AppState>,
    ) -> (UnixStream, std::thread::JoinHandle<anyhow::Result<()>>) {
        let (mut client, server) = UnixStream::pair().unwrap();
        // The handler's end of the connection, to look at its read timeout.
        let probe = server.try_clone().unwrap();
        let handler = {
            let state = state.clone();
            std::thread::spawn(move || handle_connection(server, state))
        };
        client.write_all(b"{\"id\":3,\"op\":\"attach\"}\n").unwrap();
        let mut line = String::new();
        BufReader::new(&client).read_line(&mut line).unwrap();
        assert_eq!(
            line,
            "{\"id\":3,\"ok\":true,\"data\":null,\"error\":null}\n"
        );
        // With the request's timeout left on, the daemon would end the attachment after five
        // seconds, and the extension's icon would go away for the rest of the session.
        assert_eq!(probe.read_timeout().unwrap(), None);
        (client, handler)
    }

    #[test]
    fn attach_holds_until_the_client_closes() {
        let (_dir, state) = state();
        let (mut client, handler) = attach_over_a_socket(&state);
        assert_eq!(attached(&state), 1);

        // The daemon sends nothing more and does not close the connection.
        client
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let err = client.read(&mut [0u8; 1]).unwrap_err();
        assert!(
            matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            "{err}"
        );
        assert_eq!(attached(&state), 1);

        drop(client);
        handler.join().unwrap().unwrap();
        assert_eq!(attached(&state), 0);
    }

    #[test]
    fn attach_ends_when_the_client_sends_anything() {
        let (_dir, state) = state();
        let (mut client, handler) = attach_over_a_socket(&state);
        assert_eq!(attached(&state), 1);

        client.write_all(b"x").unwrap();
        handler.join().unwrap().unwrap();
        assert_eq!(attached(&state), 0);
        assert_eq!(client.read(&mut [0u8; 1]).unwrap(), 0);
    }

    #[test]
    fn a_request_on_a_connection_is_still_answered_and_closed() {
        let (_dir, state) = state();
        let (mut client, server) = UnixStream::pair().unwrap();
        let handler = {
            let state = state.clone();
            std::thread::spawn(move || handle_connection(server, state))
        };
        client.write_all(b"{\"id\":4,\"op\":\"menu\"}\n").unwrap();
        let mut reply = String::new();
        client.read_to_string(&mut reply).unwrap();
        handler.join().unwrap().unwrap();

        let reply: Value = serde_json::from_str(reply.trim()).unwrap();
        assert_eq!(reply["id"], 4);
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["data"]["items"], json!([]));
        assert_eq!(attached(&state), 0);
    }
}
