# Guide

- [First steps](#first-steps)
- [Shortcuts](#shortcuts)
- [The tray menu](#the-tray-menu)
- [Windows](#windows)
- [Zones and layouts](#zones-and-layouts)
- [The mouse](#the-mouse)
- [Profiles](#profiles)
- [Setups](#setups)
- [Settings](#settings)
- [Updates](#updates)
- [Several monitors](#several-monitors)
- [Virtual desktops](#virtual-desktops)
- [Conflicts with Windows](#conflicts-with-windows)
- [When something is wrong](#when-something-is-wrong)

## First steps

![The introduction](images/introduction.png)

The app shows this once, when it starts for the first time. **Show again** in Settings > General brings it back.

1. **Choose a layout** on the Layouts page, or draw your own. It is a set of zones, which are the places for your windows.
2. **Take the border off** a window with Win + B, or off all of them with Win + Ctrl + B.
3. **Move the window** with Win + arrow keys, or hold Win and drag it with the middle mouse button.
4. **Save a profile** on the Windows page, if an app should open like this every time.

The app keeps running when you close its window. Click its icon next to the clock to open the window again, or right-click
it and choose **Quit** to stop the app and put all borders back.

## Shortcuts

| Keys | What they do |
| --- | --- |
| Win + B | Takes the border off the active window, or puts it back |
| Win + Ctrl + B | The same for all windows, new ones too |
| Win + Space | Fullscreen without a border. Again to go back |
| Win + M | Minimises the active window |
| Win + Q | Closes the active window |
| Win + Shift + B | Excludes the active app, or includes it again |
| Win + Shift + ` | Opens the app's window |
| Win + arrow keys | Moves the window to the next zone in that direction |
| Win + down, in the lowest zone | Minimises the window. Win + up right after that brings it back |
| Win + Alt + arrow keys | Swaps the window with the one in the next zone in that direction |
| Win + Ctrl + Alt + arrow keys | Stretches the window over more zones |
| Win + Ctrl + Shift + arrow keys | Switches to the window in that direction, and moves nothing |
| Win + Ctrl + number | Changes the layout of the monitor with the mouse |
| Win + PgUp or PgDn | Goes through the windows in the same zone |

You can choose other keys for most of these in Settings > Shortcuts, and also set one that turns snapping on or off. Only
Win + arrow keys and Win + PgUp or PgDn are always the same.

Up to version 0.32.3, Win + Ctrl + Alt + number changed the layout. To have that back, click **Change the layout** in
Settings > Shortcuts, hold those keys and press a number.

Win + Ctrl + Shift + arrow keys make the window to the left, to the right, above or below the active one. It has to be one
that you can see: windows behind others and minimised ones do not count. If two are next to it, such as two above each
other next to a high one, it is the one that you used last. This works with every window, also outside of zones, on
another monitor, and while snapping is off.

Win + M, Win + Q and the keys to switch windows also work in excluded apps. Closing is the same as a click on the close button, so an app can still
ask to save your work.

An app can also have a [shortcut that opens it](#a-shortcut-that-opens-an-app), and a [setup](#setups) one that opens a few
apps at once.

[The mouse](#the-mouse) has what you can do with it.

## The tray menu

![The tray menu, in the dark and the light mode of Windows](images/tray-menu.png)

Click the icon next to the clock for the app's window, or right-click it for this menu. It follows the light or dark
mode of Windows, unless you choose one in Settings > Appearance > Colours.

| Option | What it does |
| --- | --- |
| A layout | Changes to it, on the monitor where the menu is open |
| A setup | Starts one of your first eight [setups](#setups), and closes the menu. Only there if you have saved one |
| **Snap windows to zones** | Turns snapping on or off. Off gives Win + arrow keys back to Windows |
| **All windows borderless** | Takes the border off every window, new ones too, or puts them back |
| **See what is new in …** | Opens the screen for a new version, see [Updates](#updates). Only there if there is one |
| **Open** | Opens the app's window |
| **Settings** | Opens the app's window at the settings |
| **Quit** | Closes the app, and puts all borders back |

The menu stays open after you choose a layout or turn a switch, so that you can see the change. Esc or a click
somewhere else closes it. The arrow keys, Tab, Space and Enter work in it too.

## Windows

![The Windows page](images/windows.png)

This page lists what is open. No window is picked at first, and the small layouts below the zones change the layout
of the monitor. Pick a window, then:

- Click a zone to put the window there. The small layouts still change the layout.
- **Borderless** takes the title bar and the frame off.
- **Fullscreen** covers the whole monitor. Again to go back to how the window was.
- **Always on top** keeps it over other windows.
- **Exclude** leaves the app alone: no border changes, snapping, dragging or profile. A second click
  includes it again.
- **Save as profile** does the same whenever the app opens. It only includes a zone that you bookmark: click
  **Bookmark zone** in the zone of the window, or click that zone again.
- **Advanced options** are saved in the profile too, see [Profiles](#profiles).

Right-click a window in the list for a menu with the same four buttons, and **Save as profile**. If the app has a profile,
that is **Edit profile**.

**All windows borderless**, or Win + Ctrl + B, takes the border off every window, also of ones that open
later. Turning it off gives the borders back, except to windows that you made borderless yourself or with a
profile. If you give one window its border back while this is on, its app keeps it from then on.

Dialogs and apps from the Microsoft Store keep their title bar. On Windows 11 it turns black, and so does a
frame that an app keeps putting back. Apps that draw their own title bar keep its colours. Turn this off with
Settings > Appearance > Black title bars.

Browsers and other apps that draw their own title bar keep the frame of Windows, which cannot be seen, and fill their zone
to the edges. Windows 11 still draws a thin line around such a window. To make that line black, choose **Black** in
Settings > Appearance > Outline. Some of these apps ask for the usual colour each time that they get or lose the focus. The
app makes the line black again right after that, so it can still flash for a moment.

## Zones and layouts

![The Layouts page](images/layouts.png)

Win + arrow keys move the active window to the next zone in that direction, and Win + Ctrl + Alt + arrow keys
stretch it over more zones. If two zones are next to the window on that side, such as two above each other next to
a high one, it goes to the one without a window. A zone that is straight ahead is always the one, also with a window
in it.

A window that fills the screen goes on filling it. If its app changes its size, such as RuneLite when its panel opens, it
goes right back. That is the same for Win + Space, a maximized window, and one that is dropped over all zones. It ends when
you move the window or change its size, or when its app makes it smaller than maximized with its own button.

Win + Alt + arrow keys swap the active window with the one in the next zone. Each gets the place and the size of the
other, and the active window stays the active one. If there are several windows in that zone, it is the one on top. If
there is none, the window just moves there, and so does a window that is not in a zone yet.

- Click a layout to use it, or its pencil to edit it over the whole screen.
- A **grid** fills the screen, and its zones share their edges. A **canvas** has zones of any size anywhere,
  also over each other. The smallest zone under the mouse wins, which can be changed in Settings > Snapping.
- The number of a layout is its place: the first is 1 and the tenth is 0. Drag a layout to move it, or click
  its number to choose another. Win + Ctrl + number changes to that layout.
- The bin next to the pencil deletes a layout, after you confirm it. Monitors that used it get the layout that
  takes its place. **New layout** can bring back the ones that the app came with. The last layout stays.
- When the layout changes, windows go to the zone with the same number.

### Dynamic zones

Some apps make their own window larger, for example to open a panel at the side. Then the zones next to it get smaller,
and the windows in them with it. When the app gets smaller again, or its window is moved, minimised or closed, all zones
go back to their normal size.

- A window that cannot get as small as its zone gets the room that it needs in the same way.
- Windows only shrink to their own smallest size. If that is not enough, they overlap.
- All windows along the same line move together, as when you drag the edge between them.
- Your layout does not change. Only dragging an edge yourself does that.
- It does not work with a canvas, because its zones share no edges, or with windows that are fullscreen.

It is on at first. Turn it off with **Dynamic zones** in Settings > Snapping.

## The mouse

| What you do | What happens |
| --- | --- |
| Hold Win and drag with the middle mouse button, anywhere in a window | Shows the zones, and drops the window in one |
| Hold Win while you drag a title bar | The same |
| Hold Ctrl during a drag | Takes more than one zone |
| Hold Alt during a drag | Hides the zones, to drop the window anywhere |
| Press a number during a drag | Changes the layout |
| Drag a window to a side of the screen | Takes the zones there. A corner takes one zone, and the top takes all |
| Drag the edge between two snapped windows | Resizes both. A double-click goes back to the sizes of the layout |
| Hold Win + Shift and drag with the middle mouse button | Resizes any window by its nearest side or corner. Off at first |

You can [choose other shortcuts](#shortcuts-with-the-mouse) for dragging and for resizing in Settings > Mouse.

While the app snaps at the edges of the screen, it pauses "Snap windows" for dragging in Windows itself.
Windows gets it back when you quit, when you turn the option off, and when you sign in again.

### Shortcuts with the mouse

Click the shortcut in Settings > Mouse, hold the keys, and press a mouse button. The cross turns it off, and Esc
leaves it as it was.

- **Keys**: Win, Ctrl, Alt and Shift, one or several of them.
- **Buttons**: left, middle, right and the two at the side, which are Mouse 4 and Mouse 5. The ones at the side also
  work without a key. The left and right button need more than Shift, because apps select with those.
- Dragging and resizing each have their own, and they cannot be the same.
- A click with the shortcut, without moving the mouse, still goes to the app. A drag with it does not, so with
  Ctrl + left mouse you can no longer copy a file by dragging it with Ctrl.
- While you play a game that is borderless, it does not get a drag with the shortcut either. Exclude the game to
  give it all buttons back.

Hold the same keys while you drag a title bar to see the zones. If the shortcut is a side button without a key, that
is Win. A key of the shortcut cannot do something else during the drag, so another one takes over:

| Shortcut for dragging | More than one zone | No zone |
| --- | --- | --- |
| Without Ctrl and Alt, such as Win + middle mouse | Ctrl | Alt |
| With Ctrl | Shift | Alt |
| With Alt | Ctrl | Shift |

Settings > Mouse always shows which keys these are.

## Profiles

![The Profiles page](images/profiles.png)

A profile is what happens when an app opens. It has the same options as the [Windows](#windows) page:

- Click a zone to bookmark it, and the app opens there. Click it again, and the app opens anywhere.
- **Borderless**, **Fullscreen** and **Always on top** are how it opens. **Exclude** leaves the app alone, until you click
  it again.
- **Advanced options** has the rest.

**New profile** makes one for an app, which does not have to be open.

The list also has your [setups](#setups), which are at the top. Click **Excluded** at the bottom to see the excluded apps.

These are the advanced options:

- **Exact size**: opens at this place and size, in place of a zone. It is only on the Profiles page.
- **Title contains**: only for windows with these words in the title. It is looked at again when the title
  changes, and it goes before a profile of the same app without a title.
- **If it has several windows**: all in the same place, each in the next free zone, or only the first.
- **Hide the taskbar**, **Hide the mouse cursor**, **Keep the cursor inside**: while the app is in front. A
  cursor that the app has made itself stays. Alt + Tab lets the cursor out.
- **Mute when it is not in front**: the sound is on again when the app is in front.
- **Trim left, top, right and bottom**: cuts off a strip that the app draws itself, up to 500 pixels at each
  side. It needs a borderless window. It does nothing for browsers and other apps that are made like them, such as
  Discord, because those do not let Windows cut anything off.
- **Remove the menu bar**: only menu bars of Windows itself, not ones that the app draws.
- **Wait before changing it**: for apps that set their own size while they start, up to 60 seconds.

All of it is undone when you quit. After a crash it is undone when the app starts again.

### A shortcut that opens an app

Click **Shortcut to open it** in a profile and press the keys. It is also on the Windows page under **Advanced
options**, where it is saved with the profile. Settings > Shortcuts lists all of them.

- **If the app is not open**, it starts, and opens in the way that its profile says, such as in a bookmarked zone.
- **If it is open**, the window that you used last comes to the front, also if it was minimised. It stays in its
  place, and there is no second copy.
- A shortcut that BorderlessWM or another app's profile uses is refused, with a line that says what uses it. One of
  Windows can be used, and then no longer does what it did in Windows.
- The app starts from its entry in the Start menu if it has one, or else from where it was when it was open last. It
  never gets the administrator rights of BorderlessWM.
- **What it opens** is for apps that start with another file, such as the launcher of a game. Choose that file, or a
  shortcut to it. If you have to click something in the launcher first, you still have to do that. The next press of
  the shortcut brings the app itself to the front.
- An app that hides next to the clock when you close it is started again, which shows its window in most apps.
- Older apps from the Microsoft Store have to be open while you set the shortcut, on the Windows page. If you want one
  for several of them, give each profile a title.

## Setups

![A setup on the Profiles page](images/setups.png)

A setup is a few windows with their places, such as a game, a chat and a browser. One shortcut opens the apps that are
closed and puts every window in its place.

1. Put your windows where you want them.
2. On the Profiles page, click **New setup**. Take out the windows that do not belong, and give it a name.
3. Click **None** next to **Shortcut to start it**, and press the keys. One that is in use is refused.

You can also start it with **Start** on its page, or from the [tray menu](#the-tray-menu).

When you start it:

- All closed apps start at the same time, and each goes to its place as soon as it opens. A slow one does not hold up the
  others.
- Open apps are only moved. They are not started again, and minimised ones come back.
- The first window in the list becomes the active one, unless you have gone to another window by then. The arrow next to a
  window moves it up in the list.
- The layout changes to the one that you saved, with the sizes that the zones had.
- Pressing the shortcut again puts everything back in place.

For each setup you can change:

- **The place of each window**: a zone, fullscreen, or the exact size that it had when you saved it.
- **Add an open window**, or the cross next to a window to take it out.
- **Other windows**: **Send behind** leaves them open behind the setup. **Minimise** also takes them off the screen,
  except for excluded apps. None of them is closed.
- **Save again** replaces the places with where the windows are now. Windows that are closed keep the place that they had.

Good to know:

- The setup only has the places and whether a window has a border. Everything else, such as always on top, still comes
  from the profile of the app. An app needs no profile to be in a setup.
- If a profile has another place for the app, the setup goes first when you start it. If you open the app by itself, its
  profile counts.
- It does not remember what was open inside an app, such as documents or tabs.
- If an app has two windows in a setup, it is started once. The second window gets its place if the app opens it by itself.
- An app that has no window after two minutes is named in a message, and the others stay as they are.
- If a zone is gone because you changed the layout, that window is left where it is, and the page says so.
- A window on another virtual desktop stays there, because Windows does not let one app move the windows of another.

## Settings

![The Snapping settings](images/settings.png)

**General**

- **Start with Windows**, for the user who turns it on.
- **Introduction** shows the [first steps](#first-steps) again.
- **Check for updates**, see [Updates](#updates).
- **Advanced**
  - **Run as administrator** also changes apps that run as administrator. Windows asks each time the app
    starts. If you say no, it runs without.
  - **Settings folder** opens the folder with the app and [its files](settings-file.md).
  - **Reset settings** keeps your layouts, profiles, setups and excluded apps.

**Snapping**

- **Snap windows to zones** is for all of it. When it is off, Win + arrow keys are those of Windows.
- **Dynamic zones**: when an app needs more room than its zone has, the zones next to it get smaller, and go back when
  it no longer does. See [Dynamic zones](#dynamic-zones).
- **Snap at the edges of the screen** uses your zones in place of the snapping of Windows.
- **Layout panel** (off at first): drag a window to the top of the screen to drop it on a zone of any layout.
  It works best with the snap bar of Windows turned off, and the app shows how to do that.
- **Reopen apps in their last zone** (off at first): an app without a profile opens in the zone that you used
  last. Drag it out of the zone, and that is forgotten.
- **Back to the original size** (off at first): a window that leaves its zone gets the size from before.
- **When zones overlap** (under Advanced): which zone of a canvas a window goes to.

**Mouse**

- **Drag from anywhere in a window**: the [shortcut](#shortcuts-with-the-mouse) for it, which is Win + middle mouse at
  first.
- **Resize from anywhere in a window** (off at first): has a shortcut of its own. **Turn on** starts with Win + Shift +
  middle mouse.
- **Only show an outline while resizing** (off at first): windows get their new size once, when you let go of the
  mouse, and until then you see their places as zones. This is smoother with apps that are slow to draw. Esc leaves
  the sizes as they were. It is for resizing with the shortcut above, and for the edge between two windows. When you
  drag a window's own edge, Windows resizes it.
- **See-through window** (off at first): shows what is behind a window while you drag it. Some apps flicker with
  this.
- **Show zones with every drag** (off at first): also when you drag a title bar without holding a key. The key hides
  them then.

**Appearance**

- **Opacity** of the zones starts at 10 %. The chosen zone and the numbers are always stronger than that.
- **Colours** are for the zones, the layout panel, the tray menu and the bar between two windows. **Automatic**
  follows the light or dark mode of Windows. **Light** and **Dark** stay the same whatever Windows uses. With
  **Custom** you pick the colours of the zones, and the rest follows Windows.
- **Numbers** shows the number of each zone.
- **Gap between them** is the space between windows in zones, up to 64 pixels.
- **Square corners in zones**, **Black title bars** and **Outline**, see [Windows](#windows).
- **Window shadows** is the setting **Show shadows under windows** of Windows itself, for all apps. The switch shows what
  Windows has now. Changing it here changes it in Windows, so it also stays when you quit or reset the settings.
- **Automatically hide the taskbar** is the setting of Windows itself. The app only changes it when you use the
  switch, and does not put it back when you quit or reset the settings.
- **Only show the taskbar with the Start menu** (off at first): press the Windows key to see it. It also shows
  with the search and with what opens from the taskbar, but not with the mouse at the edge of the screen. Turn on
  automatic hiding too, else the space of the taskbar stays empty. The taskbar comes back when you quit.

**Shortcuts**

- The ones for the **active window** and the **global** ones can be changed or removed. Each needs Win, Ctrl or
  Alt.
- **Swap with the next zone**, **Stretch over more zones** and **Switch to the window beside it** always have the arrow
  keys, and **Change the layout** always has the numbers. You choose what to hold with them: click the shortcut, hold the keys, and press an arrow key or a
  number.
- **Start a setup** lists the shortcuts of your [setups](#setups).
- **All other shortcuts** lists the ones that are always the same.

**Monitors and desktops** has the options for [several monitors](#several-monitors) and
[virtual desktops](#virtual-desktops).

## Updates

The app looks for a new release on [GitHub](https://github.com/impasse-dev/BorderlessWM/releases) shortly after it starts
and then once a day. It never downloads or installs one by itself. If there is a new version, a screen says what is new
in it, with three buttons:

- **Open the release page** opens the page in your browser, where you can download the zip.
- **Later** closes the screen. **See what is new in …** in the [tray menu](#the-tray-menu) opens it again.
- **Skip this version** also takes it out of that menu. You can still find it in Settings > General.

The screen opens by itself once for each version. It waits until you have not used the keyboard or mouse for ten
seconds, nothing is fullscreen and the app's window is closed, and it leaves the keyboard with the app that you use.

To put in a new version, quit BorderlessWM, put the new `BorderlessWM.exe` in the place of the old one, and open it.
Your settings, layouts, profiles and setups stay, because they are in other files in that folder.

Turn off **Check for updates** in Settings > General if the app should never go online. GitHub sees your internet
address, as every website does. The app sends its name and nothing else: not its version, and nothing about you or your
apps.

Versions 0.26.0 to 0.29.0 could install a new version by themselves, and kept the one from before as `previous.exe`. You
can delete that file.

## Several monitors

Each monitor has its own layout. These options are in Settings > Monitors and desktops when more than one
monitor is connected, and all are off at first:

- **Win + arrows go on to the next monitor**
- **Show zones on all monitors while dragging**
- **One layout across all monitors**, if they have the same scaling
- **Open windows on the monitor with the mouse**
- **Rotate windows between monitors**: hold Alt + X and press left or right

You can also choose the first layout of a horizontal and of a vertical monitor.

## Virtual desktops

Each desktop has its own layouts, which can be turned off in Settings > Monitors and desktops. Resizing windows
together, going through windows and changing the layout only touch the desktop that you see. "All windows
borderless" changes the windows of another desktop when you go there.

## Conflicts with Windows

Some of what the app does takes the place of something in Windows. All of it is as before when you quit.

These shortcuts do something else in Windows, going by
[Microsoft's list](https://support.microsoft.com/en-us/help/12445/windows-keyboard-shortcuts):

| Keys | In Windows | To get it back |
| --- | --- | --- |
| Win + Space | Goes to the next keyboard language | Change the shortcut in Settings > Shortcuts. Win + Shift + Space still goes to the previous language |
| Win + B | Goes to the icons next to the clock | Change the shortcut in Settings > Shortcuts |
| Win + M | Minimises all windows | Change the shortcut in Settings > Shortcuts. Win + D shows the desktop |
| Win + Q | Opens the search | Change the shortcut in Settings > Shortcuts. Win + S opens the search too |
| Win + arrow keys | Snap, maximise and minimise the window | Turn off **Snap windows to zones**. Excluded apps always keep them |
| Win + Alt + up or down | Snaps the window to the upper or lower half | Change or remove **Swap with the next zone** in Settings > Shortcuts |
| Win + Ctrl + number | Goes to the last window of the app at that place on the taskbar | Change or remove **Change the layout** in Settings > Shortcuts |

The other shortcuts of the app are not in that list. If you choose your own, the app's shortcut goes before the one
of Windows. While an app that runs as administrator is in front, the shortcuts are those of Windows, unless
BorderlessWM runs as administrator too.

These features overlap:

- **Dragging to an edge of the screen** uses your zones, and the snapping of Windows is paused. Turn off **Snap at
  the edges of the screen** in Settings > Snapping to get it back.
- **Dragging to the top of the screen** can also show the snap bar of Windows, in the same place as the layout panel.
  The panel is off at first, and the app shows how to turn the snap bar off.
- **The snap layouts at the maximise button** are not there for a window without a border, because the button goes
  with the title bar. Apps that draw their own title bar can still have the button.

## When something is wrong

- **Shortcuts do nothing in one app.** It probably runs as administrator. Turn on **Run as administrator** in Settings >
  General > Advanced.
- **An app does not move, or keeps its border for a while.** It is frozen or busy. BorderlessWM goes on with all other
  windows, and the app follows as soon as it answers again.
- **An app is excluded by mistake.** Press Win + Shift + B in it, or click **Exclude** on the Windows page.
- **A window is a bit larger than its zone.** Some apps have a smallest size, and do not go below it. With
  [dynamic zones](#dynamic-zones), the windows next to it make room if they can.
- **Windows next to an app change their size by themselves.** The app needs more room than its zone has. Turn off
  **Dynamic zones** in Settings > Snapping if you do not want that.
- **Resizing is not smooth in one app.** Turn on **Only show an outline while resizing** in Settings > Mouse.
- **A profile does nothing.** Try "Wait before changing it" under Advanced options, because some apps set their own size
  while they start.
- **The shortcut of an app does nothing, or opens something else.** Open the app once in the way that you usually do, or
  choose the right file at **What it opens** in its profile.
- **Windows says that a new version has a virus.** The app is not signed, and Microsoft Defender can take a new
  unsigned app for a harmful one. Do not turn Defender off for it. Keep the version that you have, and
  [say so on GitHub](https://github.com/impasse-dev/BorderlessWM/issues).
- **Anything else.** `log.txt`, next to the app, says what it did since it started. It has the names of the
  apps that you used, so read it before you share it.
