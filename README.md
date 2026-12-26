# Aero

A web browser for Windows 11 that aims to use little memory. The engine is Chromium, through CEF; a few sites use the WebView2 of Windows. The interface is written in Rust with iced and drawn without a web page of its own. It speaks English, Turkish, German, French, Spanish and Russian.

**Status:** version 0.4.1.

![The home page of Aero: a large clock, a search field and a bar of sites over a photo of a glacier, with two tab groups in the title bar](docs/images/home.webp)

| | |
| --- | --- |
| ![Two articles side by side, their tabs in a group named Uzay](docs/images/split-view.webp) | ![The memory panel with the use of each of six open tabs and buttons that put them to sleep](docs/images/memory.webp) |
| **Tab groups and split view.** Two tabs side by side, the tabs sorted into groups with a name and a colour | **Memory.** What each open tab uses, with a button that puts it to sleep |
| ![An article in the dark reading view, with the tabs on the left](docs/images/reading-view.webp) | ![The customisation panel with the wallpapers, beside a home page with a photo of the Carina Nebula](docs/images/customise.webp) |
| **Reading view.** The text without what is around it. The tabs are on the left here | **Look.** Fifteen wallpapers with a matching colour each, or a picture of your own |

The pictures were taken shortly after version 0.3.0, with an empty profile. The interface in them is set to Turkish, and the articles are from the Turkish Wikipedia (CC BY-SA 4.0); who took the wallpapers is written in [PHOTOS.md](crates/aero-app/assets/PHOTOS.md).

## Features

| Area | What is included |
| --- | --- |
| Languages | English, Turkish, German, French, Spanish and Russian. Aero starts in the language of Windows; the setup page and the settings change it at once, Chromium's own dialogs follow after a restart. Another language is one file, see [docs/notes/languages.md](docs/notes/languages.md) |
| First start | A setup page in six short steps: import from another browser, wallpaper and colour, place of the tabs, search and blocking, default browser. Every step can be skipped, no account is needed, and the settings open it again |
| Memory | Tabs that are not used go to sleep, with a time limit and a memory budget you can set. Every few seconds, processes that hold memory they no longer touch hand it back to Windows. A panel in the menu shows what each tab uses and puts one or all of the others to sleep with a click; a tab with a call, a download, sound or unsaved text stays awake and says why |
| Blocking | Advertisements and trackers, including those on YouTube. Can be turned off per site |
| Warnings | Fake sites that steal passwords and sites that spread malware are not opened; a warning stands in their place. The lists hold about 430,000 entries, are renewed once or twice a day and are searched on this computer, so Aero sends no address you visit anywhere |
| Tabs | In place of the title bar or on the left, restored at the next start. A dragged tab stays under the mouse while the others make room, and pinned tabs keep to themselves. A sign shows which tab makes a sound, and a click on it mutes the tab |
| Tab groups | Tabs under a sign with a name and one of eight colours. Drag tabs in and out, move the group by its sign, click the sign to hide its tabs. Groups are there again after a restart |
| Split view | Two tabs side by side with a bar between them that can be moved. From the menu, from the menu of a tab, or by opening a link beside its page |
| Compatible engine | Netflix, Instagram, Spotify and 28 well-known video sites such as Kick, Twitch and TikTok open with the WebView2 that comes with Windows, because their videos and music need formats or copy protection that Aero's own engine lacks. The tab, the address bar and the back button stay the same; a sign in the address bar shows which engine is at work. Aero finds other sites itself: when the main video of a page has only formats that are missing, the site moves over and a bar offers to undo it. The page stays on the screen until the new one can take its place. For smaller and embedded videos the bar asks first. Sites can also be added from the menu of a tab or in the settings. It starts with the first such page and ends with the last |
| Several windows | Pull a tab out of the strip and it becomes a window of its own; let that go over the tabs of another window and it joins them. The page goes on as it is, a video keeps playing. Also from the menu of a tab, or `Ctrl` + `N` for an empty window. Settings, bookmarks and downloads are the same in all of them |
| Home page | A clock in one of four typefaces, a search field and a bar of your sites with their icons. Fifteen wallpapers (photos from Unsplash and NASA, credited in [PHOTOS.md](crates/aero-app/assets/PHOTOS.md)), or your own picture, and colour themes. Icons come from the sites themselves: from a visit, from the browser you imported from, or by asking a site on the bar for its icon. They are deleted with the history |
| Translation | In place, with Google and no key, or with Gemini or DeepL and your own key, into any language of the interface. Google's address for this is not an official service and may stop working |
| Passwords | Saving, filling in, and a page to view and delete saved ones, through Chromium's password manager |
| Extensions | Chrome extensions from the Chrome Web Store or from a folder. The package signature is checked and the requested permissions are listed in plain words before anything is installed. Installing, switching off and removing work without a restart |
| Private window | A second window whose cookies, cache and history stay in memory and disappear when it closes. Downloads and bookmarks are kept |
| Import | Bookmarks, history and extensions from Chrome, Edge, Brave and Vivaldi. What an extension has stored is not carried over, and Manifest V2 extensions are left out |
| Profile menu | Passwords, bookmarks, history, clearing data, private window, look and settings in one place. Everything stays on this computer; there is no account |
| Site data | Cookies and stored data, deleted for one site from the shield menu, or for all with a time range |
| Reading view | Shows the text of an article without what is around it (`F9`, or the book in the address field, which appears where there is something to read). Text size, typeface, line width and three colours, remembered for the next time |
| Screen sharing | A tab, a window or a screen, chosen in Chromium's own dialog |
| Sync | Bookmarks and settings on several computers, without an account or a server. Aero writes them encrypted (AES-256-GCM, key derived from your password) into a folder you choose, and OneDrive or a similar program carries it over. A forgotten password cannot be recovered. History, passwords, open tabs and extensions are not synced |
| Updates | Looks half a minute after the start and every three hours at [Aero-Releases](https://github.com/mehmet-esat/Aero-Releases) for a new version, checks that it is signed with Aero's own key, downloads it, checks its SHA-256 and says so with a bar and a button beside the profile. It is installed when you click; Aero then opens again with your tabs. The download can be made to wait for your click, too |
| Everyday tools | Bookmarks, history, downloads, find in page, zoom, printing, site permissions, full screen, developer tools |
| Security | Pages run in Chromium's sandbox. Translation keys are encrypted for your Windows account |
| Privacy | No account, no server, no usage statistics. [PRIVACY.md](PRIVACY.md) lists what is stored and every place Aero connects to; the same page comes with the browser, in English and Turkish |
| Problem reports | A button in the settings opens a form on GitHub with the versions filled in. If Aero ended with an error of its own, it says so at the next start and adds the place in the code. Nothing is sent by itself |

## Measurements

Measured with version 0.2.2 and the sandbox on; the YouTube case was repeated with 0.2.3 and gave 274 MB. Memory is the sum of the private working sets of all processes, the value Task Manager shows.

| Scenario | Result |
| --- | --- |
| Empty new tab, after 21 seconds | 32 MB |
| Five sites that nobody touches, after 120 seconds | 67 MB |
| YouTube playing in 1080p in a 2560 pixel wide window, with six extensions, after 33 seconds | 291 MB |
| Start to a drawn window, files already cached by Windows | 0.3 to 0.5 seconds |

These are the values once pages have settled. While a page loads, and while you scroll or change videos, the total is higher: about 510 to 610 MB nine seconds after opening YouTube with six extensions. Memory handed back to Windows is not freed by Chromium: what it has reserved stays reserved, 911 MB in the YouTube case, and Windows compresses it or writes it to disk when other programs need the room. The first start after a reboot has not been measured. The method and all results are in [docs/notes/memory.md](docs/notes/memory.md).

## Known limitations

- **No H.264, AAC or DRM in Aero's own engine.** The ready-made CEF build leaves them out. YouTube works. Sites that need them open in the compatible engine. Aero cannot find a site by itself if its player gives up before it loads anything; the menu of the tab moves such a site over.
- **The compatible engine is plainer.** Extensions, translation and the reading view do not work there, it has its own cookies, so you sign in once more, and it takes more memory: 250 to 300 MB with an Instagram video open.
- **Extensions are partly supported.** The `activeTab` permission does not work, and extensions are off in private windows.
- **Sync covers bookmarks and settings only**, and relies on another program to carry the files between computers.
- **Fixes of Chromium arrive late.** Aero waits for ready-made CEF builds, which come out later than Chrome's own updates.
- **The translations are young.** German, French, Spanish and Russian have not been read by a native speaker yet.
- **After a restart all tabs are in one window**, whichever window they were in before.
- **The installer is not signed**, so Windows warns when it is downloaded. The packaging script can sign everything as soon as there is a certificate, see [docs/notes/signing.md](docs/notes/signing.md).

## Requirements for building

- Windows 11
- Rust, stable toolchain
- Visual Studio C++ build tools
- CEF files in `cef\`, as described in [docs/notes/release.md](docs/notes/release.md)

## Build

```powershell
.\scripts\build.ps1      # target\release\aero.exe
.\scripts\package.ps1    # dist\Aero-Setup-<version>.exe; -Try for one that is not to be published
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
| `aero-core` | Logic without a user interface: tabs, sleep rules, shortcuts, translation rules, and the texts of all languages |
| `aero-engine` | The only crate that uses CEF |
| `aero-webview` | The second engine, WebView2, for the sites that need it |
| `aero-store` | Settings, history and session in SQLite |
| `aero-adblock` | Filter lists, blocking, and the lists of dangerous sites |
| `aero-app` | The window and everything drawn in it |

The home page, the settings and sleeping tabs are drawn by the application, so they need no renderer process.

`vendor/iced_tiny_skia` is a changed copy of iced's software renderer that draws only what changed. The reasons are in [docs/notes/renderer.md](docs/notes/renderer.md).

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl` + `T`, `W`, `Shift` + `T` | New tab, close tab, reopen closed tab |
| `Ctrl` + `N` | New window |
| `Ctrl` + `Shift` + `N` | Private window |
| `Ctrl` + `Tab`, `Ctrl` + `1` to `9` | Switch tabs |
| `Ctrl` + `L` | Address bar |
| `Ctrl` + `F`, `F3` | Find in page |
| `Ctrl` + `+`, `-`, `0`, or wheel | Zoom |
| `Ctrl` + `D`, `H`, `J` | Bookmark, history, downloads |
| `Ctrl` + `P` | Print |
| `F5`, `Ctrl` + `F5` | Reload, reload without cache |
| `F9` | Reading view |
| `F11`, `F12` | Full screen, developer tools |

## Contributing

Problem reports and changes are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md). Security problems are reported as described in [SECURITY.md](SECURITY.md).

## Documentation

The notes in `docs/` are partly in Turkish, partly in English: measurements, CEF findings, the renderer, network requests, languages, release steps and the design checklist.

## Licence

MIT, see [LICENSE](LICENSE). The copy of `iced_tiny_skia` is also under MIT, by Héctor Ramón and the iced contributors. Chromium and CEF come with their own licences (`Chromium-CREDITS.html`). The licences of all Rust packages and the sources of the photos are in `Lisanslar.html`, which `scripts/licenses.ps1` makes for the installer; both files are installed with Aero and open from the settings. Filter lists are not part of this repository or of the installer. They are downloaded from their sources at first start: EasyList and EasyPrivacy, the phishing filter (CC BY-SA 4.0) and URLhaus filter of [malware-filter](https://gitlab.com/malware-filter), and [Phishing.Database](https://github.com/Phishing-Database/Phishing.Database) (MIT).
