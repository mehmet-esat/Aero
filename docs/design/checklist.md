# Tasarım denetim listesi

Kaynak: `Rota-v2.html` (Yörünge), soldaki sekme çubuğu `Rota-v3.html` düzeninde, v2 renkleriyle. Renkler ve ölçüler `crates/aero-app/src/theme.rs` içinde.

Durumlar: ✓ tasarımla aynı · ≈ bilerek farklı (nedeni yanında) · – yok (nedeni yanında)

## Ekranlar

| Ekran | Durum | Not |
|---|---|---|
| Yeni sekme: Yörünge ve fotoğraflar | ✓ | Yörünge tasarımın canvas çizimi (`scripts/backdrops.py`). Bakır ve Mavi saat aynı resmin boyanmış hâliydi, kaldırıldı; yerlerine 14 fotoğraf geldi (`scripts/photos.py`, kaynaklar `crates/aero-app/assets/PHOTOS.md`). |
| Marka yazısı | ≈ | "Rota" yerine Aero; seçilen "Kanat" logosu ve çizilmiş AERO yazısı. |
| Sekme şeridi (üstte) | ✓ | |
| Sekme çubuğu (solda, 62 px) | ✓ | Saat bu düzende yok. |
| Araç çubuğu, adres alanı | ✓ | Yakınlaştırma yüzdesi, engellenen istek ve indirme sayacı eklendi. |
| Adres önerileri | ≈ | Tasarımda yoktu; aynı renk ve köşelerle eklendi. |
| Sayfada bul, izin sorusu çubukları | ≈ | Tasarımda yoktu. |
| Menü, Yer imleri, Geçmiş, İndirilenler | ✓ | Kısayollar menüde yazıyor; geçmişte arama var. |
| Kişiselleştir | ✓ | On beş arka plan ya da kendi resmin, renk teması, saat, ayrıca sekme çubuğunun yeri. |
| Gizli pencere | ≈ | Tasarımda yoktu. Baş harfler yerine şapka ve gözlük simgesi, arama alanının altında açıklama. |
| Eklentiler (yapboz düğmesi, kurma onayı) | ≈ | Tasarımda yoktu; menüyle aynı panel. |
| Gizlilik (kalkan) | ✓ | Sitede engellemeyi açıp kapatır. |
| Ayarlar | ≈ | Tasarımda küçük paneldi; seçenek çok olduğu için tam sayfa. |
| Sayfa açılamadı, sayfa çöktü | ≈ | Tasarımda yoktu. |
| İndirme bitmeden kapatma sorusu | ≈ | Tasarımda yoktu. |

## Durumlar

| Durum | Sonuç | Not |
|---|---|---|
| Üzerine gelme | ✓ | Düğme `#ffffff13`, sekme `#ffffff09`; kapat düğmesi yalnızca etkin sekmede ve üstüne gelince. |
| Basılı | ≈ | Tasarımda %97 küçülme; burada zemin biraz daha açık. iced düğmeyi ölçeklemiyor. |
| Klavye odağı | ✓ / – | Yazı alanlarında 2 px `#ffc299` çerçeve. Düğmeler iced'de klavyeyle odaklanamıyor. |
| Kapalı düğme | ✓ | %35 saydamlık. |
| Yükleniyor | ≈ | Tasarımda yoktu: araç çubuğunun altında 2 px çizgi, yenile düğmesi "durdur" olur. |
| Uyuyan sekme | ✓ | Ay simgesi, %62 saydamlık. |
| Etkin sekme | ✓ | `#343436` ve üst kenarda ince ışık; etkin olmayanların arasında ince çizgi. |
| Yer imi eklenmiş | ✓ | Yıldız dolu ve `#ffc299`. |
| Dar pencere (< 700 px) | ✓ | Logo, saat, avatar ve sol alttaki yazı gizlenir. |
| Alçak pencere (< 550 px) | ✓ | Marka yazısı gizlenir. |

## Bilerek yapılmayanlar

- **Animasyon yok** (0.2.1 ile geçersiz, bkz. `docs/notes/renderer.md`). Kabuk yazılımla çiziliyor; sekme açma/kapama animasyonu her karede pencerenin bir kısmını işlemciyle yeniden çizerdi. Plan "en çok 150 ms" diyordu, sıfır da buna uyuyor. Kısayol karelerinin 3 px yukarı kayması da bu yüzden yok.
- **Gölge yok.** tiny-skia gölgeyi yenilenen alanın dışına da çiziyor, her tuşta üst üste binip kararıyordu.
- **Açık tema yok.** Seçilen tasarımın yalnızca koyu hâli var.
- **Gömülü yazı tipi yok.** Segoe UI Windows'un kendisinde; ek lisans gerekmez.
