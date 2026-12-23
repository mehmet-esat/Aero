# Çizim: `vendor/iced_tiny_skia`

`iced_tiny_skia` 0.14.1'in değiştirilmiş kopyası (MIT, Héctor Ramón ve iced katkıcıları; lisans klasörde). `Cargo.toml` içindeki `[patch.crates-io]` onu devreye alır.

**Neden:** Kabuk işlemciyle çizilir (wgpu, CEF'in alt pencerelerini örtüyordu). Özgün çizici her kareyi baştan sona boyuyordu; 2560x1440 ekranda ayarları kaydırmak takılıyordu.

| Ne | Önce | Sonra |
| --- | --- | --- |
| Ayarları 40 tekerlek adımı kaydırmak, ana sürecin işlemci süresi | 1328 ms | 281 ms |

## Ne değişti

- `src/region.rs`: köşesi yuvarlak kutular ve düz dolgular doğrudan piksele yazılır, `tiny-skia`'nın genel yol çizicisinden geçmez. Testleri de orada.
- Yalnızca değişen bölgeler çizilir; üst üste binenler birleştirilir (`window/compositor.rs`).
- Resimler istenen boyda bir kez ölçeklenip saklanır, aslı bellekten atılır (`raster.rs`).
- SVG simgeleri için sistem yazı tipleri yüklenmez (`vector.rs`).
- `Renderer::fade` ve `set_opacity`: sonrasında çizilen her şeyi saydamlaştırır. `aero-app/src/anim.rs` bununla belirme yapar.

## iced yükseltilince

1. Yeni sürümü `vendor/iced_tiny_skia` üzerine kopyala, git farkına bakarak bu değişiklikleri yeniden uygula.
2. `cargo test --manifest-path vendor/iced_tiny_skia/Cargo.toml --features image,svg --target-dir target/vendor` (paket, çalışma alanının dışında).
3. Ayarları ve ana sayfayı ekran görüntüsüyle karşılaştır.

## Hareketler (`aero-app/src/anim.rs`)

Bütün parçalar kendi karesini kendisi ister (`request_redraw_at`), uygulama durumu değişmez. Hareket yokken kare istenmez.

- `button`: durumlar arasında renk geçişi. `appear`: belirme ve küçük kayma. `glide`: sekmelerin yerine kayması. `smooth`: tekerlek adımını harekete çevirme. `Loading`: yükleme çizgisi.
- Menü açılırken `Message::PanelAt` her karede menünün yerini bildirir, sayfanın penceresinde o kadar boşluk açılır (`Aero::shape`). Sayfa bu yüzden artık gizlenmiyor.
- Sayfalar arası geçiş (`aero-engine/src/runtime.rs`, `apply_visible`): gizlenmiş sayfanın penceresi ilk anda beyazdır. Bu yüzden yeni sayfa 60 ms (sekme kapanıyorsa 130 ms) çizdikten sonra gösterilir, eskisi o zamana kadar yerinde kalır. Seri ekran görüntüsüyle denendi.

## Pencere çerçevesi (`aero-app/src/frame.rs`)

Windows'un başlık çubuğu yok, sekmeler en üstte. winit'e göre pencere hâlâ çerçeveli (`decorations: true`); gölge, kenardan boyutlandırma, yaslama ve büyütme düğmesindeki düzen listesi böyle kalıyor.

- `WM_NCCALCSIZE` üst çerçeveyi kaldırır; büyütülmüş pencere ekranın dışına taştığı kadar içeri alınır.
- `WM_NCHITTEST` neyin ne olduğunu söyler: üst kenar boyutlandırır, sekmelerin yanındaki boşluk ve logo taşır, büyütme düğmesi `HTMAXBUTTON`'dır. Yerler çizerken kaydedilir (`anim::part`).
- `HTMAXBUTTON` üstündeki fare iletileri pencereye gelmez, elle iletilir.
- Pencere görünmeden açılır, çerçeve kurulunca gösterilir; yoksa eski başlık bir an görünür. `window::set_mode` ile gösterilmeli: Win32 ile gösterilirse winit pencereyi gizli sanır ve büyütünce saklar.
- Boş görünen ad kutularının nedeni: iced ipucu penceresine sonsuz kırpma alanı veriyor, ölçekle çarpılınca NaN olup sıfıra dönüyordu (`region.rs`, `end`).
