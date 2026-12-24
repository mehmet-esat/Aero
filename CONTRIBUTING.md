# Contributing

Problem reports and changes are welcome, in Turkish or English.

## Reporting a problem

Say what you did, what happened and what you expected, with the versions from Settings, About. "Report a problem" there opens a form that has them already. Leave out addresses and pictures of pages that are private: issues are public. Security problems go the way described in [SECURITY.md](SECURITY.md).

## Building

The requirements and commands are in the [README](README.md#build). `cargo run` does not work, because `aero.exe` is CEF's bootstrap program; use `scripts\build.ps1`.

Try your build with a folder of its own, so that it does not touch your profile:

```powershell
.\target\release\aero.exe --profile C:\Temp\aero-test
```

## Changes

- One subject per pull request. For anything larger than a repair, open an issue first.
- Both of these must pass:

  ```powershell
  . .\scripts\env.ps1
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```

- The code is not formatted with `cargo fmt`; follow the style of the lines around yours.
- Comments, names and texts in the code are in English. A text on the screen goes through `tr` and gets a line in each file in `crates/aero-core/src/lang`; if you do not speak a language, say so in the pull request and leave it out. A test names what is missing.
- Corrections of a translation and new languages are welcome: [docs/notes/languages.md](docs/notes/languages.md).
- Memory is what Aero is about. If a change may cost some, measure it as described in [docs/notes/memory.md](docs/notes/memory.md) and give the numbers.
- A new dependency needs a reason. `scripts\licenses.ps1` must be able to find its licence.
- If Aero connects to a new place, add it to `installer/Gizlilik.html`, `installer/Privacy.html`, [PRIVACY.md](PRIVACY.md) and [docs/notes/network.md](docs/notes/network.md).

By contributing you agree that your work is published under the [MIT licence](LICENSE).
