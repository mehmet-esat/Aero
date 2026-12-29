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

- `KNOWN` listesindeki 28 site ilk ziyarette doğrudan WebView2'de açılır. Kullanıcının çıkardığı site `compat.not` ayarına yazılır; YouTube baştan orada, çünkü hemen her videoyu VP9 ya da AV1 ile verir.
  - Bu gerekçe eksik (27 Aralık 2026): YouTube bazı videolarda VP9'u yalnızca 360p'ye kadar verir, üstü yalnızca H.264. Bakılan 10 ders videosunun 5'i böyleydi. `ll4EyL8GdtA`: CEF `medium` (360p), WebView2 `hd1080`. Video boş kalmadığı için `stuck.rs` bunu görmez.
- Öteki sitelerde iz aranır: HLS/DASH listesi, `video/mp4` yanıtı ya da `addSourceBuffer` reddi. İz yoksa sayfaya hiç bakılmaz.
- Liste inerken `CODECS` okunur. Yalnızca eksik biçimler varsa boş videoya ilk bakış yeter. Listede biçim yazmıyorsa video 22 bakış (yaklaşık 3,5 sn) boş kalmalı. Biçim yazmayan parça listesi `.ts` parçalardan oluşuyorsa beklenmez: MPEG-TS, CEF'in oynattığı biçimleri taşımaz. Türk kanallarının çoğu böyle.
- Video sayfanın ana işiyse (en az 640 px ve genişliğin %45'i) site geçer, değilse çubuk sorar. Neden: geçişte site yeni çerezlerle açılır, X akışındaki tek video yüzünden oturum kapanmış gibi görünmemeli. Çerçevedeki videoda kullanıcının oraya tıklamış olması gerekir, yoksa reklamlar tetikler.
- `isTypeSupported` ve `canPlayType` cevapları iz sayılmaz: YouTube da H.264 sorup "yok" alır ve oynar.
- Yakalanamayan tür: hiçbir şey indirmeden vazgeçen oynatıcı (Dailymotion böyle, bu yüzden listede).
- Listede olmayan sitede yeni sayfa ekranın 12.000 piksel yanında yüklenir, CEF'inki ekranda ve sessiz kalır (`Cover`, `engines.rs`). Belge hazır olduktan 0,7 sn sonra, en geç 5 sn'de yer değiştirirler. Gizlemek olmaz: gizli sayfa videosunu başlatmaz. Bu arada eski sayfada yapılan kaydırma ve yazı kaybolur.
- Haber siteleri (NTV, Habertürk) bilerek listede değil: bütün haber sayfaları ikinci motorda açılır, bellek boşa giderdi.
- Ölçüm (26 Aralık 2026, geliştirme derlemesi, adresten ilk görüntüye, birer ölçüm). İlk giriş, listede yok: hls.js örneği 3,7 sn, Habertürk 5,0-5,2, NTV 7,5. İkinci giriş: Habertürk 2,7, NTV 3,0. Listede: Star 4,5 (önce 9,1), TV8 4,8 (önce 7,9), Halk TV 5,0, Kick 6,2. Bir bakış 2.500 öğeli sayfada 0,4 ms, 20.000 öğelide 6 ms.

**Bellek** (özel çalışma kümesi, geliştirme derlemesi): Instagram videosu açıkken WebView2 248 MB, CEF ve kabuk 56 MB. Normal sayfaya dönünce WebView2 0 MB, toplam 67 MB. Yayın derlemesinde (0.4.0): 300 MB ve 85 MB, dönünce 0 MB, toplam 47 MB.

**Ana motor olarak** (0.5.0, 28 Aralık 2026)

- `engine.windows` ayarı (varsayılan açık, yeniden başlatınca geçerli). Açıkken `engine.own_sites` listesindekiler ve `chrome://` sayfaları dışında her şey WebView2'de; CEF yerinde duruyor, kullanıcı onaylamadan kaldırılmayacak.
- Kurallar (`rules.rs`): betik `NavigationStarting` içinde eklenirse çabuk açılan sayfaya yetişmez (example.org'da ilk açılışta hiç, YouTube'da hep yetişti). Bu yüzden `view::navigate` kayıt bitmeden yola çıkmaz. En çok 150 ms bekler (`PATIENCE`): WebView2 kaydın bittiğini ancak o an açık olan sayfa cevap verince söyler. 0.5.0 sınırsız bekliyordu, meşgul sayfadan başka adrese geçiş 7,4 sn sürdü (sınırla 0,2 sn), kilitlenmiş sayfadan hiç çıkılamıyordu. Geç kalan kural, denemede sayfaya yine yetişti (`tests/busy_page.rs`). Bağlantıya tıklanan geçişte yol hâlâ eski.
- Engellenen istek 403 alır: `fetch(no-cors)` başarılı görünür, denemede `<script>` kullan.
- Çeviri, okuma ve dil (`world.rs`): CDP ile ayrı dünya. `Runtime.addBinding`'e dünyanın adı verilirse `Runtime.enable` olmadan çalışmaz, numarası verilmeli.
- Eklenti açılır penceresi: betik kaydedilmeden sayfa istenirse betik hiç çalışmaz. Dark Reader arka planda `windowType: "normal"` sorar, WebView2'de her pencere "popup"; `background.js` bunu düzeltir. Servis betiği uyuyorsa düzeltilemez.
- Eklentinin açtığı sekme ve pencere `Target.targetCreated` ile yakalanıp Aero sekmesi olur, kendi penceresi kapatılır. 15 ms arayla bakan betik ekranda pencere görmedi.
- Eklenti ayarları CEF'ten bir kez kopyalanır (`bring_settings`), `chrome.storage.local` kaydıyla denendi.
- Parola: kaydetme sorusu geliyor. Yönetim sayfası yok (`edge://settings/passwords`, `edge://wallet/passwords` ve benzerleri açılmıyor), yalnızca hepsi silinebilir. CEF'tekiler taşınmaz.
- Çerez ve parola silme bir işaret dosyasıyla (`aero-wipe`, `aero-wipe-passwords`): açık sayfa yoksa sonraki ilk sayfadan önce yapılır.

**Eklentiler WebView2'de, ilk deneme** (27 Aralık 2026, Aero dışında küçük bir programla, `AddBrowserExtension`, 159.0.4402.78)

- FDM, uBlock Origin Lite, Dark Reader, SponsorBlock, YouTube Fresh Home ve Claude klasörden yüklendi; kimlikleri mağazadakiyle aynı, servis betikleri çalışıyor.
- Çalışan: `chrome.tabs.query`, `scripting`, `debugger`, uBlock'un engellemesi, Dark Reader'ın karartması, SponsorBlock'un düğmeleri, FDM'nin bilgisayardaki programla bağlantısı (`connectNative`).
- `chrome.tabs.group` çalışmaz ("Tabs can only be moved to and from normal windows"). Yan panelin yeri yok; Claude'un `sidepanel.html` sayfası sekme gibi açılınca giriş ekranı geldi, girişten sonrası denenmedi.
- Bellek, aynı 5 site, 45. saniye, eklentisiz, tek ölçüm: CEF 46 MB (ayrılan 527), WebView2 67 MB (ayrılan 692).

**Deneme tuzakları**

- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` ikinci motora DevTools bağlar.
- `--test-window` sayfaya odak vermez; WebView2 odaksız sayfada tam ekranı `TypeError: not granted` ile reddeder. Gerçek odakla çalışıyor.
- Pencere bütün ekranların dışına taşınırsa kabuk yeniden çizilmez, görüntü eski kalır.
- Satır içi `onclick="open(adres)"` pencere açmaz, `document.open` çağırıp sayfayı siler; `window.open` yazılmalı.
