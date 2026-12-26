# İkinci motor: WebView2

Kod: `aero-webview` (motor), `aero-app/src/engines.rs` (hangi sekme hangi motorda), `aero-core/src/compat.rs` (site listesi ve geçiş kuralı).

**Neden:** hazır CEF'te H.264, AAC ve Widevine yok (bkz. [cef-api.md](cef-api.md)), kendimiz derlemek her ay 100 GB disk ve saatler ister. Windows 11'deki WebView2'de üçü de var. 26 Aralık 2026'da 159.0.4402.78 ile denendi: Instagram reels oynadı (görüntü ve ses verisi çözüldü); Netflix'in sayfasında Widevine ve PlayReady anahtarı oluştu. Netflix'te ve Spotify'da girişten sonrası denenmedi.

- Liste `compat.sites` ayarında. Boş metin boş liste demektir; ayar yoksa varsayılan liste gelir.
- CEF'ten çıkan bağlantı `on_before_browse` içinde durdurulur, `ChangesEngine` olayıyla öteki motor aynı sekmede açar. Form gönderimi ve giriş sayfaları motor değiştirmez.
- Geride kalan CEF sayfası gizli ve sessiz bekler, geri düğmesi onu getirir. Geride kalan WebView2 sayfası kapanır, geri dönülünce yeniden yüklenir.
- Son sayfayla birlikte WebView2'nin bütün süreçleri biter.
- Veriler `<profil>\webview` klasöründe. Chromium'un "Tarama verilerini temizle" sayfası oraya dokunmaz, bu yüzden ayarlarda ayrı düğme var.
- SmartScreen açık bırakıldı: kapatmak bir korumayı kaldırmak olurdu.

**Bellek** (özel çalışma kümesi, geliştirme derlemesi): Instagram videosu açıkken WebView2 248 MB, CEF ve kabuk 56 MB. Normal sayfaya dönünce WebView2 0 MB, toplam 67 MB. Yayın derlemesinde (0.4.0): 300 MB ve 85 MB, dönünce 0 MB, toplam 47 MB.

**Deneme tuzakları**

- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` ikinci motora DevTools bağlar.
- `--test-window` sayfaya odak vermez; WebView2 odaksız sayfada tam ekranı `TypeError: not granted` ile reddeder. Gerçek odakla çalışıyor.
- Pencere bütün ekranların dışına taşınırsa kabuk yeniden çizilmez, görüntü eski kalır.
- Satır içi `onclick="open(adres)"` pencere açmaz, `document.open` çağırıp sayfayı siler; `window.open` yazılmalı.
