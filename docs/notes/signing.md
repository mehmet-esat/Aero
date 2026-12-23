# Signing the installer

Without a signature Windows says "unknown publisher" and SmartScreen warns about every
download. `scripts/package.ps1` signs everything if `AERO_SIGN` names a certificate, and
works as before if not. **There is no certificate yet.**

## With a certificate

```powershell
$env:AERO_SIGN = '/sha1 <thumbprint>'   # certmgr.msc, or: Get-ChildItem Cert:\CurrentUser\My
.\scripts\package.ps1
```

`scripts/sign.ps1` signs, puts a time stamp on it and lets Windows check the result. Signed
are `aero.exe`, `aero.dll`, Chromium's own files as far as nobody has signed them, the
uninstaller and the installer; the checksum in `latest.json` is made after that. Needs
`signtool.exe` from the Windows SDK.

**All or nothing:** CEF's bootstrap (our `aero.exe`) looks at the signatures at every start
and ends at once if one is not valid, or if `aero.exe`, `aero.dll` and `chrome_elf.dll` do
not have the same certificate. Tried on 2026-12-23 with a certificate made for the test:
Windows did not trust it, Aero did not start (0x80000003), and `sign.ps1` stops before an
installer of that kind is made. The case that all is well can only be tried with a real one.

## Which certificate (looked up on 2026-12-23)

| Way | Cost | For one person in Turkey |
| --- | --- | --- |
| [Azure Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) | about 10 USD a month | No: single developers only from the USA and Canada, and Turkey is not in the list for companies either |
| [Certum Open Source, cloud](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | 49 EUR a year | Yes, [if](https://support.certum.eu/en/code-signing-required-documents/) the project is public and shows who is behind it. Identity check and a utility bill |
| [Certum Standard, cloud](https://shop.certum.eu/standard-code-signing-in-the-cloud.html) | from 209 EUR a year | Yes, also for a project that is not public. Identity check and a utility bill |
| [SignPath Foundation](https://signpath.org/terms) | free | Only for a public project that has a name already, built automatically from its repository |
| [Microsoft Store](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) | free | As an MSIX package, which Microsoft signs. Aero would have to be packed anew and would no longer update itself |

- The certificate carries the name of the person ("Open Source Developer, name"), and
  everyone can read it in the file.
- Certum's cloud certificate needs the SimplySign app on the phone and SimplySign Desktop
  running while signing.
- **SmartScreen goes on warning for a while**, also with the dearest certificate: since
  2024 each has to earn its reputation by downloads. It counts for the certificate, so it
  grows from release to release.
