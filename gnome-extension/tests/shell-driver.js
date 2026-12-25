// Test only, never installed. shell-smoke.sh copies this file into a throwaway headless GNOME
// Shell as an extension of its own. It opens the clio menu, presses keys and moves the pointer
// through virtual devices, and writes what it saw to a log that the script reads.
//
// It looks at the menu as a user does, by its actors and their labels. Of extension.js it knows
// only the name of the row class. What the history holds it asks the throwaway clio, with the
// extension's own client. A copy cannot work there, because that clio has no clipboard.

import Atk from 'gi://Atk';
import Clutter from 'gi://Clutter';
import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import {ExtensionType} from 'resource:///org/gnome/shell/misc/extensionUtils.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import * as KeyboardStatus from 'resource:///org/gnome/shell/ui/status/keyboard.js';

const UUID = 'clio@a7chax.github.io';
const OUT = GLib.getenv('CLIO_SMOKE_OUT');
const BIN = GLib.getenv('CLIO_SMOKE_BIN');
const SEED = GLib.getenv('CLIO_SMOKE_SEED');
const SHELL_LOG = GLib.getenv('CLIO_SMOKE_SHELL_LOG');
// Set when the AppIndicator extension is loaded too. clio's own tray icon is then drawn in the
// top bar, and must be hidden while the extension shows its icon.
const APPINDICATOR = GLib.getenv('CLIO_SMOKE_APPINDICATOR') === '1';
// The box a picture row has to fit in, from the design.
const PICTURE_MAX = [340, 40];
// How long a clio that has just started waits for an extension to attach before it shows a tray
// icon of its own (ATTACH_GRACE in src/daemon.rs).
const GRACE_MS = 500;
// The key that is P on a US keyboard, as the kernel numbers it. A press by number is the same
// key on every layout; a press by symbol is whichever key has that symbol.
const P_KEY = 25;
// The same for V.
const V_KEY = 47;

const lines = [];
function say(line) {
    lines.push(line);
    GLib.file_set_contents(`${OUT}/log`, `${lines.join('\n')}\n`);
}
function note(line) {
    say(`     ${line}`);
}
// Starts a part of the run, with the time, so that it can be found in the Shell's log.
function part(name) {
    say(`--- ${GLib.DateTime.new_now_local().format('%H:%M:%S')} ${name}`);
}
function check(condition, what) {
    say(`${condition ? 'ok  ' : 'FAIL'} - ${what}`);
    return Boolean(condition);
}
function sleep(ms) {
    return new Promise(resolve => {
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            resolve();
            return GLib.SOURCE_REMOVE;
        });
    });
}
// Waits until `condition` holds, and reports it as a check. `what` may be a function, for a
// message that names what was last seen.
async function until(condition, what, ms = 4000) {
    const name = () => typeof what === 'function' ? what() : what;
    for (let waited = 0; waited < ms; waited += 25) {
        let held = false;
        try {
            held = await condition();
        } catch {
            // The actor it looks at is not there yet.
        }
        if (held)
            return check(true, name());
        await sleep(25);
    }
    let seen;
    try {
        seen = name();
    } catch (e) {
        seen = `${what}: ${e.message}`;
    }
    return check(false, `${seen} (waited ${ms} ms)`);
}
// Whether `condition` holds and goes on holding. A row that takes the keyboard because the
// pointer is over it does so a frame or two after it is made.
async function stays(condition, ms = 400) {
    for (let waited = 0; waited <= ms; waited += 25) {
        if (!condition())
            return false;
        await sleep(25);
    }
    return true;
}

// --- input ---

const now = () => GLib.get_monotonic_time();
let keyboard, pointer;
async function key(keyval, hold = 30) {
    keyboard.notify_keyval(now(), keyval, Clutter.KeyState.PRESSED);
    await sleep(hold);
    keyboard.notify_keyval(now(), keyval, Clutter.KeyState.RELEASED);
    await sleep(80);
}
async function alt(keyval, hold = 30) {
    keyboard.notify_keyval(now(), Clutter.KEY_Alt_L, Clutter.KeyState.PRESSED);
    await sleep(40);
    keyboard.notify_keyval(now(), keyval, Clutter.KeyState.PRESSED);
    await sleep(hold);
    keyboard.notify_keyval(now(), keyval, Clutter.KeyState.RELEASED);
    await sleep(40);
    keyboard.notify_keyval(now(), Clutter.KEY_Alt_L, Clutter.KeyState.RELEASED);
    await sleep(80);
}
async function type(text) {
    for (const ch of text)
        await key(Clutter.unicode_to_keysym(ch.codePointAt(0)));
}
async function altPKey() {
    keyboard.notify_keyval(now(), Clutter.KEY_Alt_L, Clutter.KeyState.PRESSED);
    await sleep(40);
    keyboard.notify_key(now(), P_KEY, Clutter.KeyState.PRESSED);
    await sleep(30);
    keyboard.notify_key(now(), P_KEY, Clutter.KeyState.RELEASED);
    await sleep(40);
    keyboard.notify_keyval(now(), Clutter.KEY_Alt_L, Clutter.KeyState.RELEASED);
    await sleep(80);
}
// Ctrl+Alt+V, the shortcut that opens the menu, by the letter or by the place of the key.
async function shortcut({keyval = Clutter.KEY_v, place = false, hold = 30} = {}) {
    const press = state => place
        ? keyboard.notify_key(now(), V_KEY, state)
        : keyboard.notify_keyval(now(), keyval, state);
    keyboard.notify_keyval(now(), Clutter.KEY_Control_L, Clutter.KeyState.PRESSED);
    keyboard.notify_keyval(now(), Clutter.KEY_Alt_L, Clutter.KeyState.PRESSED);
    await sleep(40);
    press(Clutter.KeyState.PRESSED);
    await sleep(hold);
    press(Clutter.KeyState.RELEASED);
    await sleep(40);
    keyboard.notify_keyval(now(), Clutter.KEY_Alt_L, Clutter.KeyState.RELEASED);
    keyboard.notify_keyval(now(), Clutter.KEY_Control_L, Clutter.KeyState.RELEASED);
    await sleep(150);
}
// Takes the shortcut, as another program would. Returns null when somebody has it already.
function takeShortcut() {
    const action = global.display.grab_accelerator('<Control><Alt>v', Meta.KeyBindingFlags.NONE);
    if (action === Meta.KeyBindingAction.NONE)
        return null;
    return {giveBack: () => global.display.ungrab_accelerator(action)};
}
function shortcutIsFree() {
    const taken = takeShortcut();
    taken?.giveBack();
    return taken !== null;
}
// Switches to one of the keyboard layouts that shell-smoke.sh put in the settings.
async function layout(id) {
    const manager = KeyboardStatus.getInputSourceManager();
    Object.values(manager.inputSources).find(source => source.id === id).activate(false);
    // The Shell hands the layout to the compositor, which tells nobody when it is in use.
    await sleep(900);
    return check(manager.currentSource.id === id, `the keyboard layout is "${id}"`);
}
async function pointTo(actor) {
    // The top bar moves its icons about for a moment after one is added or removed.
    let place = '';
    for (let tries = 0; tries < 20; tries++) {
        const seen = `${actor.get_transformed_position()} ${actor.get_transformed_size()}`;
        if (seen === place)
            break;
        place = seen;
        await sleep(60);
    }
    const [x, y] = actor.get_transformed_position();
    const [w, h] = actor.get_transformed_size();
    pointer.notify_absolute_motion(now(), x + w / 2, y + h / 2);
    await sleep(120);
}
async function click(actor) {
    await pointTo(actor);
    pointer.notify_button(now(), Clutter.BUTTON_PRIMARY, Clutter.ButtonState.PRESSED);
    await sleep(40);
    pointer.notify_button(now(), Clutter.BUTTON_PRIMARY, Clutter.ButtonState.RELEASED);
    await sleep(120);
}
async function shot(name) {
    try {
        const stream = Gio.File.new_for_path(`${OUT}/${name}.png`)
            .replace(null, false, Gio.FileCreateFlags.NONE, null);
        await new Shell.Screenshot().screenshot(false, stream);
        stream.close(null);
        return check(true, `screenshot ${OUT}/${name}.png`);
    } catch (e) {
        return check(false, `screenshot ${name}: ${e.message}`);
    }
}

// --- the menu, as it is on the screen ---

const indicator = () => Main.panel.statusArea[UUID];
const isOpen = () => indicator()?.menu.isOpen === true;
function items(menu = indicator().menu) {
    return menu._getMenuItems()
        .flatMap(item => item instanceof PopupMenu.PopupMenuSection ? items(item) : [item]);
}
function descendants(actor) {
    return actor.get_children().flatMap(child => [child, ...descendants(child)]);
}
const entry = () => descendants(indicator().menu.box).find(actor => actor instanceof St.Entry);
const onEntry = () => global.stage.get_key_focus() === entry().clutter_text;
const rows = () => items().filter(item => item.constructor.name === 'ClioRow');
const row = label => items().find(item => item.visible && item.label?.text === label);
const highlighted = () => rows().findIndex(item => item.has_key_focus());
const boxWidth = () => indicator().menu.box.width;
const caret = () => entry().clutter_text.cursor_position;
// What a screen reader is told about a row with a check mark.
const saysChecked = item =>
    item.get_accessible().ref_state_set().contains_state(Atk.StateType.CHECKED);
// How often the Shell's log says that a destroyed actor was used.
const disposals = () => new TextDecoder().decode(GLib.file_get_contents(SHELL_LOG)[1])
    .split('already disposed').length - 1;
// What one history row shows: its pin mark, and its text or the size of its picture.
function look(item) {
    const [star, label] = item.get_children().filter(child => child instanceof St.Label);
    const picture = item.get_children().find(child => child.content instanceof St.ImageContent);
    return {
        star: star.text,
        label: label.visible ? label.text : null,
        picture: picture?.visible ? [picture.width, picture.height] : null,
        name: item.accessible_name,
    };
}
const shown = () => rows().map(look);
const focusName = () => {
    const focus = global.stage.get_key_focus();
    return focus ? focus.constructor.name : 'nothing';
};

// --- the throwaway clio ---

async function trayStatus(pid) {
    try {
        const [names] = (await Gio.DBus.session.call('org.freedesktop.DBus',
            '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'ListNames', null, null,
            Gio.DBusCallFlags.NONE, 2000, null)).deepUnpack();
        const name = names.find(n => n.startsWith(`org.kde.StatusNotifierItem-${pid}-`));
        if (!name)
            return 'no tray icon';
        const [status] = (await Gio.DBus.session.call(name, '/StatusNotifierItem',
            'org.freedesktop.DBus.Properties', 'Get',
            new GLib.Variant('(ss)', ['org.kde.StatusNotifierItem', 'Status']), null,
            Gio.DBusCallFlags.NONE, 2000, null)).deepUnpack();
        return status.deepUnpack();
    } catch (e) {
        return `error: ${e.message}`;
    }
}

// clio's own icon as the AppIndicator extension draws it: 'visible', 'hidden' or 'none'.
function trayIcon() {
    const key = Object.keys(Main.panel.statusArea).find(k => k.startsWith('appindicator-'));
    if (!key)
        return 'none';
    return Main.panel.statusArea[key].visible ? 'visible' : 'hidden';
}

// The tray icons that are put on the bus from now on, each with the time it came.
function watchTrayItems() {
    const seen = [];
    const id = Gio.DBus.session.signal_subscribe('org.freedesktop.DBus', 'org.freedesktop.DBus',
        'NameOwnerChanged', '/org/freedesktop/DBus', null, Gio.DBusSignalFlags.NONE,
        (_connection, _sender, _path, _iface, _signal, parameters) => {
            const [name, , owner] = parameters.deepUnpack();
            if (name.startsWith('org.kde.StatusNotifierItem-') && owner !== '')
                seen.push({name, at: now()});
        });
    return {seen, stop: () => Gio.DBus.session.signal_unsubscribe(id)};
}

// Looks at both clio icons every few milliseconds until `ms` after `since`, and returns each
// change with its time.
async function follow(since, ms) {
    const changes = [];
    const passed = () => Math.round((now() - since) / 1000);
    for (let last = ''; passed() < ms; await sleep(5)) {
        const clio = indicator()?.visible === true;
        const tray = trayIcon();
        const icons = `${clio ? 'the clio icon' : 'no clio icon'}, tray icon ${tray}`;
        if (icons !== last)
            changes.push({ms: passed(), icons, clio, tray});
        last = icons;
    }
    return changes;
}

const daemonPids = [];
function startDaemon() {
    const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.NONE});
    // The Shell tells its children where its own display is. clio must have none.
    launcher.unsetenv('DISPLAY');
    launcher.unsetenv('WAYLAND_DISPLAY');
    // Kept out of the Shell's log, which the script searches for errors of the extension.
    launcher.set_stdout_file_path(`${OUT}/daemon-restarted.log`);
    launcher.set_stderr_file_path(`${OUT}/daemon-restarted.log`);
    const daemon = launcher.spawnv([BIN, 'daemon']);
    daemonPids.push(daemon.get_identifier());
    // The script stops what is listed here, should this run end early.
    GLib.file_set_contents(`${OUT}/pids`, `${daemonPids.join('\n')}\n`);
    return Number(daemon.get_identifier());
}

export default class Driver extends Extension {
    enable() {
        // The Shell may disable and enable this extension again when another one is disabled.
        if (globalThis._clioSmokeStarted)
            return;
        globalThis._clioSmokeStarted = true;
        this._run().catch(e => say(`FAIL - the driver stopped: ${e.message}\n${e.stack}`))
            .finally(() => GLib.file_set_contents(`${OUT}/done`, 'done\n'));
    }

    disable() {
    }

    async _run() {
        const seat = global.stage.context.get_backend().get_default_seat();
        keyboard = seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        pointer = seat.create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        const {Client} = await import(`file://${this.path}/../${UUID}/client.js`);
        const client = new Client();
        const menu = (search = '') => client.request('menu', search);
        const count = async () => (await client.request('status')).items;
        const seed = JSON.parse(new TextDecoder().decode(GLib.file_get_contents(SEED)[1]));
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        let daemonPid = Number(GLib.getenv('CLIO_SMOKE_DAEMON_PID'));
        // Every copy is refused, because the throwaway clio has no clipboard. The script
        // expects one logged refusal for each, and nothing else from the extension.
        let copies = 0;
        const copied = () => GLib.file_set_contents(`${OUT}/copies`, `${++copies}\n`);

        // The rows on the screen are the rows clio lists for this search, in order.
        const matches = async search => {
            const want = (await menu(search)).items;
            const have = shown();
            return have.length === want.length && want.every((item, i) =>
                have[i].star === (item.pinned ? '★' : '') &&
                have[i].name === (item.pinned ? `Pinned: ${item.label}` : item.label) &&
                (have[i].label === item.label || have[i].picture !== null && item.thumb !== null));
        };
        const open = async (what = 'a click on the icon opens the menu') => {
            await click(indicator());
            await until(isOpen, what);
            await until(() => rows().length > 0 || row('No history yet'), 'and it is filled');
            await sleep(150);
        };

        await until(() => !Main.layoutManager._startingUp, 'the Shell finished starting', 30000);
        // The script now turns the extension off and on from outside, then lets this go on.
        GLib.file_set_contents(`${OUT}/started`, 'started\n');
        await until(() => GLib.file_test(`${OUT}/go`, GLib.FileTest.EXISTS),
            'the script gave the start signal', 30000);

        part('the icon');
        await until(() => indicator()?.visible, 'the top bar has the clio icon');
        await until(async () => await trayStatus(daemonPid) === 'Passive',
            "clio's own tray icon is hidden");
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'hidden',
                () => `the AppIndicator extension does not draw a second clio icon (${trayIcon()})`);
        }
        check(!isOpen() && rows().length === 0, 'the closed menu holds no history rows');
        const manager = Main.extensionManager;
        check(!manager.updatesSupported && manager.getUuids().every(
            uuid => manager.lookup(uuid).type === ExtensionType.SYSTEM),
        'this Shell has no extension that it would ask extensions.gnome.org about');
        // A second icon to the right of clio's. Left and Right must never open its menu.
        const next = new PanelMenu.Button(0.5, 'next');
        next.add_child(new St.Label({text: 'next', y_align: Clutter.ActorAlign.CENTER}));
        next.menu.addAction('another menu', () => {});
        Main.panel.addToStatusArea('clio-smoke-next', next, 1);
        await sleep(300);

        part('open: focus, rows, pictures');
        await open();
        check(onEntry(), `the search box has the keyboard on open (${focusName()})`);
        const listed = await menu();
        check(listed.items.length === 10 && rows().length === 10, 'ten rows are listed');
        check(await matches(''), 'the rows are the ones clio lists, in the same order');
        note(`rows: ${JSON.stringify(shown().map(r =>
            `${r.star}${r.label ?? `<picture ${r.picture.join('x')}>`}`))}`);
        check(shown()[0].star === '★' && shown()[0].label === 'Tom & Jerry 100% _done_',
            'the pinned row is first, with its mark and a single "&"');
        check(shown()[1].star === '' && shown()[1].label === 'newest note', 'then the newest');
        check(shown()[0].name === 'Pinned: Tom & Jerry 100% _done_' &&
            shown()[1].name === 'newest note',
        `a screen reader is told which row is pinned ("${shown()[0].name}")`);
        const long = shown().find(r => r.label?.startsWith('The quick brown fox'));
        check(long?.label.length === 67 && long.label.endsWith('…'),
            `a long text is cut at 66 characters (${long?.label.length})`);
        check(shown().some(r => r.label === 'hello world second line'),
            'a text of two lines is shown on one');
        const width = boxWidth();
        const at = name => rows()[listed.items.findIndex(item => item.thumb === seed[name])];
        for (const name of ['wide', 'tall', 'tiny']) {
            const [, w, h] = GdkPixbuf.Pixbuf.get_file_info(seed[name]);
            const fit = Math.min(PICTURE_MAX[0] / w, PICTURE_MAX[1] / h, 1);
            const want = [w * fit * scale, h * fit * scale];
            const seen = look(at(name));
            check(seen.picture !== null && seen.label === null &&
                Math.abs(seen.picture[0] - want[0]) < 0.6 &&
                Math.abs(seen.picture[1] - want[1]) < 0.6,
            `the ${name} thumbnail of ${w}x${h} is drawn ${want.map(n => n.toFixed(1)).join('x')}, ` +
            `in the shape it has (${seen.picture?.map(n => n.toFixed(1)).join('x') ?? 'no picture'})`);
            check(seen.name.startsWith('Image  ·  '), `and is read out as "${seen.name}"`);
        }
        for (const name of ['broken', 'missing']) {
            const seen = look(at(name));
            check(seen.picture === null && seen.label?.startsWith('Image  ·  '),
                `the row with a ${name} thumbnail shows its text (${seen.label})`);
        }
        const warning = items().find(item => item.label?.text.startsWith('⚠'));
        check(warning.visible === (listed.warning !== null) &&
            (listed.warning === null || warning.label.text === `⚠ ${listed.warning}`),
        `the capture problem clio reports is shown: ${warning.label.text.slice(0, 50)}…`);
        check(row('Pause capture') && !row('Resume capture'), 'the pause row says "Pause capture"');
        const autostart = row('Launch at startup');
        const checkMark = () => autostart.get_children()
            .some(child => child instanceof St.Label && child.text === '✓' && child.visible);
        check(!checkMark() && !saysChecked(autostart),
            '"Launch at startup" has no check mark while it is off, nor for a screen reader');
        check(['Settings…', 'Clear history', 'Quit'].every(row), 'the other rows are there');
        await shot('1-open');

        part('search');
        await type('note');
        await until(() => rows().length === 4, () => `typing "note" leaves ${rows().length} rows`);
        check(await matches('note'), 'they are the matches clio lists for it');
        check(shown().some(r => r.label === 'note one'),
            'one of them is older than the ten rows, so the whole history is searched');
        check(boxWidth() === width, `the menu keeps its width (${boxWidth()})`);
        check(onEntry(), 'the search box still has the keyboard');
        await shot('2-search');
        await key(Clutter.KEY_Left);
        check(entry().clutter_text.cursor_position === 3 && isOpen(),
            `Left moves the caret (${entry().clutter_text.cursor_position})`);
        // A menu that was left and opened again has lost its search.
        const stayed = () => isOpen() && !next.menu.isOpen && onEntry() && entry().text === 'note';
        for (let i = 0; i < 5; i++)
            await key(Clutter.KEY_Left);
        check(stayed(), 'Left at the start of the text does not switch to another menu');
        for (let i = 0; i < 6; i++)
            await key(Clutter.KEY_Right);
        check(stayed(), 'Right at the end of the text does not switch to another menu');
        await alt(Clutter.KEY_Right);
        check(stayed(), 'nor does Alt+Right');
        await alt(Clutter.KEY_Left);
        check(stayed(), 'nor Alt+Left');
        await alt(Clutter.KEY_p);
        check(entry().text === 'note', `Alt+P in the search box types nothing (${entry().text})`);
        check((await menu('note')).items.every(item => !item.pinned), 'and pins nothing');
        await key(Clutter.KEY_Return);
        copied();
        await until(() => !isOpen(), 'Return with a search closes the menu');
        await sleep(300);

        await open('the menu opens again');
        check(entry().text === '' && rows().length === 10, 'the search is empty again');
        check(onEntry(), 'and the search box has the keyboard again');
        await key(Clutter.KEY_Return);
        await sleep(300);
        check(isOpen(), 'Return with an empty search does nothing');
        await type('zzzz');
        await until(() => row('No matches') && rows().length === 0,
            'a search without a match says "No matches"');
        check(boxWidth() === width, 'the menu keeps its width with no rows');
        for (let i = 0; i < 4; i++)
            await key(Clutter.KEY_BackSpace);
        await until(() => rows().length === 10, 'deleting the search brings the ten rows back');

        part('arrows, and typing while a row is highlighted');
        await key(Clutter.KEY_Down);
        check(highlighted() === 0, `Down from the box highlights the first row (${focusName()})`);
        await key(Clutter.KEY_Down);
        check(highlighted() === 1, 'Down again highlights the second');
        await key(Clutter.KEY_Up);
        await key(Clutter.KEY_Up);
        check(onEntry(), `Up from the first row returns to the box (${focusName()})`);
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Down);
        await type('note t');
        await until(() => entry().text === 'note t' && rows().length === 2,
            () => `typing on a row goes to the search box, a space too ("${entry().text}")`);
        check(isOpen(), 'and the menu stays open');
        await key(Clutter.KEY_Down);
        check(highlighted() === 0, 'Down highlights the first match');
        // With a search typed, the keys that move the caret are meant for the box.
        await key(Clutter.KEY_Left);
        check(isOpen() && onEntry() && caret() === 5,
            `Left on a row moves the caret in the search box (${focusName()}, ${caret()})`);
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Home);
        check(onEntry() && caret() === 0, `Home on a row moves it to the start (${caret()})`);
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_End);
        check(onEntry() && [-1, 6].includes(caret()),
            `End on a row moves it to the end (${caret()})`);
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Right);
        check(isOpen() && !next.menu.isOpen && onEntry() && entry().text === 'note t',
            `Right on a row goes to the search box too, and to no other menu (${focusName()})`);
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_BackSpace);
        await until(() => entry().text === 'note ' && onEntry(),
            () => `BackSpace on a row edits the search ("${entry().text}")`);
        for (let i = 0; i < 5; i++)
            await key(Clutter.KEY_BackSpace);
        await until(() => rows().length === 10 && entry().text === '', 'the search is cleared');

        part('Alt+P and Alt+BackSpace');
        for (let i = 0; i < 4; i++)
            await key(Clutter.KEY_Down);
        check(highlighted() === 3, `the fourth row is highlighted (${highlighted()})`);
        const target = (await menu()).items[3];
        let before = await count();
        await alt(Clutter.KEY_p);
        await until(async () => (await menu()).items.find(i => i.id === target.id).pinned,
            `Alt+P pins the highlighted row in the store ("${target.label}")`);
        await until(async () => await matches(''), 'the rows are listed again, the pinned one marked');
        check(isOpen(), 'the menu stays open');
        check(highlighted() === 3, `the highlight stays at the same place (${highlighted()})`);
        await shot('3-pinned');
        // The pinned item moved up. Go to it and unpin it.
        const moved = (await menu()).items.findIndex(i => i.id === target.id);
        for (let i = 3; i > moved; i--)
            await key(Clutter.KEY_Up);
        check(highlighted() === moved, `the highlight is moved to the pinned row (${moved})`);
        await alt(Clutter.KEY_P);
        await until(async () => !(await menu()).items.find(i => i.id === target.id).pinned,
            'Alt+P again unpins it');
        check(await count() === before, 'pinning deleted nothing');
        await until(async () => await matches(''), 'the rows are listed again');

        const place = highlighted();
        const doomed = (await menu()).items[place];
        await alt(Clutter.KEY_BackSpace);
        await until(async () => await count() === before - 1,
            `Alt+BackSpace deletes one item from the store ("${doomed.label}")`);
        await until(async () => await matches('') &&
            !(await menu()).items.some(i => i.id === doomed.id), 'the row is gone from the menu');
        check(isOpen() && highlighted() === place,
            `the menu stays open with the highlight in place (${highlighted()} = ${place})`);
        before = await count();
        await alt(Clutter.KEY_Delete, 1500);
        await sleep(300);
        check(await count() === before - 1,
            `Alt+Delete held down deletes one item, not several (${before} to ${await count()})`);
        check(isOpen(), 'the menu is still open');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        await sleep(400);
        check(rows().length === 0, 'the rows are destroyed once the menu has closed');

        part('the pointer rests on the menu');
        await open('the menu opens again');
        await pointTo(rows()[2]);
        await until(() => highlighted() === 2, 'a pointer moved onto a row takes the keyboard');
        await type('not');
        await until(() => entry().text === 'not',
            () => `typing still reaches the search box ("${entry().text}")`);
        // The rows of the search are new ones, and one of them is under the pointer now.
        await until(async () => await matches('not'), 'the matches are listed');
        check(await stays(onEntry), 'and the search box keeps the keyboard, though the pointer ' +
            `rests on one of the new rows (${focusName()})`);
        await pointTo(row('Pause capture'));
        await until(() => row('Pause capture').has_key_focus(),
            'a pointer on "Pause capture" takes the keyboard too');
        await type('e');
        await until(() => entry().text === 'note',
            () => `and typing there reaches the search box ("${entry().text}")`);
        for (let i = 0; i < 4; i++)
            await key(Clutter.KEY_BackSpace);
        await until(() => entry().text === '' && rows().length > 4, 'the search is cleared');
        await sleep(200);
        await click(rows()[1]);
        copied();
        await until(() => !isOpen(), 'a click on a row closes the menu');
        await sleep(300);

        // Which rows are activated from now on, by their place in the list.
        let activated = [];
        const watchRows = () => {
            activated = [];
            rows().forEach((item, i) => item.connect('activate', () => activated.push(i)));
        };
        await open('the menu opens again');
        await pointTo(rows()[2]);
        await until(() => highlighted() === 2, 'the pointer is moved onto the third row again');
        await type('note');
        await until(async () => await matches('note'), 'a search is typed, and its matches listed');
        const under = rows().findIndex(item => item.hover);
        check(under > 0 && await stays(onEntry),
            `the pointer rests on match ${under + 1}, and the search box keeps the keyboard`);
        watchRows();
        await key(Clutter.KEY_Return);
        copied();
        await until(() => !isOpen(), 'Return closes the menu');
        check(activated.join() === '0', 'and copies the top match, not the row under the ' +
            `pointer (row ${activated.join() || 'none'})`);
        await sleep(300);

        await open('the menu opens again');
        await pointTo(rows()[1]);
        await until(() => highlighted() === 1, 'the pointer is moved onto the second row');
        for (let i = 0; i < 3; i++)
            await key(Clutter.KEY_Down);
        check(highlighted() === 4, `three times Down highlights the fifth row (${highlighted()})`);
        let fifth = (await menu()).items[4];
        await alt(Clutter.KEY_BackSpace);
        await until(async () => await matches('') &&
            !(await menu()).items.some(i => i.id === fifth.id), 'Alt+BackSpace deletes that row');
        check(await stays(() => highlighted() === 4), 'the highlight stays at its place, and ' +
            `does not go to the row under the pointer (${highlighted()})`);
        fifth = (await menu()).items[4];
        await alt(Clutter.KEY_BackSpace);
        await until(async () => !(await menu()).items.some(i => i.id === fifth.id),
            'so Alt+BackSpace again deletes the row that moved up to that place');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        await sleep(300);

        await open('the menu opens again');
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Return);
        copied();
        await until(() => !isOpen(), 'Return on a highlighted row closes the menu');
        await sleep(300);
        // The Enter key of the number pad, which is mostly used with Num Lock on.
        const keymap = global.stage.context.get_backend().get_default_seat().get_keymap();
        for (const numLock of [false, true]) {
            if (numLock)
                await key(Clutter.KEY_Num_Lock);
            const lock = `Num Lock ${keymap.get_num_lock_state() ? 'on' : 'off'}`;
            await open(`the menu opens again, with ${lock}`);
            await key(Clutter.KEY_Down);
            await key(Clutter.KEY_Down);
            watchRows();
            await key(Clutter.KEY_KP_Enter);
            const closed = await until(() => !isOpen(),
                `with ${lock}, the Enter key of the number pad on a row closes the menu`);
            check(keymap.get_num_lock_state() === numLock && activated.join() === '1',
                `and copies that row (row ${activated.join() || 'none'})`);
            if (closed)
                copied();
            else
                await key(Clutter.KEY_Escape);
            await sleep(300);
        }
        await key(Clutter.KEY_Num_Lock);
        // The checks that Left and Right stay in the search box mean something only if the
        // next menu can be reached with them at all.
        await open('the menu opens again');
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Right);
        await until(() => next.menu.isOpen, 'control: Right on a row does switch to the next menu');
        next.menu.close();
        await sleep(300);

        part('Ctrl+Alt+V');
        check(!shortcutIsFree(), 'clio holds the shortcut while its icon is shown');
        await shortcut();
        await until(isOpen, 'Ctrl+Alt+V opens the menu');
        await until(async () => rows().length > 0 && await matches(''), 'and it is filled');
        check(onEntry() && entry().text === '',
            `the search box has the keyboard and is empty (${focusName()}, "${entry().text}")`);
        await type('note');
        await until(async () => await matches('note'), 'what is typed then is searched for');
        await shortcut();
        await until(() => !isOpen(), 'Ctrl+Alt+V again closes the menu');
        await sleep(300);
        let toggles = 0;
        const toggleId = indicator().menu.connect('open-state-changed', () => toggles++);
        await shortcut({hold: 1500});
        check(isOpen() && toggles === 1,
            `held down, it opens the menu once and leaves it open (${toggles} changes)`);
        indicator().menu.disconnect(toggleId);
        await key(Clutter.KEY_Down);
        check(highlighted() === 0, 'a row is highlighted');
        await shortcut();
        await until(() => !isOpen(), 'the shortcut closes the menu from a row too');
        await sleep(300);
        await key(Clutter.KEY_Caps_Lock);
        check(keymap.get_caps_lock_state(), 'Caps Lock is on');
        await shortcut({place: true});
        await until(isOpen, 'with Caps Lock on, the shortcut opens the menu');
        await key(Clutter.KEY_Caps_Lock);
        check(!keymap.get_caps_lock_state(), 'Caps Lock is off again');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        await sleep(300);
        next.menu.open();
        await sleep(300);
        await shortcut();
        await until(() => isOpen() && !next.menu.isOpen,
            'while the menu of another icon is open, the shortcut switches to clio');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        await sleep(300);
        // As under a window that fills the screen. The menu would have no icon to hang from.
        Main.layoutManager.panelBox.hide();
        await shortcut();
        check(await stays(() => !isOpen()), 'while the top bar is hidden, the shortcut does nothing');
        Main.layoutManager.panelBox.show();
        await sleep(300);

        part('other keyboard layouts');
        // Whether clio now has the pin of this item the other way round, and putting it back.
        const toggled = async item =>
            (await menu()).items.find(i => i.id === item.id)?.pinned === !item.pinned;
        const putBack = item => client.request(item.pinned ? 'pin' : 'unpin', `${item.id}`);
        // In a session the keyboard indicator of the top bar loads the layouts from the
        // settings. This Shell has an empty top bar.
        KeyboardStatus.getInputSourceManager().reload();
        await sleep(1500);
        await layout('ru');
        await open('the menu opens again');
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Down);
        let second = (await menu()).items[1];
        await altPKey();
        await until(() => toggled(second), 'with a Russian layout, Alt and the key that is P ' +
            `on a US keyboard pin the highlighted row ("${second.label}")`);
        check(isOpen() && entry().text === '', `and type nothing ("${entry().text}")`);
        await putBack(second);
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        await open('the menu opens again');
        await altPKey();
        await sleep(300);
        check(onEntry() && entry().text === '',
            `in the search box the same keys type nothing ("${entry().text}")`);
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');

        await shortcut({place: true});
        await until(isOpen, 'with a Russian layout, Ctrl+Alt and the key that is V on a US ' +
            'keyboard open the menu');
        await shortcut({place: true});
        await until(() => !isOpen(), 'and close it');
        await sleep(300);

        // Dvorak has the letter L on that key, and P on another one.
        await layout('us+dvorak');
        await shortcut({place: true});
        check(await stays(() => !isOpen()),
            'with a Dvorak layout, Ctrl+Alt and that key, which is K there, do nothing');
        await shortcut();
        await until(isOpen, 'Ctrl+Alt and the key that is V there open the menu');
        await shortcut();
        await until(() => !isOpen(), 'and close it');
        await sleep(300);
        await open('the menu opens again');
        await key(Clutter.KEY_Down);
        await key(Clutter.KEY_Down);
        second = (await menu()).items[1];
        await altPKey();
        await sleep(400);
        check(!await toggled(second) && highlighted() === 1,
            'with a Dvorak layout, Alt and that key, which is L there, pin nothing');
        await alt(Clutter.KEY_p);
        await until(() => toggled(second), 'Alt and the key that is P there do');
        await putBack(second);
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');

        // A dead key types nothing by itself: it puts its accent on the next letter. The
        // Compose key starts a sequence of keys that make one character. The last layout is
        // the one that the rest of the run types with.
        const sequences = [
            ['us+intl', 'the dead key for an acute accent, then "a"',
                [Clutter.KEY_dead_acute, Clutter.KEY_a]],
            ['us', 'Compose, then an apostrophe and "a"',
                [Clutter.KEY_Multi_key, Clutter.KEY_apostrophe, Clutter.KEY_a]],
        ];
        for (const [id, name, [first, ...rest]] of sequences) {
            await layout(id);
            await open('the menu opens again');
            await key(first);
            for (const keyval of rest)
                await key(keyval);
            await sleep(300);
            const inBox = entry().text;
            check(inBox !== '', `in the search box, ${name} types "${inBox}"`);
            await key(Clutter.KEY_BackSpace);
            await until(() => entry().text === '' && rows().length > 0, 'the search is cleared');
            await key(Clutter.KEY_Down);
            check(highlighted() === 0, 'a row is highlighted');
            await key(first);
            check(onEntry(), 'on a row, the first of these keys moves the keyboard to the ' +
                `search box (${focusName()})`);
            for (const keyval of rest)
                await key(keyval);
            await until(() => entry().text === inBox,
                () => `and the keys type the same there ("${entry().text}")`, 1500);
            await key(Clutter.KEY_Escape);
            await until(() => !isOpen(), 'Escape closes the menu');
            await sleep(300);
        }

        part('the rows that control clio');
        await open('the menu opens again');
        await click(row('Pause capture'));
        await until(() => !isOpen(), 'a click on "Pause capture" closes the menu');
        await until(async () => (await client.request('status')).paused === true,
            'and capture is paused');
        await open('the menu opens again');
        await until(() => row('Resume capture'), 'the row now says "Resume capture"');
        await click(row('Resume capture'));
        await until(async () => (await client.request('status')).paused === false,
            'a click on it resumes capture');
        await open('the menu opens again');
        await click(autostart);
        await until(async () => (await menu()).autostart === true,
            '"Launch at startup" turns autostart on');
        await open('the menu opens again');
        await until(() => checkMark() && saysChecked(autostart),
            'and the row then has its check mark, for a screen reader too');
        await shot('4-autostart');
        await click(autostart);
        await until(async () => (await menu()).autostart === false, 'a second click turns it off');
        await open('the menu opens again');
        await until(() => !checkMark() && !saysChecked(autostart), 'and the check mark is gone');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        // Let clio refuse the last copy before the extension is turned off under it.
        await sleep(2500);

        part('turned off while the menu is open and a request is in flight');
        await open('the menu opens again');
        entry().text = 'n';
        Main.extensionManager.disableExtension(UUID);
        check(indicator() === undefined,
            'turning the extension off removes the icon at once, menu open and request in flight');
        await until(async () => await trayStatus(daemonPid) === 'Active',
            "clio's own tray icon returns");
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'visible',
                () => `the AppIndicator extension draws it again (${trayIcon()})`);
        }
        await sleep(1000);
        const other = takeShortcut();
        check(other !== null, 'the shortcut is free while the extension is off');
        Main.extensionManager.enableExtension(UUID);
        await until(() => indicator()?.visible === true,
            'turned on while another program has the shortcut, the icon is back');
        await open('and a click opens the menu');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        await shortcut();
        check(await stays(() => !isOpen()), 'the shortcut is left to the other program');
        Main.extensionManager.disableExtension(UUID);
        other?.giveBack();
        // Long enough for the AppIndicator extension to load the menu of clio's tray icon.
        await sleep(1000);
        Main.extensionManager.enableExtension(UUID);
        await until(() => indicator()?.visible === true, 'turned on again, the icon is back');
        await shortcut();
        await until(isOpen, 'and Ctrl+Alt+V opens the menu');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes the menu');
        await until(async () => await trayStatus(daemonPid) === 'Passive',
            "and clio's own tray icon is hidden again");
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'hidden',
                () => `also in the AppIndicator extension (${trayIcon()})`);
        }

        // A screen lock can come between a key and clio's answer to it. A clio that is
        // stopped takes the request and does not answer.
        part('turned off while clio has not answered a pin');
        await open('the menu opens again');
        await key(Clutter.KEY_Down);
        check(highlighted() === 0, 'the first row is highlighted');
        const [asked] = (await menu()).items;
        const logged = disposals();
        GLib.spawn_command_line_sync(`kill -STOP ${daemonPid}`);
        try {
            await alt(Clutter.KEY_p);
            Main.extensionManager.disableExtension(UUID);
            await sleep(300);
        } finally {
            GLib.spawn_command_line_sync(`kill -CONT ${daemonPid}`);
        }
        await until(() => toggled(asked),
            'clio had the request to pin when the extension was turned off, and carries it out');
        await sleep(300);
        check(disposals() === logged, 'the answer touches nothing of the menu that is gone ' +
            `(${disposals() - logged} "already disposed" lines in the Shell's log)`);
        await putBack(asked);
        Main.extensionManager.enableExtension(UUID);
        await until(() => indicator()?.visible === true, 'turned on again, the icon is back');
        await until(async () => await trayStatus(daemonPid) === 'Passive',
            "and clio's own tray icon is hidden again");
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'hidden',
                () => `also in the AppIndicator extension (${trayIcon()})`);
        }

        // Locking the screen puts the Shell in this mode, which turns every extension off.
        // There is no screen lock in a headless Shell, so only the change of mode is made.
        part('the mode of the lock screen, and back');
        Main.sessionMode.pushMode('unlock-dialog');
        await until(() => indicator() === undefined, 'the lock screen has no clio icon');
        check(shortcutIsFree(), 'nor the shortcut');
        await until(async () => await trayStatus(daemonPid) === 'Active',
            "and clio's own tray icon is not hidden meanwhile");
        await sleep(500);
        Main.sessionMode.popMode('unlock-dialog');
        await until(() => indicator()?.visible === true, 'unlocked, the icon is back');
        await until(async () => await trayStatus(daemonPid) === 'Passive',
            "and clio's own tray icon is hidden again");
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'hidden',
                () => `also in the AppIndicator extension (${trayIcon()})`);
        }
        await open('the menu opens after that');
        check(onEntry() && await matches(''), 'with the keyboard in the search box, and its rows');
        await key(Clutter.KEY_Escape);
        await until(() => !isOpen(), 'Escape closes it');
        await shortcut();
        await until(isOpen, 'and Ctrl+Alt+V opens it');
        await shortcut();
        await until(() => !isOpen(), 'and closes it');
        await sleep(300);

        part('clio dies while the menu is open');
        await open('the menu opens again');
        GLib.spawn_command_line_sync(`kill -9 ${daemonPid}`);
        await until(() => !indicator().visible, 'the icon hides when clio is killed');
        check(!isOpen(), 'and its menu closes');
        check(shortcutIsFree(), 'and Ctrl+Alt+V goes to other programs again');
        await sleep(300);

        // At a login the Shell and the extension run before clio does. clio must leave the
        // extension time to attach before it shows a tray icon. An icon that is shown and hidden
        // at once is a second clio icon for a moment, and the AppIndicator extension logs errors
        // when an icon goes while it is still loading the rows of its menu.
        part('clio starts after the Shell and the extension, as at a login');
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'none',
                () => `the tray icon of the killed clio is gone (${trayIcon()})`);
        }
        let trayItems = watchTrayItems();
        let since = now();
        daemonPid = startDaemon();
        // Well past the time after which a clio without an extension shows its tray icon.
        const seen = await follow(since, 3 * GRACE_MS);
        trayItems.stop();
        note(`icons: ${seen.map(s => `${s.ms} ms ${s.icons}`).join(' -> ')}`);
        const back = seen.find(s => s.clio);
        check(back !== undefined,
            `the icon returns when clio is started again (after ${back?.ms} ms)`);
        check(trayItems.seen.length === 0,
            `that clio put no tray icon of its own on the bus (${trayItems.seen.length})`);
        check(await trayStatus(daemonPid) === 'no tray icon',
            `and has none now (${await trayStatus(daemonPid)})`);
        if (APPINDICATOR) {
            check(seen.every(s => s.tray !== 'visible'),
                'so the AppIndicator extension never drew a second clio icon');
        }
        await sleep(300);

        part('clear, quit');
        await shortcut();
        await until(() => isOpen() && rows().length > 0, 'Ctrl+Alt+V opens the menu of that clio');
        await click(row('Clear history'));
        await until(async () => await count() === 0, '"Clear history" empties the history');
        await open('the menu opens again');
        await until(() => row('No history yet') && rows().length === 0,
            'an empty history says "No history yet"');
        await shot('5-empty');
        await click(row('Quit'));
        await until(() => !indicator().visible, '"Quit" stops clio and the icon goes away');

        part('clio starts with the extension turned off');
        Main.extensionManager.disableExtension(UUID);
        await sleep(300);
        trayItems = watchTrayItems();
        since = now();
        daemonPid = startDaemon();
        await until(() => trayItems.seen.length > 0,
            'with no extension to attach, clio puts a tray icon on the bus');
        trayItems.stop();
        const waited = Math.round(((trayItems.seen[0]?.at ?? since) - since) / 1000);
        check(waited >= GRACE_MS,
            `after it gave an extension ${GRACE_MS} ms to attach (${waited} ms after its start)`);
        await until(async () => await trayStatus(daemonPid) === 'Active', 'the tray icon is shown');
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'visible',
                () => `the AppIndicator extension draws it (${trayIcon()})`);
        }
        // Long enough for the AppIndicator extension to load the menu of that icon.
        await sleep(1000);
        Main.extensionManager.enableExtension(UUID);
        await until(() => indicator()?.visible === true, 'turned on, the extension shows its icon');
        await until(async () => await trayStatus(daemonPid) === 'Passive',
            "and clio's own tray icon is hidden");
        if (APPINDICATOR) {
            await until(() => trayIcon() === 'hidden',
                () => `also in the AppIndicator extension (${trayIcon()})`);
        }
        await client.request('quit');
        await until(() => !indicator().visible, 'clio is told to quit, and the icon goes away');
        client.destroy();
        next.destroy();
    }
}
