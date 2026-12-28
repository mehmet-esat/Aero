# Security

## Reporting a problem

Please do not describe a security problem in a public issue. Use "Report a vulnerability" in the Security tab of this repository, which only the maintainer can read. Say which version you use (Settings, About) and what to do to see the problem.

Only the latest version is supported. Problems in Chromium itself belong to the [Chromium project](https://www.chromium.org/Home/chromium-security/reporting-security-bugs/); WebView2 gets their fixes through Windows, Aero's own engine with a new CEF version.

## What protects you

- Pages run in Chromium's sandbox. How it is set up and checked is in [docs/notes/cef-api.md](docs/notes/cef-api.md).
- Updates are signed. An installed Aero accepts a new version only if the announcement of its version, file name and SHA-256 is signed with a key that is not kept on GitHub (`crates/aero-app/src/update.rs`, `scripts/update-key.ps1`).
- Extension packages from the Chrome Web Store are checked for their signature before they are installed.

## What you should know

- Pages open in WebView2, which Windows updates. If you choose Aero's own engine, you depend on ready-made CEF builds. They come out later than Chrome's own updates, sometimes by one to two weeks, and until then that engine has the problems Chrome has already fixed.
- The installer has no code signing certificate, so Windows cannot say who made it. Compare its SHA-256 with `latest.json` of the same release.
