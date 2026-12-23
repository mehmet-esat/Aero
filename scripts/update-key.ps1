# The key that signs updates. Aero installs only what this key has signed, so somebody
# who gets into the GitHub account still cannot send anything to people's computers.
#
#   update-key.ps1 new [-Backup <file.pfx>]      makes the key, once; asks for a password
#   update-key.ps1 restore -Backup <file.pfx>    takes it back from the backup, on a new computer
#   update-key.ps1 sign <version> <file> <sha256>               prints the signature
#   update-key.ps1 check <version> <file> <sha256> <signature>  fails if Aero would refuse it
#
# The private half is in the Windows key store of this account, from where it cannot be
# copied, and in the backup. The public half is crates\aero-app\assets\update-key.txt.
param(
  [Parameter(Mandatory, Position = 0)][ValidateSet('new', 'restore', 'sign', 'check')][string]$Do,
  [Parameter(Position = 1)][string]$Version, [Parameter(Position = 2)][string]$File,
  [Parameter(Position = 3)][string]$Sha256, [Parameter(Position = 4)][string]$Signature,
  [string]$Backup = "$([Environment]::GetFolderPath('MyDocuments'))\Aero-update-key.pfx"
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Core
$subject = 'CN=Aero update key'
$public = "$(Split-Path -Parent $PSScriptRoot)\crates\aero-app\assets\update-key.txt"
$ec = [Security.Cryptography.X509Certificates.ECDsaCertificateExtensions]

function ConvertTo-Hex([byte[]]$Bytes) { -join ($Bytes | ForEach-Object { $_.ToString('x2') }) }
function ConvertFrom-Hex([string]$Text) { , [byte[]]@(for ($i = 0; $i -lt $Text.Length; $i += 2) { [Convert]::ToByte($Text.Substring($i, 2), 16) }) }

# What is signed; the same lines are put together in update.rs.
function Get-Digest {
  $text = "Aero`n$Version`n$File`n$($Sha256.ToLower())"
  , [Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($text))
}

# X and Y of the point on the curve, without the header Windows puts before them.
function Get-PublicHalf($Key) { ConvertTo-Hex $Key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)[8..71] }

function Get-Stored { Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $subject -and $_.HasPrivateKey } }

function Read-Password([string]$Ask) {
  $typed = Read-Host $Ask -AsSecureString
  if ($typed.Length -lt 14) { throw 'The password needs at least 14 characters.' }
  $typed
}

# Takes the key into the Windows key store; without -Exportable it stays there.
function Save-Key([Security.SecureString]$Password) {
  $cert = Import-PfxCertificate -FilePath $Backup -CertStoreLocation Cert:\CurrentUser\My -Password $Password
  $half = Get-PublicHalf $ec::GetECDsaPublicKey($cert)
  # One key per line: a new one can be announced by a version the old one still signs.
  $known = @(Get-Content $public -ErrorAction SilentlyContinue | Where-Object { $_ })
  if ($known -notcontains $half) { [IO.File]::WriteAllText($public, ((@($known) + $half) -join "`n") + "`n") }
  "Public half: $half"
}

switch ($Do) {
  'new' {
    if (Get-Stored) { throw 'There is a key already.' }
    if (Test-Path $Backup) { throw "$Backup exists already." }
    $password = Read-Password 'Password for the backup of the key (14 characters or more)'
    $again = Read-Password 'The same password again'
    $plain = { param($s) (New-Object Management.Automation.PSCredential 'x', $s).GetNetworkCredential().Password }
    if ((& $plain $password) -cne (& $plain $again)) { throw 'The passwords differ.' }
    $key = New-Object Security.Cryptography.ECDsaCng 256
    $request = New-Object Security.Cryptography.X509Certificates.CertificateRequest $subject, $key, ([Security.Cryptography.HashAlgorithmName]::SHA256)
    $now = [DateTimeOffset]::UtcNow
    [IO.File]::WriteAllBytes($Backup, $request.CreateSelfSigned($now.AddDays(-1), $now.AddYears(50)).Export('Pfx', $password))
    Save-Key $password
    "Backup: $Backup"
    'Keep that file and its password in a second place. Without them no update can be sent to installed copies.'
  }
  'restore' { Save-Key (Read-Host 'Password of the backup' -AsSecureString) }
  'sign' {
    $cert = @(Get-Stored)
    if ($cert.Count -ne 1) { throw "$($cert.Count) update keys on this computer, one is needed: update-key.ps1 new or restore" }
    ConvertTo-Hex $ec::GetECDsaPrivateKey($cert[0]).SignHash((Get-Digest))
  }
  'check' {
    foreach ($half in Get-Content $public | Where-Object { $_ }) {
      # "ECS1", the length of a half, X, Y.
      $blob = [byte[]](0x45, 0x43, 0x53, 0x31, 32, 0, 0, 0) + (ConvertFrom-Hex $half)
      $key = [Security.Cryptography.CngKey]::Import($blob, [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
      if ((New-Object Security.Cryptography.ECDsaCng $key).VerifyHash((Get-Digest), (ConvertFrom-Hex $Signature))) { return }
    }
    throw 'Aero would refuse this update: the signature is not by a key in update-key.txt'
  }
}
