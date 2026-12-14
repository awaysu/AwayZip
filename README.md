# AwayZip

用 Rust 寫的跨平台壓縮／解壓縮工具（Windows / macOS / Linux），介面使用 egui。

## 下載安裝

到 [Releases](https://github.com/awaysu/AwayZip/releases) 下載：

| 平台 | 檔案 | 說明 |
|---|---|---|
| Windows | `AwayZip-Setup-x.y.z.exe` | 安裝給目前使用者，不需要系統管理員權限；可選擇加入右鍵選單、桌面捷徑 |
| Windows | `AwayZip-x.y.z-windows-portable.zip` | 免安裝版，解壓縮後直接執行 `AwayZip.exe` |
| macOS | `AwayZip-x.y.z-macOS.dmg` | Universal（Apple Silicon 與 Intel），已簽章並經 Apple 公證 |
| Linux | `awayzip_x.y.z_amd64.deb`、`awayzip-x.y.z-1.x86_64.rpm` | Debian/Ubuntu、Fedora/openSUSE |

## 支援格式

| 格式 | 壓縮 | 解壓縮 | 備註 |
|---|:-:|:-:|---|
| ZIP | ✅ | ✅ | 可讀取 AES、ZipCrypto 加密；非 UTF-8 檔名依系統字碼頁解碼（繁中 Windows 為 Big5） |
| 7z | ✅ | ✅ | LZMA2；可設定 AES-256 密碼（檔名一併加密）與分割大小（`.7z.001`、`.002`…） |
| TAR | ✅ | ✅ | |
| TAR.GZ / TAR.BZ2 / TAR.XZ / TAR.ZST | ✅ | ✅ | |
| GZ / BZ2 / XZ / ZST（單一檔案） | — | ✅ | |
| RAR（含 RAR5、多卷、加密） | — | ✅ | 使用 RARLAB unRAR 原始碼，依授權只能解壓縮 |
| ISO | — | ✅ | 支援 UDF（Windows 安裝光碟、DVD）、Joliet、ISO 9660 |

壓縮等級：僅儲存／最快／快／一般／佳／最佳（預設「一般」）。

## 介面

傳統 Windows 桌面程式的版面，啟動時視窗最大化：上方是選單列（檔案、命令、選項、說明）和大圖示工作列，下方是狀態列（選取數量、壓縮檔格式與壓縮率）。兩邊清單都可以按右鍵叫出選單。

- **左邊**：檔案總管。位址列有「上一層」「桌面」「下載」「重新整理」按鈕、磁碟選單、路徑欄，最右邊的「…」會開啟系統的「瀏覽資料夾」對話框。預設只列出資料夾和壓縮檔，按工作列的「顯示全部檔案」可以列出所有檔案。欄位為「名稱、大小、類型、修改日期」，點欄位標題可排序。
- **右邊**：壓縮檔內容。在左邊點選壓縮檔時，會先跳出小視窗詢問要不要顯示內容。小視窗下方的「每次都直接顯示內容，不再詢問」預設不勾選；勾選後，之後點選壓縮檔會直接顯示內容（可在「設定」裡改回來）。
  連按兩下右邊的資料夾可以進入，連按兩下檔案會解到暫存資料夾並用預設程式開啟。
- **工作列**：
  - **壓縮成檔案**：輸入壓縮檔名稱，選擇格式（預設 zip）和壓縮等級（預設一般）。選 7z 時可再設定密碼和分割大小（預設不加密、不分割）。
  - **解壓縮到**：輸入目的地路徑，或按「…」用系統對話框選資料夾。「先建立資料夾再解壓縮至裡面」（預設勾選）會建立和壓縮檔同名的資料夾。覆寫方式預設為「覆寫已存在的檔案-先詢問」：遇到相同檔名時可選覆寫、略過或取新名稱（`aaa.zip` → `aaa_1.zip`），也可以讓後續檔案都照同一種方式處理；另外可選直接覆寫或直接略過。若在右邊選了項目，就只解壓縮選取的項目。
  - **測試**：檢查壓縮檔是否完整（CRC）。
  - **刪除**：左邊會把檔案移到資源回收筒；右邊會從壓縮檔刪除項目（支援 ZIP、7z、TAR 系列）。
  - **尋找**：可在目前資料夾（含子資料夾）或壓縮檔內容中搜尋，支援 `*`、`?` 萬用字元。
  - **顯示全部檔案**：切換左邊清單要列出全部檔案，或只列出資料夾和壓縮檔（設定會記住）。
  - **設定**：介面語言（繁體中文／English）、點選壓縮檔時是否直接顯示內容、安裝或移除檔案總管右鍵選單。
  - **關於**：版本、編譯時間、作者、下載與原始碼網址、支援格式、著作權、第三方元件授權與商標聲明。
- **檢查更新**：在「說明」選單或「關於」視窗按「檢查更新」，會向 awaysu.cc 查詢最新版本，有新版時顯示更新說明和下載頁連結。只有按下時才會連線，啟動時不會自動查詢。
- 快速鍵：`Delete` 刪除、`Backspace` 回上一層、`Enter` 開啟、`Ctrl+A` 全選、`Ctrl+F` 尋找、`F5` 重新整理。
- 可以把檔案拖曳到視窗上：拖曳壓縮檔會開啟它，拖曳其他檔案會開啟壓縮對話框。

## 右鍵選單

| 對象 | 選單項目 |
|---|---|
| 檔案、資料夾 | **用AwayZip壓縮**（開啟「壓縮成檔案」對話框）<br>**用AwayZip壓縮成 "名稱.zip"** |
| 壓縮檔 | **用AwayZip解壓縮**（開啟「解壓縮到」對話框）<br>**用AwayZip解壓縮到這**（解壓縮到壓縮檔所在的資料夾） |

「名稱」的規則：選取一個項目時用它的名稱（檔案會去掉副檔名）；選取多個項目時用上層資料夾的名稱。名稱已存在時會自動加上 ` (2)`。

安裝方式：在「設定」按「安裝」，或執行 `AwayZip --register`（移除：`AwayZip --unregister`）。

- **Windows**：使用殼層擴充 `AwayZipShell.dll`，所以選單能顯示實際的檔名。只寫入目前使用者的登錄（HKCU），不需要系統管理員權限。Windows 11 請在右鍵選單點「顯示其他選項」或按 `Shift+F10`。`AwayZipShell.dll` 必須和 `AwayZip.exe` 放在同一個資料夾。
- **Linux**：Nautilus（指令稿子選單）、Nemo、Dolphin。只有 Nemo 能動態顯示檔名，其他檔案管理員顯示「用AwayZip壓縮成 zip」。
- **macOS**：Finder 的「快速動作」，選單一樣是固定文字。

## 編譯

需要 Rust 1.88 以上，以及 C/C++ 編譯器（unRAR、zstd、liblzma 是 C/C++ 程式庫）。

```sh
cargo build --release --workspace
```

產生的檔案：

- Windows：`target/release/AwayZip.exe`、`target/release/AwayZipShell.dll`
- macOS / Linux：`target/release/AwayZip`

Linux 還需要安裝 X11/Wayland 開發套件，例如 Debian/Ubuntu：

```sh
sudo apt install build-essential libxkbcommon-dev libwayland-dev libxcursor-dev libxrandr-dev libxi-dev
```

中文字型會自動載入系統字型：Windows 用微軟正黑體，macOS 用蘋方，Linux 用 Noto Sans CJK 或文泉驛。

### 打包安裝檔

- **Windows**：用 NSIS 3：`makensis /DVERSION=1.0.5 /DSRC=<放 AwayZip.exe、AwayZipShell.dll、THIRD-PARTY-NOTICES.txt 的資料夾> installer\windows\AwayZip.nsi`
- **Linux**：`cargo install cargo-deb cargo-generate-rpm`，然後 `cargo build --release && cargo deb && cargo generate-rpm`（設定在 `Cargo.toml` 的 `[package.metadata.deb]`、`[package.metadata.generate-rpm]`）
- **macOS**：`installer/macos/build_dmg.sh`（建置 Universal 版、包成 `AwayZip.app`，可選擇簽章與公證，再做成 DMG）

圖示：工作列圖示在 `assets/toolbar/`，程式圖示的原始檔是 `assets/icon-src/app.png`（1024×1024）；改了以後執行 `python tools/gen_icons.py` 重新產生 `assets/app.png`、`.ico`、Linux 用的 png 和 macOS 的 iconset。

## 命令列

```text
AwayZip [路徑]                       開啟主視窗（路徑是壓縮檔時直接顯示內容）
AwayZip --compress <檔案…>           「壓縮成檔案」對話框
AwayZip --compress-zip <檔案…>       直接壓縮成 <名稱>.zip
AwayZip --extract <壓縮檔…>          「解壓縮到」對話框
AwayZip --extract-here <壓縮檔…>     解壓縮到壓縮檔所在的資料夾
AwayZip --register | --unregister    安裝／移除右鍵選單

# 自動化與測試用
AwayZip --cli-list <壓縮檔> [密碼]
AwayZip --cli-test <壓縮檔> [密碼]
AwayZip --cli-extract <壓縮檔> <目的地> [密碼]
AwayZip --cli-compress <zip|7z|tar|tar.gz|tar.bz2|tar.xz|tar.zst> <等級0-5> <輸出> <來源…> [--password 密碼] [--split 位元組]
AwayZip --cli-delete <壓縮檔> <項目…>
```

## 專案結構

```text
src/
  main.rs              進入點
  cli.rs               命令列參數
  app.rs               主視窗（左右兩欄、工作列、各種對話框）
  dialogs.rs           資料夾選擇器、壓縮、解壓縮、尋找對話框
  ops.rs               背景工作與進度
  config.rs            設定檔（%APPDATA%/AwayZip/config.json）
  platform.rs          磁碟清單、字碼頁、檔案類型名稱
  fonts.rs             載入介面字型與中文字型
  i18n.rs              介面語言（繁體中文／English）
  update.rs            檢查更新（awaysu.cc 軟體 API）
  theme.rs             配色與共用元件（工作列按鈕、分組框、對話框按鈕）
  icons.rs             圖示（工作列用 assets/toolbar/*.png，其餘是程式畫的向量圖示）
  shell_integration.rs 右鍵選單安裝（Windows / Linux / macOS）
  archive/
    mod.rs             格式判斷、共用工具、安全路徑處理
    zipfmt.rs  sevenz.rs  tarfmt.rs  rar.rs  iso.rs  multivol.rs
shell_ext/             Windows 右鍵選單 DLL（IContextMenu），選單文字依設定的語言顯示
  examples/menu_test.rs  不透過檔案總管直接測試 DLL
assets/                程式圖示、工作列圖示、Linux .desktop
installer/             Windows NSIS 腳本、macOS DMG 打包腳本
tools/                 gen_notices.py（THIRD-PARTY-NOTICES.txt）、gen_icons.py（程式圖示）
```

## 安全性

解壓縮時會擋下 `../` 路徑穿越、絕對路徑和磁碟代號，所有檔案一定會寫在目的資料夾裡面。

## 著作權與授權

作者：Chih-Wei Su (Awaysu)

AwayZip Copyright © 2026。著作權人名稱寫在 `src/app.rs` 的 `COPYRIGHT` 常數。

所有第三方元件的名稱、版本與授權都列在 `THIRD-PARTY-NOTICES.txt`，要跟執行檔放在一起散布。更新相依套件後，執行 `python tools/gen_notices.py` 重新產生。

RAR、WinRAR 是 Alexander Roshal 的商標；7-Zip 是 Igor Pavlov 的商標。AwayZip 與他們沒有任何關係。

### unRAR 授權條款（依其要求附上）

> UnRAR source code may be used in any software to handle RAR archives without limitations free of charge, but cannot be used to develop RAR (WinRAR) compatible archiver and to re-create RAR compression algorithm, which is proprietary. Distribution of modified UnRAR source code in separate form or as a part of other software is permitted, provided that full text of this paragraph, starting from "UnRAR source code" words, is included in license, or in documentation if license is not available, and in source code comments of resulting package.

### 注意事項

- RAR 解壓縮使用 RARLAB 的 unRAR 原始碼（透過 `unrar` crate）。它的授權允許解壓縮，但禁止用來開發 RAR 壓縮器，而且與 GPL 不相容。
- 其他格式與使用的程式庫都是開放格式，採用 MIT、BSD、Apache 或 Public Domain 等寬鬆授權。
