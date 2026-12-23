# Tabs, groups and split view

- `aero-core/src/tabs.rs` holds the rules and knows nothing of windows: the order,
  the groups, which two tabs are shown side by side. `tests/tabs.rs` also does 300
  times 60 random operations and checks after each that groups are in one piece, that
  two tabs of a pair are neighbours and that the active tab can be seen.
- Tab and group numbers come from one counter, so `strip::Tracks` can use both as
  keys.
- Two tabs side by side are always neighbours in the strip and in the same group.
  Everything that moves one moves both. Closing one of them ends the split.
- A group ends when its last tab leaves it. Hiding a group's tabs moves the active tab
  to the nearest one that can be seen; if there is none, a new tab opens.

## Moving

`strip.rs::drag` looks at the strip without what is in the hand (`block`: a tab, a
pair, or a sign with its tabs), goes through the gaps between the rest and asks
`place` whether it may lie there and which group it would be in. The nearest gap wins.
At the end of a group two answers are possible for the same gap: a tab of the group
stays in it until it is pulled half its width further.

## Two pages

- `Aero::panes` is the only place that knows where the pages go. `sync_views` puts the
  CEF windows there, `view::page_area` draws the frames around them.
- The bar sends one message for each frame, not for each movement of the mouse; the
  pages are laid out anew every time.
- The page that has the keyboard is the active tab (`EngineEvent::PageFocused`). What
  Aero draws itself (new tab, error, warning) is wrapped in `split::pane`, which tells
  of a press before the content gets it.
- The tab beside the active one does not go to sleep.

## Session

Database version 2: `session.tab_group`, `session.share` (percent of the left page; the
next tab is the right one) and the table `session_groups`. A file of version 1 gets the
columns at the first start and keeps its tabs.
