# Çizim: `vendor/iced_tiny_skia`

`iced_tiny_skia` 0.14.1'in değiştirilmiş kopyası (MIT, Héctor Ramón ve iced katkıcıları; lisans klasörde). `Cargo.toml` içindeki `[patch.crates-io]` onu devreye alır.

**Neden:** Kabuk işlemciyle çizilir (wgpu, CEF'in alt pencerelerini örtüyordu). Özgün çizici her kareyi baştan sona boyuyordu; 2560x1440 ekranda ayarları kaydırmak takılıyordu.

| Ne | Önce | Sonra |
| --- | --- | --- |
| Ayarları 40 tekerlek adımı kaydırmak, ana sürecin işlemci süresi | 1328 ms | 281 ms |

## Ne değişti

- `src/region.rs`: köşesi yuvarlak kutular ve düz dolgular doğrudan piksele yazılır, `tiny-skia`'nın genel yol çizicisinden geçmez. Testleri de orada.
- Yalnızca değişen bölgeler çizilir; üst üste binenler birleştirilir (`window/compositor.rs`).
- Resimler istenen boyda bir kez ölçeklenip saklanır, aslı bellekten atılır (`raster.rs`). Büyük resimlerden en son görülen, ekranda değilken de kalır: duvar kâğıdı, yeni sekmede yeniden gerekir (2560x1395'te 14 MB).
- `prepare`: duvar kâğıdını başka bir iş parçacığında okuyup boyuna getirir. Uygulama bunu pencere boyu değişince, bir sayfa öndeyken çağırır (`prepare_picture`); ilk yeni sekme böylece beklemez.
- SVG simgeleri için sistem yazı tipleri yüklenmez (`vector.rs`).
- Ekrana da yalnızca değişen bölgeler kopyalanır (`present_with_damage`). Saniyede bir ve Windows pencerenin bir yerini yeniden isteyince (`EXPOSED`, `frame.rs` içindeki `WM_PAINT`) tamamı gider.
- 400 bin pikselden büyük boyamalar en çok dört iş parçacığına bölünür (`Canvas::each_row`).
- `compositor::frame_time`: son beş karenin ortancası; `anim.rs` kareleri buna göre aralar. 0.2.3'te yavaşça azalan en büyük değerdi: tek yavaş kare, sonraki yarım saniyeyi de seyrekleştiriyordu.
- `Renderer::fade` ve `set_opacity`: sonrasında çizilen her şeyi saydamlaştırır. `aero-app/src/anim.rs` bununla belirme yapar.

## iced yükseltilince

1. Yeni sürümü `vendor/iced_tiny_skia` üzerine kopyala, git farkına bakarak bu değişiklikleri yeniden uygula.
2. `cargo test --manifest-path vendor/iced_tiny_skia/Cargo.toml --features image,svg --target-dir target/vendor` (paket, çalışma alanının dışında).
3. Ayarları ve ana sayfayı ekran görüntüsüyle karşılaştır.

## Hareketler (`aero-app/src/anim.rs`)

Bütün parçalar kendi karesini kendisi ister (`request_redraw_at`), uygulama durumu değişmez. Hareket yokken kare istenmez.

- `button`: durumlar arasında renk geçişi, istenirse üstüne gelince yükselme (`lift`). `appear`: belirme, küçük kayma, gecikmeyle sıralama (`after`), kapanırken geri gitme (`leaves`) ve menülerde açılma (`unfold`). `glide`: sekmelerin yerine ve genişliğine kayması (yay, `Spring`). `smooth`: tekerlek adımını harekete çevirme. `Steps`: kurulum sayfasının noktaları. `Loading`: yükleme çizgisi.
- Zamanlama ekranın yenilenmesine bağlıdır (`next_frame`, `DwmGetCompositionTimingInfo`): her ekran karesine bir çizim, eşit aralıkla. Çizim bir ekran karesine sığmıyorsa her ikincisi ya da üçüncüsü kullanılır.
- Ölçüm (180 Hz ekran, 2560x1395 piksel pencere, kareler arası orta süre / çizim ve kopyalama): önce 11,1 / 2,8 ms, sonra 5,6 / 0,5 ms; web sayfası üstünde menü 5,6 / 1,7 ms. Tam pencere boyunca belirme 11 ms'de bir kare.
- Menü açılırken `Message::PanelAt` her karede menünün yerini bildirir, sayfanın penceresinde o kadar boşluk açılır (`Aero::shape`). Sayfa bu yüzden artık gizlenmiyor.
- Sayfalar arası geçiş (`aero-engine/src/runtime.rs`, `apply_visible`): gizlenmiş sayfanın penceresi ilk anda beyazdır. Bu yüzden yeni sayfa 60 ms (sekme kapanıyorsa 130 ms) çizdikten sonra gösterilir, eskisi o zamana kadar yerinde kalır. Seri ekran görüntüsüyle denendi.

Kayan bir parçanın içi, `viewport` olarak kendi sınırlarını almalı. iced'in `stack`'i katmanlarını bu sınırla açar; pencerenin sınırı verilirse katman parçayla birlikte kayar ve her karede bütün pencere değişmiş sayılır (3,9 ms yerine 0,3 ms).

## Sekmeler (`aero-app/src/strip.rs`)

Basılan sekme `Tracks` içinde tutulur. İmleç 4 pikselden fazla gidince sekme elin altında kalır, ötekilerin üstünde çizilir ve en yakın yerin sahibi olur (`TabMoved`); ötekiler yayla yer açar. Bırakılınca yay onu yerine götürür. Sabitlenmiş sekmeler kendi aralarında kalır. Uygulama yalnızca sıra değişince haber alır.

Sekme açıp kapatırken ölçülen (YouTube açık, altı eklenti, 180 Hz ekran):

| Ne | 0.2.3 | 0.2.4 |
| --- | --- | --- |
| En yavaş kare | 50-60 ms | 13 ms |
| Yavaş kareden sonra kare aralığı | yarım saniye boyunca 73'ten 38 ms'ye | 5,5-11,5 ms |
| Sürüklerken bir kare | ölçülmedi, sekme yalnızca yer değiştiriyordu | 0,3-0,4 ms |

Hızlı fare: iced yeni bir kare istenince öncekini unutur (`iced_winit`, `Window::request_redraw`). Saniyede 1000 hareket bildiren farede her hareket, sırası gelmiş kareyi bir sonraki yenilemeye atıyordu ve fare durana kadar neredeyse hiç kare çizilmiyordu. Fareye yanıt veren parça bu yüzden `next_frame` değil `frame_for_mouse` ister: istenmiş kare ertelenmez, zamanı geçmişse hemen çizilir. Denemeler saniyede en az 1000 iletiyle yapılmalı; 125 ile bu hata görünmüyor.

| Sürüklerken (180 Hz ekran) | 0.2.4 | Sonra |
| --- | --- | --- |
| 125 Hz fare | saniyede 145 kare | 175 kare |
| 1000 Hz fare | 46 kare, en uzun ara 494 ms | 185 kare, en uzun ara 11 ms |
| 4000 Hz fare | 48 kare, en uzun ara 703 ms | 171 kare, en uzun ara 22 ms |

## Pencere çerçevesi (`aero-app/src/frame.rs`)

Windows'un başlık çubuğu yok, sekmeler en üstte. winit'e göre pencere hâlâ çerçeveli (`decorations: true`); gölge, kenardan boyutlandırma, yaslama ve büyütme düğmesindeki düzen listesi böyle kalıyor.

- `WM_NCCALCSIZE` üst çerçeveyi kaldırır; büyütülmüş pencere ekranın dışına taştığı kadar içeri alınır.
- `WM_NCHITTEST` neyin ne olduğunu söyler: üst kenar boyutlandırır, sekmelerin yanındaki boşluk ve logo taşır, büyütme düğmesi `HTMAXBUTTON`'dır. Yerler çizerken kaydedilir (`anim::part`).
- Küçült, büyüt ve kapat düğmelerine basıldığını iced değil `frame.rs` anlar (`HTMINBUTTON`, `HTMAXBUTTON`, `HTCLOSE`; `WM_NCLBUTTONUP`): iced bir turdaki bütün fare iletilerini son fare yeriyle değerlendirdiği için basış kaybolabiliyordu, açık menü varken de ilk tıklama yalnızca menüyü kapatıyordu.
- `HTMAXBUTTON` üstündeki fare iletileri pencereye gelmez, elle iletilir.
- Pencere görünmeden açılır, çerçeve kurulunca gösterilir; yoksa eski başlık bir an görünür. `window::set_mode` ile gösterilmeli: Win32 ile gösterilirse winit pencereyi gizli sanır ve büyütünce saklar.
- Boş görünen ad kutularının nedeni: iced ipucu penceresine sonsuz kırpma alanı veriyor, ölçekle çarpılınca NaN olup sıfıra dönüyordu (`region.rs`, `end`).
