# Bellek ölçümleri

Ölçüt: Görev Yöneticisi "Bellek" = bütün `aero.exe` süreçlerinin özel çalışma kümesi toplamı (`scripts/mem.ps1`).

| Tarih | Derleme | Senaryo | Toplam |
|---|---|---|---|
| 2026-12-21 | release | Boş yeni sekme (CEF tarayıcısı yok, renderer yok) | 68,4 MB |
| 2026-12-21 | release | 1 sekme: tr.wikipedia.org/wiki/Rust_(programlama_dili), 15 sn sonra | 128,6 MB |
| 2026-12-21 | debug | Aynı Vikipedi sayfası | 120,6 MB |
| 2026-12-22 | release | Boş yeni sekme, filtre motoru yüklü | 68,6 MB |
| 2026-12-22 | release | bbc.com/news, engelleme **açık** (3 tur: 179,2 / 198,1 / 186,3; 6–7 süreç) | ort. 187,9 MB |
| 2026-12-22 | release | bbc.com/news, engelleme **kapalı** (3 tur: 654,3 / 525,4 / 465,2; 17–26 süreç) | ort. 548,3 MB |

Notlar:
- Kabuk arayüzü iced'in **tiny-skia** (yazılım) çizicisiyle çalışıyor; wgpu yok. Bunun iki nedeni var: (1) wgpu'nun flip-model sunumu CEF alt pencerelerini örtüyordu, (2) kabuk için ayrı GPU cihazı açılmıyor.
- bbc.com ölçümü: iki kopya ayrı profillerle aynı anda yan yana açıldı, yaklaşık 25 sn sonra her kopyanın süreç ağacı ayrı toplandı. Farkın çoğu reklam çerçevelerinin açtığı ek süreçlerden geliyor; kapalıyken sonuç gösterilen reklama göre çok oynuyor.
- Uyuyan sekme ve CEF bayrak denemeleri henüz yok (Görev 8).
