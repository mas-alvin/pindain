# SPECIFICATION.md — CamScanner Desktop (`1.1.3`) Clean-Room Technical Specification (`PindainApp`)

> **Dokumen Sumber Fase 1 (Audit REA &** `**rtk**`**)**  
> Spesifikasi ini disusun secara _clean-room_ berdasarkan bukti statis langsung dari artefak target [CamScanner-1.1.3-x64.exe](file:///home/dev-alvin/PROJECTS/Pindain/CamScanner-1.1.3-x64.exe) menggunakan **REA (**`**rea-agents@7.0.0**`**)** dan terminal `**rtk**` **(**`**1.4.0**`**)**. Tidak ada kode sumber atau aset proprietary yang disalin mentah ke proyek Rust.

---

## 1\. Identitas Artefak & Rantai Bukti REA (Evidence Provenance)

### 1.1 Artefak yang Diinspeksi

| Lapisan Artefak | Nama / Path Relatif | Ukuran (bytes) | SHA-256 | Operasi REA & Evidence ID |
| --- | --- | --- | --- | --- |
| **Installer Wrapper** | `CamScanner-1.1.3-x64.exe` (PE32 x86 NSIS) | `58,381,960` | `f99fb30c063d3edff6c7ab2ab8640627196fe2780b29644842a4902aeea02973` | `inspect_pe_overlay`: `ev_d6375f21d9306105007b7479635f1b456ea7536f3dad7cf8f3bb1188cb2a5595`  
`inspect_pe_certificates`: `ev_999ff85d14958300978c2edf5ea071ee639d1d4f952f0d3eb0923ae6df5d1524`  
`inspect_pe_imports`: `ev_be36ff1595260c38f4d2595818bafb547a5e598e379b73a9223ec3d5598f2277`  
`inspect_pe_resources`: `ev_6c85be20e17423088b58ec1afcd6ea64a50b54d61d8d41d9912bb23f0ff008e1` |
| **Payload Tersemat** | `app-64.7z` (offset `146868` di overlay NSIS) | `57,857,901` | _(dekripsi 76 entri Electron x64)_ | Ekstraksi terverifikasi ke scratch via `sevenz-rust2` |
| **Direktori Aplikasi** | `camscanner_unpacked/` (`CamScanner.exe`, `resources/app.asar`, dll.) | 76 entri | `a71bcbe97a1b772ffdb9dfdcfc5470d072db95266b1b91e784b23ddce37e26ad` | `inspect_desktop_application`: `ev_3cf32155114372882604c6df3591f925035abf4ff16b550fa4d1edb943160fe5` |
| **Executable Host** | `CamScanner.exe` (PE32+ x86\_64 Electron) | `126,247,424` | `6fac9da1245291ca84e48a433ec2a871ec164acd0b0592c38223e6f52190a0df` | `inspect_electron_fuses`: `ev_9fe63648777998c104afac03de2a6efd5634a8ad1f75b64c3114ff785b1732bd` _(fuse sentinel = 0)_ |
| **Bundle Aplikasi** | `resources/app.asar` | `10,429,175` | `9b37c731fee52f615fe086dd47d6d39900791372040e8d4b076ceccbbd204aea` | `inspect_artifact`: `ev_1e65763436854b46940cd3f647456343db2bf6f57f718fbde2966a796cc0db2b`  
`extract_artifact`: `ev_c6f38ed7a3ca728b3af3b3296e55f6bdaf32bc3882dbd4537054103cf1868e74` _(760 file, 0 kontradiksi)_  
`audit_release_exposure`: `ev_5171dc34bb61a03e782f1b90f0509e4bbfff466fd083af11b563ea519400d9cd` |
| **Graf Aplikasi JS** | 37 berkas first-party (`package.json`, `src/**`, `preload.js`) | `151,514` teks | `9b37c731fee52f615fe086dd47d6d39900791372040e8d4b076ceccbbd204aea` | `analyze_javascript_application`: `ev_7bc418db2697160893391484c3ca857816ce9fdb7bde2fa8b9e310bd11f87f81` |
| **Fokus Main & IPC** | 8 berkas inti (`main2.js`, `main.js`, `preload.js`, `tray.js`, `capture.js`, `draw.js`, `clip.js`) | — | `9b37c731fee52f615fe086dd47d6d39900791372040e8d4b076ceccbbd204aea` | `analyze_javascript_application`: `ev_363e0dc2156893f9ad9d0dc4e4d7dc70958d26299d5c389c314355a695a3c566` |

### 1.2 Temuan Arsitektur Kritis & Batasan Analisis Statis (_Unknowns_)

1.  **Arsitektur Dua-Lapis di Dalam** `**app.asar**`:
    *   **Entrypoint Aktif (**`**package.json**` **→** `**"main": "src/main2.js"**`**,** `**desktopVersion = "1.0.3"**`**, produk** `**"CamScanner"**` `**1.1.3**`**)**: Berfungsi sebagai shell Electron _compact-to-expanded_ (`520px` ↔ `1280px`) yang memuat aplikasi web jarak jauh `https://v4.camscanner.com/file/recent`, mencegat event unduhan (`will-download`), serta menyediakan dialog pemilihan direktori simpan (`savePath`) dan jendela progres unduhan (`download`).
    *   **Paket Fitur OCR & Screen-Capture Lokal (**`**src/main.js**` **+** `**src/components/***`**)**: Terbundel lengkap di dalam `app.asar` (kemungkinan entrypoint desktop OCR sebelum/pendamping v4 web), berisi Home Launcher (`1024×768`), System Tray + Global Hotkeys, Full-Screen Capture Selector (`clip.html` + `draw.js`), Panduan Izin Layar (`auth.html`), Pemilih File Lokal (`uploadImg.js`), Split-View OCR Result Editor (`resultWindow.html`), Toast Notifikasi, serta klien API Cloud OCR (`clip.js`, `common.js`, `config/*`).
2.  **Batasan Analisis (**_**Explicit Unknowns**_**)**:
    *   **SPA Jarak Jauh (**`**https://v4.camscanner.com/file/recent**`**)**: Karena HTML/JS/CSS halaman web v4 disajikan secara dinamis oleh server IntSig dan tidak ikut terbundel di dalam `app.asar`, DOM internal serta rute sisi klien `v4.camscanner.com` tidak teramati oleh inspeksi statis `.exe`.
    *   **Native** `**.node**` **/** `**.wasm**` **Addons**: Tidak ditemukan file `.node`, `.wasm`, atau database SQLite tertanam di dalam `app.asar` (`0` berkas).
    *   **Kredensial Build pada** `**.env**`: REA menandai keberadaan file `.env` / source maps di dalam paket rilis; nilai kredensial build tidak disalin maupun dipakai dalam reimplementasi clean-room.
3.  **Arah Reimplementasi Clean-Room (**`**PindainApp**`**)**:
    *   `PindainApp` menggabungkan **kedua kapabilitas** menjadi aplikasi **mandiri &** _**offline-first**_ **dalam Rust (**`**Dioxus 0.7.3**`**)** untuk **Linux, Windows, macOS, Android, dan iOS**: memiliki _Workspace Dokumen & Download/Export Manager_ (mode compact `520px` ↔ expanded `1280px`, manajemen folder/sort/filter sesuai konstanta `src/config/shared.js`, dan penyimpanan lokal SQLite) sekaligus _Quick OCR / Screen-or-Camera Capture / Crop Canvas / Split-View Result Studio_ secara lokal tanpa ketergantungan wajib pada server remote `v4.camscanner.com`.

---

## 2\. Inventaris Fitur, Shortcut Keyboard & Alur Input-Output

### 2.1 Daftar Fitur Inti & Edge-Case

| ID | Modul / Fitur | Sumber Bukti REA / File | Perilaku & Edge-Case Terobservasi |
| --- | --- | --- | --- |
| **F-01** | **Workspace Host & Dynamic Window Sizing** | `src/main2.js:178-204,295-301,343-350` | Jendela utama awal berukuran `520 × workAreaHeight` (`minWidth: 520`, `titleBarStyle: 'hiddenInset'`). Mendukung transisi ke mode penuh `1280 × workAreaHeight` (`maxSize-window`), kembali ke `520 × workAreaHeight` (`minSize-window`), atau ukuran kustom terpusat (`reSize-window(w, h)`). Mengirim event `enter-screen` / `leave-screen` saat fullscreen atau startup Windows. |
| **F-02** | **Save Path Picker Dialog** | `src/main2.js:67-100,302-342`; `src/components/savePath/index.html` | Jendela modal `528 × 300` (`resizable: false`) sebelum unduhan (kecuali `platform == 'convertList2'` yang langsung membuka jendela progres). Menampilkan nama file target, direktori default dari `electron-store` key `savePath` (fallback `app.getPath('downloads')`), tombol **Browse** (`dialog.showOpenDialog` `openDirectory`), **Cancel**, dan **Confirm** (menyimpan `savePath` permanen lalu memicu jendela progres). |
| **F-03** | **Download / Export Progress Manager** | `src/main2.js:31-64,215-285`; `src/components/download/index.html` | Jendela `558 × 228` (`resizable: false`, `titleBarStyle: 'hiddenInset'`). Mendengarkan `will-download` di Electron session, menyimpan ke `filePath + sep + filename`, dan melacak status per `downId` (`item.getStartTime()`): `'ready'` → `'download'` → `'done'` / `'falied'` _(sic, ejaan asli di kode target)_. Menghitung `speedBytes = offset - lastBytes` dan format ukuran `KB/MB/GB/TB`. **Edge-case**: jika `total == 0`, progress bar menampilkan lebar `30%` dengan animasi `.totalNone` tak hingga (`@keyframes show`). Saat selesai (`'done'`), menampilkan tombol **Open Directory** (`shell.showItemInFolder`). |
| **F-04** | **Home Quick-OCR Launcher & Drag-and-Drop** | `src/main.js:22-71`; `src/components/home/index.html`, `index.js` | Jendela `1024 × 768` (`minWidth: 668, minHeight: 610`, `frame: false`). Menampilkan ilustrasi panduan, tip, dan 2 tombol utama: **Screenshot OCR** (`CmdOrCtrl+1`) dan **Local image OCR**. Mendukung _drag-and-drop_: saat `dragover`, overlay `.drag-area` muncul dan `.main-c` meredup ke `opacity: 0.1`. Saat `drop`, memvalidasi ekstensi melalui `util.isAssetTypeAnImage(ext)` (\`png |
| **F-05** | **System Tray & Global Shortcuts** | `src/components/clip/controller/tray.js:25-107` | Ikon tray adaptif tema gelap/terang (`font_dark.png` vs `font.png`, listen `nativeTheme.on('updated')`). Menu konteks: _Screenshot OCR_ (`CmdOrCtrl+1`), _Local image OCR_ (`CmdOrCtrl+2`), _Quit_ (`CmdOrCtrl+Q`). **Edge-case**: `globalShortcut` untuk `CmdOrCtrl+1` dan `CmdOrCtrl+2` diblokir jika `store.get("dialog") == true` agar tidak bertabrakan dengan dialog peringatan aktif. |
| **F-06** | **Full-Screen Capture & Selection Canvas** | `src/components/clip/controller/tray.js:109-175,209-224`; `capture.js`; `draw.js`; `clip.html` | Mengambil snapshot layar via `desktopCapturer` berskala `scaleFactor` pada `BrowserWindow` fullscreen transparan (`alwaysOnTop: 'screen-saver'`, `frame: false`, `skipTaskbar: true`). Pengguna menyeret kotak seleksi pada kanvas; **edge-case**: seleksi \`w \<= 3 |
| **F-07** | **Screen Recording Permission Check** | `src/main.js:257-268,292-293`; `tray.js:177-224`; `auth.html` | Pada macOS (`darwin`), memeriksa `systemPreferences.getMediaAccessStatus("screen")`. Jika `auth_status === false`, memicu prompt sistem lalu membuka jendela panduan `1024 × 768` (`auth.html`) berisi teks instruksi lokalisasi dan gambar panduan per bahasa (`auth.png` untuk `zh-cn`, `auth_en.png` untuk lainnya). |
| **F-08** | **Local Image Upload Picker** | `src/components/uploadImg/uploadImg.js:7-53` | Membuka file dialog single-selection (`openFile`, filter `Images`: `jpg`, `jpeg`, `png`, `bmp`) di atas helper `BrowserWindow` `alwaysOnTop` (`flag` guard mencegah dialog ganda). |
| **F-09** | **Split-View OCR Result & Editor Studio** | `src/components/resultWindow/resultWindow.js`, `resultWindow.html` | Jendela `1024 × 768` (`minWidth: 668, minHeight: 610`). Panel kiri (`#F5F6F7`) menampilkan gambar terpusat (`max-width/height: calc(100% - 40px)`). Panel kanan (`#FFFFFF`) memutar animasi loading SVG (`loading_2020.10.27.json`) selama proses OCR, lalu me-render paragraf `position_detail[].lines[].text` ke dalam rich-text editor (`wangEditor`, tag `<h5>`), otomatis menyalin hasil ke clipboard, dan menampilkan toast _"Copied to ClipBoard"_ (`2000 ms`). Tombol **Copy** tetap tersedia di pojok kanan bawah (`bottom: 14px; right: 24px`). Jika OCR gagal, muncul banner error `#FFDEDE` di atas layar (penutupan manual ikon `X` atau timeout). |
| **F-10** | **Quota, Auth & Upgrade Gate Prompts** | `src/components/common/common.js:28-212` | Mengecek `ocr_balance` (`screenshot_count`) atau status VIP (`psnl_vip_property.expiry * 1000 > now`). Jika kuota habis & belum login → dialog `type=1/4` (_Login/Register_ membuka `${loadUrl}/user/login`). Jika sudah login & kuota 0 → dialog `type=2` (_Upgrade_ membuka `${loadUrl}/premium/index`). Error HTTP `406` dengan `x-is-error-code: "105"` mengarahkan ulang ke login. |
| **F-11** | **Manajemen Dokumen & Kolaborasi (Konstanta Domain)** | `src/config/shared.js:1-60` | Mendefinisikan konstanta domain aplikasi penuh: 6 mode pengurutan, 4 tingkatan akun (`Normal/Premium/Business/Prestige`), 7 operasi folder, 9 izin tim berbasis bitmask (`1..256`), 5 status pesan sistem, dan 4 tipe toast. |

### 2.2 Shortcut Keyboard & Menu Aplikasi

| Shortcut | Konteks | Aksi | Sumber Bukti |
| --- | --- | --- | --- |
| `CmdOrCtrl+1` | Global & Tray | Memulai Screenshot OCR (`clipOCR`) — diblokir saat `dialog == true` | `tray.js:35,58` |
| `CmdOrCtrl+2` | Global & Tray | Memulai Local Image OCR (`fileOCR`) — diblokir saat `dialog == true` | `tray.js:42,65` |
| `CmdOrCtrl+Q` | Global & Tray | Keluar aplikasi & bersihkan tray/overlay (`appQuit`) | `tray.js:49,72` |
| `Esc` | Global (saat overlay aktif) | Menutup jendela capture overlay | `tray.js:73-78` |
| `Right-Click` | Capture Overlay | Membatalkan & menutup capture overlay | `draw.js:214-218` |
| `CmdOrCtrl+N` | Menu File | Membuka jendela utama baru (`createWindow(true)`) | `main2.js:110`, `main.js:103` |
| `CmdOrCtrl+Z` / `Y` / `X` / `C` / `V` | Menu Edit | Undo, Redo, Cut, Copy, Paste | `main2.js:123-140`, `main.js:120-142` |
| `CmdOrCtrl+R` / `CmdOrCtrl+I` / `F11` | Menu View | Force Reload, Toggle DevTools, Toggle Fullscreen (`main2.js`) | `main2.js:147-156` |
| `Cmd+M` / `Cmd+W` | Menu Window | Minimize, Close Window | `main2.js:163-171` |

### 2.3 Alur Input-Output Utama

1.  **Alur Workspace & Export (**`**main2.js**`**)**:  
    `User Action di Workspace` → `IPC open-savePath(platform, fileName)` → `[Jika bukan convertList2]` → `SavePath Dialog` (opsional `openDir-savePath` pilih folder) → `btnDownload-savePath` simpan ke `savePath` → `session will-download` → `Download Progress Window` (`ready` → `download` → `done`/`falied`) → `openFolder(path)` membuka OS File Manager.
2.  **Alur OCR Capture / Upload (**`**main.js**`**)**:  
    `Tray / Shortcut / Home Button / Drop File` → `[Clip: Capture Screen → Draw Select Rect → Base64 PNG]` ATAU `[Upload/Drop: File Dialog / Read Base64]` → `Create Result Window` → `Show Image + Start Lottie` → `Query Balance / VIP / Cloud OCR` → `[Sukses: Render Editor + Auto-Copy + Toast]` ATAU `[Kuota Habis / Error: Alert Dialog / Error Banner]`.

---

## 3\. Model Data, Penyimpanan Lokal & State Management

### 3.1 Skema Penyimpanan Lokal (`electron-store` JSON Config)

Seluruh persistensi lokal pada aplikasi target menggunakan `electron-store` (`config.json` di user data directory OS) tanpa SQLite internal:

| Key | Tipe | Nilai Default / Format | Digunakan Oleh |
| --- | --- | --- | --- |
| `savePath` | `String` | `app.getPath('downloads')` | `main2.js:16-21,323` |
| `locales` | `Object` (`LocaleDict`) | Hasil `utils.getLocale(app)` (`zh-cn`, `en-us`, `zh-tw`) | `main2.js:104`, `main.js:275`, seluruh renderer |
| `deviceId` | `String` | `PC_<uuid_tanpa_dash>_<Macstore|Winstore>` | `main.js:248-255`, `common.js`, `clip.js` |
| `token` | `Option<String>` | Token sesi autentikasi pengguna | `main.js:213`, `common.js:24` |
| `isDomestic` | `Option<bool>` | Flag wilayah domestik (CN) vs internasional | `main.js:215`, `common.js:25` |
| `ocr_balance` | `Option<u32>` | Sisa kuota OCR gratis perangkat/akun | `common.js:41` |
| `csConfig` | `Option<Object>` | Konfigurasi server dari `/get_cs_cfg` (termasuk `ocr_free: bool`) | `common.js:177` |
| `CLIP_TYPE` | `u8` | `1` = Screenshot OCR, `2` = Local File OCR | `tray.js:82,88`, `main.js:220`, `common.js` |
| `dialog` | `bool` | Guard lock saat modal dialog aktif (`true`/`false`) | `tray.js:60,67`, `common.js:104,114` |
| `auth_status` | `bool` | Status izin Screen Recording (macOS; `true` di OS lain) | `main.js:293`, `tray.js:210` |

### 3.2 Struktur State & Entitas Domain

1.  **Download Item (**`**downloadList[]**` **di** `**src/main2.js:235-282**`**)**:
2.  **Capture Selection Canvas (**`**selectRectMeta**` **di** `**src/components/clip/controller/draw.js:49-60**`**)**:
3.  **OCR Result Payload (**`**cloud_ocr**` **/** `**paragraph_ocr**` **di** `**resultWindow.html:221-231**` **&** `**common.js:224-238**`**)**:
4.  **Domain Constants (**`**src/config/shared.js:1-62**`**)** — wajib direpresentasikan sebagai Rust `enum` / `bitflags`:
    *   `SortOrder`: `CreateDesc(0)`, `CreateAsc(1)`, `NameDesc(2)`, `NameAsc(3)`, `UpdateDesc(4)`, `UpdateAsc(5)`
    *   `UserTier`: `Normal(0)`, `Premium(1)`, `Business(2)`, `Prestige(3)`
    *   `FolderOp`: `CreateDir(1)`, `RenameDir(2)`, `RemoveDir(3)`, `MoveToDir(4)`, `CopyToDir(5)`, `MoveDirToDir(6)`, `CopyDirToDir(7)`
    *   `TeamPermission` (bitmask): `DirManager(1)`, `Upload(2)`, `SeeMine(4)`, `SeeOther(8)`, `Download(16)`, `Add(32)`, `Modify(64)`, `Delete(128)`, `Auth(256)`
    *   `SystemMsgStatus`: `Unread("0")`, `Read("1")`, `Deleted("2")`, `Confirmed("3")`, `Refused("4")`
    *   `ToastKind`: `Success("success")`, `Progress("progress")`, `Warning("orange_warn")`, `Error("error")`
    *   `SupportedImageFormats`: `.jpg`, `.jpeg`, `.png`, `.bmp`, `.gif`, `.svg` (plus `.webp`, `.psd`, `.tiff` di `util.isAssetTypeAnImage`)
    *   `LocaleId`: `zh-cn`, `en-us` (default fallback), `zh-tw` (43 key UI terobservasi di `src/locales/*.json`) + `id-id` (tambahan clean-room opsional).

### 3.3 Rancangan Model Persistensi Clean-Room untuk `PindainApp` (SQLite + JSON)

Karena aplikasi target mengandalkan web server untuk daftar dokumen `v4.camscanner.com/file/recent`, `PindainApp` menambahkan penyimpanan lokal penuh via `**rusqlite**` **(**`**bundled**`**)** + file konfigurasi JSON untuk menggantikan peran backend remote dalam mode _offline-first_:

*   **SQLite (**`**pindain.db**`**)**: Tabel `folders` (`id`, `parent_id`, `name`, `created_at`, `updated_at`), `documents` (`id`, `folder_id`, `title`, `tags_json`, `page_count`, `created_at`, `updated_at`, `thumbnail_path`), `pages` (`id`, `document_id`, `order_index`, `source_path`, `processed_path`, `filter_mode`, `rotation_deg`, `crop_quad_json`, `ocr_text`), `export_jobs` (`id`, `file_name`, `target_path`, `total_bytes`, `written_bytes`, `status`, `created_at`).
*   **Config JSON (**`**settings.json**`**)**: `save_path`, `locale`, `device_id`, `viewport_mode`, `api_base_url_override`, `offline_mode`, `ocr_provider`.

---

## 4\. Integrasi Eksternal, Protokol Jaringan & Kontrak IPC

### 4.1 Kontrak IPC Electron (`preload.js`, `main2.js`, `main.js`, `draw.js`, `home/index.js`, `common.js`, `resultWindow.js`)

Bukti REA (`ev_7bc418db...` & `ev_363e0dc2...`): `29` operasi IPC, `15` nama channel literal, `21` handler listener.

| Channel IPC | Arah | Payload / Parameter | Handler & Lokasi Sumber |
| --- | --- | --- | --- |
| `maxSize-window` | Renderer → Main | _(kosong)_ | Resize ke `1280 × workAreaHeight`, center, kirim `enter-screen` (`src/main2.js:295`, `src/main.js:199`) |
| `minSize-window` | Renderer → Main | _(kosong)_ | Resize ke `520 × workAreaHeight`, center (`src/main2.js:343`, `src/main.js:203`) |
| `reSize-window` | Renderer → Main | `(width, height)` | Resize & center (`src/main2.js:347`, `src/main.js:207`) |
| `open-window` | Renderer → Main | `(url)` | Buka tautan di browser eksternal via `shell.openExternal` (`src/main2.js:292`, `src/main.js:196`) |
| `openFolder` | Renderer → Main | `(filePath)` | Sorot file di file manager via `shell.showItemInFolder` (`src/main2.js:289`) |
| `open-savePath` | Renderer → Main | `(platform, fileName)` | Buka `savePathMain` atau langsung `createDownload()` jika `platform == 'convertList2'` (`src/main2.js:302`) |
| `close-savePath` | Renderer → Main | _(kosong)_ | Tutup modal `savePathMain` (`src/main2.js:313`) |
| `btnDownload-savePath` | Renderer → Main | _(kosong)_ | Persist `savePath`, tutup modal, buka `createDownload()` (`src/main2.js:317`) |
| `openDir-savePath` | Renderer → Main | _(kosong)_ | Buka OS folder picker, kirim balik `btn-savePath(selectedPath)` (`src/main2.js:330`) |
| `user-info` | Renderer → Main | `{ token, isDomestic }` | Simpan `token` & `isDomestic` ke store (`src/main.js:212`) |
| `open-innerWindow` | Renderer → Main | `{ imgData, ocrUserText }` | Tutup capture/main, buka Result Window (`src/main.js:219`, `home/index.js:38`, `draw.js:284`) |
| `async-msg` | Renderer → Main | `{ imgData, ocrUserText }` | Alias di `main2.js:351` untuk membuka Result Window |
| `open-dialog` | Renderer → Main | `{ message, type }` | Tutup overlay capture, tampilkan dialog peringatan/login/upgrade (`src/main2.js:355`, `src/main.js:232`) |
| `clip` | Renderer → Main | `{ type: "close" | "clip" | "upload", msg }` | Kontrol mode screen-clip/upload/close (`src/main2.js:359`, `src/main.js:236`) |
| `enter-screen` / `leave-screen` | Main → Renderer | _(kosong)_ | Notifikasi mode fullscreen/Windows (`src/main2.js:197-203`) |
| `DestTopDownloadReady` | Main → DownloadWin | `downId` | Inisialisasi item unduhan aktif (`src/main2.js:217`, `download/index.html:146`) |
| `DestTopDownload` | Main → DownloadWin | `downloadList[]` | Pembaruan progres real-time (`src/main2.js:257,270,280`, `download/index.html:155`) |
| `downloadi18n` | Main → DownloadWin | `locales` | Injeksi string terlokalisasi (`src/main2.js:61`) |
| `download-savePath` | Main → MainWin | `downloadForm` | Konfirmasi origin platform ke `mainWin` (`src/main2.js:62`) |
| `btnDefult-savePath` / `i18n-savePath` / `filename-savePath` / `btn-savePath` | Main → SavePathWin | `path` / `locales` / `fileName` | Sinkronisasi state dialog simpan (`src/main2.js:95-97,337`) |
| `pageData` / `update-pageData` / `error-pageData` / `loading-start` | Main → Views | `{ imgData, ocrUserText, locales, locale }` | Siklus muat data Home, Auth, dan Result Window (`src/main.js:64`, `tray.js:199`, `resultWindow.js:35-48`) |
| `capture` | Main → ClipWin | `{ screenImgUrl, width, height, scaleFactor }` | Kirim snapshot layar ke canvas `Draw` (`tray.js:158`, `clip.html:103`) |

### 4.2 Protokol HTTP & Endpoint API Terpetakan

**Aturan Protokol Request (**`**src/core/request/index.js**` **&** `**interceptors/***`**)**:

*   **Query Cache Buster**: Untuk setiap `GET`, interceptor menyuntikkan parameter `t=<epoch_ms>`.
*   **Serializer Query**: `qs` dengan `allowDots: true`, `arrayFormat: 'brackets'`, pengurutan kunci `localeCompare` (A–Z).
*   **Encoding Body** `**POST**`:
    *   Key diawali `OLD_*`: `Content-Type: application/x-www-form-urlencoded` (serialized via `qs`).
    *   Key lainnya (`OAPI`, `SAPI_*`, `PAPI`, dll.): `Content-Type: text/plain;charset=UTF-8` (body `String` mentah untuk data gambar base64, atau `JSON.stringify(data)` untuk objek, atau `Blob` apa adanya).
*   **Error Header Mapping**: Interceptor response mengekstrak `response.data.errcode`, `response.data.message`, serta header custom `x-is-error-code` (`"105"` = token invalid/expired → pemicu login).

**Inventaris Endpoint Aktif (**`**online**` **di** `**src/config/online/api.js**` **&** `**src/config/index.js**`**)**:

| Service Key | Base URL (`online`) | Base URL (`test`/`dev` sandbox) | Endpoint & Method Terobservasi | Sumber |
| --- | --- | --- | --- | --- |
| **Main Web App** | `https://v4.camscanner.com/file/recent` | `http://v4-sandbox.camscanner.com` | `BrowserWindow.loadURL(...)` | `src/main2.js:191`, `src/config/index.js:22,34` |
| `OLD_WEB_API_USER` | `https://v3.camscanner.com/api` | `https://v3-sandbox.camscanner.com/api` | `POST /setUserAttribute` (`attribute='reg_device'`, `client_app`, `device_id`, `value`)  
`POST /queryProperty` (`token`, `device_id`, `property='screenshot_count'`, `client_app`, `time_zone`) | `clip.js:4-12,29-31`, `common.js:33-39` |
| `OAPI` | `https://open.camscanner.com/sync/` | `https://open-sandbox.camscanner.com/sync/` | `GET /get_cs_cfg` (`platform`, `upload_time`)  
`POST /web/cloud_ocr?type=paragraph&token=...` (atau `&device_id=...`, body: base64 image) | `clip.js:13-21,32-42` |
| `SAPI_DOMESTIC` / `SAPI_FOREIGN` | `https://cs8.intsig.net/sync` / `https://d82.intsig.net/sync` | `https://cs1-sandbox.intsig.net/sync` / `https://cs2-sandbox.intsig.net/sync` | `POST /cloud_ocr?type=screenshot&token=...` (body: base64 image) | `clip.js:44-48` |
| `PAPI` | `https://api-cs.intsig.net/purchase/` | `https://api-cs-sandbox.intsig.net/purchase/` | `GET /cs/query_property` (`token`, `property_id='cs_vip|ocr_count'`) | `clip.js:22-28`, `common.js:182-185` |
| `UBD_LOGGER` | `https://webcs-ubd.intsig.net` | `https://webcs-ubd-sandbox.intsig.net` | Telemetry `@ccint/flogger` (`appName: 'electron-camscanner'`) | `src/core/flog.js:4-12` |
| **Auth / Portal Web** | `https://v4.camscanner.com/user/login`  
`https://v4.camscanner.com/premium/index` | — | Dibuka eksternal (`shell.openExternal`) atau internal `loadURL` | `common.js:117-123`, `main.js:192` |
| **Konfigurasi Domain Lain (Tersedia di** `**api.js**`**)** | `UAPI`, `API_QR_LOGIN`, `API_SYNC_*`, `API_MSG_*`, `TAPI_*`, `DAPI`, `WXMP_*`, `*_HW` | _(varian sandbox di_ `_test/api.js_`_)_ | Dideklarasikan di peta `config.api` untuk modul web v3/v4 | `src/config/online/api.js:1-27` |

> \[!NOTE\]  
> Dalam reimplementasi `PindainApp` Fase 4, seluruh endpoint di atas dimodelkan sebagai `ApiEndpointConfig` yang dapat dikonfigurasi dan di-mock/dialihkan, sementara mesin **OCR lokal / pemindaian & penyimpanan dokumen** beroperasi secara _local-first_ tanpa memerlukan akun/server IntSig agar aplikasi langsung berfungsi penuh secara offline.

---

## 5\. Cetak Biru UI/UX (_Pixel & Layout Parity Blueprint_)

### 5.1 Palet Warna (Kode HEX Eksak dari CSS, JS & Lottie)

| Token Semantik | Nilai HEX / RGBA | Penggunaan Terobservasi | Lokasi Bukti |
| --- | --- | --- | --- |
| `color-brand-primary` | `#19BCAA` | Tombol utama (_Screenshot OCR_, _Copy_, _Open Folder_), border tombol outline, border seleksi kanvas `2px`, judul nama file unduhan, progress bar fill, animasi Lottie | `home/index.html:42,49,52`, `draw.js:146`, `check.svg`, `download/index.html:39,63,85`, `resultWindow.html:39`, `loading_2020.10.27.json` |
| `color-brand-hover` | `#16A898` | State hover tombol primary & outline | `home/index.html:46,56,57`, `resultWindow.html:49` |
| `color-action-blue` | `#45A6F8` | Tombol konfirmasi utama (_OK_) pada Save Path Dialog | `savePath/index.html:117,118` |
| `color-action-blue-hover` | `#2A97F0` | State hover tombol biru konfirmasi | `savePath/index.html:122` |
| `color-danger-close` | `#FF5348` | Ikon silang (`X`) pembatalan pada toolbar capture | `src/assets/close.svg` |
| `color-error-text` | `#FF6F6F` | Teks judul & deskripsi toast error, ikon `err-tip.svg` & `close-red.svg` | `toast.css:32`, `resultWindow.html:161`, `err-tip.svg`, `close-red.svg` |
| `color-error-bg` | `#FFDEDE` | Latar banner/toast error | `toast.css:2`, `resultWindow.html:128` |
| `color-error-border` | `#FFC3C3` | Border `1px solid` toast error | `toast.css:3`, `resultWindow.html:129` |
| `color-text-primary` | `#212121` | Tipografi utama (judul tip, teks hasil OCR, nama file, input path) | `home/index.html:37`, `auth.html:21`, `savePath/index.html:44,69`, `resultWindow.html:101` |
| `color-text-secondary` | `#5A5A5A` | Teks sekunder, label _Download to:_, tombol sekunder, teks drag-area | `home/index.html:95`, `download/index.html:45`, `savePath/index.html:55,86,108` |
| `color-text-toolbar` | `#343434` | Teks toolbar capture | `clip.html:62` |
| `color-border-neutral` | `#CCCCCC` | Border input/tombol netral (`1px solid`) & border putus-putus drag-area (`4px dashed`) | `home/index.html:87`, `savePath/index.html:66,83,107` |
| `color-bg-surface` | `#FFFFFF` | Latar utama window, panel editor kanan, input/tombol putih, teks di atas tombol aksi | `home/index.html:19,50,75`, `resultWindow.html:30,98` |
| `color-bg-canvas` | `#F5F6F7` | Latar panel pratinjau gambar kiri pada Result Window | `resultWindow.html:77` |
| `color-bg-toolbar` | `#F5F5F5` | Latar toolbar mengambang pada overlay capture | `clip.html:64` |
| `color-bg-hover-subtle` | `#F4F4F4` | State hover tombol _Browse_ & _Cancel_ | `savePath/index.html:91,113` |
| `color-bg-track` | `#F1F1F1` | Track latar progress bar unduhan | `download/index.html:52` |
| `color-overlay-scrim` | `rgba(0, 0, 0, 0.4)` | Scrim gelap penuh pada layar saat screen-capture aktif | `clip.html:36` |
| `color-toast-dark` | `rgba(0, 0, 0, 0.8)` | Pill notifikasi _"Copied to ClipBoard"_ (`#000000`, `opacity: 0.8`) | `resultWindow.html:63-65` |
| `shadow-card-preview` | `0 0 16px 0 rgba(0, 0, 0, 0.16)` | Bayangan pratinjau gambar di panel kiri Result Window | `resultWindow.html:89` |
| `shadow-toolbar` | `0 0 20px rgba(0, 0, 0, 0.4)` | Bayangan toolbar mengambang capture | `clip.html:69` |
| `shadow-error-toast` | `0 2px 6px 0 rgba(254, 53, 53, 0.12)` | Bayangan banner error | `toast.css:4`, `resultWindow.html:130` |

### 5.2 Tipografi & Skala Jarak

*   **Font Stack**: `'PingFangSC-Regular', 'PingFang SC', -apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans', sans-serif` (dengan bobot `400` Regular, `500` Medium, `600` Semibold; monospace/toolbar fallback `Arial, Consolas, sans-serif`).
*   **Skala Ukuran Teks**:
    *   `32px` (Semibold): Teks overlay drag-and-drop (`#5A5A5A`).
    *   `20px` (Medium): Heading/tip utama di Home & Auth (`#212121`).
    *   `16px` (Regular/Semibold): Label tombol utama, isi editor OCR, nama file di download progress.
    *   `14px` (Regular/Medium/Bold): Label form Save Path, heading `<h5>` di editor hasil OCR, judul toast error, toast copy, tombol aksi modal.
    *   `12px` (Regular): Sub-label shortcut `Command+1` / `Ctrl+1`, deskripsi toast error, badge dimensi seleksi (`200*200`), teks kecepatan unduhan.
*   **Radius & Spacing Standar**:
    *   Border radius tombol & input: `2px`; toast error & toolbar capture: `4px`; progress bar track/fill: `5px`.
    *   Jarak standar: margin horizontal dialog `40px`, gap antar item vertikal `20px`, gap antar tombol modal `24px`, gap tombol home `8px` (`0 4px`).

### 5.3 Spesifikasi Tata Letak Per Tampilan

1.  **Workspace Utama (**`**main2.js**` **—** `**520px**` **Compact ↔** `**1280px**` **Expanded)**:
    *   _Desktop Compact (_`_520px_`_)_: Tata letak vertikal padat dengan topbar draggable, daftar dokumen terbaru (_Recent_), tombol cepat _Import / Scan / OCR_, serta status folder.
    *   _Desktop Expanded (_`_1280px_`_)_: Tata letak multi-kolom (Sidebar navigasi kiri `~220px` + Toolbar & Filter atas + Grid/List Kartu Dokumen di tengah + Inspector/Preview kanan), berpindah mulus melalui aksi toggle ukuran (`maxSize-window` / `minSize-window`).
2.  **Home Launcher (**`**home/index.html**` **—** `**1024 × 768**`**)**:
    *   Kolom terpusat vertikal (`text-align: center`, `background: #FFFFFF`), wilayah window draggable (`-webkit-app-region: drag` kecuali elemen interaktif).
    *   Ilustrasi vektor atas (`720 × 300`, `margin-top: 153px` pada ukuran penuh) → Teks tip `20px` (`margin-top: 32px`) → Baris Flexbox 2 tombol `180 × 48px` (`margin-top: 32px`, gap `8px`): tombol kiri solid `#19BCAA` (2 baris: judul `16px` + label shortcut `12px`) dan tombol kanan outline `1px solid #19BCAA`.
    *   Overlay penuh `.drag-area` (`4px dashed #CCCCCC`, `rgba(175,175,175,0.1)`).
3.  **Screen Capture & Crop Selector (**`**clip.html**`**)**:
    *   Lapisan tumpuk penuh layar: `.bg` (snapshot layar) → `.mask` (`rgba(0,0,0,0.4)`) → `.rect` (area seleksi tajam berbingkai `2px solid #19BCAA`) → `.toolbar` mengambang (`108 × 36px`, radius `4px`, background `#F5F5F5`, padding `5px 10px`, berisi 2 tombol ikon `42 × 24px`: Cancel `#FF5348` & Confirm `#19BCAA`).
4.  **Result Window Split-View (**`**resultWindow.html**` **—** `**1024 × 768**`**,** `**min 668 × 610**`**)**:
    *   Flexbox horizontal 2 kolom setara (`flex: 1`):
        *   **Panel Kiri (**`**.left**`**)**: Latar `#F5F6F7`, gambar dokumen terpusat (`max 100% - 40px`) dengan shadow `0 0 16px rgba(0,0,0,0.16)`.
        *   **Panel Kanan (**`**#lottie-container**`**)**: Latar `#FFFFFF`, padding teks `40px 20px 0 20px`, area editor tinggi `calc(100% - 104px)`, footer aksi tinggi `64px` dengan tombol **Copy** (`100 × 36px`, `#19BCAA`, `bottom: 14px; right: 24px`).
    *   **Animasi Loading**: Lottie SVG `loading_2020.10.27.json` (`30 fps`, `40 frame`, warna `#19BCAA`) di tengah panel kanan selama proses OCR berlangsung.
    *   **Floating Pill & Banner**: Toast _"Copied to ClipBoard"_ di tengah (`rgba(0,0,0,0.8)`, `padding: 10px 22px`, muncul `2000 ms`); Banner error mengambang di atas (`top: 13px`, `height: 56px`, `#FFDEDE`, ikon `52px` kiri + kolom teks `302px` + tombol close `44px` kanan).
5.  **Save Path Dialog (**`**savePath/index.html**` **—** `**528 × 300**`**)**:
    *   Flex column terpusat (`margin: 0 40px`), 3 baris (`margin-bottom: 20px`):
        *   Baris 1: Ikon folder `23px` + nama file `14px` ellipsis (`max-width: 300px`).
        *   Baris 2: Label _Download to:_ + kotak path (`height: 32px`, `border: 1px solid #CCCCCC`, `flex: 1`) + tombol _Browse_ (`76 × 32px`, `margin-left: 24px`).
        *   Baris 3 (rata kanan): Tombol _Cancel_ (`100 × 36px`, outline `#CCCCCC`, `margin-right: 24px`) + tombol _Confirm_ (`100 × 36px`, `#45A6F8` solid).
6.  **Download Progress Dialog (**`**download/index.html**` **—** `**558 × 228**`**)**:
    *   Flex terpusat (`width: 90%`) dengan 4 state eksklusif:
        *   `ready`: Teks terpusat _"File is being prepared"_.
        *   `download`: Nama file (`16px` bold `#19BCAA`) + status (`14px` `#5A5A5A`) + track progress (`height: 8px`, `#F1F1F1`, radius `5px`, fill `#19BCAA` atau animasi `.totalNone` `2s linear infinite`) + kecepatan & ukuran (`KB/s - offset / total`).
        *   `done`: Ikon centang `44 × 44px` + pesan selesai + tombol _Open Directory_ (`140 × 44px`, `#19BCAA`).
        *   `falied`: Ikon peringatan `44 × 44px` + pesan gagal.
7.  **Aset Ikon & Ilustrasi Clean-Room**:
    *   `check.svg` (`24×24`, `#19BCAA`), `close.svg` (`24×24`, `#FF5348`), `close-red.svg` (`20×20`, `#FF6F6F`), `err-tip.svg` (`20×20`, `#FF6F6F`).
    *   Ilustrasi _Home Hero_ (`main-bg.png`), _Folder Icon_ (`dir.png`), _Status Success/Warning_ (`success.png`/`warning.png`), dan _Permission Guide_ (`auth*.png`) digambar ulang sebagai vektor SVG clean-room dengan warna dan komposisi setara tanpa menyalin aset bitmap IntSig.

---

## 6\. Matriks Adaptasi Multi-Platform (`Dioxus 0.7.3`: Linux, Windows, macOS, Android, iOS)

| Komponen / Aspek | Desktop (`Linux`, `Windows`, `macOS`) | Mobile (`Android`, `iOS`) | Implementasi di `PindainApp` |
| --- | --- | --- | --- |
| **Tata Letak Workspace** | Compact `520px` ↔ Expanded `1280px` multi-panel (sidebar + grid/list + inspector) | Single-column fluid `100vw`, bottom navigation bar (4 tab: _Recent_, _Folders_, _Scan/OCR_, _Settings_), header ringkas | CSS `@media (max-width: 767px)` + `env(safe-area-inset-top/bottom)` + signal `ViewportMode` |
| **Target Sentuh & Interaksi** | Klik mouse, hover states (`#16A898`, `#F4F4F4`), drag-and-drop file, klik kanan | Touch target minimal `48×48 px`, swipe/tap, pinch/pan pada pratinjau dokumen, tombol _Capture / Gallery_ | CSS responsive sizing + `PlatformHost` gesture/input handlers |
| **Sumber Dokumen & Capture** | Screen capture region (`Crop Canvas`), Drag-and-drop, File Dialog (`jpg/png/bmp/pdf`) | Kamera perangkat / Photo Library / Android Storage Access Framework (SAF) / iOS Document Picker | Trait `PlatformHost::pick_document_files()` & `PlatformHost::capture_screen_or_camera()` |
| **Result Window Split-View** | Split horizontal kiri (gambar) + kanan (teks hasil OCR) | Split vertikal atas (gambar terlipat/expandable) + bawah (teks editable) + sticky CTA bar | Flex direction `row` (`>= 768px`) → `column` (`< 768px`) |
| **Save Path & Export** | Modal folder picker native + tombol _Open Directory_ | Export ke _Downloads_ / _MediaStore_ / sistem _Share Sheet_ | Trait `PlatformHost::export_file()` & `open_containing_folder()` |
| **Penyimpanan Lokal** | `directories::ProjectDirs` (`~/.local/share/pindain`, `%APPDATA%`, `~/Library/Application Support`) | App sandbox internal files dir (`filesDir` Android / `NSDocumentDirectory` iOS) | `rusqlite` (`bundled`) + `PlatformHost::app_data_dir()` |
| **Shortcut & Navigasi** | Menu bar + keyboard shortcuts (`Ctrl/Cmd+1`, `Ctrl/Cmd+2`, `Esc`, `Ctrl/Cmd+N`) | Tombol back sistem Android (`BackHandler`), swipe-back iOS | Event keyboard global/window di Desktop + router stack di Mobile |

---

## 7\. Peta Modul Rust Target (`PindainApp` untuk Fase 2–4)

```
PindainApp/
├── Cargo.toml                  # Crate hybrid [lib] (rlib, cdylib, staticlib) + [[bin]], Dioxus 0.7.3 (desktop/mobile)
├── Dioxus.toml                 # Konfigurasi asset bundler & target Desktop/Android/iOS
├── SPECIFICATION.md            # Dokumen spesifikasi ini (Fase 1)
├── assets/
│   └── styles/
│       ├── tokens.css          # Variabel CSS HEX, tipografi, radius, shadow, animasi
│       └── app.css             # Layout Desktop + responsive Mobile + safe-area insets
└── src/
    ├── main.rs                 # Entrypoint Desktop (Linux/Windows/macOS)
    ├── lib.rs                  # Root aplikasi Dioxus, android_main / mobile entrypoint & re-exports
    ├── models/                 # Document, Page, Folder, DownloadItem, SelectionRect, OcrResult, SharedEnums, Locale
    ├── state/                  # AppState, NavigationRoute, ViewportMode, Undo/History, Async Task dispatch
    ├── services/               # PlatformHost trait (+ impl OS), SqliteStorage, ImagePipeline, PdfExporter, ApiClient
    └── ui/                     # Theme constants, SVG clean-room components, Views (Workspace, Home, CaptureCrop, ResultStudio, SaveModal, DownloadModal, AuthGuide, Settings)
```

```
OcrParagraphResponse {
  position_detail: Vec<ParagraphBlock { lines: Vec<TextLine { text: String }> }>
}
```

```
SelectionRect {
  x: f64, y: f64, startX: f64, startY: f64, w: f64, h: f64,
  drawing: bool, dragging: bool,
  rgba_data: Option<Buffer>, base64_data: Option<String>
}
```

```
DownloadItem {
  downId: u64 (timestamp ms),
  fileName: String,
  total: u64 (bytes, 0 jika indeterminate),
  offset: u64 (bytes terunduh),
  speedBytes: u64 (delta bytes per tick),
  path: Option<String>,
  download: enum { Ready("ready"), Downloading("download"), Done("done"), Failed("falied") }
}
```