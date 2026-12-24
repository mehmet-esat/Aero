# What Aero connects to

`installer/Privacy.html`, `installer/Gizlilik.html` and `PRIVACY.md` tell the user where Aero connects to. This is
how that was found out, so that it can be checked again with a new CEF version.

- **Our own requests** all go through `translate::agent` or `lists.rs`: search for
  `agent()` in `crates/`. They do not send cookies.
- **Chromium's requests** are in its network log:

  ```powershell
  .\target\release\aero.exe --profile C:\Temp\net --log-net-log=C:\Temp\net\log.json
  ```

  Wait a minute, close Aero, and look for `URL_REQUEST_START_JOB` in the file.

## Measured on 2026-12-23, Chromium 158, empty profile

| Request | Why | Now |
| --- | --- | --- |
| `update.googleapis.com`, `edgedl.me.gvt1.com` | Component updater, which also brings lists for security | stays |
| `clients2.google.com/time/1/current` | The time, for the text of certificate errors | off, `NetworkTimeServiceQuerying` |
| `www.google.com/async/folae` | Whether Google's AI search is offered | off, `AimEnabled`, `AimServerEligibilityEnabled` |
| `content-autofill.googleapis.com` | The outline of every form, on each page with one | off, `AutofillServerCommunication` |
| `passwordsleakcheck-pa.googleapis.com` | Whether a password that was typed in is known to be stolen, after signing in | off, `profile.password_manager_leak_detection` |

The last two need a key of Google's that CEF does not have: both answered 400, so they
were asked for nothing. Aero never warned about stolen passwords and does not now. The
features are switched off in `runtime.rs`, the preference in `chrome.rs`.
