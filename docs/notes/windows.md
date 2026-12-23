# Several windows

One process, one Chromium, several windows. `aero-app/src/app/windows.rs`.

- **An `Aero` is one window** and stays the one window from beginning to end. `Windows`
  holds them all and is what iced (`iced::daemon`) talks to; it hands each message to the
  window it is for, by a number (`key`), because iced's own id comes later than the first
  messages.
- **What all have in common** (`Common`: settings, bookmarks, downloads, extensions,
  update, sync, ...) lies in an `Rc` that each window holds. `Aero` derefs to it, so
  `self.settings` reads and writes as before. A write makes a copy (`Rc::make_mut`) if
  there are other windows, and after each message the others are given the new one.
- **Numbers of tabs and groups** never clash: each window counts from `key << 32` on. So
  an event of the engine finds its window by the tab, and a tab keeps its number for life.
- **Names of text fields** have the window's number in them: iced looks for a field in
  all windows.

## Moving a page

`Engine::move_tab` is `SetParent` on the page's own window. The page notices nothing: no
reload, a video keeps playing, and `screenX` is right afterwards.

- Called on our own thread, not on CEF's. `SetFocus` may follow at once, and with the page
  still in the old window that one would come to the front.
- **Windows moves the window that the graphics process draws into twice as far** as the
  rest (`Intermediate D3D Window`, a child of the page's window that belongs to another
  process). The page then lay askew by the distance between the two windows. So the
  places of all children are noted before and put right after.
- A window that closes lets go of every page that is still in it first (`close_window`):
  one that is kept for its download would otherwise be destroyed with it.

## Pulling a tab out

34 px beyond the strip (`PULL`), or at once if it is the only tab. The new window is
handed to Windows' own way of moving windows (`window::drag`), so snapping and the like
work, but only if the button is really down (`GetAsyncKeyState`). `WM_EXITSIZEMOVE` tells
when it is let go; over the strip of another Aero window its tab joins that window.

## Closing

- One of several closes just its own tabs, without asking about downloads: they go on.
  Its tabs can be reopened with Ctrl+Shift+T in the window used last.
- The last one ends Aero. A restart or an update closes all.
- The session is the tabs of all open windows, one window after the other. After a restart
  they are all in one window.

## Tests

`--test-window` keeps every window in the background, and there a pulled out window is
never tied to the mouse. `WM_EXITSIZEMOVE` with a place on the screen in `lParam` stands in
for letting go. Tried that way on 2026-12-23: pulling out from the top and from the left,
joining, a pair side by side, the menus, full screen in the second window, closing the
window a page came from, and the session after the process was killed. **Not tried:** the
move with a real mouse, and windows on two screens of different scale.
