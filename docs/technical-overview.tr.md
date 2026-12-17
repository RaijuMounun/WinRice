# WinRice: teknik genel bakış

Durum: 18 Aralık 2026. Neler yapıldı, neler kaldı. Ayrıntılar bağlantı verilen belgelerde; bu sayfa bir harita. İngilizce sürümü: [technical-overview.md](technical-overview.md). İkisi birlikte güncel tutulur.

## WinRice nedir

WinRice, Windows'u özelleştirme ("ricing") araçlarını, ilk olarak YASB'ı, git deposu olarak paylaşılan tema paketlerinden kurar ve temalar. Temel söz şu: bir temayı uygulamak, değiştirmek ya da kaldırmak kurulumunu asla bozmaz ve geride iz bırakmaz. Her değişiklik geri alınabilir, "WinRice'tan önce" haline kadar.

Konumlandırma: "Windows'u senin yap, güvenle". WinRice davranış olarak bir Windows uygulaması gibidir (diyaloglar, izinler, kaldırma), ama kendi görünümü vardır. Vurgu rengi etkin temayı takip eder.

## Bir sayfada nasıl çalışır

1. **Tema paketi**, bir manifest ve bir ya da daha fazla parçanın dosyalarını (bar ayarı, stiller, duvar kâğıdı, fontlar) içeren bir git deposudur. Biçimi spec 001 tanımlar.
2. **Doğrulayıcı** paketi okur ve neyin kurulabileceğine karar verir. YASB ayarları komut çalıştırabilir. Bu yüzden komut çalıştıran widget'lar, kullanıcı yerel bir diyalogda açıkça onay vermedikçe çıkarılır. WinRice paketin ham dosyalarını asla kurmaz; YAML ve CSS'in kendi temiz kopyasını yazar. Bu, bir komutu denetleyiciden saklamaya yönelik hileleri engeller.
3. **Plan** hesaplanır: adımların tam listesi (şu dosyayı yaz, şu kayıt defteri değerini ayarla, şu klasörü oluştur). Kullanıcı bunu bir şey olmadan önce görür. Uygulama isteği planın hash'ini taşımak zorundadır; böylece çalışan şey tam olarak gösterilen şeydir.
4. **İşlem (transaction)** planı çalıştırır:
   - Her adım önce hedefin hâlâ planın beklediği gibi olup olmadığını kontrol eder. Değilse bu bir çakışmadır.
   - Sonra işi yapar, sonucu geri okur ve doğrular.
   - İlk adımdan önce yazılan bir günlük, WinRice'ın bir çökme ya da elektrik kesintisinden sonra işi bitirmesini veya geri almasını sağlar.
5. **Nesiller**, WinRice'ın yönettiği her şeyin sıra numaralı tam anlık görüntüleridir. Geri almak "sistemi N numaralı nesille eşleştir" demektir ve bu da yeni bir nesil olur; geçmiş yalnızca büyür. Nesil 0 "WinRice'tan önce"dir.
6. **Depo**, WinRice'ın yazdığı ya da yerine koyduğu her dosya sürümünü SHA-256 hash'iyle adlandırarak bir kez saklar. Bu sayede her geri dönüş noktası internetsiz yeniden kurulabilir.
7. **Sapma (drift).** Kullanıcı yönetilen bir dosyayı elle değiştirirse WinRice bunu fark eder, o sürümü "elle değişiklik" noktası olarak kaydeder ve asla sessizce üzerine yazmaz.

## Yapılanlar

### Ön üretim: koddan önce yazılan tasarım

- **Vizyon ve kapsam** (`docs/vision.md`):
  - v1, YASB'ı, duvar kâğıdını ve fontları kapsar.
  - Sonraya bırakılan fikirler not edildi: kısayollar için oyun modu, bir MCP sunucusu, daha fazla araç.
- **Spec 001, tema paketi biçimi.**
  - Manifest, parçalar ve varyantlar.
  - Altı doğrulama katmanı.
  - Komut kuralları: hangi YASB anahtarlarının program çalıştırabildiği ve onlara ne olduğu.
  - Kalıntı sözleşmesi: her işlemin geride neyi bırakabileceği ve neyi temizlemek zorunda olduğu.
- **Spec 002, kullanıcı akışları.** Her ekran akışı, F1'den F12'ye: keşfet, kurulum planı ve onay, uygulama, geri al, geçmiş, ayarlar, güncelleme akışı, kaldırma ve "onarım gerekiyor". Görsel yön de bu spec'te.
- **Spec 003, motor ve durum biçimi.**
  - Kaynaklar, adım türleri, SQLite tabloları, uygulama, kurtarma, sapma, saklama süresi ve geliştirici CLI'ı.
  - "Onarım gerekiyor" için son çare bir çıkış yolu: önce yeniden başlat, sonra "her şeyi şu anki haliyle bırak". Bu seçenek mevcut durumu bir elle değişiklik noktası olarak kaydeder ve hiçbir şey silmeden engeli kaldırır.
- **On mimari karar kaydı (ADR)** (`docs/adr/`):

  | ADR | Karar |
  | :- | :- |
  | 0001 | Tauri 2 (Rust arka uç, sistem WebView'i). |
  | 0002 | Arayüz için Svelte 5. |
  | 0003 | İşlemler, nesiller, içerik deposu, sapma ve dosya değiştirme kuralları. |
  | 0004 | YASB, sürümü ve sağlama toplamı sabitlenmiş resmi MSI'ından kurulur. |
  | 0005 | Paketler, tam commit hash'iyle GitHub arşivi olarak indirilir. |
  | 0006 | Performans bütçesi (soğuk başlangıç, doğrulama süresi). |
  | 0007 | Güven sınırı: arayüz asla yol ya da komut göndermez, sadece arka ucun tuttuğu planlara referans verir; WebView kilitlidir. |
  | 0008 | Dağıtım: kullanıcı başına kurulum, SignPath Foundation ile imzalama, imzalı çevrimdışı güncellemeler. Kaldırırken sorar: "WinRice'tan önceye dön ve her şeyi sil" (varsayılan) ya da "yeniden kurulum için sakla". |
  | 0009 | Kod düzeni ve sekiz test seviyesi. |
  | 0010 | Durum için SQLite; anchor ve tag'leri reddeden sıkı bir YAML ayrıştırıcı; gerçek bir CSS tokenizer; üretilen IPC tipleri; yalnızca yerel loglar. |
- **İncelemeler.** Tüm spec ve ADR'lerin baştan incelenmesi boşlukları ve çelişkileri buldu; her bulgu çözüldü ve kaydedildi (`docs/reviews/`). İkinci bir tarama, konuşulup yazılmamış fikirleri kurtardı.
- **Politika:**
  - Lisans: MIT OR Apache-2.0.
  - Telemetri yok, sadece yerel loglar ve bir "tanı bilgisini kopyala" düğmesi.
  - Geliştirici CLI'ı v1'de var; MCP sunucusu sonra gelecek.
- **Tıklanabilir prototip** (bir Claude tasarım tuvali). Çalışma yönü bu, ama son görünüm değil. Görünümü değiştirmek kolay olsun diye arayüz tasarım token'ları ve birkaç kendi bileşenimizle kurulacak; yeni bir tasarım baştan yazım demek olmayacak.

### M0: temiz başlangıç

- **Yeni proje iskeleti:**
  - Tüm mantık tek bir `winrice-core` kütüphanesinde: motor, paketler, indirme ve sistem erişimi.
  - `winrice-cli` geliştirici aracı.
  - Tauri uygulaması ince bir kabuk.
  - Eski iskelet tamamen silindi.
- **Her push'ta Windows üzerinde CI'ın denetlediği korkuluklar:**
  - Biçimlendirme ve lint'ler; `unsafe` kod tek bir modülde serbest.
  - Testler.
  - Bağımlılıkların lisans ve güvenlik açığı kontrolü.
  - Sadece Svelte 5 sözdizimi.
  - Arayüzde dile duyarsız büyük/küçük harf çevirisi yasak. Türkçe için önemli: "i" harfi "İ" olur.
  - Sabitlenmiş derleyici sürümü ve sabitlenmiş CI eylemleri.
- **Windows Sandbox test düzeneği** (`tools/sandbox/`):
  - Kullanıcı profilinin ve HKCU'nun anlık görüntüsünü alır, bir senaryo çalıştırır, tekrar görüntü alır ve izin listesinde olmayan her farkı raporlar. "Geride iz bırakmaz" iddiası böyle kanıtlanıyor.
  - İlk çalıştırmaların bulguları:
    - Windows, oturum açıldıktan sonraki ilk dakikada kendi kendine yaklaşık 100 şey değiştiriyor. Bunların arasında YASB'ın da dokunduğu görev çubuğu boyut değerleri var.
    - Bu gürültüyü izin listesine gizlemek yerine düzenek artık ilk görüntüden önce iki dakika bekliyor.
    - Boş bir senaryo artık sıfır fark üretiyor. İzin listesinde tek bir dar girdi var: kayıt defteri dosyasının kendi günlüğü.
- **GitHub indirme denemesi:** GitHub'ın indirme sunucusundan tam commit hash'iyle arşiv indirmek API limitine sayılmıyor. API'nin kendi arşiv adresi sayılıyor.

### M1

#### Sistem katmanı

Tüm sistem erişimi üç küçük arayüzden geçiyor: dosyalar, HKCU kayıt defteri ve saat. Motor Windows'u asla doğrudan çağırmıyor. Bu, her şeyin iki uygulamasını mümkün kılıyor.

**Testler için sahte sistem.** Bellekte çalışan bir Windows. Şunları yapabiliyor:
- her sistem çağrısını sayar;
- herhangi bir çağrıda, o çağrı etkisini göstermeden önce ya da gösterdikten sonra "çökebilir";
- tek bir dosya ya da kayıt defteri anahtarını "kullanımda", "erişim reddedildi" gibi hatalarla birkaç kez ya da kalıcı olarak başarısız yapabilir;
- tüm durumunu önce ve sonra karşılaştırabilir.

Bu, asıl önemli testi mümkün kılıyor: bir tema değişikliğini çalıştır, sırayla her adımda çökert, yeniden başlat ve sistemin ya tam önceki ya da tam sonraki halde olduğunu kontrol et. Yarım kalmış bir hal asla kabul edilmiyor.

**Windows üzerinde gerçek sistem.** Gerçek disk üzerindeki testlerin bulup düzelttikleri:
- **Dosyalar güvenle yazılıyor.** Yeni içerik hedefin yanındaki geçici bir dosyaya yazılıyor, diske zorlanıyor ve tek adımda hedefin yerini alıyor. Bir çökme ya eski dosyayı ya yenisini bırakır, asla karışımını değil.
- **Antivirüs kilitleri bekleniyor, izin hatasıyla karıştırılmıyor.** Başka bir program (antivirüs, arama dizinleyici) bir dosyayı açık tuttuğunda Windows "dosya kullanımda" yerine "erişim reddedildi" diyor. WinRice artık hangisinin gerçek olduğunu kontrol ediyor. Kilit ise giderek uzayan aralarla 10 saniyeye kadar tekrar deniyor; gerçek bir izin sorunu ise hemen duruyor.
- **Salt okunur dosyalara saygı gösteriliyor.** Rust'ın standart silme fonksiyonu Windows'ta salt okunur dosyaları sessizce siliyor. WinRice bunları, üzerine yazmayı reddettiği gibi silmeyi de reddediyor: bir dosyayı salt okunur yapan kullanıcı onu korumak istemiştir.
- **Dosya izinleri ve özellikleri korunuyor.** Bir dosyayı sadece yenisini yerine taşıyarak değiştirmek, eski dosyanın izin girdilerini siliyor (ölçüldü). WinRice bunun yerine Windows'un "dosya değiştir" işlemini kullanıyor; izinler ve özellikler (örneğin "gizli") yeni içeriğe aktarılıyor.
- **Linkler asla takip edilmiyor.** Sembolik linkler ve junction'lar böyle tanınıyor ve reddediliyor; bir tema WinRice'ı kandırıp başka bir yere yazdıramaz.
- **Kayıt defteri tam olarak işleniyor:**
  - Kodda sadece HKCU ifade edilebiliyor; diğer kovanlar yapı gereği erişilemez.
  - Anahtarlar her seferinde tek seviye oluşturuluyor ve sadece boşken siliniyor, asla bütün ağaç halinde değil.
  - Değerler ham bayt olarak saklanıyor; `%LOCALAPPDATA%` gibi bir ifade yazıldığı gibi kalıyor, asla açılmıyor.

#### Durum veritabanı ve içerik deposu

- **Veritabanı:** spec'teki şema yazıldı.
  - Tablolar yanlış tipte veriyi ve geçersiz değerleri reddediyor.
  - Nesil numaraları en yenisi silinse bile asla tekrar kullanılmıyor.
  - Veritabanı her açılışta en güvenli yazma kipinde mi diye kontrol ediliyor; bu kip, onaylanmış bir yazmanın elektrik kesintisinden sağ çıkmasını sağlıyor.
  - Daha yeni bir WinRice sürümünün yazdığı veritabanına eski sürüm dokunmuyor.
- **İçerik deposu:**
  - Her dosya sürümü SHA-256 adıyla bir kez saklanıyor; okunurken hash tekrar kontrol ediliyor, böylece bozulmuş içerik yakalanıyor.
  - Bir veritabanı satırı bir dosyaya işaret etmeden önce o dosya diske tam olarak yazılmış oluyor.
  - Kaydetme işlemi her sistem çağrısında, etkiden önce ve sonra çökertilerek test edildi. Sonuç ya tam bir dosya ya da hiçbir şey; tekrar denemek her zaman başarılı oluyor.

#### Kaynaklar ve planlar

- **Kaynak anahtarları**, WinRice'ın yönettiği şeyleri adlandırır; örneğin `file:{RoamingAppData}\yasb\config.yaml` ya da HKCU altındaki bir kayıt defteri değeri.
  - Yollar bilinen bir klasörden başlar (profil, roaming ya da local app data, WinRice'ın durum klasörü). Profil klasörü taşınsa bile çalışır.
  - Anahtarlar sıkı kontrol edilir: `..` yok, `CON` gibi Windows'un ayrılmış adları yok, akış (stream) sözdizimi yok, HKCU dışında kovan yok. Bir anahtar kendi klasörünün dışını gösteremez.
  - Anahtarlar Windows gibi büyük/küçük harf ayırmadan karşılaştırılır.
- **Planlar** iki tam anlık görüntüden hesaplanır:
  - Hedef görüntüde olmayan hiçbir şey yönetilmez ve ona asla dokunulmaz.
  - Sıra hesaplanır, asla paketten alınmaz: önce klasörler ve kayıt defteri anahtarları (üstten alta), sonra dosyalar, sonra onları gösterebilecek kayıt defteri değerleri. Tüm silmeler tüm yazmalardan sonra gelir, alttan üste.
  - Bir dosyayı, aynı anda silinecek bir klasörün içine koymaya çalışan bir hedef reddedilir.
  - Her adımın birebir tersi var; geri alma bunu kullanır.
  - Planın hash'i her adımı kapsar; bir dosyada tek bayt değişse bile hash değişir.

### M0 ve M1 kodunun review'u (2026-12-07)

Motor kodu, testler, Sandbox düzeneği ve CI düşmanca bir gözle incelendi ve on sorun bulundu. Her biri düzeltilirken ayrıca doğrulandı, düzeltmeler sırasında da on birinci bir sorun çıktı. Hepsi düzeltildi:

- **Başarısız bir dosya değiştirme artık eski dosyayı kaybettiremez.** Windows'un dosya değiştirme işlemi yedek adı verilmeden çağrılırsa, yarıda kaldığında eski dosyayı silebilir ya da kimsenin bilmediği bir ada taşıyabilir. WinRice artık her zaman bir yedek adı veriyor ve günlük bu adı kaydedecek. İşlem yarıda kalırsa eski dosya geri taşınıyor ya da tam olarak nerede olduğu raporlanıyor.
- **Uzun yollar her yerde çalışıyor.** 260 karakteri aşan yollarda dosya oluşturulabiliyordu ama yerine konamıyor ve silinemiyordu.
- **Kayıt defteri değerleri bayt bayt saklanıyor.** Windows'un alışılmış yazma fonksiyonu bazı metin değerlerinin sonuna sessizce bir sonlandırıcı ekliyordu, yaklaşık dört yazmada bir (düzeltmeleri doğrularken bulundu). WinRice artık kendisine verileni olduğu gibi saklayan alt seviye çağrılarla yazıp okuyor.
- **Yoldaki junction'lar reddediliyor.** Eskiden yolun yalnızca son parçası kontrol ediliyordu. `%APPDATA%\yasb` gibi bir dotfiles deposuna junction olan bir klasör artık reddediliyor, içinden yazılmıyor.
- **İsimler tam Windows gibi karşılaştırılıyor.** Rust'ın büyük harf kuralları Windows'unkinden yaklaşık 250 karakterde ayrılıyor (`ß`, Türkçe noktasız `ı`, Gürcüce). Windows'ta farklı olan iki dosya tek anahtara düşebiliyordu. WinRice artık Windows'un kendisinden üretilen tablosunun bir kopyasını kullanıyor; bir test bunu gerçek diskle karşılaştırıyor.
- **Sahte sistem gerçeğiyle aynı davranıyor, kanıtlı olarak.** Tek bir sözleşme test seti hem sahte sistemde hem gerçek Windows'ta (dosyalar ve kayıt defteri) çalışıyor. Bu sırada sahte sisteme salt okunur dosyalar da eklendi.
- **Küçük düzeltmeler:**
  - İçerik deposundaki bozuk bir dosya artık boyutu doğru diye güvenilmiyor, onarılıyor.
  - Eski geri dönüş noktalarını temizlemek artık geçmiş işlemlerin kaydına takılmıyor.
  - CI, ADR 0009'un istediği gibi motoru Linux'ta da derliyor.
- **Sandbox düzeneği daha çok şey görüyor.** Geride kalan link ve junction'lar, okunamayan klasörler, sadece harf büyüklüğünü değiştiren yeniden adlandırmalar ve başka programların açık tuttuğu dosyalardaki içerik değişiklikleri artık farkta görünüyor.

**Mevcut durumu okuma ve durum kilidi (2026-12-07).** Motor artık yönettiği her dosyanın, klasörün ve kayıt defteri değerinin şu anki halini okuyabiliyor; dosya içeriklerini kaydetmeden önce depoya alıyor. Bir anahtarın altında yönetmediği bir şey bulursa (dosya olması gereken yerde klasör, bir link, bilinmeyen bir kayıt türü) bunu tahmin etmiyor, olduğu gibi bildiriyor. Durum kilidi aynı anda tek bir WinRice çalışmasını sağlıyor; program kapanınca, çökse bile, Windows kilidi bırakıyor, yani eski bir kilit sonraki açılışı asla engelleyemiyor.

**İşlemler (2026-12-07).** Bir planı uygulamak artık baştan sona çalışıyor. WinRice önce her kaynağı yeniden okuyor; plan gösterildikten sonra bir şey değiştiyse hiçbir şey çalışmıyor, ve plan kullanıcının gördüğü hash'i taşımak zorunda. Sonra günlüğü yazıyor ve her adımı çalıştırıyor: kontrol et, uygula, geri oku. Bir adım başarısız olursa biten adımlar en yeniden başlayarak geri alınıyor ve sistem tam olarak eski haline dönüyor. Geri alma da mümkün değilse (sürekli açık tutulan bir dosya, başkasının değiştirdiği bir kaynak) işlem "onarım gerekiyor" olarak işaretleniyor, neden adımın üstüne yazılıyor ve bu çözülene kadar yeni değişiklikler reddediliyor. Bir test, bir uygulamayı 85 sistem çağrısının her birinde, çağrının etkisinden önce ve sonra çökertiyor ve ardından yapılan geri almanın her seferinde tam başlangıç durumunu verdiğini kontrol ediyor. Bir başka test de gerçek bir geçici klasörde ve kayıt defteri anahtarında değişiklik uygulayıp başlangıcı bayt bayt geri getiriyor.

**Kurtarma ve "her şeyi şu anki haliyle bırak" (2026-12-07).** WinRice artık her açılışta bir çökmenin yarıda bıraktığını tamamlıyor: bitmemiş işlemi sistemi okuyarak geri alıyor, bu yüzden kurtarma sırasında yaşanan bir çökme de bir sonraki açılışta kurtarılıyor. Kullanıcı arada bir dosyayı değiştirdiyse WinRice onun sürümünü koruyor, asla üzerine yazmıyor ve bunu bir "elle yapılan değişiklikler" noktası olarak kaydediyor. Hâlâ geri alınamayan bir şey varsa işlem "onarım gerekiyor" durumunda kalıyor; her kaynak için nedeni ve yeniden başlatma önerisi için bir deneme sayacı tutuluyor. "Her şeyi şu anki haliyle bırak" diskte olanı yeni bir geri dönüş noktası olarak kabul ediyor ve hiçbir şeyi değiştirmeden ya da silmeden engeli kaldırıyor; önceki noktalar geri yüklenebilir kalıyor. Açık tutulduğu için silinemeyen geçici dosyalar sonraki bir açılışta siliniyor. Testler kurtarmanın kendisini de her sistem çağrısında çökertiyor ve sonraki açılışın yine tam başlangıç durumuna döndüğünü kontrol ediyor.

**Elle yapılan değişiklikler, saklama ve temizlik (2026-12-07).** WinRice artık yönettiği bir dosyanın ya da kayıt defteri değerinin dışarıdan değiştirildiğini fark edebiliyor: oradakini kaydedip bir "elle yapılan değişiklikler" noktası oluşturuyor; art arda gelen elle değişiklikler tek bir noktada birleşiyor. Eski geri dönüş noktaları saklama kuralına göre temizleniyor (varsayılan 30): başlangıç noktası, sabitlenmiş noktalar, mevcut ve bir önceki nokta ve en yeni 30 nokta kalıyor; bunların yanında saklanan bir noktanın üstündeki elle değişiklik noktaları da kalıyor. Ardından hiçbir saklanan noktanın ihtiyaç duymadığı dosyalar depodan siliniyor. Rastgele bir test yüzlerce uygulama, düzenleme, sapma kontrolü ve temizlik yapıyor ve her adımdan sonra numaraların sadece arttığını, mevcut noktanın ve başlangıç noktasının hiç silinmediğini ve saklanan her noktanın depodan yeniden kurulabildiğini kontrol ediyor.

**Bir noktaya geri dönmek (2026-12-08).** WinRice her dosyanın ve kayıt defteri değerinin, ona ilk dokunmadan önce nasıl olduğunu hatırlıyor. Bu yüzden eski bir noktaya dönmek o noktadan sonra kurulanları da kaldırıyor; "WinRice'tan önceki hal" ise her şeyi dokunulmamış haline getiriyor. Rastgele test, rastgele noktalara dönüp her sonucu tam olarak kontrol ediyor.

**Geliştirici komut satırı (2026-12-08).** Artık motoru test için kullanan bir `winrice` komut satırı aracı var: istenen durumu planlamak, uygulamak, geri dönüş noktalarını listelemek, geri dönmek ("WinRice'tan önceki hal"e de), depoyu kontrol etmek ve takılmış bir onarımı çözmek. Sadece test klasörlerinde ve bir test kayıt defteri anahtarında çalışıyor, gerçek profile asla dokunmuyor. Bir test onu ayrı bir program olarak baştan sona bir oturumda çalıştırıyor; bir başkası uygulamayı her adımında öldürüp bir sonraki açılışın her şeyi tam olarak geri koyduğunu kontrol ediyor.

**Kod incelemesi düzeltmeleri (2026-12-08).** M1 motoru ve komut satırı üzerine yapılan inceleme 17 sorun buldu; 16'sı düzeltildi, her birinin düzeltmeden önce düşen bir testi var. En önemlileri: bir dosyanın değiştirilmesinin tam ortasında çökme, kurtarmadan sonra kullanıcının dosyasını silinmiş bırakabiliyordu (artık yedekten geri konuyor); WinRice'ın oluşturduğu ama sonra YASB'nin doldurduğu bir klasör "WinRice'tan önceki hal"e dönmeyi imkânsız kılıyordu (artık klasör kalıyor ve plan bunu söylüyor); tema değiştirmek eski temanın dosyalarını geride bırakıyordu (artık kaldırılıyor); WinRice'ın kendi veritabanı yönetilecek bir dosya olarak verilebiliyordu (artık reddediliyor). Değişiklikler ayrıca kaydedilmeden önce diske yazılıyor, böylece elektrik kesintisi geçmişle diski birbirinden ayıramıyor. Bir madde, kayıt defteri bağlantıları, araç adaptörünü bekliyor.

Test sayısı: 138 test, hepsi geçiyor (çökme testiyle 139). 101'i sahte sistem ve bellekteki veritabanıyla, 37'si gerçek disk ve kayıt defteri üzerinde çalışıyor; bunlar sadece geçici bir klasörde ve `HKCU\Software\WinRice-Test` altında.

### M1: motor, CLI ve test VM'i (14 Aralık 2026'da bitti)

- Journal'lı transaction'lar, geri alma, çökme sonrası kurtarma, "onarım gerekli" ve "her şeyi olduğu gibi bırak", geçmiş, geri dönüş noktaları, sapma tespiti ve temizlik (spec 003). Geliştirici CLI'ı hepsini bir test kökünde çalıştırıyor. Her çağrıda çökme ve rastgele dizi testleri geçiyor.
- Windows Sandbox'ın yerini Hyper-V test VM'i aldı (`tools/vm/`); M1'in bitiş koşulu orada kalıntısız koştu. M0 spike'larının hepsi (YASB MSI, standart kullanıcı UAC, Mica) `docs/research/` altında cevaplandı.

## Yapılacaklar

### M2 Paketler ve doğrulayıcı (sürüyor)

- **Yapılan:** 9 adımın 1. ve 2.'si (spec 004): doğrulama raporu, manifest kuralları (MF), dosya kuralları (L1), üretilen durumlarla birlikte fixture test düzeni ve `winrice validate`. Sıradaki: L2 YAML.
- **18 Aralık 2026 review'ları:** doğrulayıcı (8 bulgu), daha önce hiç review edilmemiş motor kodu (5 bulgu) ve tasarımın bütünü (mimari review, 13 bulgu). Koddaki bulguların hepsi düzeltildi. İş artık branch ve pull request üzerinden ilerliyor.

### M2.5 Çekirdek servis (M2 ile M3 arasında)

- CLI'ın ve uygulamanın ortak kullandığı tek bir motor girişi (`winrice_core::app::Engine`); İngilizce cümleler yerine hata kodları; birden fazla thread'den güvenle kullanılabilen sistem katmanı ve ilerleme bildirimi; dar bir public API. Mimari review'dan geliyor (`docs/reviews/2026-12-18-architecture-review.md`).

### Hâlâ açık

- **OneDrive yer tutucuları.** Bunlar açılana kadar sadece bulutta duran dosyalar. WinRice birini indiremediğinde "bu dosya sadece OneDrive'da" diyor, ama henüz otomatik test yok. Gerçek OneDrive hesapla oturum açmayı gerektiriyor ve şu an geliştirme bilgisayarında istenmiyor.
- **VM'de boş senaryo temel koşusu:** 18 Aralık'taki `noop` koşusu 43 satır Windows arka plan gürültüsü buldu; scriptin çıkış kodunun bir anlam taşıması için bunların izin listesine eklenmesi gerekiyor.

### Sonraki aşamalar

| Aşama | Hedef |
| :- | :- |
| **M2** Paketler ve doğrulayıcı | Herhangi bir paketi okuyup tam olarak neyin kurulacağını söylemek. Her doğrulama kuralı için bir örnek paket. Ayrıştırıcılar fuzz testinden geçiyor. Doğrulama 200 ms'nin altında. |
| **M2.5** Çekirdek servis | CLI ve uygulama için tek motor girişi, hata kodları, ilerleme bildirimi, dar bir API (mimari review, 18 Aralık 2026). |
| **M3** Uçtan uca YASB | Yerel bir klasörden ilk gerçek tema uygulaması: YASB'ı durdur, yaz, başlat, sağlıklı mı kontrol et, değilse geri al. Ayrıca duvar kâğıdı, fontlar, YASB'ı MSI'ıyla yetki yükselterek kurmak ve komut onayı diyaloğu. |
| **M4** İndirme ve linkler | GitHub linklerinden paketler, `winrice://` linkleri, plan olarak gösterilen paket güncellemeleri, depo ele geçirme (repo-jacking) kontrolleri. |
| **M5** Uygulama | Her akış için Svelte arayüzü, Türkçe ve İngilizce, klavye ve ekran okuyucu desteği, 1,5 saniyenin altında soğuk başlangıç ve sahte arka uçla tarayıcı kipi. |
| **M6** Dağıtım | Kurulum programı, kaldırma sorusu, imzalı güncelleyici, gizlilik bildirimi ve ilk herkese açık önizleme; ardından SignPath imzalama başvurusu. |
| **M7** YASB galerisinden içe aktarma | YASB'ın kendi galerisindeki temaları getirmek; bunlar aynı zamanda büyük, gerçek dünyadan bir test seti olacak. |
| **M8** Cila ve v1.0 | Temayı takip eden vurgu rengi, performans ölçümü, imzalı sürüm ve winget. |

### Açık sorular (bir şeyi engellemiyor)

- **Para kazanma.** WinRice açık kaynak kalıyor. Seçenekler not edildi ama hiçbir şeye karar verilmedi (karar günlüğü, Open 7).
- **Görsel yön.** M5'ten önce prototiple karşılaştırmak için 2–3 alternatif tasarım.
- **Talep ve yaklaşımın riskleri.** Karar günlüğündeki 2026-12-06 kaydına bakın.
