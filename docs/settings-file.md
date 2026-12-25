# The settings file

`settings.txt` is next to the app. The app's window changes it, and you can edit it too: quit BorderlessWM first,
so that it does not write the old values back. Each line is `name = value`, and lines that start with `#` are
notes, but notes of your own are gone after the next change in the app. A line that cannot be read is
skipped, and named in `log.txt`. A setting that is not in the file has its default.

Other files in the same folder: `places.txt` has the last zone of each app, for "Reopen apps in their last zone".
`apps.txt` has where the files of apps with a shortcut or in a setup are. `frames.txt` has what the app has learned about up to 1000
apps, one on each line: if one with a title bar of its own keeps its frame, and if one puts its border back when it opens.
You can delete it, and the app then finds out again. `update.txt` has the newest version with what is new in
it, and which versions were shown or skipped. `undo.txt` is there while something in Windows is changed, so that it can
be undone after a crash. `log.txt` starts again each time the app starts. It has the names of apps, but no window
titles.

## Options

| Name | Default | Values and meaning |
| --- | --- | --- |
| `introduction seen` | `on` | `off` shows the introduction. The file that a first start makes has `off` |
| `start minimized` | `off` | `on` starts without opening the app's window |
| `check for updates` | `on` | Once a day, on GitHub. `off` means that the app never goes online |
| `snapping` | `on` | Win + arrow keys and dragging use the zones |
| `zones with every drag` | `off` | Shows the zones without the drag key |
| `top panel` | `off` | The panel with layouts at the top of the screen |
| `overlapping zones` | `smallest` | `smallest`, `largest`, `split` or `nearest` |
| `reopen in last zone` | `off` | Apps without a profile open in their last zone |
| `square corners` | `on` | No round corners in zones |
| `black title bars` | `on` | For title bars and frames that cannot be removed |
| `outline` | `native` | `native` or `black`, for the thin line of Windows 11 around apps that draw their own title bar, such as browsers |
| `see through while dragging` | `off` | |
| `run as administrator` | `off` | Windows asks each time the app starts |
| `colors` | `auto` | `auto` for the mode of Windows, `light` or `dark` |
| `zone color`, `chosen zone color`, `zone edge color`, `zone number color` | `auto` | `auto`, or a colour such as `#3F9BE0`. One of these makes it Custom in the app |
| `arrows across monitors` | `off` | Win + arrow keys go on to the next monitor |
| `zones on all monitors` | `off` | While dragging |
| `zones span monitors` | `off` | One layout across all monitors |
| `open on active monitor` | `off` | Windows open on the monitor with the mouse |
| `rotate windows` | `off` | Alt + X, then left or right |
| `start layout`, `start layout for tall monitors` | `4`, `6` | The number of the first layout of a monitor |
| `ready layouts` | `8` | How many of the layouts that come with the app were in the list once, so that a new version only adds new ones |
| `layouts per desktop` | `on` | Each virtual desktop has its own |
| `taskbar only with start` | `off` | |
| `screen edges` | `on` | Dragging to an edge of the screen snaps |
| `follow layout` | `on` | Windows go along when the layout changes |
| `dynamic zones` | `on` | The zones next to a window get smaller when it needs more room. Not for a canvas |
| `size from before` | `off` | For a window that leaves its zone |
| `grab and move` | `Win+Middle` | Keys and a mouse button, or `off`. The buttons are `Left`, `Middle`, `Right`, `Mouse4` and `Mouse5` |
| `resize with the mouse` | `off` | The same, for resizing |
| `outline while resizing` | `off` | Windows get their new size when you let go of the mouse |
| `only borderless` | `off` | Only snaps windows without a border. Not in the app's window |
| `zone numbers` | `on` | |
| `zone opacity` | `10` | 10 to 100 |
| `graphics card` | `on` | `off` draws the zones without it. Not in the app's window |
| `space` | `0` | Pixels between zones, 0 to 200 |
| `all borderless` | `off` | Every window loses its border |

## Layouts

`layout 0` to `layout 9` are the ten layouts, and `name 0` to `name 9` their names. An empty value means that
there is no layout with that number.

| Value | Zones |
| --- | --- |
| `columns 3` | Three equal columns |
| `columns 25 50 25` | Columns with these shares |
| `rows 2` | Like columns, from top to bottom |
| `grid 4` | A grid of four zones |
| `priority 3` | A wide middle, with the others at its sides |
| `split left`, `split right` | Two halves, with that one split into two |
| `zones 0,0,5000,10000 5000,0,10000,10000` | Left, top, right and bottom of each zone, in parts of 10000 of the screen |
| `canvas 500,500,5000,7500` | The same, but zones can overlap and leave parts free |

`monitor display1 = 4` is the layout that a monitor has now. `resized …` lines have the sizes after you dragged
the edge between two windows.

## Shortcuts

| Name | Default |
| --- | --- |
| `shortcut border` | `Win+B` |
| `shortcut all borderless` | `Win+Ctrl+B` |
| `shortcut fullscreen` | `Win+Space` |
| `shortcut minimise` | `Win+M` |
| `shortcut close` | `Win+Q` |
| `shortcut exclude` | `Win+Shift+B` |
| `shortcut open` | ``Win+Shift+` `` |
| `shortcut snapping` | none |

An empty value removes a shortcut. It needs `Win`, `Ctrl` or `Alt`, and one other key.

These four only have the keys to hold, and `off` turns them off:

| Name | Default | Used with |
| --- | --- | --- |
| `swap windows` | `Win+Alt` | The arrow keys |
| `stretch windows` | `Win+Ctrl+Alt` | The arrow keys |
| `switch windows` | `Win+Ctrl+Shift` | The arrow keys |
| `change layout` | `Win+Ctrl` | The numbers |

## Apps

- `never = Game.exe` excludes an app.
- `keep border = Game.exe` keeps the border of an app while `all borderless` is on.
- `profile = Game.exe | …` is what happens when an app opens, with any of these parts:

| Part | Meaning |
| --- | --- |
| `borderless` | Without it, the app opens with its border |
| `zone 2` | Opens in this zone |
| `fullscreen` | Covers the monitor |
| `at 100 100 1280 720` | Left, top, width and height in pixels |
| `next free zone` | The next windows go to zones without a window |
| `only the first window` | Later windows are left alone |
| `title "Main"` | Only for windows with this in the title |
| `trim 0 30 0 0` | Cuts off left, top, right and bottom, up to 500 pixels each |
| `always on top`, `remove menus`, `hide taskbar`, `hide cursor`, `keep cursor inside`, `mute in background` | As in the app |
| `shortcut Win+Alt+G` | Opens the app, or brings it to the front |
| `starts "C:\Game\Launcher.exe"` | What the shortcut starts in place of the app itself |
| `delay 3` | Waits this many seconds, up to 60 |
| `off` | Keeps the profile, but does not use it |

For example: `profile = Game.exe | borderless | zone 3 | hide taskbar`

## Setups

A [setup](guide.md#setups) takes a few lines, in this order:

```
setup = Evening | shortcut Win+Alt+1 | minimise others
setup layout = display1 | 3 | columns 3
setup window = Game.exe | on display1 | borderless | zone 2
setup window = Chat.exe | on display1 | borderless | zone 1
```

- `setup` has the name. The shortcut is optional, and without `minimise others` the other windows go behind.
- `setup layout` has a monitor, the number of its layout, and how that layout looked. If the edges between windows were
  dragged, their sizes come after that. They no longer count when the layout has changed.
- `setup window` has an app and its place: `zone 2`, or `zone 1 2` for more than one, `fullscreen`, or `at 100 100 1280 720`.
  `borderless`, `title "Main"` and `starts "C:\Game\Launcher.exe"` mean the same as in a profile.
