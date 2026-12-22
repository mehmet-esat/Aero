# Aero

Windows 11 için az bellek harcayan bir web tarayıcısı. Motoru Chromium (CEF), arayüzü Rust ve iced.

- **Bellek:** kullanılmayan sekmeler uyur, reklam ve izleyiciler engellenir. Ölçümler: [docs/notes/memory.md](docs/notes/memory.md).
- **Güvenlik:** sayfalar Chromium'un sandbox'ında çalışır.
- **Arayüz:** sekmeler üstte ya da solda, üç arka plan, yer imleri, geçmiş, indirmeler, site izinleri, sayfada bul, yakınlaştırma.

## Bilinen sınırlar

- **H.264 ve AAC yok.** CEF'in hazır derlemesi bu lisanslı biçimleri içermez. YouTube (VP9/AV1) çalışır; yalnızca H.264 veren siteler (bazı haber siteleri, sosyal medya videoları) oynamaz.
- **DRM yok (Widevine).** Netflix ve Spotify gibi korumalı yayınlar çalışmaz.
- Uzantı, eşitleme ve parola yöneticisi yok.
- Kendini güncellemez. Chromium yamaları için sürüm ayda bir elle yükseltilir: [docs/notes/release.md](docs/notes/release.md).
- Kurucu imzalı değil.

## Derleme

Rust (stable), Visual Studio C++ araçları ve `cef\` altında CEF dosyaları gerekir (bkz. [release.md](docs/notes/release.md)).

```powershell
.\scripts\build.ps1      # target\release\aero.exe
.\scripts\package.ps1    # dist\Aero-Setup-<sürüm>.exe
```

`cargo run` çalışmaz: `aero.exe`, sandbox'ı taşıyan CEF önyükleyicisidir ve `aero.dll`'i yükler. Ayrıntı: [docs/notes/cef-api.md](docs/notes/cef-api.md).

## Kısayollar

| | |
|---|---|
| Ctrl+T / W / Shift+T | Yeni sekme / kapat / kapatılanı aç |
| Ctrl+Tab, Ctrl+1…9 | Sekme değiştir |
| Ctrl+L | Adres çubuğu |
| Ctrl+F, F3 | Sayfada bul |
| Ctrl + / − / 0, Ctrl+tekerlek | Yakınlaştır |
| Ctrl+D / H / J | Yer imi / geçmiş / indirilenler |
| Ctrl+P | Yazdır |
| F5, Ctrl+F5 | Yenile, önbelleksiz yenile |
| F11, F12 | Tam ekran, geliştirici araçları |

## Lisans

MIT ([LICENSE](LICENSE)). Chromium ve CEF kendi lisanslarıyla gelir (`Chromium-CREDITS.html`). Engelleme listeleri (EasyList ve benzerleri) ilk açılışta kaynağından indirilir.
