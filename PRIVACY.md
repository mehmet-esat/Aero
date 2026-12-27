# Privacy

Aero has no account, no server of its own, no advertising and no usage statistics. Nothing is sent to the people who make it. The same page comes with the browser (`installer/Privacy.html`, and `installer/Gizlilik.html` in Turkish) and opens from Settings, About. How the list below was measured is in [docs/notes/network.md](docs/notes/network.md).

## What stays on your computer

Everything is in `%LOCALAPPDATA%\Aero\Profile`:

- History, bookmarks, open tabs, settings and site permissions.
- Cookies, data stored by sites, and the cache.
- Two engines keep this data apart from each other: WebView2 of Windows, which opens the sites, in the folder `webview`, and Aero's own engine in the folder `cef`. The second one is used for sites you leave to it, or for all if you choose it in the settings. What was there before version 0.5.0 stays there.
- Saved passwords and translation keys, encrypted for your Windows account.
- If Aero ends with an error of its own, a record of that error (`crash.txt`). It is not sent by itself.

History, cookies and passwords can be deleted in the settings. The uninstaller asks whether this folder should be deleted too. The history and cookies of a private window are deleted when it closes; downloads and bookmarks stay.

## Where Aero connects to

Whoever is at the other end sees your IP address, as with any program.

| Where | When | What is sent |
| --- | --- | --- |
| The sites you open | When you open them | As in any browser. Addresses of advertisements and trackers are blocked |
| The search engine you chose | When you press Enter in the address field or on the home page | The words you search for. Nothing is sent while you type; suggestions come from your own history |
| GitHub | Half a minute after the start and every three hours | A look for a new version, nothing about you |
| easylist.to, gitlab.io, GitHub | Once a week; once or twice a day for the lists of fake sites | Filter lists are downloaded. They are searched on your computer, the addresses you visit are not sent |
| Google (Chromium components) | Now and then while Aero is open | Chromium renews its own security data. The versions of Chromium and Windows are sent |
| Microsoft (WebView2) | While a site is open in WebView2, the engine Aero uses unless you choose the other one | WebView2 is part of Windows and follows Microsoft's rules. Its SmartScreen may check the addresses of the sites you open and of downloads |
| Google (Chrome Web Store) | When you install an extension, and once a day | The identifiers and versions of your extensions |
| Google or DeepL (translation) | Only when you ask for a page to be translated | The text of the page. The settings say which service gets it |
| Sites on the home page | If their icon is not known yet | A request for the icon |

## Sync

Off by default. If you turn it on, bookmarks and settings are encrypted with your password and written to a folder you choose. The program that carries the folder over, such as OneDrive, sees the files and cannot open them. History and passwords are not synced.

## Extensions and problem reports

Extensions you install may collect data under their own rules. The permissions they ask for are shown before they are installed.

The button for reporting a problem opens a public form on GitHub. It comes with the versions of Aero, Chromium and Windows and, after an error, the place in the code. Nothing is sent until you send it.
