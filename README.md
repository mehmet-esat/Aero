# Aero

A web browser for Windows 11 that aims to use little memory. The engine is Chromium, through CEF. The interface is written in Rust with iced and drawn without a web page of its own. The interface is in Turkish.

**Status:** version 0.2.0 is in development. Some features below are newer than the last installer.

## Features

| Area | What is included |
| --- | --- |
| Memory | Tabs that are not used go to sleep, with a time limit and a memory budget you can set |
| Blocking | Advertisements and trackers, including those on YouTube. Can be turned off per site |
| Tabs | On top or on the left, restored at the next start |
| Home page | A clock, a search field and a bar of your sites with their icons. Fifteen wallpapers (photos from Unsplash and NASA, credited in [PHOTOS.md](crates/aero-app/assets/PHOTOS.md)), or your own picture, and colour themes. Icons come from the sites themselves and are deleted with the history |
| Translation | Google by default, or in place with Gemini or DeepL and your own key |
| Passwords | Saving and filling in, through Chromium's password manager |
| Everyday tools | Bookmarks, history, downloads, find in page, zoom, printing, site permissions, full screen, developer tools |
| Security | Pages run in Chromium's sandbox. Translation keys are encrypted for your Windows account |

## Measurements

Version 0.1.0 with the sandbox on. Memory is the sum of the private working sets of all processes, the value Task Manager shows.

| Scenario | Result |
| --- | --- |
| Empty new tab | 67 MB |
| Five sites, after 130 seconds | 226 MB |
| Start to a drawn window, files already cached by Windows | about 0.3 seconds |

With five sites the total starts at about 425 MB and falls as tabs go to sleep. The first start after a reboot has not been measured. The method and all results are in [docs/notes/memory.md](docs/notes/memory.md).

## Known limitations

- **No H.264 or AAC.** The ready-made CEF build leaves out these licensed formats. YouTube works; sites that offer only H.264 do not play.
- **No DRM.** Protected services such as Netflix and Spotify do not work.
- **No extensions yet.** Support is being built.
- **No sync and no automatic updates.**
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

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl` + `T`, `W`, `Shift` + `T` | New tab, close tab, reopen closed tab |
| `Ctrl` + `Tab`, `Ctrl` + `1` to `9` | Switch tabs |
| `Ctrl` + `L` | Address bar |
| `Ctrl` + `F`, `F3` | Find in page |
| `Ctrl` + `+`, `-`, `0`, or wheel | Zoom |
| `Ctrl` + `D`, `H`, `J` | Bookmark, history, downloads |
| `Ctrl` + `P` | Print |
| `F5`, `Ctrl` + `F5` | Reload, reload without cache |
| `F11`, `F12` | Full screen, developer tools |

## Documentation

The notes in `docs/` are in Turkish: measurements, CEF findings, release steps and the design checklist.

## Licence

MIT, see [LICENSE](LICENSE). Chromium and CEF come with their own licences (`Chromium-CREDITS.html`). Filter lists such as EasyList are downloaded from their source at first start.
