# Signs the given files for Windows and checks the result.
# The certificate is named in AERO_SIGN, in signtool's own words and without spaces inside
# a value; without it nothing is signed:
#   $env:AERO_SIGN = '/sha1 <thumbprint of the certificate>'
# See docs\notes\signing.md.
param([Parameter(Mandatory)][string[]]$Files)
$ErrorActionPreference = 'Stop'
if (-not $env:AERO_SIGN) { exit 0 }
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty FullName
if (-not $signtool) { throw 'signtool.exe not found: install the Windows SDK' }
$certificate = -split $env:AERO_SIGN
# With a time stamp the signature stays good after the certificate has run out.
$ErrorActionPreference = 'Continue'
& $signtool sign /q @certificate /fd sha256 /tr http://time.certum.pl /td sha256 $Files
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE) { throw "signtool failed ($LASTEXITCODE)" }
# CEF's bootstrap ends at once if a signature is not valid here, or if aero.exe, aero.dll
# and chrome_elf.dll are not all signed by the same certificate.
$signatures = Get-AuthenticodeSignature -LiteralPath $Files
$bad = @($signatures | Where-Object Status -ne 'Valid')
if ($bad) { throw "Windows does not accept the signature of $(Split-Path $bad[0].Path -Leaf): $($bad[0].StatusMessage)" }
if (@($signatures.SignerCertificate.Thumbprint | Select-Object -Unique).Count -ne 1) { throw 'the files are signed by different certificates' }
"signed by $($signatures[0].SignerCertificate.Subject): $(($Files | Split-Path -Leaf) -join ', ')"
