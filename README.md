# Aero

A web browser for Windows 11 that aims to use little memory. The engine is Chromium, through CEF. The interface is written in Rust with iced and drawn without a web page of its own. The interface is in Turkish.

**Status:** version 0.2.1.

## Features

| Area | What is included |
| --- | --- |
| Memory | Tabs that are not used go to sleep, with a time limit and a memory budget you can set. Memory that open pages have not touched lately is handed back to Windows |
| Blocking | Advertisements and trackers, including those on YouTube. Can be turned off per site |
| Tabs | On top or on the left, restored at the next start. A sign shows which tab makes a sound, and a click on it mutes the tab |
| Home page | A clock in one of four typefaces, a search field and a bar of your sites with their icons. Fifteen wallpapers (photos from Unsplash and NASA, credited in [PHOTOS.md](crates/aero-app/assets/PHOTOS.md)), or your own picture, and colour themes. Icons come from the sites themselves and are deleted with the history |
| Translation | In place, with Google and no key, or with Gemini or DeepL and your own key. Google's address for this is not an official service and may stop working |
| Passwords | Saving, filling in, and a page to view and delete saved ones, through Chromium's password manager |
| Extensions | Chrome extensions from the Chrome Web Store or from a folder. The package signature is checked and the requested permissions are listed in Turkish before anything is installed |
| Private window | A second window whose cookies, cache and history stay in memory and disappear when it closes. Downloads and bookmarks are kept |
| Import | Bookmarks, history and extensions from Chrome, Edge, Brave and Vivaldi. What an extension has stored is not carried over, and Manifest V2 extensions are left out |
| Site data | Cookies and stored data, deleted for one site from the shield menu, or for all with a time range |
| Screen sharing | A tab, a window or a screen, chosen in Chromium's own dialog |
| Updates | Looks once a day at [Aero-Releases](https://github.com/mehmet-esat/Aero-Releases) for a new version, and installs it after you agree |
| Everyday tools | Bookmarks, history, downloads, find in page, zoom, printing, site permissions, full screen, developer tools |
| Security | Pages run in Chromium's sandbox. Translation keys are encrypted for your Windows account |

## Measurements

Measured with version 0.2.0 and the sandbox on. Memory is the sum of the private working sets of all processes, the value Task Manager shows.

| Scenario | Result |
| --- | --- |
| Empty new tab | 77 MB |
| Five sites, after 130 seconds | 231 MB |
| Start to a drawn window, files already cached by Windows | 0.3 to 0.5 seconds |

With five sites the total starts at about 430 MB and falls as tabs go to sleep. The first start after a reboot has not been measured. The method and all results are in [docs/notes/memory.md](docs/notes/memory.md).

## Known limitations

- **No H.264 or AAC.** The ready-made CEF build leaves out these licensed formats. YouTube works; sites that offer only H.264 do not play.
- **No DRM.** Protected services such as Netflix and Spotify do not work.
- **Extensions are partly supported.** Installing or removing one needs a restart. The `activeTab` permission does not work, and extensions are off in private windows.
- **No sync.**
- The installer is not signed.

## Requirements for building

- Windows 11
- Rust, stable toolchain
- Visual Studio C++ build tools
- CEF files in `cef\`, as described in [docs/notes/release.md](docs/notes/release.md)

## Build

```powershell
.\scripts\build.ps1      # target\release\aero.exe
.\scripts\package.ps1    # dist\Aero-Setup-<version>.exe
.\scripts\publish.ps1 -Notes docs\releases\<version>.md    # publishes it in Aero-Releases
```

`cargo run` does not work. `aero.exe` is the CEF bootstrap program that carries the sandbox, and it loads the browser itself from `aero.dll`. Details are in [docs/notes/cef-api.md](docs/notes/cef-api.md).

## Tests

```powershell
. .\scripts\env.ps1
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

To try a build without touching your own profile, start it with `aero.exe --profile <empty folder>`.

## Architecture

| Crate | Responsibility |
| --- | --- |
| `aero-core` | Logic without a user interface: tabs, sleep rules, shortcuts, translation rules |
| `aero-engine` | The only crate that uses CEF |
| `aero-store` | Settings, history and session in SQLite |
| `aero-adblock` | Filter lists and blocking |
| `aero-app` | The window and everything drawn in it |

The home page, the settings and sleeping tabs are drawn by the application, so they need no renderer process.

`vendor/iced_tiny_skia` is a changed copy of iced's software renderer that draws only what changed. The reasons are in [docs/notes/renderer.md](docs/notes/renderer.md).

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl` + `T`, `W`, `Shift` + `T` | New tab, close tab, reopen closed tab |
| `Ctrl` + `Shift` + `N` | Private window |
| `Ctrl` + `Tab`, `Ctrl` + `1` to `9` | Switch tabs |
| `Ctrl` + `L` | Address bar |
| `Ctrl` + `F`, `F3` | Find in page |
| `Ctrl` + `+`, `-`, `0`, or wheel | Zoom |
| `Ctrl` + `D`, `H`, `J` | Bookmark, history, downloads |
| `Ctrl` + `P` | Print |
| `F5`, `Ctrl` + `F5` | Reload, reload without cache |
| `F11`, `F12` | Full screen, developer tools |

## Documentation

The notes in `docs/` are in Turkish: measurements, CEF findings, the renderer, release steps and the design checklist.

## Licence

MIT, see [LICENSE](LICENSE). The copy of `iced_tiny_skia` is also under MIT, by Héctor Ramón and the iced contributors. Chromium and CEF come with their own licences (`Chromium-CREDITS.html`). Filter lists such as EasyList are downloaded from their source at first start.
