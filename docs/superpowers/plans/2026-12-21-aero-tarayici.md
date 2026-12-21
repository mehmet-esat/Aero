# Aero Tarayıcı — Uygulama Planı

> **Ajanlar için:** GEREKLİ ALT BECERİ: superpowers:executing-plans (ya da superpowers:subagent-driven-development). Adımlar `- [ ]` kutularıyla izlenir. Kod, tanımlayıcılar ve commit mesajları İngilizce; kullanıcıya giden her metin Türkçe.

**Amaç:** Windows 11 için, arayüzü Rust ile yazılmış, Chromium motorlu, hızlı ve az bellek kullanan modern bir tarayıcı.

**Mimari:** Kabuk Rust'ta, arayüz `iced` (GPU ile çizim). Web sayfalarını CEF (Chromium Embedded Framework) çiziyor; her sekmenin CEF penceresi iced penceresinin içine alt pencere (child HWND) olarak yerleşiyor. CEF bir `Engine` arayüzünün arkasında duruyor, böylece kabuk motoru doğrudan tanımıyor ve ileride Servo'ya geçmek mümkün kalıyor. Bellek üç yoldan düşük tutulur: reklam engelleme, uyuyan sekmeler, süreç sınırları.

**Teknolojiler:** Rust 1.100 (stable, MSVC), `cef` crate'i (tauri-apps/cef-rs, CEF 151.x), `iced` (son kararlı sürüm), `adblock` (Brave'in adblock-rust'ı), `rusqlite` (`bundled`), `url`, `psl`, `windows` crate'i, `tokio` (yalnızca ağ işleri için).

**Çalışma adı:** Aero (crate'ler `aero-*`, exe `aero.exe`). İsim sonradan değişebilir.

**Kaynak:** Bu plan, 2026-12-21 sohbetindeki kararlara ve gelecek tasarım dosyasına (`docs/design/`) dayanıyor. Kararların özeti aşağıda.

## Karar özeti (spec)

- Motor Chromium (CEF). Gecko kullanılmıyor çünkü masaüstünde gömme desteği yok. Servo ileride değerlendirilebilir, ama şu an site uyumluluğu yetersiz.
- Kabuğun bütün kodu Rust. Arayüz web tabanlı değil, çünkü ayrı bir renderer süreci ek 30–50 MB demek.
- Bellek hedefi Görev Yöneticisi'ndeki "Bellek" değeri, yani bütün süreç ağacının özel çalışma kümesi toplamı:
  - 1 boş sekme ≤ 180 MB
  - "5 site senaryosu" (aşağıda) 2 dakika sonra ≤ 300 MB
- Hedef platform yalnızca Windows 11 x64.
- Yeni sekme, ayarlar ve uyuyan sekmeler iced ile çizilir. Bu sekmelerde CEF tarayıcısı yaratılmaz, yani renderer süreci açılmaz.

## Global kısıtlar

- Rust stable 1.100+, hedef `x86_64-pc-windows-msvc`. Nightly özelliği kullanılmayacak.
- CEF, `aero-engine` crate'i dışında hiçbir crate'te geçmeyecek. Diğer crate'ler yalnızca `aero-core` türlerini görür.
- Profil klasörü varsayılan olarak `%LOCALAPPDATA%\Aero\Profile`, `--profile <klasör>` bayrağıyla değiştirilebilir. **Claude uygulamasından başlatılan testlerde her zaman `--profile` verilecek**, çünkü Claude'un sanallaştırması `%LOCALAPPDATA%` yazılarını gizliyor (TahoeShell'de yaşandı).
- Bellek ölçüm birimi `PrivateWorkingSetSize`, süreç ağacının toplamı alınır (`aero.exe` ve bütün alt süreçleri).
- Varsayılan arama: `https://www.google.com/search?q={q}`, ayarlardan değiştirilebilir.
- "5 site senaryosu": `https://tr.wikipedia.org/wiki/Rust_(programlama_dili)`, `https://github.com/rust-lang/rust`, `https://news.ycombinator.com`, `https://doc.rust-lang.org/book/`, `https://www.bbc.com/news`. Hepsi açılır, aktif sekme sonuncusu olur, 2 dakika beklenir, sonra ölçülür.
- Her görevin sonunda `cargo test --workspace` ve `cargo clippy --workspace -- -D warnings` temiz geçmeli.

## Dikkat edilecek noktalar (testlerin kendiliğinden yakalamadığı riskler)

1. **DPI ve monitör değişimi:** Pencere %150 ölçekli monitöre taşınınca CEF alt penceresi araç çubuğunun altına tam oturmalı, boşluk ya da taşma olmamalı. Görev 4'te `logical_to_physical` testiyle sabitlenir, elle de denenir.
2. **Kapanışta yetim süreç kalması:** Sayfalar yüklenirken pencere kapatılırsa 5 saniye içinde hiçbir `aero.exe` alt süreci kalmamalı. Görev 1'deki `--smoke` kapanış denetimiyle sabitlenir.
3. **Giriş açılır pencereleri (OAuth):** "Google ile giriş yap" gibi `window.open` ile boyut verilerek açılan pencereler sekmeye dönüşmemeli, `window.opener` bağlantısı korunmalı, yoksa giriş tamamlanmaz. Görev 5'teki `classify_popup` testiyle sabitlenir.
4. **Uyutulan sekmede kayıp:** Ses ya da video çalan, sabitlenmiş ya da aktif sekme asla uyutulmaz. Uyanınca aynı adrese döner. Görev 8'deki politika testleriyle sabitlenir.
5. **Adres çubuğuna garip girdi:** Türkçe karakterli alan adı, birden çok satır yapıştırma, yalnızca boşluk, Windows dosya yolu girilebilir. Görev 3 testleriyle sabitlenir.

---

## Dosya yapısı

```
C:\Projects\Aero-Browser\
  Cargo.toml                    # workspace
  crates\
    aero-core\src\              # CEF'siz, saf mantık, tamamen test edilir
      lib.rs  ids.rs  engine.rs  omnibox.rs  tabs.rs  sleep.rs  geometry.rs
    aero-engine\src\            # Engine arayüzünün CEF uygulaması
      lib.rs  cef_app.rs  client.rs  handlers.rs  popup.rs  memory.rs
    aero-store\src\             # SQLite: geçmiş, yer imleri, oturum, ayarlar
      lib.rs  schema.sql
    aero-adblock\src\           # adblock-rust sarmalı ve liste güncelleme
      lib.rs  lists.rs
    aero-app\src\               # iced arayüzü, bin: aero.exe
      main.rs  app.rs  theme.rs  toolbar.rs  tabstrip.rs  newtab.rs
      settings.rs  downloads.rs  shortcuts.rs
  docs\design\                  # tasarım aracının çıktısı
  docs\superpowers\plans\       # bu plan
  scripts\measure.ps1           # bellek senaryosu ölçümü
```

---

## Görev 0: Ortam ve depo

**Dosyalar:** oluşturulacak `C:\Projects\Aero-Browser\` (git deposu), `Cargo.toml`, `.gitignore`, `rust-toolchain.toml`.

- [ ] **Adım 1:** Gerekenler kurulu mu kontrol et: `rustc --version` ≥ 1.100 (kurulu: 1.100.0), VS 2022 C++ Build Tools. Eksik olan CMake ve Ninja'yı kur: `winget install Kitware.CMake Ninja-build.Ninja`. Beklenen sonuç: `cmake --version` ve `ninja --version` çıktı veriyor.
- [ ] **Adım 2:** `git init`, workspace `Cargo.toml` (members `crates/*`, `resolver = "3"`), `.gitignore` (`target/`, `cef/`, `*.pdb`), `rust-toolchain.toml` (`channel = "stable"`).
- [ ] **Adım 3:** CEF ikili dosyalarını tek yerde tut: `cargo install export-cef-dir`, sonra `export-cef-dir --force C:\Projects\Aero-Browser\cef`. Ortam değişkeni `CEF_PATH=C:\Projects\Aero-Browser\cef`; PATH'e de eklenir. (Bunu `cef` crate'inin sürümü her değiştiğinde tekrarla.)
- [ ] **Adım 4:** Bu planı `docs/superpowers/plans/` içine kopyala. Commit: `chore: workspace skeleton`.

## Görev 1: CEF öncü denemesi (spike) ve `--smoke` modu

En riskli parça CEF'in iced içine gömülmesi. Bu görev, bunun çalıştığını arayüz yazılmadan önce kanıtlıyor.

**Dosyalar:** oluşturulacak `crates/aero-engine/src/{lib.rs,cef_app.rs,client.rs}`, `crates/aero-app/src/main.rs`.

**Ürettiği arayüz:** `aero_engine::run_subprocess_if_needed() -> Option<i32>` (CEF alt süreciyse çıkış kodunu döner, `main` hemen çıkar); `aero_engine::init(profile_dir: &Path) -> Result<CefRuntime>`; `CefRuntime::shutdown(self)`.

- [ ] **Adım 1:** cef-rs deposundaki Windows örneğini oku (`examples/`), şu üç şeyin API adlarını not et: alt süreç girişi (`execute_process`), `Settings` (`multi_threaded_message_loop`, `root_cache_path`, `no_sandbox`) ve alt pencere olarak tarayıcı yaratma (`WindowInfo` + parent HWND). Notları `docs/notes/cef-api.md` dosyasına yaz. Sonraki görevler bu dosyaya bakar.
- [ ] **Adım 2:** Tek exe yapısını kur: `main`'in ilk satırı `run_subprocess_if_needed()`. Renderer, GPU ve utility süreçleri aynı `aero.exe` ile açılır. Ayarlar: `multi_threaded_message_loop = true` (CEF kendi UI iş parçacığında döner, ana iş parçacığı iced'e kalır), `root_cache_path = <profile>\cef`, şimdilik `no_sandbox = true` (bkz. Görev 11).
- [ ] **Adım 3:** `aero.exe --smoke <url> --profile <dir>` modu: arayüzsüz, gizli bir üst pencere açar, URL'yi yükler, `OnLoadEnd` gelince `loaded <http_status> <ms>` yazar, CEF'i kapatır ve 0 koduyla çıkar. 15 saniyede yüklenmezse 1 koduyla çıkar.
- [ ] **Adım 4:** Doğrula: `cargo run -p aero-app -- --smoke https://example.com --profile %TEMP%\aero-smoke` çalıştır. Beklenen: `loaded 200 <ms>`, çıkış kodu 0. Ardından `Get-Process aero -ErrorAction SilentlyContinue` 5 saniye içinde boş dönmeli (risk 2).
- [ ] **Adım 5:** iced penceresi içinde çalıştığını gösteren deneme: en küçük iced uygulaması aç, pencerenin HWND'sini al (iced'in pencere tutamacı API'si; adını `cef-api.md`'ye yaz), CEF tarayıcısını bu HWND'ye alt pencere olarak 40 px aşağıdan başlat. Üst pencerede `WS_CLIPCHILDREN` kapalı olmalı (iced_wry'de aynı sorun çözülmüş). Beklenen: üstte 40 px iced alanı, altında example.com, pencere boyutlanınca sayfa da boyutlanıyor.
- [ ] **Adım 6:** Commit: `feat(engine): CEF bootstrap, single-exe subprocesses, --smoke mode`.

## Görev 2: Motor arayüzü (`aero-core::engine`)

**Dosyalar:** oluşturulacak `crates/aero-core/src/{ids.rs,engine.rs,geometry.rs}`; test `crates/aero-core/tests/geometry.rs`.

**Ürettiği arayüz** (bundan sonraki bütün görevler bunu kullanır):

```rust
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub struct TabId(pub u64);
#[derive(Clone, Copy, PartialEq, Debug)] pub struct PhysRect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
pub enum PopupKind { Tab { foreground: bool }, Window { w: i32, h: i32 } }
pub enum EngineEvent {
    AddressChanged { tab: TabId, url: String },
    TitleChanged { tab: TabId, title: String },
    LoadingState { tab: TabId, loading: bool, can_back: bool, can_forward: bool },
    FaviconUrl { tab: TabId, url: String },
    OpenRequested { opener: TabId, url: String, kind: PopupKind },
    AudioState { tab: TabId, playing: bool },
    LoadError { tab: TabId, url: String, code: i32, text: String },
    Fullscreen { tab: TabId, on: bool },
    Crashed { tab: TabId },
    Closed { tab: TabId },
}
pub trait Engine: Send + Sync {
    fn create_tab(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str);
    fn navigate(&self, tab: TabId, url: &str);
    fn go_back(&self, tab: TabId);  fn go_forward(&self, tab: TabId);
    fn reload(&self, tab: TabId);   fn stop(&self, tab: TabId);
    fn set_bounds(&self, tab: TabId, rect: PhysRect);
    fn set_visible(&self, tab: TabId, visible: bool);
    fn close_tab(&self, tab: TabId);
    fn find(&self, tab: TabId, text: &str, forward: bool); fn stop_find(&self, tab: TabId);
    fn set_zoom(&self, tab: TabId, level: f64);
}
pub fn logical_to_physical(x: f32, y: f32, w: f32, h: f32, scale: f64) -> PhysRect;
```

Olaylar, `std::sync::mpsc::Receiver<EngineEvent>` üzerinden kabuğa akar. `Engine::create`, `(impl Engine, Receiver<EngineEvent>)` döner.

- [ ] **Adım 1:** Testleri yaz: `logical_to_physical_rounds_at_150_percent` (`(0.0, 40.0, 800.5, 600.0, 1.5)` girdisi `PhysRect{x:0,y:60,w:1201,h:900}` vermeli: konumda aşağı yuvarla, boyutta yukarı yuvarla, böylece boşluk kalmaz), `logical_to_physical_identity_at_100_percent`.
- [ ] **Adım 2:** Testin başarısız olduğunu gör: `cargo test -p aero-core`.
- [ ] **Adım 3:** Türleri ve fonksiyonu yaz.
- [ ] **Adım 4:** `cargo test -p aero-core`, PASS bekleniyor.
- [ ] **Adım 5:** Commit: `feat(core): engine trait and geometry`.

## Görev 3: Adres çubuğu çözümleme (`omnibox`)

**Dosyalar:** oluşturulacak `crates/aero-core/src/omnibox.rs`; test `crates/aero-core/tests/omnibox.rs`.

**Ürettiği arayüz:** `pub enum Resolved { Url(String), Search(String) }`, `pub fn resolve(input: &str, search_template: &str) -> Option<Resolved>`. Bilinen üst alan adı denetimi `psl` crate'iyle yapılır.

- [ ] **Adım 1:** Testleri yaz (şablon `https://www.google.com/search?q={q}`):
  - `resolve("example.com")` → `Url("https://example.com/")`
  - `resolve("https://rust-lang.org/learn")` → `Url("https://rust-lang.org/learn")`
  - `resolve("localhost:5173")` → `Url("http://localhost:5173/")`
  - `resolve("192.168.1.1")` → `Url("http://192.168.1.1/")`
  - `resolve("rust ownership nedir")` → `Search("https://www.google.com/search?q=rust+ownership+nedir")`
  - `resolve("dosya.txt")` → `Search(..)` (`.txt` bir üst alan adı değil)
  - `resolve("türkçe.com")` → `Url(u)`, `u`'nun ana makinesi `xn--` ile başlıyor
  - `resolve("C:\\Users\\a\\x.html")` → `Url("file:///C:/Users/a/x.html")`
  - `resolve("about:blank")` ve `resolve("aero://settings")` olduğu gibi `Url`
  - `resolve("   ")` → `None`; `resolve("satır bir\nsatır iki")` → `Search(..q=satır+bir+satır+iki)`
  - `resolve("c++ ref")` → arama sorgusunda `c%2B%2B+ref`
- [ ] **Adım 2:** Testlerin başarısız olduğunu gör.
- [ ] **Adım 3:** `resolve` fonksiyonunu yaz. Sıra şöyle: satırları birleştir ve kırp → şema varsa (`http`, `https`, `file`, `about`, `aero`) olduğu gibi → sürücü harfli yol ise `file:` → boşluk yoksa ve (`localhost[:port]`, IPv4 ya da bilinen üst alan adı) ise URL → aksi halde arama.
- [ ] **Adım 4:** PASS. **Adım 5:** Commit: `feat(core): omnibox input resolution`.

## Görev 4: Ana pencere ve araç çubuğu (iced + CEF birlikte)

**Dosyalar:** oluşturulacak `crates/aero-app/src/{app.rs,theme.rs,toolbar.rs}`, `crates/aero-engine/src/handlers.rs`; değişecek `main.rs`.

**Kullandığı arayüzler:** Görev 2'deki `Engine` ve `EngineEvent`, Görev 3'teki `resolve`.
**Ürettiği arayüz:** `theme::Tokens` (renkler, yazı tipleri, köşe yarıçapları, boşluklar, `toolbar_height`, `tab_height`). Bütün arayüz değerleri buradan okunur, koda gömülü renk ya da piksel değeri olmaz. Tasarım geldiğinde yalnızca bu dosya ve bileşen düzenleri değişir.

- [ ] **Adım 1:** `aero-engine` içinde `Engine` arayüzünü CEF ile uygula. Komutlar CEF UI iş parçacığına `post_task(TID_UI)` ile gönderilir. `DisplayHandler` (adres, başlık, favicon, tam ekran), `LoadHandler` (yükleme durumu, hata) ve `LifeSpanHandler` (kapanma) olayları kanala yazar. `TabId` ile CEF tarayıcısı arasındaki eşleme bir `HashMap` içinde ve yalnızca UI iş parçacığında tutulur.
- [ ] **Adım 2:** iced uygulaması: tek sekme. Araç çubuğunda geri, ileri, yenile/durdur ve adres alanı var. Enter'a basınca `resolve` çağrılır, sonra `navigate`. Olaylar `iced::Subscription` ile kanaldan okunur. Pencere boyutu ya da ölçek değişince `set_bounds(logical_to_physical(...))` çağrılır.
- [ ] **Adım 3:** Yükleme hatasında (`LoadError`) sayfanın yerine iced ile çizilmiş Türkçe hata görünümü gelir ("Sayfa açılamadı", hata metni, Yeniden dene düğmesi).
- [ ] **Adım 4:** Elle doğrulama: `cargo run -p aero-app -- --profile %TEMP%\aero-dev`. Kontrol listesi: `example.com` yazıp Enter'a basınca açılıyor; bir bağlantıya tıklayınca adres çubuğu güncelleniyor; geri ve ileri çalışıyor; `olmayan-alan-adi-xyz.com` hata görünümünü gösteriyor; pencere %150 ölçekli monitöre taşınınca sayfa araç çubuğuna tam oturuyor (risk 1).
- [ ] **Adım 5:** Commit: `feat(app): main window, toolbar, CEF child view`.

## Görev 5: Sekmeler ve açılır pencereler

**Dosyalar:** oluşturulacak `crates/aero-core/src/tabs.rs`, `crates/aero-engine/src/popup.rs`, `crates/aero-app/src/{tabstrip.rs,newtab.rs,shortcuts.rs}`; testler `crates/aero-core/tests/tabs.rs`, `crates/aero-engine/tests/popup.rs`.

**Ürettiği arayüz:**
```rust
pub enum TabState { NewTab, Live, Sleeping }
pub struct Tab { pub id: TabId, pub url: String, pub title: String, pub pinned: bool, pub state: TabState }
impl Tabs {
    pub fn open(&mut self, url: Option<String>, foreground: bool) -> TabId; // aktif sekmenin hemen sağına
    pub fn close(&mut self, id: TabId) -> Option<TabId>;   // yeni aktif sekme
    pub fn activate(&mut self, id: TabId);
    pub fn reopen_closed(&mut self) -> Option<TabId>;      // Ctrl+Shift+T
    pub fn move_to(&mut self, id: TabId, index: usize);
    pub fn set_pinned(&mut self, id: TabId, pinned: bool); // sabitliler hep solda
    pub fn active(&self) -> Option<&Tab>; pub fn iter(&self) -> impl Iterator<Item=&Tab>;
}
pub enum Disposition { CurrentTab, NewForegroundTab, NewBackgroundTab, NewPopup, NewWindow }
pub fn classify_popup(user_gesture: bool, disposition: Disposition, has_size_features: bool) -> PopupKind;
```
(`Disposition`, `aero-core` içinde tanımlanır; CEF'in `WindowOpenDisposition` değerinden dönüşüm `aero-engine/popup.rs` içinde yapılır, test de orada.)

- [ ] **Adım 1:** `tabs` testlerini yaz:
  - `open_inserts_right_of_active`
  - `close_active_picks_right_then_left`
  - `close_last_tab_returns_none`
  - `reopen_closed_restores_url_and_index` (en fazla 25 kapatılan sekme saklanır)
  - `pinned_tabs_stay_left_on_move`
  - `open_background_keeps_active`
- [ ] **Adım 2:** `classify_popup` testlerini yaz: `target=_blank` tıklaması → `Tab{foreground:true}`; orta tık ya da Ctrl+tık → `Tab{foreground:false}`; boyut özellikli `window.open` → `Window{w,h}` (risk 3); kullanıcı hareketi olmayan açılır pencere → `Tab{foreground:false}`.
- [ ] **Adım 3:** Başarısız gör, yaz, PASS gör.
- [ ] **Adım 4:** Arayüzü bağla. Sekme şeridi var. Yeni sekme (`TabState::NewTab`) iced ile çizilir, CEF tarayıcısı ilk gezinmede yaratılır. Yalnızca aktif sekmenin CEF penceresi görünür (`set_visible`). `OnBeforePopup`, `classify_popup` sonucuna göre davranır: `Window` için CEF'in kendi açılır penceresine izin verilir, böylece `window.opener` korunur. `Tab` için açılış iptal edilir ve `OpenRequested` gönderilir.
- [ ] **Adım 5:** Kısayollar (`shortcuts.rs`): Ctrl+T, Ctrl+W, Ctrl+Shift+T, Ctrl+Tab ve Ctrl+Shift+Tab, Ctrl+1…9, Ctrl+L, F5 ve Ctrl+R, Alt+← ve Alt+→, Esc (durdur). CEF odaktayken basılan tuşlar `KeyboardHandler::OnPreKeyEvent` ile yakalanıp kabuğa iletilir.
- [ ] **Adım 6:** Elle doğrulama: 5 sekme aç, kapat, geri aç, sürükleyerek sırala. GitHub'da "Sign in with Google" açılır penceresi ayrı pencere olarak açılıyor ve giriş tamamlanıyor (gerekirse kullanıcı kendi girer).
- [ ] **Adım 7:** Commit: `feat: tabs, popups, keyboard shortcuts`.

## Görev 6: Veri katmanı (`aero-store`)

**Dosyalar:** oluşturulacak `crates/aero-store/src/{lib.rs,schema.sql}`; test `crates/aero-store/tests/store.rs`.

**Ürettiği arayüz:**
```rust
impl Store {
    pub fn open(path: &Path) -> Result<Store>;  pub fn open_in_memory() -> Result<Store>;
    pub fn add_visit(&self, url: &str, title: &str, at_unix: i64) -> Result<()>;
    pub fn suggest(&self, prefix: &str, limit: usize) -> Result<Vec<HistoryEntry>>; // ziyaret sayısına göre sıralı
    pub fn add_bookmark(&self, url: &str, title: &str) -> Result<i64>;
    pub fn remove_bookmark(&self, id: i64) -> Result<()>;  pub fn bookmarks(&self) -> Result<Vec<Bookmark>>;
    pub fn save_session(&self, tabs: &[SessionTab]) -> Result<()>;  pub fn load_session(&self) -> Result<Vec<SessionTab>>;
    pub fn get_setting(&self, key: &str) -> Result<Option<String>>;  pub fn set_setting(&self, key: &str, v: &str) -> Result<()>;
    pub fn clear_history(&self) -> Result<()>;
}
pub struct SessionTab { pub url: String, pub title: String, pub pinned: bool, pub active: bool }
```

- [ ] **Adım 1:** Testleri yaz:
  - `suggest_matches_url_and_title_prefix_ranked_by_visits`
  - `suggest_ignores_case_and_turkish_i` (`"İstanbul"` başlığı `"ist"` önekiyle bulunur)
  - `session_roundtrip_preserves_order_and_flags`
  - `schema_migrates_from_empty_file` (`PRAGMA user_version` = 1)
  - `clear_history_keeps_bookmarks`
- [ ] **Adım 2:** Başarısız gör, yaz (`rusqlite` `bundled`, WAL kipi), PASS gör.
- [ ] **Adım 3:** Bağla: ziyaretler `AddressChanged` ve `TitleChanged` olaylarıyla kaydedilir. Adres çubuğunda yazdıkça açılır öneri listesi (`suggest`, en fazla 6 öneri) çıkar. Oturum her sekme değişiminde 2 saniye gecikmeyle (debounce) kaydedilir, açılışta geri yüklenir. Geri yüklenen sekmeler `Sleeping` durumunda başlar, yalnızca aktif olan yüklenir.
- [ ] **Adım 4:** Commit: `feat(store): history, bookmarks, session restore`.

## Görev 7: Reklam ve izleyici engelleme (`aero-adblock`)

**Dosyalar:** oluşturulacak `crates/aero-adblock/src/{lib.rs,lists.rs}`, `crates/aero-adblock/tests/fixtures/mini.txt`; test `crates/aero-adblock/tests/blocker.rs`.

**Ürettiği arayüz:**
```rust
pub enum ResourceKind { Document, Script, Image, Stylesheet, Xhr, Media, Font, Other }
impl Blocker {
    pub fn from_lists(lists: &[String]) -> Blocker;
    pub fn should_block(&self, url: &str, source_url: &str, kind: ResourceKind) -> bool;
    pub fn cosmetic_css(&self, page_url: &str) -> String;
    pub fn serialize(&self) -> Vec<u8>;  pub fn deserialize(bytes: &[u8]) -> Option<Blocker>;
}
pub async fn refresh_lists(dir: &Path, max_age: Duration) -> Result<Vec<String>>; // ETag ile, 7 gün
```

- [ ] **Adım 1:** Testleri yaz. Örnek liste `mini.txt` şunları içerir: `||ads.example.com^`, `@@||ads.example.com/ok.js`, `news.test##.ad-banner`.
  - `blocks_listed_domain_script` (`https://ads.example.com/a.js` adresi `https://news.test/` sayfasından istendiğinde, Script, engellenir)
  - `allows_exception_rule` (`.../ok.js` engellenmez)
  - `allows_unlisted` (`https://example.com/` engellenmez)
  - `cosmetic_css_contains_selector` (`.ad-banner`)
  - `serialize_roundtrip_same_decisions`
- [ ] **Adım 2:** Başarısız gör, yaz, PASS gör.
- [ ] **Adım 3:** Listeler: EasyList (`https://easylist.to/easylist/easylist.txt`) ve EasyPrivacy (`https://easylist.to/easylist/easyprivacy.txt`) `<profile>\adblock\` klasörüne iner. Derlenmiş motor `engine.bin` olarak saklanır, açılışta oradan okunur (hedef < 100 ms). Güncelleme arka planda, en fazla 7 günde bir yapılır.
- [ ] **Adım 4:** CEF'e bağla: `RequestHandler::GetResourceRequestHandler` → `OnBeforeResourceLoad` içinde `should_block` true dönerse `RV_CANCEL`. Kozmetik CSS `OnLoadStart` (ana çerçeve) sırasında `<style>` olarak eklenir. Site bazında kapatma `aero-store` ayarlarında tutulur (`adblock.disabled.<host>`). Araç çubuğunda engellenen istek sayacı gösterilir.
- [ ] **Adım 5:** Doğrulama: `--smoke https://www.bbc.com/news` engelleme açıkken ve kapalıyken iki kez çalıştırılır, `scripts/measure.ps1` ile bellek farkı not edilir.
- [ ] **Adım 6:** Commit: `feat(adblock): network and cosmetic filtering`.

## Görev 8: Bellek yönetimi (uyuyan sekmeler ve ölçüm)

**Dosyalar:** oluşturulacak `crates/aero-core/src/sleep.rs`, `crates/aero-engine/src/memory.rs`, `scripts/measure.ps1`; testler `crates/aero-core/tests/sleep.rs`, `crates/aero-engine/tests/memory.rs`.

**Ürettiği arayüz:**
```rust
pub struct TabActivity { pub id: TabId, pub last_active: Instant, pub is_active: bool,
                         pub pinned: bool, pub playing_audio: bool, pub sleeping: bool }
pub struct SleepPolicy { pub idle_after: Duration /* 10 dk */, pub budget_bytes: u64 /* 300 MiB */ }
pub fn tabs_to_sleep(tabs: &[TabActivity], now: Instant, total_bytes: u64, p: &SleepPolicy) -> Vec<TabId>;
pub fn process_tree_private_bytes(root_pid: u32) -> u64; // aero-engine::memory
```

Kurallar: aktif, sabitlenmiş, ses çalan ya da zaten uyuyan sekme asla seçilmez. `idle_after` süresini aşan bütün sekmeler seçilir. Toplam bellek bütçeyi aşıyorsa, bunlara ek olarak en uzun süredir kullanılmayan **bir** sekme daha seçilir (her 30 saniyelik turda bir tane).

- [ ] **Adım 1:** Politika testlerini yaz:
  - `never_sleeps_active_pinned_audio`
  - `sleeps_all_idle_beyond_threshold`
  - `over_budget_adds_one_lru`
  - `under_budget_and_fresh_returns_empty`
  - `already_sleeping_ignored`
- [ ] **Adım 2:** Ölçüm testini yaz: `tree_includes_child_process`. Bir `ping -n 3 127.0.0.1` alt süreci başlatılır, kendi sürecimizin toplamı alt süreç eklenince artmalı.
- [ ] **Adım 3:** Başarısız gör, yaz (Toolhelp32 ile süreç ağacı, `K32GetProcessMemoryInfo` ve `PROCESS_MEMORY_COUNTERS_EX2.PrivateWorkingSetSize`), PASS gör.
- [ ] **Adım 4:** Uyutma işlemini bağla. Uyutulan sekmenin CEF tarayıcısı kapatılır (`close_tab`), `Tab`'da adres, başlık ve favicon kalır, iced'de soluk bir yer tutucu görünür. Sekmeye tıklanınca aynı adresle yeniden yaratılır. Ses durumu `AudioState` olayından gelir. CEF bunu bildirmiyorsa sekme uyutulmadan önce JS ile `video, audio` öğelerinin `paused` durumu sorulur. Ayarlar: uyutma süresi (5/10/30 dk/kapalı) ve bellek bütçesi.
- [ ] **Adım 5:** CEF bayraklarını tek tek dene, her birinin bellek etkisini `measure.ps1` ile ölç: `--renderer-process-limit=4`, `--process-per-site`. **Yalnızca belleği düşürüp hiçbir siteyi bozmayanları tut**, sonuçları `docs/notes/memory.md` dosyasına tablo olarak yaz.
- [ ] **Adım 6:** `main.rs`'e `--open-urls <url>...` bayrağını ekle (her URL'yi sırayla sekmede açar, sonuncusu aktif olur). `scripts/measure.ps1`: `aero.exe`'yi `--profile` ile başlatır, 5 site senaryosunu bu bayrakla açar, 120 saniye bekler, süreç ağacının özel çalışma kümesi toplamını MB olarak yazar ve kapatır. Beklenen: boş sekmede ≤ 180 MB, senaryoda ≤ 300 MB. Aşılırsa en büyük süreci ve nedenini `memory.md` dosyasına yaz, rakamı gizleme.
- [ ] **Adım 7:** Commit: `feat: tab sleeping, memory meter, measured CEF flags`.

## Görev 9: Günlük kullanım özellikleri

**Dosyalar:** oluşturulacak `crates/aero-app/src/{downloads.rs,settings.rs}`; değişecek `handlers.rs`, `toolbar.rs`.

- [ ] **Adım 1:** İndirmeler: `DownloadHandler` dosyaları kullanıcının İndirilenler klasörüne kaydeder (aynı ad varsa ` (1)` eklenir). İlerleme ve tamamlanma bir panelde görünür; "Klasörde göster" ve "İptal" düğmeleri var. Test: `unique_download_name` için `a.zip`, `a (1).zip`, `a (2).zip` dizisi (saf fonksiyon, `aero-core`).
- [ ] **Adım 2:** Sayfada bul (Ctrl+F) iced çubuğuyla yapılır (`find` / `stop_find`), eşleşme sayısı `FindHandler`'dan gelir. Yakınlaştırma Ctrl+artı, Ctrl+eksi ve Ctrl+0 ile yapılır, seviye site bazında ayarlarda saklanır.
- [ ] **Adım 3:** İzinler (kamera, mikrofon, konum, bildirim): `PermissionHandler` sorusu iced'de üstte bir şerit olarak çıkar (İzin ver / Engelle / Bu sefer). Karar site bazında saklanır, ayarlardan silinebilir.
- [ ] **Adım 4:** Tam ekran video: `Fullscreen` olayı gelince sekme şeridi ve araç çubuğu gizlenir, pencere tam ekran olur, Esc ile çıkılır.
- [ ] **Adım 5:** Ayarlar sayfası (`aero://settings`, iced ile): arama motoru, uyutma süresi, bellek bütçesi, reklam engelleme (genel ve site bazında), geçmişi temizle, izinler, açılışta oturumu geri yükle.
- [ ] **Adım 6:** Yer imleri: adres çubuğunda yıldız düğmesi (Ctrl+D), yeni sekme sayfasında yer imleri ızgarası.
- [ ] **Adım 7:** Elle doğrulama listesi: bir dosya indir, YouTube'da tam ekrana geç ve çık, `webcamtests.com` sitesinde kamera izni ver ve reddet, Ctrl+F ile bul, ayar değiştirip yeniden açınca ayarın kaldığını gör. Commit: `feat: downloads, find, zoom, permissions, settings, bookmarks`.

## Görev 10: Tasarımı uygulama

**Seçilen tasarım (2026-12-21):** `docs/design/Rota-v2.html` (Yörünge: koyu `#151517`, vurgu `#ffc299`, sekmeler üstte yatay). Ek olarak **ayarlardan "Sekme çubuğu: Üstte / Solda"** seçeneği var. "Solda" seçilince `docs/design/Rota-v3.html`'deki 62 px genişliğindeki dikey ikon şeridi kullanılır, ama renkler v2'den alınır. Ayar `tabs.layout = "top" | "left"` olarak `aero-store` ayarlarında tutulur ve yeniden başlatmadan uygulanır. Sol düzende CEF görünümü `x = 62 px` ofsetle yerleşir. Ad artık **Aero** (tasarımdaki "Rota" yazıları ve logo adı Aero olacak). Tasarım belli olduğu için Görev 4 ve 5 doğrudan bu tasarımla yapılır, bu görev kalan ekranları (ayarlar, indirmeler, izin şeridi) ve son karşılaştırmayı kapsar.

**Dosyalar:** `docs/design/` (gelen tasarım), değişecek `theme.rs`, `toolbar.rs`, `tabstrip.rs`, `newtab.rs`, `settings.rs`, `downloads.rs`.

- [ ] **Adım 1:** Tasarımı `docs/design/` içine koy. Her ekranı ve her durumu (normal, üzerine gelme, basılı, odak, devre dışı, yükleniyor, uyuyan sekme, hata) bir listeye çıkar: `docs/design/checklist.md`.
- [ ] **Adım 2:** Ölçüleri ve renkleri `theme::Tokens` içine aktar (açık ve koyu tema). Yazı tipi gömülecekse lisansını kontrol et. İkonlar SVG olarak `assets/icons/` içine konur.
- [ ] **Adım 3:** Bileşenleri tasarıma göre yeniden düzenle. Animasyonlar (sekme açılış ve kapanışı, yükleme çubuğu) en fazla 150 ms sürer, boştayken CPU %0 kalır.
- [ ] **Adım 4:** Doğrulama: her ekranın ekran görüntüsünü al, tasarımla yan yana koy, farkları `checklist.md` dosyasına işle. Fark kalmayınca kutuyu işaretle. Commit: `feat(ui): apply design`.

## Görev 11: Güvenlik, paketleme ve son ölçüm

**Dosyalar:** oluşturulacak `packaging/`, `docs/notes/release.md`.

- [ ] **Adım 1: Sandbox.** CEF'in Windows sandbox'ını aç (`cef_sandbox.lib` bağlantısı ve `no_sandbox = false`). cef-rs bunu destekliyor mu, `cef-api.md`'ye yaz. **Sandbox açılamazsa bu durum ayarlar sayfasında ve README'de açıkça yazılır, tarayıcı günlük kullanım için "hazır" denmez.** Sandbox, web'den gelen bir açığın bilgisayara geçmesini önleyen ana duvar.
- [ ] **Adım 2:** Sürüm derlemesi: `cargo build --release` (`lto = "thin"`, `codegen-units = 1`, `panic = "abort"`). CEF dosyaları exe'nin yanına kopyalanır: `libcef.dll`, `chrome_elf.dll`, `*.pak`, `icudtl.dat`, `v8_context_snapshot.bin` ve `locales/` (yalnızca `en-US` ve `tr`).
- [ ] **Adım 3:** Kurucu (NSIS, `cargo-packager`): Başlat menüsü kısayolu, "Varsayılan uygulamalar" listesine kayıt (`RegisteredApplications`, `StartMenuInternet`, `http`, `https`, `.html` ilişkileri). Varsayılan tarayıcı Windows ayarlarından kullanıcı tarafından seçilir, program bunu kendisi zorlayamaz.
- [ ] **Adım 4:** Güncelleme: `cef` crate'i her CEF sürümünde güncellenir (Chromium güvenlik yamaları için ayda bir). Adımlar `docs/notes/release.md` dosyasına yazılır: crate sürümünü artır, `export-cef-dir` çalıştır, smoke testleri ve ölçümü yap.
- [ ] **Adım 5:** Son ölçüm: `measure.ps1` (boş sekme, 5 site senaryosu, uyutmadan sonra) ve soğuk açılış süresi (`aero.exe` başladıktan ilk çizime kadar, hedef < 1 s). Sonuçlar `memory.md` dosyasına yazılır. Commit ve sürüm etiketi `v0.1.0`.

---

## Aşama hedefleri (goal cümleleri)

Her biri bağımsız olarak çalışan bir sürüm verir:

- **Aşama A, temel (Görev 0–4):** "Aero tek sekmede sayfa açıyor: adres çubuğu, geri, ileri ve yenile çalışıyor; `--smoke` geçiyor; kapanınca süreç kalmıyor; testler ve clippy temiz."
- **Aşama B, kullanılabilir tarayıcı (Görev 5–7):** "Sekmeler, kısayollar, açılır pencereler, geçmiş önerileri, oturum geri yükleme ve reklam engelleme çalışıyor; Google ile giriş tamamlanıyor."
- **Aşama C, hafif tarayıcı (Görev 8–9):** "Uyuyan sekmeler, bellek ölçümü, indirmeler, bul, izinler ve ayarlar çalışıyor; boş sekme ≤ 180 MB, 5 site senaryosu ≤ 300 MB ve ölçüm `memory.md`'de."
- **Aşama D, tasarım ve teslim (Görev 10–11):** "Arayüz tasarımla birebir; sandbox açık (ya da açılamadığı açıkça yazılı); kurucu çalışıyor; `v0.1.0` etiketli."

## Tasarım aracından beklenenler

Tasarımı yaptırırken şunları iste. Görev 10 bunları kullanır:

1. **Ekranlar:** ana pencere (sekme şeridi ve araç çubuğu), yeni sekme sayfası, adres çubuğu öneri listesi, ayarlar, indirmeler paneli, sayfada bul çubuğu, izin şeridi, hata sayfası, uyuyan sekme görünümü, tam ekran.
2. **Durumlar:** sekme için normal, üzerine gelme, aktif, sabitlenmiş, yükleniyor, ses çalıyor ve uyuyor; düğmeler için normal, üzerine gelme, basılı ve devre dışı.
3. **Değerler:** renk kodları (açık ve koyu tema), yazı tipi adı ve boyutları, köşe yarıçapları, boşluklar, araç çubuğu ve sekme yükseklikleri; hepsi piksel olarak.
4. **İkonlar:** SVG.
5. **Format:** Figma, HTML ya da yüksek çözünürlüklü PNG olabilir; değerler yazılı olursa daha iyi.
