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
| 2026-12-22 | release | Boş yeni sekme, uyutma ve bayraklarla son derleme (40. sn) | 70,9 MB |
| 2026-12-22 | release | **5 site senaryosu**, varsayılan ayarlar (10 dk / 300 MB), 125. sn | **215,0 MB** |
| 2026-12-22 | release | 5 site senaryosu, uyutma **kapalı**, bayraksız, 120. sn | 345,1 MB |
| 2026-12-22 | **v0.1.0** | Boş yeni sekme, sandbox açık, 40. sn | **67,2 MB** |
| 2026-12-22 | **v0.1.0** | **5 site senaryosu**, sandbox açık, varsayılan ayarlar, 130. sn | **226,1 MB** |
| 2026-12-23 | **v0.2.0** | Boş yeni sekme, sandbox açık, 40. sn | **76,8 MB** |
| 2026-12-23 | **v0.2.0** | **5 site senaryosu**, varsayılan ayarlar, 130. sn | **230,7 MB** |

## 2026-12-23: boşta 200-300, YouTube'da 700 MB şikâyeti

Hepsi release, reklam engelleyici açık. "Önce" = 0.1.1 ve aynı bayraklarla depodaki sürüm (ikisi aynı çıktı).

| Senaryo | Önce | Sonra | Ne yaptı |
|---|---|---|---|
| Aynı sekmede art arda 5 site | 501 MB | 297 MB | `BackForwardCache` kapatıldı: gezilen sayfalar "geri" tuşu için bellekte kalıyordu |
| YouTube, video oynuyor, 480p | 505 / 471 MB | 392 / 388 MB | V8 `--optimize-for-size` |
| YouTube, 4K 60 kare, 47. sn | 547 MB (tampon sınırsız) | 509 MB | video tamponu en çok 30 MB (Chromium'da 150); kare kaybı 0 / 2611 |
| Son sekme kapandıktan 6 / 21 sn sonra (öncesinde 389 MB'lık YouTube) | 181-435 MB | 23 / 51 MB | bekleyen süreçlerin belleği Windows'a geri verilir (`release_idle`) |

- "Önce" sütunundaki 4K ölçümünde `--optimize-for-size` zaten açıktı.
- `release_idle` (0.2.2'den beri `memory::keep_small`) belleği silmez: çalışma kümesinden çıkarır, Windows gerekirse sıkıştırır ya da diske yazar. "Ayrılan" (commit) değer aynı kalır. Yalnızca hiç sayfa yokken yapılır.
- Bedel: `--optimize-for-size` ile küçük bir JavaScript ölçümü %6 yavaşladı (30,8 → 32,6 ms geometrik ortalama). "Geri" sayfayı önbellekten yeniden yükler.
- Denendi, işe yaramadı: `--enable-low-end-device-mode` (üstüne kazanç yok), `Memory.simulatePressureNotification` (0 MB), elle çöp toplama (8 MB).

## 2026-12-23: gerçek kullanım koşulunda yeniden (0.2.1)

Önceki ölçümler küçük pencerede yapılmıştı ve kullanıcının gördüğünü göstermiyordu. Bunlar 2560×1440 pencerede, tek kopya:

| Senaryo | Çalışma kümesi | Ayrılan |
|---|---|---|
| YouTube 1080p oynuyor + GitHub sekmesi, 14. sn | 517 MB | 806 MB |
| Aynısı, 36. sn (geri verme az önce yapıldı) | 138 MB | 799 MB |
| Aynısı, 58. sn | 247 MB | 816 MB |
| Aynısı, 69. sn (video 3581 karede 0 düşürdü) | **251 MB** | 797 MB |

- Bunu yapan `aero_core::sleep::Release`: 0.2.1'de sayfa yüklendikten 20-30 sn sonra bütün süreçlere birden uygulanıyordu. 0.2.2'de süreç başınadır, aşağıya bak.
- **Ayrılan bellek düşmez.** Dokunulmayan sayfalar çalışma kümesinden çıkar; Windows onları boş yer oldukça RAM'de bekletir, yer gerekince sıkıştırır ya da diske yazar. Yani diğer programlara yer açılır ama Chromium'un istediği bellek azalmış olmaz.
- Denendi, işe yaramadı (tam boy pencere, YouTube, 50. sn; ayarsız 535 MB): SkiaGraphite kapalı 549, `--max-semi-space-size=2` 532, ağ servisi ana süreçte 536, çöp toplama 429 → 423, bellek baskısı bildirimi 423 → 421.

## 5 site senaryosu (hedef ≤ 300 MB)

`scripts/measure.ps1 -ProfileDir <klasör>`; varsayılan ayarlarla zaman içinde:

| 25. sn | 50. sn | 75. sn | 100. sn | 125. sn |
|---|---|---|---|---|
| 398,0 | 351,9 | 303,0 | 215,2 | 215,0 MB |

- Hedef uyutma sayesinde tutuyor. İlk 75 saniyede toplam 300 MB'nin üstünde: bir sekme en az 60 sn kullanılmadan uyutulmaz (`MIN_IDLE`; 29 Aralık 2026'dan beri 5 dakika, çünkü tek bir YouTube sayfası sınırı aşıyor ve sıraya açılan videolar izlenmeden uyuyordu) ve sınır aşılınca her 30 sn'de bir tek sekme uyutulur.
- Uyutma kapalıyken hedef **aşılıyor** (345 MB). En büyük süreçler sayfaların renderer'ları (80,6 ve 66,9 MB), sonra ana süreç (53 MB) ve GPU süreci (39,6 MB).

v0.1.0 (sandbox açık): 26. sn 425,6 · 52. sn 366,9 · 78. sn 315,8 · 104. sn 227,9 · 130. sn 226,1 MB.

v0.2.0: 26. sn 431,2 · 52. sn 387,2 · 78. sn 343,7 · 104. sn 315,7 · 130. sn 230,7 MB. Boş sekme ölçümü aynı anda, ayrı profille yapıldı; tek tur.

## Açılış süresi (hedef < 1 sn)

`scripts/startup.ps1 -ProfileDir <klasör>`, v0.1.0, boş yeni sekme, çizilmiş pencereye kadar: 308, 246, 264, 274, 264 ms. Dosyalar Windows'un önbelleğindeyken ölçüldü; bilgisayar yeniden başlatıldıktan sonraki **ilk** açılış ölçülmedi, daha uzun sürer.

v0.2.0, bilgisayar kullanımdayken, 2. ekranda: 407, 313, 337, 487, 415 ms. Hedef tutuyor.

Boşta işlemci: ana süreç 10 sn'de 16 ms.

## CEF bayrakları

8 sekme (4'ü Vikipedi), uyutma kapalı, 45. sn, üç kopya yan yana, 3 tur:

| Bayrak | Tur 1 | Tur 2 | Tur 3 | Ortalama | Renderer |
|---|---|---|---|---|---|
| yok | 566,1 | 553,2 | 538,9 | 552,7 MB | 9 |
| `--renderer-process-limit=4` | 489,7 | 482,5 | 458,0 | 476,7 MB (−%14) | 5 |
| `--process-per-site` | 488,8 | 471,0 | 466,2 | 475,3 MB (−%14) | 6 |

**Tutulan:** `--renderer-process-limit=4`. İkisi aynı kazancı veriyor; `process-per-site` ise az sekmede bile aynı sitenin bütün sekmelerini tek sürece koyuyor, yani biri çökerse hepsi gider. Farklı siteler iki durumda da ayrı süreçte. 5 site senaryosunda her site zaten farklı olduğundan bayrağın etkisi küçük.

Notlar:
- Kabuk arayüzü iced'in **tiny-skia** (yazılım) çizicisiyle çalışıyor; wgpu yok. Bunun iki nedeni var: (1) wgpu'nun flip-model sunumu CEF alt pencerelerini örtüyordu, (2) kabuk için ayrı GPU cihazı açılmıyor.
- bbc.com ölçümü: iki kopya ayrı profillerle aynı anda yan yana açıldı, yaklaşık 25 sn sonra her kopyanın süreç ağacı ayrı toplandı. Farkın çoğu reklam çerçevelerinin açtığı ek süreçlerden geliyor; kapalıyken sonuç gösterilen reklama göre çok oynuyor.

## 0.2.1, 2560x1440, bir pencerede YouTube (oynuyor) ve GitHub

| Açılıştan sonra | Görev Yöneticisi değeri | Ayrılan (commit) |
| --- | --- | --- |
| 14 sn | 506 MB | 787 MB |
| 36 sn | 233 MB | 789 MB |
| 58 sn | 256 MB | 783 MB |

Ayrılan miktar düşmüyor: sayfanın yüklerken kullandığı, sonra dokunmadığı bellek Windows'a geri veriliyor, Chromium'un kendi ayırdığı küçülmüyor.

## 0.2.2: "bazen 400-500'e fırlıyor"

Neden: sayfa açılırken kod çalışır, resimler çözülür, video tamponu dolar; altı eklentinin her biri de kendi sürecini açar (toplam 150 MB). Bunlar 0.2.1'de sayfa açıldıktan 20-30 sn sonrasına kadar geri verilmiyordu.

YouTube 1080p + kullanıcının altı eklentisi, 2560 piksel genişlik, tek pencere (çalışma kümesi / ayrılan, MB):

| Açılıştan sonra | 0.2.1 kuralı | 0.2.2 |
| --- | --- | --- |
| 9 sn | 599 / 1364 | 507 / 1100 |
| 16 sn | 607 / 1109 | 90 / 968 |
| 28-33 sn | 618 / 929 | 291 / 911 |
| 37-44 sn | 233 / 856 | 268 / 840 (ara derleme) |

- **Geri verme artık süreç başına** (`aero_core::sleep::Release`, 5 sn'de bir `aero_engine::memory::keep_small`). Son 5 sn'de işlemciyi %3'ten az kullanan süreç ilk 5 sn'den sonra, çalışan süreç 10 sn'den sonra; ikisi de sonra en az 20 sn arayla ve 10 / 60 MB büyüdükçe. Video 2142 karede 0 düşürdü.
- Kararlı durumdaki değer aynı kaldı (270-290 MB). Değişen, tepenin süresi: yaklaşık 30 sn yerine 10-15 sn. Sürekli kaydırıp video değiştirirken toplam yine 300-560 MB arasında gezer.
- **`SkiaGraphite` kapalı:** ayrılan bellek yaklaşık 300 MB az (1071 ve 1133 → 776 ve 705; uzun kullanımda 1460-1500 → 1215). Çalışma kümesi aynı. Kaydırmada kareler arası orta süre iki durumda 5,6 ms, p99 50-61 ve 67-78 ms, düşen kare 0 ve 10'a karşı 1 ve 3. 0.2.1'de yalnızca çalışma kümesine bakıldığı için "işe yaramadı" denmişti.
- **Geri tuşu:** çıkılan son sayfa 2 dakika saklanır (`BackForwardCacheSize`, `BackForwardCacheTimeToLiveControl`). Yerel sayfada geri dönüş 74 → 19 ms. Bedeli saklanan sayfanın ayrılan belleği; çalışma kümesi 5 sn sonra birkaç MB. Ömrün gerçekten dolduğu 8 sn'lik denemeyle görüldü.
- `--optimize-for-size` yeniden ölçüldü: 25 sn'de fark yok, uzun kullanımda sayfanın süreci 336 / 343 yerine 361 / 359 MB. Bırakıldı.
- Etkisi olmadı: `--force-gpu-mem-available-mb=160` ve `256`, `--num-raster-threads=2`, `--disable-spare-renderer` olmadan gezinme (101 → 92 ms, ölçüm oynaması içinde; CEF bir süreci zaten hazır tutuyor).
- Açılış, boş yeni sekme, orta değer: 0.2.1 517 ms, 0.2.2 477 ms (aynı profil, arka arkaya).

0.2.2'nin öbür ölçümleri (çalışma kümesi; tek tur):

| Senaryo | 0.2.0 | 0.2.2 |
| --- | --- | --- |
| Boş yeni sekme | 76,8 MB (40. sn) | 32 MB (21. sn; 5. sn'de 82) |
| 5 site senaryosu, 30 / 60 / 90 / 120. sn | 431 / 387 / 344 / 316 (26 / 52 / 78 / 104. sn) | 59 / 36 / 78 / 67 MB |

- Bu senaryoda sayfalara kimse dokunmaz, yani en iyi durumdur: duran sayfaların belleği geri verilmiştir, dokununca bir kısmı döner.
- Yan etkisi: toplam artık 300 MB bütçesini az aşar, bu yüzden sekmeler bütçeden değil çoğunlukla 10 dakikalık süreden uyur. O zamana kadar ayrılan bellekleri durur.

## 0.2.3: hareketler ve kurulum sayfası belleği artırdı mı?

YouTube 1080p + altı eklenti, 0.2.2 ile aynı düzen, tek tur (çalışma kümesi / ayrılan, MB): 9 sn 607 / 988, 16 sn 81 / 990, 33 sn 274 / 898, 40 sn 246 / 856. Kararlı değer 0.2.2 ile aynı (291). Tepe bu turda 100 MB yüksek; sayfanın o anda ne yaptığına bağlı oynadığı için tek turdan sonuç çıkmaz.

Dikkat: altı eklentiden biri ilk açılışta kendi giriş sekmesini öne açıyor. Kapatılmadan ölçülürse video arka planda kalır ve değerler karşılaştırılamaz.

## 0.3.0: sekme başına bellek

Menüdeki "Bellek" satırı bir panel açar (`Panel::Memory`). Panel açıkken 2 sn'de bir ölçülür, kapalıyken hiç.

- Hangi sürecin hangi sekmeye ait olduğunu sayfanın kendisi söyler: `page_use.rs` her çerçeveye sorar, yanıtla birlikte süreç numarası gelir. CEF'te bunun için hazır bir çağrı yok.
- Bir süreci birden çok sekme kullanıyorsa bellek aralarında bölünür (`memory::split`), yoksa toplam gerçek toplamı aşardı. Eklenti süreçleri komut satırındaki `--extension-process` ile ayrılır. Kalan (kabuk, GPU, ağ) "Aero'nun kendisi" satırındadır. Satırların toplamı üstteki toplamı verir.
- "Uyut" kullanıcının açık isteğidir, bu yüzden bekleme süresine bakılmaz. Görüşme, indirme, yazılmış metin ya da ses varsa sekme yine uyumaz ve nedeni satırında yazar (`Busy`).

0.3.0'ın YouTube ölçümü (1080p, altı eklenti, ikinci ekranda, tek tur; çalışma kümesi / ayrılan, MB): 33 sn 206 / 1070, 48 sn 272 / 1049. Video sekmesi elle öne alındı (yukarıdaki uyarıya bkz.). Yeni özellikler kararlı değeri artırmadı.
