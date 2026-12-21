# Bellek ölçümleri

Ölçüt: Görev Yöneticisi "Bellek" = bütün `aero.exe` süreçlerinin özel çalışma kümesi toplamı (`scripts/mem.ps1`).

| Tarih | Derleme | Senaryo | Toplam |
|---|---|---|---|
| 2026-12-21 | release | Boş yeni sekme (CEF tarayıcısı yok, renderer yok) | 68,4 MB |
| 2026-12-21 | release | 1 sekme: tr.wikipedia.org/wiki/Rust_(programlama_dili), 15 sn sonra | 128,6 MB |
| 2026-12-21 | debug | Aynı Vikipedi sayfası | 120,6 MB |

Notlar:
- Kabuk arayüzü iced'in **tiny-skia** (yazılım) çizicisiyle çalışıyor; wgpu yok. Bunun iki nedeni var: (1) wgpu'nun flip-model sunumu CEF alt pencerelerini örtüyordu, (2) kabuk için ayrı GPU cihazı açılmıyor.
- Henüz reklam engelleme, uyuyan sekme ve CEF bayrak denemeleri yok (Görev 7–8).
