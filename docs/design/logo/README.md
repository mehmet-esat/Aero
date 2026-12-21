# Aero logosu

Seçilen işaret: **Kanat** (`mark-kanat.svg`), iki tonlu şeftali renginde ok ucu. Diğer iki fikir (Yörünge, Ufuk) burada karşılaştırma için duruyor.

- Asıl kaynak: `crates/aero-app/assets/logo/aero-mark.svg`. Uygulama içindeki logo bu dosyadan çiziliyor.
- Exe ve pencere simgesi: `aero-icon.svg` (32 px ve üstü) ve `aero-icon-small.svg` (16–24 px, işaret daha büyük). Bu ikisinden `aero.ico`, `aero-64.png` ve `aero-256.png` üretiliyor:
  `cargo run -p aero-app --example gen_icons`
- Yeni bir logo gelirse yalnızca bu SVG dosyalarını değiştirip yukarıdaki komutu çalıştırmak yeterli.
- `preview.html` dosyası `python build_preview.py` ile üretiliyor (SVG'ler sayfanın içine gömülü).

## Yazı (wordmark)

Yeni sekme sayfasındaki "AERO" yazısı bir fonttan gelmiyor, çizgilerle çizildi: `assets/logo/aero-word.svg`, kaynağı `word-upper-light.svg`. Diğer seçenekler (`word-lower-light.svg`, `word-lower-regular.svg`) `python build_words.py` ile üretiliyor. Hepsi `words-preview.html` sayfasında gerçek arka planın üzerinde karşılaştırılabilir.
