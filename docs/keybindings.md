# Entropy_OS key bindings

`Super` is the Windows/Command key. When Pinnacle runs nested inside another
desktop (for testing), `Alt` replaces `Super`.

Both sessions share these bindings where niri has an equivalent. Press
`Super+S` in either session for an on-screen list.

## Everyday

| Keys | Pinnacle (main) | niri (fallback) |
|---|---|---|
| `Super+Space` | Step menu | Step menu |
| `Super+right-click` | Step menu | (not available) |
| Right-click on the empty desktop | Step menu | Step menu |
| `Super+Return` | Terminal (Ghostty) | same |
| `Super+D` | App launcher (fuzzel) | same |
| `Super+Ctrl+K` | Show or hide the on-screen keyboard | same |
| `Super+Q` | Close window | same |
| `Super+Escape` | Lock screen | same |
| `Super+S` | Show all bindings | same |
| `Print` | Screenshot a region to the clipboard | Interactive screenshot |
| `Shift+Print` | Screenshot the screen to `~/Pictures/Screenshots` | same |

## Windows

| Keys | Pinnacle (main) | niri (fallback) |
|---|---|---|
| `Super+H/J/K/L` or arrows | Focus left/down/up/right | Focus column / window |
| `Super+Shift+H/J/K/L` or arrows | Swap with the window in that direction | Move column / window |
| `Super+F` | Fullscreen | same |
| `Super+M` | Maximize | Maximize column |
| `Super+Ctrl+Space` | Toggle floating | same |
| `Super+left-drag` | Move window | same (built in) |
| `Super+Shift+left-drag` | Resize window | `Super+right-drag` (built in) |
| `Super+.` / `Super+,` | Next / previous layout | Cycle column width / center column |
| `Super+O` | — | Overview |

Pinnacle layouts, in cycle order: master left, master right, dwindle, fair,
fair (rows), corner, floating. Each workspace keeps its own: it starts in the
default set in Settings › Workspaces, and a change made with these keys is
remembered across logins. A notice in the middle of the screen shows the new
layout for about a second.

## Workspaces

| Keys | Pinnacle (main) | niri (fallback) |
|---|---|---|
| `Super+1…9` | Go to workspace (on the monitor under the pointer) | same |
| `Super+Shift+1…9` | Move window to workspace | Move column to workspace |
| `Super+Ctrl+1…9` | Also show that workspace (tags can combine) | — |

## Session

| Keys | Action |
|---|---|
| `Super+Shift+Q` | Log out (asks first only if Settings › Step menu says so) |
| `Super+Ctrl+Shift+Q` | Log out immediately |
| `Super+Ctrl+R` | Reload the Pinnacle config |

Media, volume and brightness keys work in both sessions, including on the
lock screen. Volume, mute, microphone mute and brightness show a moment's
overlay at the bottom of the screen in the style of an old Trinitron TV
(`entropy-osd`): the title and the sound device above a row of bars and the
level. `entropy-osd show volume` shows it without changing anything.
