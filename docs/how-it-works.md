# How it works

BorderlessWM only uses public Windows functions, from its own processes. It puts no code in other apps.

## Two processes

- **The main process** has the icon next to the clock, the shortcuts and all changes to windows. It has an
  invisible window, and everything that happens arrives there as a message.
- **The app's window** is the same exe, started with `--window <page>`. It writes `settings.txt` and tells the
  main process to read it again. Because it is separate, nothing in it can hold up the keyboard. While
  you can see it, it hears when windows or settings change, and only draws itself again if something that it shows is
  different. It also looks by itself every few seconds, in case it missed something. While the mouse only moves over it,
  it draws itself at most 30 times a second.

Starting the exe again opens the window. Starting another copy or version takes the place of the one that runs:
the old one quits and undoes its changes, and the new one goes on with the settings in its own folder.

Other words on the command line: `--tray` starts without the window, and `--replace` takes the place of the
one that runs.

## What it uses

| For | Windows functions |
| --- | --- |
| Borders | `SetWindowLongPtrW` takes the title bar and the frame out of the style of a window. The old style is kept on the window with `SetPropW`, so that a later start can put it back too. A window that leaves room for a frame even then, as browsers do, keeps the invisible frame of Windows, because it draws its own title bar. Where the content of a window starts tells if it does. Apps made with Chromium are known by the class of their window, and for others the result of the first try is kept in `frames.txt` |
| Black title bars and outlines | `DwmSetWindowAttribute` |
| Window shadows | `SystemParametersInfoW` with `SPI_SETDROPSHADOW` |
| Moving | `SetWindowPos`, from a thread for each window, so that a slow app does not hold up the others. That thread does everything else that waits for the app too, such as taking its border off, in the order in which it was asked for. The main thread waits up to 50 milliseconds for it, once until the app answers again. A window that opens loses its border in the same step. If a window did not get as small as its zone, its size is remembered until it closes The windows at an edge that you drag move from one thread in common steps, so that both sides stay together. One that does not answer within 50 milliseconds goes back to its own thread, and the others go on without it |
| Shortcuts and dragging | `SetWindowsHookExW` with the low-level keyboard and mouse hooks. They run on their own thread and only post messages |
| New and moved windows | `SetWinEventHook`. Only borderless windows are looked at with a timer as well, four times a second, for apps that put their border back. An app that is known to do that is looked at every few milliseconds in its first five seconds. For dynamic zones it hears about changes of place and size, but only from the apps of windows that are in zones. The windows next to one that changes its size follow with the first report, at most once every 10 milliseconds. The same goes for windows that cover a monitor, which are put back when their app changes their size |
| Zones on the screen | Direct2D and DirectWrite, or GDI if that fails |
| Sound of an app | The audio sessions of Windows |
| Looking for a new version | WinHTTP |
| Starting a setup | `SetWinEventHook` tells when a window opens, so nothing is looked at in between. One timer ends the wait after two minutes |
| Starting apps | `ShellExecuteW`. If this app runs as administrator, it asks the desktop to start them with `IShellDispatch2`, so that they do not get its rights |
| Hiding the taskbar automatically | `SHAppBarMessage` |
| Virtual desktops | The registry, which Windows keeps up to date |

The keyboard hook sees every key, as any such hook does. It only acts on the shortcuts, and does not store
or send anything. The mouse hook is only there while the keys of a mouse shortcut are held, or always if that
shortcut has no keys. The only code for the network is the one for [updates](#updates).

Everything is undone when the app quits: borders, title bar colours, the taskbar, sound, the mouse cursor, and
the snapping of Windows at the edges of the screen. Only automatic hiding of the taskbar and the shadows of
windows stay as you chose them, because those are settings of Windows.

## Updates

1. A thread asks `api.github.com` for the latest release over HTTPS, which is never a draft or a test version. It has to
   be newer than the app and have the zip under its usual name.
2. The first list in the notes of the release is shown as plain text, on a screen in the app's window.
3. The button for the release page opens an address that is made from the version number. No address from the answer is
   used.

The app downloads no program and changes none. Versions 0.26.0 to 0.29.0 did, and can still install a newer one, which
then takes over the windows as they are.

## The code

| File | What is in it |
| --- | --- |
| `main.rs` | The start, the main window and its messages |
| `app.rs` | What happens with keys, the mouse and windows |
| `window.rs` | Other apps' windows: what they are, where they are, and their border |
| `zones.rs`, `edit.rs` | Layouts, the choice of the next zone, and changes to zones. No Windows functions |
| `beside.rs` | Which window is next to the active one, for the keys that switch. No Windows functions |
| `dynamic.rs`, `watch.rs` | Zones that make room for a window, and hearing when one changes its size |
| `settings.rs`, `store.rs`, `places.rs`, `frames.rs` | The files next to the app |
| `outline.rs` | Keeps outlines black when the focus changes, from a thread of its own |
| `keys.rs` | The keyboard and mouse hooks |
| `shortcut.rs`, `launch.rs` | Shortcuts that open an app: what they start, what else uses the keys, and starting it |
| `setups.rs`, `app/setups.rs` | Setups: what they are, without Windows functions, and starting one |
| `grab.rs` | Shortcuts with a mouse button, and what the other keys do during a drag |
| `mover.rs`, `handles.rs` | Everything that waits for another app, such as moving its windows, and the edges between windows that can be dragged |
| `together.rs` | Moves the windows at an edge that is dragged in common steps |
| `overlay.rs`, `painter.rs`, `panel.rs`, `theme.rs` | What shows over the screen while dragging |
| `extras.rs` | The advanced options of a profile that change more than the window |
| `tray.rs`, `flyout.rs`, `popup.rs` | The icon next to the clock and its panel |
| `desktop.rs`, `snapbar.rs`, `startup.rs`, `admin.rs` | Virtual desktops, settings of Windows, "Start with Windows", administrator |
| `update.rs`, `release.rs` | Looking for a new version, and reading the answer of GitHub |
| `ui.rs`, `ui/` | The app's window, with [egui](https://github.com/emilk/egui) |

## Old names

The app was called Borderless Zones and then ImmersiveWM. Names that Windows knows it by still start with
`BorderlessZones`, such as the class of its main window and its value for "Start with Windows". That way it can
take the place of an older version, and undo what that one left.
