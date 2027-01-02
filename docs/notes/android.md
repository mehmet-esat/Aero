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
- Sanal telefonda (API 37, emülatör 37.2.13) Dark Reader açıkken Vikipedi çizilince bütün ekran donuyor; dört denemede dördü, `-gpu swiftshader_indirect` ile de. Dönüp duran iş parçacıkları (`GrallocUploadThread`) Aero'da değil `system_server`, `systemui` ve ana ekran uygulamasında; eklentisiz aynı adımlar sorunsuz. Emülatör hatası gibi duruyor ama **gerçek telefonda denenmedi**.
