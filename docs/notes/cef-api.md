# CEF (cef-rs 158.1.1) notları

- Alt süreç girişi: `api_hash(sys::CEF_API_VERSION_LAST, 0)` → `args::Args::new()` → `--type` switch'i varsa `execute_process(Some(&main_args), Some(&mut app), null)` dönüş kodu ile çık. (`aero_engine::run_subprocess_if_needed`)
- `Settings { multi_threaded_message_loop: 1, no_sandbox: 1, root_cache_path, cache_path = root/Default }`. `initialize` döner, `on_context_initialized` gelince tarayıcı yaratılabilir (bir kanalla beklenir).
- Pencere bilgisi: `WindowInfo { runtime_style: ALLOY }.set_as_child(sys::HWND(parent), &Rect)`. `WindowInfo` `Send` değil, CEF UI iş parçacığında kurulur.
- `Browser`, `RefGuard` sayesinde `Send + Sync`; `HashMap<TabId, Browser>` bir `Mutex` içinde tutulabilir.
- Komutlar `post_task(ThreadId::UI, ...)` ile (`wrap_task!`), bkz. `ui_task.rs`.
- **Kapanış:** `DoClose` 1 döndürür (0 dönerse CEF üst pencereye WM_CLOSE yollar ve bütün tarayıcı kapanır). Bu durumda tarayıcının kendi HWND'sini `DestroyWindow` ile biz yok ediyoruz; ardından `OnBeforeClose` gelir.
- Sandbox: `cef/sandbox` özelliği var, ama Windows'ta cdylib + `bootstrap.exe` düzeni istiyor (`bundle-cef-app`). Görev 11'de.
- Derleme: `libcef_dll_wrapper` CMake + Ninja ile derleniyor (`tools/`, `scripts/env.ps1`). CEF ikili dosyaları `cef/158.0.7/` (609 MB, git dışı).
- Manifest (Windows 10 uyumluluğu) olmadan Chromium çalışmaz: `crates/aero-app/build.rs`.
- **Odak:** `OnSetFocus(NAVIGATION)` ilk yüklemede de gelir. Sekme klavyeye zaten sahipken reddedilirse Windows odağı sayfada görünür ama `OnGotFocus` gelmez ve sayfaya tıklanana kadar hiçbir tuş `OnPreKeyEvent`'e ulaşmaz.
- **Yükleme hatası sırası:** `OnLoadError` → `OnLoadEnd` (Chromium'un kendi hata sayfası için). `OnLoadStart` hata sayfasında gelmez; hatayı temizleyen odur.
- `background_color`, zemini olmayan sayfaların rengidir; beyaz kalmalı.
- Bellek önbelleğinden gelen dosyalar `OnBeforeResourceLoad`'a uğramaz; engelleme ayarı değişince `reload_ignore_cache` gerekir.
