# Aero releases

Installers for Aero, a web browser for Windows 11 built on Chromium. The interface is in Turkish.

## Install

1. Download `Aero-Setup-<version>.exe` from the [latest release](https://github.com/mehmet-esat/Aero-Releases/releases/latest).
2. Run it. It installs for the current user only and does not ask for administrator rights.

The installer is not signed, so Windows SmartScreen shows a warning the first time.

## Check the download

`latest.json` beside each installer holds its SHA-256. Compare it with:

```powershell
Get-FileHash .\Aero-Setup-<version>.exe
```

## Updates

An installed Aero (0.2.0 or later) reads `latest.json` of the latest release once a day. When there is a newer version it says so in its menu and in the settings. Nothing is downloaded or installed until you agree, and the SHA-256 is checked before the installer starts.

## Known limitations

- No H.264 or AAC: sites that offer video only in these formats do not play.
- No DRM: services such as Netflix and Spotify do not work.

## Licences

Aero is under the MIT licence. Chromium and the other parts have their own licences, installed with the browser as `Chromium-CREDITS.html`.

This repository holds only installers. `.github/workflows/publish.yml` joins an uploaded installer, checks it against `latest.json` and publishes it.
