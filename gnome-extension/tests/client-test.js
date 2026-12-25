// Tests client.js against a real clio daemon. Run it with tests/run.sh, which gives the daemon
// its own directories, its own D-Bus session and no display.
//
//   gjs -m client-test.js <socket> <clio binary> <file for the pids of started daemons>

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import System from 'system';

import {Client, LatestOnly, Presence, socketPath} from '../client.js';

const [socket, clio, pidFile] = ARGV;
const loop = new GLib.MainLoop(null, false);
const here = GLib.path_get_dirname(GLib.filename_from_uri(import.meta.url)[0]);
const decoder = new TextDecoder();

function check(condition, what) {
    if (!condition)
        throw new Error(what);
    print(`ok - ${what}`);
}

function sleep(ms) {
    return new Promise(resolve => {
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            resolve();
            return GLib.SOURCE_REMOVE;
        });
    });
}

// Waits until `condition` holds, then reports it as a passed check.
async function until(condition, what, ms = 3000) {
    for (let waited = 0; !condition(); waited += 20) {
        if (waited >= ms)
            throw new Error(`${what} (waited ${ms} ms)`);
        await sleep(20);
    }
    print(`ok - ${what}`);
}

// The error a promise rejects with. A promise that resolves is a failure.
async function rejection(promise, what) {
    let value;
    try {
        value = await promise;
    } catch (e) {
        print(`ok - ${what}`);
        return e;
    }
    throw new Error(`${what}, but it resolved with ${JSON.stringify(value)}`);
}

function isIOError(error, code) {
    return error instanceof GLib.Error && error.matches(Gio.IOErrorEnum, code);
}

const daemons = new Set();

function startDaemon() {
    const daemon = Gio.Subprocess.new([clio, 'daemon'], Gio.SubprocessFlags.NONE);
    daemons.add(daemon);
    // run.sh kills whatever is listed here, in case this script dies first.
    const pids = [...daemons].map(d => d.get_identifier()).join('\n');
    GLib.file_set_contents(pidFile, `${pids}\n`);
    return daemon;
}

async function exited(daemon) {
    await new Promise(resolve => daemon.wait_async(null, resolve));
    daemons.delete(daemon);
}

// What the daemon's tray icon tells the panel. A panel does not draw a "Passive" icon.
function trayStatus(daemon) {
    const bus = Gio.DBus.session;
    const [names] = bus.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus',
        'org.freedesktop.DBus', 'ListNames', null, null, Gio.DBusCallFlags.NONE, 2000, null)
        .deepUnpack();
    const name = names.find(n => n.startsWith(`org.kde.StatusNotifierItem-${daemon.get_identifier()}-`));
    if (!name)
        return 'no tray icon';
    const [status] = bus.call_sync(name, '/StatusNotifierItem', 'org.freedesktop.DBus.Properties',
        'Get', new GLib.Variant('(ss)', ['org.kde.StatusNotifierItem', 'Status']), null,
        Gio.DBusCallFlags.NONE, 2000, null).deepUnpack();
    return status.deepUnpack();
}

// Stands in for a daemon that misbehaves. `answer` gets each request line and returns the reply
// line, or null to stay silent and keep the connection open. It also gets `send`, with which it
// can give that reply later.
function fakeDaemon(path, answer) {
    GLib.mkdir_with_parents(GLib.path_get_dirname(path), 0o700);
    const service = new Gio.SocketService();
    service.add_address(new Gio.UnixSocketAddress({path}),
        Gio.SocketType.STREAM, Gio.SocketProtocol.DEFAULT, null);
    const held = [];
    service.connect('incoming', (_service, connection) => {
        held.push(connection);
        const input = new Gio.DataInputStream({base_stream: connection.get_input_stream()});
        input.read_line_async(GLib.PRIORITY_DEFAULT, null, (_input, result) => {
            const [line] = input.read_line_finish(result);
            const send = reply => {
                connection.get_output_stream().write_all(`${reply}\n`, null);
                connection.close(null);
            };
            const reply = line === null ? null : answer(decoder.decode(line), send);
            if (reply !== null)
                send(reply);
        });
        return true;
    });
    return {
        requests: () => held.length,
        stop: () => {
            service.stop();
            service.close();
            held.forEach(connection => connection.close(null));
        },
    };
}

async function main() {
    check(socketPath() === socket, 'socketPath() is $XDG_RUNTIME_DIR/clio/sock');

    // The Shell extension's file has to parse. Loading it needs GNOME Shell.
    const [, source] = GLib.file_get_contents(`${here}/../extension.js`);
    Reflect.parse(decoder.decode(source), {target: 'module'});
    print('ok - extension.js parses as a module');

    // --- clio is not running yet ---

    const client = new Client();
    await rejection(client.request('menu'), 'a request rejects when clio has never run');

    const changes = [];
    const presence = new Presence(socket, present => changes.push(present));
    presence.start();
    const dir = Gio.File.new_for_path(GLib.path_get_dirname(socket));
    const info = dir.query_info('unix::mode', Gio.FileQueryInfoFlags.NONE, null);
    check((info.get_attribute_uint32('unix::mode') & 0o777) === 0o700,
        'Presence creates the socket directory with mode 0700');
    await sleep(300);
    check(changes.length === 0, 'Presence reports nothing while clio is not running');

    // --- clio starts after the extension, as at login ---

    let daemon = startDaemon();
    await until(() => changes.join() === 'true', 'Presence reports true when clio starts');
    // clio gives an extension half a second to attach before it makes a tray icon. This one
    // was waiting for it, so there is none.
    await sleep(1000);
    check(trayStatus(daemon) === 'no tray icon', 'a clio that is attached to at once makes no tray icon');

    const reply = await client.request('menu');
    check(Array.isArray(reply.items) && reply.items.length === 0, 'menu replies with items');
    check(reply.paused === false, 'menu replies with paused');
    check(reply.autostart === false, 'menu replies with autostart');
    check(reply.warning === null || typeof reply.warning === 'string', 'menu replies with warning');

    check(await client.request('pause') === true, 'pause is accepted');
    check((await client.request('menu')).paused === true, 'menu shows paused after pause');
    await client.request('resume');
    check((await client.request('menu')).paused === false, 'menu shows running after resume');

    const odd = await client.request('menu', '100% _done_ \\ "q" \u{1F642}\nsecond line');
    check(odd.items.length === 0, 'a search with special characters and a newline is answered');

    const refused = await rejection(client.request('nope'), 'an unknown operation rejects');
    check(refused.message === 'unknown operation nope', 'the rejection carries clio\'s message');

    // The menu asks again on every keystroke. Only the answer to the latest question may be shown.
    // Here clio answers in about a millisecond; a daemon that answers out of order is further down.
    const latest = new LatestOnly(client);
    const [older, newer] = await Promise.all(
        [latest.request('menu', 'a'), latest.request('menu', 'ab')]);
    check(older === null, 'of two overlapping requests, the answer to the earlier is dropped');
    check(Array.isArray(newer.items), 'and the answer to the later is kept');
    check(Array.isArray((await latest.request('menu')).items), 'a request alone is answered');

    const second = [];
    const other = new Presence(socket, present => second.push(present));
    other.start();
    await until(() => second.join() === 'true', 'a Presence started while clio runs reports true');
    other.destroy();
    await sleep(200);
    check(trayStatus(daemon) === 'no tray icon', 'there is still none while one of two is attached');
    check(second.join() === 'true', 'a destroyed Presence reports nothing more');

    // --- clio is killed: its socket file stays behind ---

    daemon.force_exit();
    await exited(daemon);
    await until(() => changes.join() === 'true,false', 'Presence reports false when clio is killed');
    const down = await rejection(client.request('menu'), 'a request rejects while clio is down');
    check(isIOError(down, Gio.IOErrorEnum.CONNECTION_REFUSED), 'the stale socket refuses it');

    daemon = startDaemon();
    await until(() => changes.join() === 'true,false,true',
        'Presence reports true when clio is started again');
    check((await client.request('menu')).paused === false, 'requests work again');

    // --- clio quits by itself: the socket file goes away ---

    await client.request('quit');
    await exited(daemon);
    await until(() => changes.join() === 'true,false,true,false',
        'Presence reports false when clio quits');
    check(!GLib.file_test(socket, GLib.FileTest.EXISTS), 'the socket is gone after quit');
    await rejection(client.request('menu'), 'a request rejects when the socket is gone');

    daemon = startDaemon();
    await until(() => changes.join() === 'true,false,true,false,true',
        'Presence reports true when clio starts once more');
    await sleep(1000);
    check(trayStatus(daemon) === 'no tray icon', 'the new clio makes no tray icon either');

    // --- the extension is disabled ---

    const pending = client.request('menu');
    client.destroy();
    const cancelled = await rejection(pending, 'destroy() rejects a request in flight');
    check(isIOError(cancelled, Gio.IOErrorEnum.CANCELLED), 'it rejects as cancelled');
    const late = await rejection(client.request('menu'), 'a destroyed client rejects new requests');
    check(isIOError(late, Gio.IOErrorEnum.CANCELLED), 'they reject as cancelled too');

    presence.destroy();
    await until(() => trayStatus(daemon) === 'Active',
        'the tray icon returns when the Presence is destroyed');
    // The icon exists now. An extension that attaches later hides it, and it returns again.
    const latePresence = new Presence(socket, () => {});
    latePresence.start();
    await until(() => trayStatus(daemon) === 'Passive', 'a later attach hides the tray icon');
    latePresence.destroy();
    await until(() => trayStatus(daemon) === 'Active', 'and it returns when that one leaves');
    daemon.force_exit();
    await exited(daemon);
    await sleep(300);
    check(changes.join() === 'true,false,true,false,true',
        'a destroyed Presence reports nothing, even when clio dies');

    // --- daemons that misbehave ---

    const fakeSocket = GLib.build_filenamev([GLib.path_get_dirname(socket), 'fake', 'sock']);

    // The build installed before `attach` existed answers like this. The plain tray icon stays.
    let fake = fakeDaemon(fakeSocket, line => {
        const {id, op} = JSON.parse(line);
        return JSON.stringify({id, ok: false, data: null, error: `unknown operation ${op}`});
    });
    const old = [];
    const oldPresence = new Presence(fakeSocket, present => old.push(present));
    oldPresence.start();
    await until(() => fake.requests() === 1, 'Presence asks a running daemon to attach');
    await sleep(700);
    check(old.length === 0, 'a daemon that does not know attach is not present');
    check(fake.requests() === 1, 'and is not asked again');
    oldPresence.destroy();
    fake.stop();
    GLib.unlink(fakeSocket);

    // A socket that exists but does not listen yet, as when clio is just starting.
    const slow = [];
    const slowPresence = new Presence(fakeSocket, present => slow.push(present));
    slowPresence.start();
    const listener = Gio.Socket.new(Gio.SocketFamily.UNIX, Gio.SocketType.STREAM,
        Gio.SocketProtocol.DEFAULT);
    listener.bind(new Gio.UnixSocketAddress({path: fakeSocket}), false);
    await sleep(350);
    check(slow.length === 0, 'a socket that does not listen yet is not present');
    listener.listen();
    const service = new Gio.SocketService();
    service.add_socket(listener, null);
    const attached = [];
    service.connect('incoming', (_service, connection) => {
        attached.push(connection);
        connection.get_output_stream().write_all('{"id":1,"ok":true,"data":null,"error":null}\n', null);
        return true;
    });
    await until(() => slow.join() === 'true', 'Presence tries again and attaches once it listens', 1000);
    await sleep(4500);
    check(slow.join() === 'true', 'an attachment outlives the request timeout');
    attached.forEach(connection => connection.close(null));
    await until(() => slow.join() === 'true,false', 'Presence reports false at end of file');
    slowPresence.destroy();
    service.stop();
    service.close();
    GLib.unlink(fakeSocket);

    // clio answers each connection on a thread of its own, so the answer to an older search can
    // come after the answer to a newer one. This daemon answers when the test says so.
    const unanswered = new Map();
    fake = fakeDaemon(fakeSocket, (line, send) => {
        const {id, arg} = JSON.parse(line);
        unanswered.set(arg, () => send(JSON.stringify({id, ok: true, data: `rows for ${arg}`})));
        return null;
    });
    const typing = new LatestOnly(new Client(fakeSocket));
    const forA = typing.request('menu', 'a');
    const forAb = typing.request('menu', 'ab');
    await until(() => unanswered.size === 2, 'two overlapping requests reach the daemon');
    unanswered.get('ab')();
    check(await forAb === 'rows for ab', 'the answer to the later request is kept');
    unanswered.get('a')();
    check(await forA === null, 'the answer to the earlier one, which came after it, is dropped');
    fake.stop();
    GLib.unlink(fakeSocket);

    // A daemon that accepts and never answers must not hold a request for ever.
    fake = fakeDaemon(fakeSocket, () => null);
    const started = GLib.get_monotonic_time();
    const silent = new Client(fakeSocket);
    const timeout = await rejection(silent.request('menu'), 'a request to a silent daemon rejects');
    const seconds = (GLib.get_monotonic_time() - started) / 1e6;
    check(isIOError(timeout, Gio.IOErrorEnum.TIMED_OUT), 'it rejects as timed out');
    check(seconds > 3 && seconds < 6, `after about 4 seconds (${seconds.toFixed(1)} s)`);
    silent.destroy();
    fake.stop();
}

let status = 1;
main().then(() => {
    print('PASS');
    status = 0;
}).catch(e => {
    print(`FAIL: ${e.message}`);
    if (!(e instanceof Error) || e instanceof SyntaxError || e instanceof TypeError)
        print(e.stack ?? e);
}).finally(() => {
    daemons.forEach(daemon => daemon.force_exit());
    loop.quit();
});
loop.run();
System.exit(status);
