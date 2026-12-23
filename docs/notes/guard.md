# Sahte ve zararlı site uyarısı

Kod: `aero-adblock/src/guard.rs`. Google Safe Browsing kullanılmıyor: anahtar ister ve adresin özetini Google'a yollar. Onun yerine açık listeler indirilir, arama bu bilgisayarda yapılır.

| Liste | İçerik (23 Aralık 2026) | Yenileme | Lisans |
| --- | --- | --- | --- |
| malware-filter `phishing-filter.txt` | 38.900 satır; 24.000'i tek bir sayfanın adresi | 12 saat | CC BY-SA 4.0 |
| malware-filter `urlhaus-filter-domains.txt` | 21.400 alan adı ve IP | 12 saat | CC0 / MIT |
| Phishing.Database `phishing-domains-ACTIVE` | 393.000 alan adı, 3,5 MB sıkıştırılmış | 24 saat | MIT |

- Listelerin kendisi pakete konmaz, kullanıcının bilgisayarına kaynağından iner.
- Dosyada her giriş 8 baytlık bir özet, sıralı duruyor (toplam 3,6 MB). Arama dosyanın içinde ikili arama: bellekte liste yok, sayfa başına birkaç yüz mikrosaniye.
- Büyük liste bazı ortak hizmetleri bütünüyle yazıyor (`sites.google.com`, `gravatar.com`, `mercadolibre.com.ar`, `pastebin.com` …). En çok ziyaret edilen 200.000 siteyle karşılaştırılıp çıkarıldı: `shared_hosts.txt`. Oradaki sitelerde yalnızca tam sayfa adresi sayılır.
- `on_before_browse` yönlendirmelerde de gelir. Ana çerçevede sayfa yerine uyarı çizilir, gömülü çerçeve sessizce açılmaz, `can_download` listedeki siteden dosya indirmez.
- İptal edilen gezinmede CEF arkadaki sayfanın başlığını yeniden yollar; uyarı varken gelen başlık arkadaki sayfanındır.
- "Yine de aç" o siteyi Aero kapanana kadar serbest bırakır.
- Deneme: `https://testsafebrowsing.appspot.com/s/phishing.html` ve `malware.html` listede olmadan da uyarı verir (Google'ın zararsız sayfaları).
- USOM'un zararlı bağlantı listesinin eski adresleri artık yalnızca bir web sayfası döndürüyor, bu yüzden kullanılamadı.
