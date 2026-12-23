# Sürüm çıkarma

## Paket

```powershell
.\scripts\package.ps1
```

`dist\Aero-Setup-<sürüm>.exe` çıkar. NSIS 3 gerekir (`makensis.exe`; PATH'te, `Program Files (x86)\NSIS`'te ya da Tauri'nin indirdiği kopyada aranır). Kurucu yalnızca o kullanıcıya kurar, yönetici izni istemez. Sertifika olmadığı için imzalı değildir: internetten indirilirse Windows SmartScreen uyarır. İmzalamak için `AERO_SIGN`, bkz. [signing.md](signing.md).

Aero açıkken `target\release\aero.dll` kilitlidir. O zaman başka klasöre derle: `$env:CARGO_TARGET_DIR = "$PWD\target\alt"`.

## Aylık güncelleme

Chromium'un güvenlik yamaları yalnızca CEF yükseltilince gelir. Bu yüzden ayda bir:

1. `Cargo.toml` → `cef = "=<yeni sürüm>"` (<https://crates.io/crates/cef>), `version`'u artır.
2. CEF dosyaları ilk derlemede `cef\<sürüm>\` altına kendiliğinden iner (`.cargo\config.toml` → `CEF_PATH`). Yeni sürüm çalışınca eski klasörü sil.
3. `. .\scripts\env.ps1; cargo test --workspace; cargo clippy --workspace --all-targets -- -D warnings`
4. `.\scripts\build.ps1`, sonra duman testi: `aero.exe --profile <boş klasör> --smoke https://example.com` çıkış kodu 0 olmalı. Ardından `.\scripts\check-start.ps1 -ProfileDir <boş klasör>`: sayfalar açılmalı, pencere hemen kapanmalı.
5. Sandbox'ı denetle: hiçbir süreçte `--no-sandbox` olmamalı, renderer'lar Untrusted bütünlükte olmalı.
6. `.\scripts\measure.ps1 -ProfileDir <boş klasör>` → `memory.md`'ye yaz; hedef 5 site ≤ 300 MB. `.\scripts\startup.ps1` açılış süresini ölçer (hedef < 1 sn).
7. Elle bak: YouTube, tam ekran, indirme, kamera izni, Google girişi, sekme uyutma.
8. `.\scripts\package.ps1`, commit, `git tag v<sürüm>`.
9. `docs\releases\<sürüm>.md` yaz (İngilizce, herkese açık), sonra `.\scripts\publish.ps1 -Notes docs\releases\<sürüm>.md`. Betik kurucuyu 45 MB'lık parçalarla herkese açık `Aero-Releases` reposunun `upload/v<sürüm>` dalına gönderir (git 100 MB'tan büyük dosya almıyor); oradaki iş akışı birleştirir, SHA-256'yı denetler, sürümü yayımlar ve dalı siler. Kurulu Aero'lar açılıştan yarım dakika sonra ve üç saatte bir `latest.json`'a bakar, yeni sürümü indirip haber verir; kurmak kullanıcının tıklamasıyla olur (kapanırken kendiliğinden kurmak, hemen yeniden açılan Aero ile dosyaları değiştiren kurucuyu çakıştırırdı).

    Güncelleme ekranlarını denemek: `build.ps1 -Dev` ile derle, `AERO_RELEASES` değişkenine yerel bir sunucunun adresini ver (`latest.json` ve küçük bir `.exe` yeter); yalnızca geliştirme derlemesi bu değişkene bakar. Repodaki dosyaların aslı `releases\` klasöründe.
10. Yayımlanan dosyada Windows hesap adı geçmemeli: `build.ps1` yolları gizler, `publish.ps1` denetler ve bulursa durur.

Kullanıcı bilgisayarı kullanırken: ölçüm betiklerine `-ExtraArgs '--test-window','x,y'` ver; pencere orada açılır ve odağı almaz.
