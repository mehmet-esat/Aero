# Aero releases

Installers for Aero, a web browser for Windows 11 built on Chromium. It speaks English, Turkish, German, French, Spanish and Russian and starts in the language of Windows; versions up to 0.3.0 are in Turkish only.

## Install

1. Download `Aero-Setup-<version>.exe` from the [latest release](https://github.com/mehmet-esat/Aero-Releases/releases/latest).
2. Run it. It installs for the current user only and does not ask for administrator rights.

The installer is not signed, so Windows SmartScreen shows a warning the first time.

## Check the download

`latest.json` beside each installer holds its SHA-256 and, after version 0.3.0, a signature that an installed Aero checks before it takes an update. For the first installation, compare the SHA-256 with:

```powershell
Get-FileHash .\Aero-Setup-<version>.exe
```

## Updates

An installed Aero reads `latest.json` of the latest release. Since 0.2.3 it does so half a minute after the start and every three hours, downloads a newer version in the background, checks its SHA-256 and says that it is ready with a bar and a button. Nothing is installed until you click, and in the settings (Updates) the download can be made to wait for your click, too. Versions 0.2.0 to 0.2.2 look once a day and download only after you agree.

## Known limitations

- Aero's own engine has no H.264, AAC or DRM. Since 0.4.0, Netflix, Instagram, Spotify and the sites you add open with the WebView2 of Windows instead. Extensions, translation and the reading view do not work there, and a video of these sites embedded in a page of another site does not play.

## Licences

Aero is under the MIT licence. Chromium and the other parts have their own licences, installed with the browser as `Chromium-CREDITS.html` and `Lisanslar.html`.

This repository holds only installers. `.github/workflows/publish.yml` joins an uploaded installer, checks it against `latest.json` and publishes it.
