# Android sürümü

`android/` klasörü ayrı bir uygulamadır: Kotlin ve Jetpack Compose ile yazılır, Windows sürümüyle kod paylaşmaz. Ana sayfa, fotoğraflar, renkler ve sahte site listeleri ortaktır.

## Motor: neden GeckoView

Eklenti desteği şarttı. Android'in kendi WebView'i eklenti çalıştıramaz, Chromium'u eklentiyle derlemek de bu projenin boyunu aşar. GeckoView, Firefox'un motorudur; Firefox eklentilerini (addons.mozilla.org) olduğu gibi çalıştırır. Bedeli: APK yaklaşık 100 MB, Chrome mağazasındaki eklentiler kurulamaz ve **motorun güvenlik düzeltmeleri yalnızca yeni bir Aero sürümüyle gelir**.

## Motoru yükseltme

Firefox dört haftada bir yeni sürüm çıkarır. `android/app/build.gradle.kts` içindeki `gecko` satırını [maven.mozilla.org](https://maven.mozilla.org/maven2/org/mozilla/geckoview/geckoview/maven-metadata.xml) üzerindeki son sürümle değiştir, `release`'i artır, aşağıdaki denemeleri yap, yayınla.

## Derleme

Android Studio yeter: JDK'sı (`jbr`) ve SDK'sı kullanılır, eksik SDK parçasını Gradle indirir.

```powershell
$env:JAVA_HOME = "$env:ProgramFiles\Android\Android Studio\jbr"
cd android
.\gradlew.bat :app:assembleDebug           # denemek için, adı "io.github.mehmet_esat.aero.dev"
.\gradlew.bat :app:testDebugUnitTest
.\gradlew.bat :app:assembleRelease         # imzalı, app\build\outputs\apk\release
```

## İmza anahtarı

`android/keystore.properties` (repoda yok) anahtarın yerini ve parolasını söyler:

```
file=C:/…/aero-android.jks
password=…
```

Anahtar repo dışında durur. **Anahtar ya da parola kaybolursa kurulu Aero'lara bir daha güncelleme gönderilemez**; herkesin kaldırıp yeniden kurması, yani yer imlerini kaybetmesi gerekir. İkisinin yedeği başka bir yerde de durmalı.

## Yayınlama

```powershell
.\scripts\publish-android.ps1 -Notes docs\releases\android-<sürüm>.md
```

Betik APK'ların anahtarını denetler, 45 MB'lık parçalara böler ve `Aero-Releases` reposunda `upload/android-v<sürüm>` dalına atar. Oradaki `publish-android.yml` parçaları birleştirir, özetleri karşılaştırır, `android-v<sürüm>` sürümünü açar ve `android.json`'u günceller. Kurulu kopyalar günde iki kez `android.json`'a bakar.

Android sürümü hiçbir zaman "latest" işaretlenmez: Windows'taki Aero güncellemesini `releases/latest` adresinde arar.

## Bilmek gerekenler

- Motor dosyaları yoluyla açar, Android ise başka uygulamanın dosya yolunu vermez. Sayfaya yüklenen dosya bu yüzden önce `cache/uploads`'a kopyalanır (`Prompts.kt`), açılışta silinir.
- `aero-page`, uygulamanın içindeki küçük bir eklentidir; motor sayfa simgelerini vermediği için onları bildirir.
- Aynı anda en çok 8 sekme uyanık kalır, gerisi kaydedilip kapatılır ve dokununca geri gelir.
- İzleyici engelleme Firefox'un standart düzeyindedir, sıkı düzeyde değil: sıkı düzey, dizi sitelerindeki gömülü oynatıcıları kesiyor ve çark sonsuza dek dönüyordu (0.1.0). Reklamı uBlock Origin keser.
- Motor, izin cevabını site başına sonsuza dek saklar. Sesli başlama izni bu yüzden her sayfada silinir (`Permissions.forgetSound`), reddederken de saklanmayan `VALUE_PROMPT` döner.
- Sanal telefonun (API 37, emülatör 37.2.13) ekranı bazı sayfalarda tümüyle donuyor: Dark Reader ile Vikipedi, bazı dizi siteleri. Dönüp duran iş parçacıkları (`GrallocUploadThread`) Aero'da değil sistem süreçlerinde. Denerken motoru yazılımla çizdirmek yardım ediyor: `/data/local/tmp/<paket>-geckoview-config.yaml` içine `prefs:` altında `gfx.webrender.software: true` yaz, `adb shell am set-debug-app --persistent <paket>` çalıştır. Gerçek telefonda görülmedi.
