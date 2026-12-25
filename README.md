<p align="center">
  <img src="assets/icon.png" width="72" alt="">
</p>

<h1 align="center">BorderlessWM</h1>

<p align="center">
  Borderless windows that snap into place, for Windows 11.
</p>

BorderlessWM takes the title bar and the frame off your windows, and puts them side by side in zones that you
draw yourself. It works with the keyboard and with the mouse, and can set up each app the way you like when it
opens.

![The Windows page of BorderlessWM: the open windows, and the zones of the monitor](docs/images/windows.png)

## Why use it

- **Nothing around your windows.** One shortcut takes the border off a window, and another one off all of them.
- **Your own zones.** Pick a ready-made layout or draw one. Move a window to another zone, or swap two windows.
- **Zones make room.** When an app makes its window larger, such as to open a panel at its side, the windows next to it
  shrink, and go back after. This is called [dynamic zones](docs/guide.md#dynamic-zones), and can be turned off.
- **Apps open where you want them.** A profile gives an app its zone, its size or the full screen each time.
- **A shortcut for each app.** It [opens the app](docs/guide.md#a-shortcut-that-opens-an-app), or brings it to the
  front if it is already open.
- **Your apps at once.** A [setup](docs/guide.md#setups) opens a few apps with one shortcut, each in its zone.
- **It leaves apps alone.** It only uses functions that Windows offers to every program, and puts no code in other
  apps. Quitting puts every border back.
- **Small and private.** One file without an installer. It only goes online to look for a new version on GitHub, sends
  nothing about you or your apps, and has a switch to turn that off.

## The main shortcuts

| Keys | What they do |
| --- | --- |
| **Win + B** | Border of the active window off or on |
| **Win + Ctrl + B** | Borders of all windows off or on |
| **Win + Space** | Fullscreen, and back |
| **Win + M** | Minimise the active window |
| **Win + Q** | Close the active window |
| **Win + arrow keys** | Move the window to the next zone. Down minimises it from the lowest one |
| **Win + Alt + arrow keys** | Swap the window with the one in the next zone |
| **Win + Ctrl + Shift + arrow keys** | Switch to the window beside the active one |
| **Win + Ctrl + number** | Change the layout |
| **Win + middle mouse button** | Drag a window from anywhere inside it, to a zone |
| **Win + Shift + `** | Open the app's window |

You can also drag a window to an edge of the screen, and drag the edge between two windows to resize both.
You can choose other shortcuts in Settings > Shortcuts, and other keys and buttons for dragging in Settings > Mouse.
[The guide](docs/guide.md) has all shortcuts and options.

## The tray menu

Right-click the icon next to the clock. A left click opens the app's window.

![The tray menu, in the dark and the light mode of Windows](docs/images/tray-menu.png)

| Option | What it does |
| --- | --- |
| A layout | Changes to it, on the monitor where the menu is open |
| **Snap windows to zones** | Turns snapping on or off. Off gives Win + arrow keys back to Windows |
| **All windows borderless** | Takes the border off every window, new ones too, or puts them back |
| **See what is new in …** | Shows what a new version has, and where to get it. Only there if there is one |
| **Open** | Opens the app's window |
| **Settings** | Opens the app's window at the settings |
| **Quit** | Closes the app, and puts all borders back |

## Layouts

A layout is a set of zones. Use one of the ready-made ones, or draw your own over the whole screen.

![The Layouts page, with the ready-made layouts](docs/images/layouts.png)

## Get started

1. Download the zip of the [latest release](https://github.com/impasse-dev/BorderlessWM/releases/latest), or
   [build the app](#build) yourself.
2. Put `BorderlessWM.exe` in a folder of its own. It keeps its settings there.
3. Open it. A short introduction shows the first steps, and an icon appears next to the clock.
4. Choose a layout, and press Win + arrow keys to move a window through its zones.

![The introduction, with the first steps](docs/images/introduction.png)

From then on the app looks for new releases once a day. If there is one, a screen shows what is new and how to put it
in. The app does not download or install anything by itself. You can turn this off in Settings > General.
[Updates](docs/guide.md#updates) has the details.

Windows may warn you the first time, because the app is not signed. To remove the app, turn off "Start with
Windows" if you turned it on, quit it and delete its folder.

## Good to know

- It is used on Windows 11 with one monitor. Several monitors are only tested with pretend ones, and Windows 10 is
  not tested.
- Some apps, such as many browsers, draw their own title bar. That bar stays, because it is a part of the app, but the
  window still fills its zone to the edges.
- Every app has a smallest size. If the windows in a layout need more room than the screen has, they overlap.
- To change apps that run as administrator, BorderlessWM has to run as administrator too. There is a setting for it.

## Documentation

- [Guide](docs/guide.md): every page and option
- [The settings file](docs/settings-file.md): for changing settings by hand
- [How it works](docs/how-it-works.md): the code, and what it uses of Windows

## Build

You need [Rust](https://rustup.rs). `rust-toolchain.toml` picks the right version by itself.

On Linux, which is how the app is built and tested so far:

    sudo apt install mingw-w64
    rustup target add x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

The app is then `target/x86_64-pc-windows-gnu/release/BorderlessWM.exe`.

On Windows, `cargo build --release` with the C++ build tools of Visual Studio should give
`target\release\BorderlessWM.exe`. That is not tested yet.

`cargo test` runs the tests, also on Linux.

## Licence and credits

Copyright (C) 2026 impasse-dev

BorderlessWM is free software: you can redistribute it and change it under the terms of the
[GNU General Public License](LICENSE), version 3 only. It comes without any warranty.

It is written from scratch, with ideas from [ihateborders](https://github.com/Z1xus/ihateborders) and
[Borderless Gaming](https://github.com/andrewmd5/Borderless-Gaming). Parts of it follow Microsoft PowerToys, and
the icons are from Fluent UI System Icons, but it is not a Microsoft product. [NOTICE](NOTICE) and
[THIRD-PARTY.txt](THIRD-PARTY.txt) have the licences of these parts and of the libraries. If you pass on the exe,
give these files and [LICENSE](LICENSE) along with it, and say where its source code is.
