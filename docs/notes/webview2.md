# İkinci motor: WebView2

Kod: `aero-webview` (motor), `aero-app/src/engines.rs` (hangi sekme hangi motorda), `aero-core/src/compat.rs` (site listesi ve geçiş kuralı).

**Neden:** hazır CEF'te H.264, AAC ve Widevine yok (bkz. [cef-api.md](cef-api.md)), kendimiz derlemek her ay 100 GB disk ve saatler ister. Windows 11'deki WebView2'de üçü de var. 26 Aralık 2026'da 159.0.4402.78 ile denendi: Instagram reels oynadı (görüntü ve ses verisi çözüldü); Netflix'in sayfasında Widevine ve PlayReady anahtarı oluştu. Netflix'te ve Spotify'da girişten sonrası denenmedi.

- Liste `compat.sites` ayarında. Boş metin boş liste demektir; ayar yoksa varsayılan liste gelir.
- CEF'ten çıkan bağlantı `on_before_browse` içinde durdurulur, `ChangesEngine` olayıyla öteki motor aynı sekmede açar. Form gönderimi ve giriş sayfaları motor değiştirmez.
- Geride kalan CEF sayfası gizli ve sessiz bekler, geri düğmesi onu getirir. Geride kalan WebView2 sayfası kapanır, geri dönülünce yeniden yüklenir.
- Son sayfayla birlikte WebView2'nin bütün süreçleri biter.
- Veriler `<profil>\webview` klasöründe. Chromium'un "Tarama verilerini temizle" sayfası oraya dokunmaz, bu yüzden ayarlarda ayrı düğme var.
- SmartScreen açık bırakıldı: kapatmak bir korumayı kaldırmak olurdu.

**Siteyi kendisi bulma** (0.4.0'dan sonra; `aero-engine/src/stuck.rs`, `stuck.js`, `refused.js`)

- `KNOWN` listesindeki 20 site ilk ziyarette doğrudan WebView2'de açılır. Kullanıcının çıkardığı site `compat.not` ayarına yazılır; YouTube baştan orada, çünkü hemen her videoyu VP9 ya da AV1 ile verir.
- Öteki sitelerde iz aranır: HLS/DASH listesi, `video/mp4` yanıtı ya da `addSourceBuffer` reddi. İz yoksa sayfaya hiç bakılmaz.
- Liste inerken `CODECS` okunur. Yalnızca eksik biçimler varsa boş videoya ilk bakış yeter. Listede biçim yazmıyorsa video 10 bakış (yaklaşık 3,5 sn) boş kalmalı.
- Video sayfanın ana işiyse (en az 640 px ve genişliğin %45'i) site geçer, değilse çubuk sorar. Neden: geçişte site yeni çerezlerle açılır, X akışındaki tek video yüzünden oturum kapanmış gibi görünmemeli. Çerçevedeki videoda kullanıcının oraya tıklamış olması gerekir, yoksa reklamlar tetikler.
- `isTypeSupported` ve `canPlayType` cevapları iz sayılmaz: YouTube da H.264 sorup "yok" alır ve oynar.
- Yakalanamayan tür: hiçbir şey indirmeden vazgeçen oynatıcı (Dailymotion böyle, bu yüzden listede).
- Ölçüm (26 Aralık 2026, geliştirme derlemesi, sayfa açılışından geçişe): Kick 1,3-2,2 sn (listeden), hls.js örneği 2,9 sn, Habertürk canlı yayın 3,4 sn, NTV canlı yayın 7,9 sn. Bir bakış 2.500 öğeli sayfada 0,4 ms, 20.000 öğelide 6 ms.

**Bellek** (özel çalışma kümesi, geliştirme derlemesi): Instagram videosu açıkken WebView2 248 MB, CEF ve kabuk 56 MB. Normal sayfaya dönünce WebView2 0 MB, toplam 67 MB. Yayın derlemesinde (0.4.0): 300 MB ve 85 MB, dönünce 0 MB, toplam 47 MB.

**Deneme tuzakları**

- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` ikinci motora DevTools bağlar.
- `--test-window` sayfaya odak vermez; WebView2 odaksız sayfada tam ekranı `TypeError: not granted` ile reddeder. Gerçek odakla çalışıyor.
- Pencere bütün ekranların dışına taşınırsa kabuk yeniden çizilmez, görüntü eski kalır.
- Satır içi `onclick="open(adres)"` pencere açmaz, `document.open` çağırıp sayfayı siler; `window.open` yazılmalı.
