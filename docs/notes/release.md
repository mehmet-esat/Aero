# Sürüm çıkarma

## Paket

```powershell
.\scripts\package.ps1
```

`dist\Aero-Setup-<sürüm>.exe` çıkar. NSIS 3 gerekir (`makensis.exe`; PATH'te, `Program Files (x86)\NSIS`'te ya da Tauri'nin indirdiği kopyada aranır). Kurucu yalnızca o kullanıcıya kurar, yönetici izni istemez. Sertifika olmadığı için imzalı değildir: internetten indirilirse Windows SmartScreen uyarır. İmzalamak için `AERO_SIGN`, bkz. [signing.md](signing.md).

Denemek için `.\scripts\package.ps1 -Try`: `dist\Aero-Setup-<sürüm>-try.exe` ve `target\package\try` çıkar, yayımlanmış kurucuya dokunmaz. Düz hâli yayımlanmış bir sürümü yeniden paketlemez ve `target\package\Aero` içinden çalışan bir Aero varsa hiçbir şey silmeden durur (23 Aralık'ta günlük kullanılan kopyanın dil dosyalarını silmişti). `target\package` içindeki kopya kullanmak için değildir: kaldırıcısı olmadığı için kendini güncellemez.

Aero açıkken `target\release\aero.dll` kilitlidir. O zaman başka klasöre derle: `$env:CARGO_TARGET_DIR = "$PWD\target\alt"`.

## Güncelleme anahtarı

Kurulu Aero'lar yalnızca bizim anahtarımızla imzalanmış bir duyuruyu kabul eder (`update.rs`, `scripts\update-key.ps1`). Dosya ve özeti aynı GitHub hesabında durduğu için hesap ele geçirilirse özet tek başına korumaz.

- Anahtar bir kez yapılır: `.\scripts\update-key.ps1 new`. Gizli yarısı Windows anahtar deposuna (dışarı alınamaz) ve parolalı yedeğe (`Aero-update-key.pfx`) gider, açık yarısı `crates\aero-app\assets\update-key.txt`'e yazılır ve commit edilir.
- Yeni bilgisayarda: `.\scripts\update-key.ps1 restore -Backup <dosya>`.
- **Yedek ve parola kaybolursa kurulu Aero'lara bir daha güncelleme gönderilemez**, herkesin elle kurması gerekir.
- Anahtar değiştirmek: yenisini `update-key.txt`'e ikinci satır olarak ekle, bu sürümü eskisiyle imzala, sonraki sürümde eskisini sil.
- 0.3.0 ve öncesi imzaya bakmaz; onları ilk imzalı sürüme SHA-256 taşır.

## Motoru yükseltme

Chromium'un güvenlik yamaları yalnızca CEF yükseltilince gelir. Yeni kararlı CEF çıktıkça (<https://cef-builds.spotifycdn.com/index.json>), en geç ayda bir:

1. `Cargo.toml` → `cef = "=<yeni sürüm>"` (<https://crates.io/crates/cef>), `version`'u artır.
2. CEF dosyaları ilk derlemede `cef\<sürüm>\` altına kendiliğinden iner (`.cargo\config.toml` → `CEF_PATH`). Yeni sürüm çalışınca eski klasörü sil.
3. `. .\scripts\env.ps1; cargo test --workspace; cargo clippy --workspace --all-targets -- -D warnings`
4. `.\scripts\build.ps1`, sonra duman testi: `aero.exe --profile <boş klasör> --smoke https://example.com` çıkış kodu 0 olmalı. Ardından `.\scripts\check-start.ps1 -ProfileDir <boş klasör>`: sayfalar açılmalı, pencere hemen kapanmalı.
5. Sandbox'ı denetle: hiçbir süreçte `--no-sandbox` olmamalı, renderer'lar Untrusted bütünlükte olmalı.
6. `.\scripts\measure.ps1 -ProfileDir <boş klasör>` → `memory.md`'ye yaz; hedef 5 site ≤ 300 MB. `.\scripts\startup.ps1` açılış süresini ölçer (hedef < 1 sn).
7. Elle bak: YouTube, tam ekran, indirme, kamera izni, Google girişi, sekme uyutma.
8. `.\scripts\package.ps1`, commit, `git tag v<sürüm>`. Betik anahtar varsa `latest.json`'u imzalar; `publish.ps1` imzasızı yayımlamaz.
9. `docs\releases\<sürüm>.md` yaz (İngilizce, herkese açık), sonra `.\scripts\publish.ps1 -Notes docs\releases\<sürüm>.md`. Betik kurucuyu 45 MB'lık parçalarla herkese açık `Aero-Releases` reposunun `upload/v<sürüm>` dalına gönderir (git 100 MB'tan büyük dosya almıyor); oradaki iş akışı birleştirir, SHA-256'yı denetler, sürümü yayımlar ve dalı siler. Kurulu Aero'lar açılıştan yarım dakika sonra ve üç saatte bir `latest.json`'a bakar, yeni sürümü indirip haber verir; kurmak kullanıcının tıklamasıyla olur (kapanırken kendiliğinden kurmak, hemen yeniden açılan Aero ile dosyaları değiştiren kurucuyu çakıştırırdı).

    Güncelleme ekranlarını denemek: `build.ps1 -Dev` ile derle, `AERO_RELEASES` değişkenine yerel bir sunucunun adresini ver (`latest.json` ve küçük bir `.exe` yeter); yalnızca geliştirme derlemesi bu değişkene bakar. Repodaki dosyaların aslı `releases\` klasöründe.
10. Yayımlanan dosyada Windows hesap adı geçmemeli: `build.ps1` yolları gizler, `publish.ps1` denetler ve bulursa durur.

Kullanıcı bilgisayarı kullanırken: ölçüm betiklerine `-ExtraArgs '--test-window','x,y'` ver; pencere orada açılır ve odağı almaz.
