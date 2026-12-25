// The clio menu in the GNOME top bar: a search box, the history rows, and the rows that control
// clio. This file only draws the menu and sends requests. The clio daemon builds the rows, and it
// alone reads the clipboard and the database. While the menu is closed, the extension only keeps
// its `attach` connection to clio, watches for clio's socket to appear, and holds the shortcut
// that opens the menu. It does not poll.

import Atk from 'gi://Atk';
import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

import {Client, LatestOnly, Presence, socketPath} from './client.js';

Gio._promisify(Gio.File.prototype, 'read_async');
Gio._promisify(GdkPixbuf.Pixbuf, 'new_from_stream_async');

// The box a picture row has to fit in, in logical pixels. The macOS menu uses the same one.
const PICTURE_MAX = [340, 40];
// Opens and closes the menu from any window.
const SHORTCUT = '<Control><Alt>v';
// The number of the key that is P on a US keyboard.
const P_KEY_CODE = 33;

// Whether a key press is of the P key. Where the keyboard layout has Latin letters, that is the
// key with the letter. A layout without them, such as Russian or Greek, has no such key, and
// there it is the key in the same place. Going by the place alone would give Dvorak, which has
// L in that place, a second P key.
function isP(event) {
    const symbol = event.get_key_symbol();
    return symbol === Clutter.KEY_p || symbol === Clutter.KEY_P ||
        (symbol > 0x7f && event.get_key_code() === P_KEY_CODE);
}

// A request fails when clio is not running, and a picture fails when its file is missing. Both
// are expected and stay out of the journal. What is left is logged: clio refusing a request, such
// as a copy of an item that is gone, or a mistake in this file.
function report(error) {
    if (!(error instanceof GLib.Error))
        logError(error, 'clio');
}

// A key combination that works whatever window has the keyboard. While it is held here, no
// application gets it.
class Shortcut {
    constructor(accelerator, onPress) {
        this._accelerator = accelerator;
        this._action = Meta.KeyBindingAction.NONE;
        this._pressedId = global.display.connect('accelerator-activated', (_display, action) => {
            if (action === this._action)
                onPress();
        });
    }

    hold() {
        if (this._action !== Meta.KeyBindingAction.NONE)
            return;
        // Without this flag a held key would open and close the menu again and again.
        this._action = global.display.grab_accelerator(
            this._accelerator, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
        if (this._action === Meta.KeyBindingAction.NONE) {
            console.warn(`clio cannot use ${this._accelerator}: something else has it`);
            return;
        }
        // Where the Shell's own shortcuts for top bar menus work: also in the overview, and
        // while a menu is open, but not over a dialog or on the lock screen.
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(this._action),
            Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW | Shell.ActionMode.POPUP);
    }

    release() {
        if (this._action === Meta.KeyBindingAction.NONE)
            return;
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(this._action),
            Shell.ActionMode.NONE);
        global.display.ungrab_accelerator(this._action);
        this._action = Meta.KeyBindingAction.NONE;
    }

    destroy() {
        this.release();
        global.display.disconnect(this._pressedId);
    }
}

// One item of the history. A text row shows its label, an image row its picture.
const Row = GObject.registerClass(
class ClioRow extends PopupMenu.PopupBaseMenuItem {
    // `change(op)` deletes, pins or unpins this row's item.
    _init(item, change) {
        // Not `hover`: with it the row under the pointer takes the keyboard, also when it is a
        // new row that appeared under a pointer at rest. The rows are made again after each
        // keystroke of a search and after a delete or pin, and that must not move the keyboard.
        super._init({hover: false});
        this.connect('motion-event', () => {
            this.active = true;
            return Clutter.EVENT_PROPAGATE;
        });
        this._item = item;
        this._change = change;
        // Read out by screen readers, also when the picture has replaced the label. The pin
        // mark is a label of its own, which they do not read once the row has a name.
        this.accessible_name = item.pinned ? `Pinned: ${item.label}` : item.label;

        this.add_child(new St.Label({
            text: item.pinned ? '★' : '',
            style_class: 'clio-star',
            y_align: Clutter.ActorAlign.CENTER,
        }));
        this._label = new St.Label({text: item.label, y_align: Clutter.ActorAlign.CENTER});
        this.add_child(this._label);

        if (item.thumb) {
            this._loading = new Gio.Cancellable();
            this.connect('destroy', () => this._loading.cancel());
            this._showPicture(item.thumb).catch(report);
        }
    }

    // Shows the thumbnail in place of the label. It throws when the file is missing or is not
    // an image, or when the row has been destroyed meanwhile; the label then stays.
    async _showPicture(path) {
        const stream = await Gio.File.new_for_path(path)
            .read_async(GLib.PRIORITY_DEFAULT, this._loading);
        let pixbuf;
        try {
            pixbuf = await GdkPixbuf.Pixbuf.new_from_stream_async(stream, this._loading);
        } finally {
            stream.close(null);
        }

        const {width, height} = pixbuf;
        const content = St.ImageContent.new_with_preferred_size(width, height);
        content.set_bytes(
            global.stage.context.get_backend().get_cogl_context(),
            pixbuf.read_pixel_bytes(),
            pixbuf.has_alpha ? Cogl.PixelFormat.RGBA_8888 : Cogl.PixelFormat.RGB_888,
            width, height, pixbuf.rowstride);

        // Fit the box, keep the shape, never enlarge.
        const fit = Math.min(PICTURE_MAX[0] / width, PICTURE_MAX[1] / height, 1);
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        this._label.hide();
        this.add_child(new Clutter.Actor({
            content,
            width: Math.max(width * fit, 1) * scale,
            height: Math.max(height * fit, 1) * scale,
            y_align: Clutter.ActorAlign.CENTER,
            // Thumbnails are stored at twice the size of the box, and older ones larger still.
            minification_filter: Clutter.ScalingFilter.TRILINEAR,
        }));
    }

    // Alt+BackSpace or Alt+Delete deletes this row, Alt+P pins or unpins it. The menu closes
    // only when a row is activated, and these keys do not activate it.
    vfunc_key_press_event(event) {
        const symbol = event.get_key_symbol();
        const state = event.get_state();
        if (state & Clutter.ModifierType.MOD1_MASK) {
            let op = null;
            if (symbol === Clutter.KEY_BackSpace || symbol === Clutter.KEY_Delete)
                op = 'delete';
            else if (isP(event))
                op = this._item.pinned ? 'unpin' : 'pin';
            if (op) {
                // A held key repeats, and would go on to delete the rows that move up.
                if (!(event.get_flags() & Clutter.EventFlags.FLAG_REPEATED))
                    this._change(op);
                return Clutter.EVENT_STOP;
            }
        }

        // A menu row takes Return, but not the Enter key of the number pad, which the search
        // box does take. As for Return, Caps Lock and Num Lock do not count as modifiers.
        const modifiers = state & Clutter.ModifierType.MODIFIER_MASK &
            ~(Clutter.ModifierType.LOCK_MASK | Clutter.ModifierType.MOD2_MASK);
        if (!modifiers && (symbol === Clutter.KEY_KP_Enter || symbol === Clutter.KEY_ISO_Enter)) {
            this.activate(event);
            return Clutter.EVENT_STOP;
        }
        return super.vfunc_key_press_event(event);
    }
});

const Indicator = GObject.registerClass(
class ClioIndicator extends PanelMenu.Button {
    _init(client, icon) {
        super._init(0.5, 'clio');
        this._client = client;
        this._rows = [];
        this._paused = false;
        // For the `menu` requests: a late answer to an older one is dropped.
        this._latest = new LatestOnly(client);
        // Settles when the latest `menu` request has been answered and shown.
        this._listed = Promise.resolve();

        this.add_child(new St.Icon({gicon: icon, style_class: 'system-status-icon'}));
        // A fixed width, so the menu does not jump about while the rows change with the search.
        this.menu.box.add_style_class_name('clio-menu');

        // The search box is not a row that can be highlighted: only its text takes the keyboard.
        const search = new PopupMenu.PopupBaseMenuItem({reactive: false, can_focus: false});
        this._entry = new St.Entry({
            hint_text: 'Type to search…',
            primary_icon: new St.Icon({icon_name: 'edit-find-symbolic'}),
            style_class: 'clio-search',
            can_focus: true,
            x_expand: true,
        });
        search.add_child(this._entry);
        this.menu.addMenuItem(search);

        this._history = new PopupMenu.PopupMenuSection();
        this.menu.addMenuItem(this._history);
        this._warning = new PopupMenu.PopupMenuItem('', {reactive: false, can_focus: false});
        this._warning.label.clutter_text.line_wrap = true;
        this._warning.hide();
        this.menu.addMenuItem(this._warning);
        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        this._pause = this.menu.addAction('Pause capture',
            () => this._send(this._paused ? 'resume' : 'pause'));
        this._autostart = this.menu.addAction('Launch at startup',
            () => this._send('autostart'));
        this._autostartCheck = new St.Label({
            text: '✓',
            x_expand: true,
            x_align: Clutter.ActorAlign.END,
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        this._autostart.add_child(this._autostartCheck);
        this.menu.addAction('Settings…', () => this._send('settings'));
        this.menu.addAction('Clear history', () => this._send('clear'));
        this.menu.addAction('Quit', () => this._send('quit'));

        const text = this._entry.clutter_text;
        text.connect('text-changed', () => {
            this._listed = this._refresh();
        });
        text.connect('activate', () => this._copyTopMatch().catch(report));
        text.connect('key-press-event', (_text, event) => {
            // Alt+P pins the highlighted row. Here none is highlighted, and without this the
            // text box would type the letter of that key.
            const alt = event.get_state() & Clutter.ModifierType.MOD1_MASK;
            if (alt && isP(event))
                return Clutter.EVENT_STOP;
            return Clutter.EVENT_PROPAGATE;
        });
        this._entry.connect('key-press-event', (_entry, event) => {
            // Left and Right move the caret. This sees them only when the text had no use for
            // them, as with Alt held. Passed on, they would switch to the menu of the next icon
            // in the top bar.
            const symbol = event.get_key_symbol();
            if (symbol === Clutter.KEY_Left || symbol === Clutter.KEY_Right)
                return Clutter.EVENT_STOP;
            return Clutter.EVENT_PROPAGATE;
        });
        this.menu.actor.connect('captured-event', (_actor, event) => this._typeAhead(event));
        // Kept until the menu has faded out, so that it does not shrink while it closes.
        this.menu.connect('menu-closed', () => this._setRows([]));
    }

    // Call this once the indicator is in the top bar. The top bar gives the keyboard to the menu
    // when it opens, and this handler has to run after that one to give it to the search box.
    focusSearchOnOpen() {
        this.menu.connect('open-state-changed', (_menu, open) => {
            if (!open)
                return;
            this._entry.text = '';
            this._listed = this._refresh();
            this._entry.grab_key_focus();
        });
    }

    // For the shortcut. The top bar is hidden under a window that fills the screen, and the menu
    // then has no icon to open from.
    toggle() {
        if (this.mapped)
            this.menu.toggle();
    }

    // The keyboard is on the row that the pointer rests on, or that the arrow keys moved to.
    // What is typed there is still meant for the search box.
    _typeAhead(event) {
        if (event.type() !== Clutter.EventType.KEY_PRESS || !this.menu.isOpen ||
            this._entry.clutter_text.has_key_focus())
            return Clutter.EVENT_PROPAGATE;

        const symbol = event.get_key_symbol();
        // With a search typed, the keys that move the caret are meant for the box too. On a
        // row, Left and Right would switch to the menu of the next icon in the top bar, and the
        // search would be lost.
        const caret = this._entry.text !== '' && [Clutter.KEY_Left, Clutter.KEY_Right,
            Clutter.KEY_Home, Clutter.KEY_End].includes(symbol);
        // A dead key and the Compose key are no character themselves, but begin one.
        const composes = symbol === Clutter.KEY_Multi_key ||
            (symbol >= Clutter.KEY_dead_grave && symbol <= Clutter.KEY_dead_longsolidusoverlay);
        const types = Clutter.keysym_to_unicode(symbol) !== 0 ||
            symbol === Clutter.KEY_BackSpace || caret || composes;
        const shortcut = event.get_state() & (Clutter.ModifierType.CONTROL_MASK |
            Clutter.ModifierType.MOD1_MASK | Clutter.ModifierType.SUPER_MASK);
        if (!types || shortcut)
            return Clutter.EVENT_PROPAGATE;

        this._entry.grab_key_focus();
        this._entry.clutter_text.event(event, false);
        return Clutter.EVENT_STOP;
    }

    // Return in the search box copies the first match and closes the menu.
    async _copyTopMatch() {
        // With nothing typed, the first row is only the newest item, which nobody asked for.
        if (this._entry.text.trim() === '')
            return;
        const event = Clutter.get_current_event();
        // Return can come before the answer to the last keystroke. The rows are then still
        // those of the search before it.
        await this._listed;
        if (this.menu.isOpen)
            this._rows[0]?.activate(event);
    }

    // Sends a request whose answer the menu does not need.
    _send(op, arg = null) {
        this._client.request(op, arg).catch(report);
    }

    // Deletes, pins or unpins an item and lists the history again. The menu stays open.
    async _change(op, id) {
        await this._client.request(op, `${id}`).catch(report);
        this._listed = this._refresh();
    }

    // Asks clio for the rows that match the search box, and for its state, and shows them.
    async _refresh() {
        // A delete or pin may be answered when the menu has closed, or when disable() has
        // destroyed it. There is then nothing to list, and no search box to read.
        if (!this.menu.isOpen)
            return;
        let reply;
        try {
            reply = await this._latest.request('menu', this._entry.text);
        } catch (e) {
            report(e);
            return;
        }
        // An older answer, which comes as null, must not replace a newer one. And the menu may
        // have closed meanwhile.
        if (reply === null || !this.menu.isOpen)
            return;

        // After a delete or pin, the highlight stays at the same place in the list.
        const highlighted = this._rows.findIndex(row => row.has_key_focus());
        if (highlighted >= 0)
            this._entry.grab_key_focus();
        this._setRows(reply.items);
        if (highlighted >= 0)
            this._rows[Math.min(highlighted, this._rows.length - 1)]?.grab_key_focus();

        this._warning.label.text = `⚠ ${reply.warning ?? ''}`;
        this._warning.visible = reply.warning !== null;
        this._paused = reply.paused;
        this._pause.label.text = reply.paused ? 'Resume capture' : 'Pause capture';
        this._autostartCheck.visible = reply.autostart;
        // A screen reader cannot tell that the mark belongs to the row. It reads this state.
        if (reply.autostart)
            this._autostart.add_accessible_state(Atk.StateType.CHECKED);
        else
            this._autostart.remove_accessible_state(Atk.StateType.CHECKED);
    }

    _setRows(items) {
        this._history.removeAll();
        this._rows = items.map(item => {
            const row = new Row(item, op => this._change(op, item.id));
            row.connect('activate', () => this._send('copy', `${item.id}`));
            this._history.addMenuItem(row);
            return row;
        });
        if (this._rows.length === 0 && this.menu.isOpen) {
            const nothing = this._entry.text.trim() === '' ? 'No history yet' : 'No matches';
            this._history.addMenuItem(
                new PopupMenu.PopupMenuItem(nothing, {reactive: false, can_focus: false}));
        }
    }
});

export default class ClioExtension extends Extension {
    enable() {
        this._client = new Client();
        this._indicator = new Indicator(this._client,
            Gio.icon_new_for_string(`${this.path}/icons/clio-symbolic.svg`));
        // Shown only while clio is attached. Until then clio's own tray icon is the menu.
        this._indicator.hide();
        Main.panel.addToStatusArea(this.uuid, this._indicator);
        this._indicator.focusSearchOnOpen();

        this._shortcut = new Shortcut(SHORTCUT, () => this._indicator.toggle());
        this._presence = new Presence(socketPath(), present => {
            this._indicator.visible = present;
            // Without clio there is no menu to open, and the keys are for the applications.
            if (present)
                this._shortcut.hold();
            else
                this._shortcut.release();
        });
        this._presence.start();
    }

    // Runs at every screen lock too, so it has to undo all of enable().
    disable() {
        // Closing the connection brings clio's own tray icon back.
        this._presence.destroy();
        this._presence = null;
        this._shortcut.destroy();
        this._shortcut = null;
        this._client.destroy();
        this._client = null;
        this._indicator.destroy();
        this._indicator = null;
    }
}
