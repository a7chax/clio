// How the extension talks to the clio daemon: one JSON line per request over clio's unix socket.
//
// Only Gio and GLib are used, so this file also runs under plain gjs (see tests/). Nothing here
// blocks: GNOME Shell runs extensions on the thread that draws the desktop.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

Gio._promisify(Gio.SocketClient.prototype, 'connect_async');
Gio._promisify(Gio.OutputStream.prototype, 'write_bytes_async');
Gio._promisify(Gio.DataInputStream.prototype, 'read_line_async');

// A request that takes longer than this has failed.
const TIMEOUT_SECONDS = 4;
// A socket that has just appeared may not accept connections yet.
const ATTACH_TRIES = 3;
const ATTACH_RETRY_MS = 250;

export function socketPath() {
    return GLib.build_filenamev([GLib.get_user_runtime_dir(), 'clio', 'sock']);
}

// Connects, sends one request and reads its reply. Returns the open connection, the reader that
// holds whatever else has arrived on it, and the reply's data. Throws when clio is not running,
// does not answer in time, or refuses the request.
async function exchange(path, op, arg, cancellable) {
    const connection = await new Gio.SocketClient({timeout: TIMEOUT_SECONDS})
        .connect_async(new Gio.UnixSocketAddress({path}), cancellable);
    try {
        const output = connection.get_output_stream();
        let unsent = new TextEncoder().encode(`${JSON.stringify({id: 1, op, arg})}\n`);
        // One write can take only part of a long line, such as a long text pasted into the search.
        while (unsent.length > 0) {
            const sent = await output.write_bytes_async(
                new GLib.Bytes(unsent), GLib.PRIORITY_DEFAULT, cancellable);
            unsent = unsent.slice(sent);
        }

        const reader = new Gio.DataInputStream({base_stream: connection.get_input_stream()});
        const [line] = await reader.read_line_async(GLib.PRIORITY_DEFAULT, cancellable);
        if (line === null)
            throw new Error('clio closed the connection without a reply');
        const reply = JSON.parse(new TextDecoder().decode(line));
        if (!reply.ok)
            throw new Error(reply.error ?? 'clio refused the request');
        return {connection, reader, data: reply.data};
    } catch (e) {
        connection.close(null);
        throw e;
    }
}

export class Client {
    constructor(path = socketPath()) {
        this._path = path;
        this._cancellable = new Gio.Cancellable();
    }

    // Sends one request on a connection of its own and returns the reply's data.
    async request(op, arg = null) {
        const {connection, data} = await exchange(this._path, op, arg, this._cancellable);
        connection.close(null);
        return data;
    }

    // Rejects the requests in flight, and every later one, as cancelled.
    destroy() {
        this._cancellable.cancel();
    }
}

// Sends requests of which only the latest answer counts, as for the rows of a search that is
// still being typed. clio answers each connection on a thread of its own, so the answer to an
// older request can come after the answer to a newer one.
export class LatestOnly {
    constructor(client) {
        this._client = client;
        this._sent = 0;
    }

    // Returns the reply's data, or null when a newer request was sent before this one was
    // answered. Throws when `Client.request` does.
    async request(op, arg = null) {
        const sent = ++this._sent;
        const data = await this._client.request(op, arg);
        return sent === this._sent ? data : null;
    }
}

// Tells whether clio is running, by holding one `attach` connection to it. While clio has such a
// connection it hides its own tray icon, and it shows the icon again when the connection ends.
// So there is one clio icon, whichever side stops first.
export class Presence {
    // `onChange(present)` is called whenever clio becomes or stops being attached.
    constructor(path, onChange) {
        this._path = path;
        this._onChange = onChange;
        this._present = false;
        this._monitor = null;
        this._cancellable = null;
        this._retryId = 0;
    }

    start() {
        // At login the Shell is usually up before clio. Its socket is watched for, not polled
        // for, and that needs the directory to exist.
        const dir = GLib.path_get_dirname(this._path);
        GLib.mkdir_with_parents(dir, 0o700);
        this._monitor = Gio.File.new_for_path(dir)
            .monitor_directory(Gio.FileMonitorFlags.NONE, null);
        this._monitor.connect('changed', (_monitor, file, _other, event) => {
            if (event === Gio.FileMonitorEvent.CREATED && file.get_path() === this._path)
                this._attach(ATTACH_TRIES);
        });
        this._attach(1);
    }

    // Closes the connection, so clio shows its tray icon again. `onChange` is not called again.
    destroy() {
        this._onChange = null;
        this._monitor?.cancel();
        this._monitor = null;
        this._detach();
    }

    _set(present) {
        if (present === this._present)
            return;
        this._present = present;
        this._onChange?.(present);
    }

    _detach() {
        if (this._retryId)
            GLib.source_remove(this._retryId);
        this._retryId = 0;
        this._cancellable?.cancel();
        this._cancellable = null;
        this._set(false);
    }

    // Attaches to the clio behind the socket and stays attached until that clio goes away.
    async _attach(tries) {
        // A new socket belongs to a new clio. A connection to the one before it is of no use.
        this._detach();
        const cancellable = this._cancellable = new Gio.Cancellable();

        for (let attempt = 1; attempt <= tries; attempt++) {
            try {
                await this._hold(cancellable);
                return;
            } catch {
                // clio is not running, is not listening yet, or is too old to know `attach`.
                // In each case its own tray icon is the menu.
            }
            if (cancellable.is_cancelled() || attempt === tries)
                return;
            await new Promise(resolve => {
                this._retryId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ATTACH_RETRY_MS, () => {
                    this._retryId = 0;
                    resolve();
                    return GLib.SOURCE_REMOVE;
                });
            });
        }
    }

    // Returns when clio ends the connection. Throws when it could not attach, or was cancelled.
    async _hold(cancellable) {
        const {connection, reader} = await exchange(this._path, 'attach', null, cancellable);
        try {
            // clio sends nothing more on this connection, so the wait is for its end.
            connection.get_socket().set_timeout(0);
            this._set(true);
            await reader.read_line_async(GLib.PRIORITY_DEFAULT, cancellable);
        } finally {
            connection.close(null);
            // A cancelled connection was replaced by a newer one, which has its own say.
            if (!cancellable.is_cancelled())
                this._set(false);
        }
    }
}
