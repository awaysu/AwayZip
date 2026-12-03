# AwayZip

用 Rust 寫的跨平台壓縮／解壓縮工具（Windows / macOS / Linux），介面使用 egui。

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

- **左邊**：檔案總管，可選磁碟和資料夾，欄位為「名稱、大小、類型、修改日期」，點欄位標題可排序。
- **右邊**：壓縮檔內容。在左邊點選壓縮檔時，會先跳出小視窗詢問要不要顯示內容。小視窗下方的「每次都直接顯示內容，不再詢問」預設不勾選；勾選後，之後點選壓縮檔會直接顯示內容（可在「關於」裡改回來）。
  連按兩下右邊的資料夾可以進入，連按兩下檔案會解到暫存資料夾並用預設程式開啟。
- **工作列**：
  - **壓縮成檔案**：輸入壓縮檔名稱，選擇格式（預設 zip）和壓縮等級（預設一般）。選 7z 時可再設定密碼和分割大小（預設不加密、不分割）。
  - **解壓縮到**：用類似檔案總管的資料夾選擇器選擇位置。若在右邊選了項目，就只解壓縮選取的項目。
  - **測試**：檢查壓縮檔是否完整（CRC）。
  - **刪除**：左邊會把檔案移到資源回收筒；右邊會從壓縮檔刪除項目（支援 ZIP、7z、TAR 系列）。
  - **尋找**：可在目前資料夾（含子資料夾）或壓縮檔內容中搜尋，支援 `*`、`?` 萬用字元。
  - **關於**：版本、格式說明，以及安裝或移除右鍵選單。
- 快速鍵：`Delete` 刪除、`Backspace` 回上一層、`Enter` 開啟、`Ctrl+A` 全選、`Ctrl+F` 尋找、`F5` 重新整理。
- 可以把檔案拖曳到視窗上：拖曳壓縮檔會開啟它，拖曳其他檔案會開啟壓縮對話框。

## 右鍵選單

| 對象 | 選單項目 |
|---|---|
| 檔案、資料夾 | **用AwayZip壓縮**（開啟「壓縮成檔案」對話框）<br>**用AwayZip壓縮成 "名稱.zip"** |
| 壓縮檔 | **用AwayZip解壓縮**（開啟「解壓縮到」對話框）<br>**用AwayZip解壓縮到這**（解壓縮到壓縮檔所在的資料夾） |

「名稱」的規則：選取一個項目時用它的名稱（檔案會去掉副檔名）；選取多個項目時用上層資料夾的名稱。名稱已存在時會自動加上 ` (2)`。

安裝方式：在「關於」按「加入右鍵選單」，或執行 `awayzip --register`（移除：`awayzip --unregister`）。

- **Windows**：使用殼層擴充 `awayzip_shell.dll`，所以選單能顯示實際的檔名。只寫入目前使用者的登錄（HKCU），不需要系統管理員權限。Windows 11 請在右鍵選單點「顯示其他選項」或按 `Shift+F10`。`awayzip_shell.dll` 必須和 `awayzip.exe` 放在同一個資料夾。
- **Linux**：Nautilus（指令稿子選單）、Nemo、Dolphin。只有 Nemo 能動態顯示檔名，其他檔案管理員顯示「用AwayZip壓縮成 zip」。
- **macOS**：Finder 的「快速動作」，選單一樣是固定文字。

## 編譯

需要 Rust 1.88 以上，以及 C/C++ 編譯器（unRAR、zstd、liblzma 是 C/C++ 程式庫）。

```sh
cargo build --release --workspace
```

產生的檔案：

- Windows：`target/release/awayzip.exe`、`target/release/awayzip_shell.dll`
- macOS / Linux：`target/release/awayzip`

Linux 還需要安裝 X11/Wayland 開發套件，例如 Debian/Ubuntu：

```sh
sudo apt install build-essential libxkbcommon-dev libwayland-dev libxcursor-dev libxrandr-dev libxi-dev
```

中文字型會自動載入系統字型：Windows 用微軟正黑體，macOS 用蘋方，Linux 用 Noto Sans CJK 或文泉驛。

## 命令列

```text
awayzip [路徑]                       開啟主視窗（路徑是壓縮檔時直接顯示內容）
awayzip --compress <檔案…>           「壓縮成檔案」對話框
awayzip --compress-zip <檔案…>       直接壓縮成 <名稱>.zip
awayzip --extract <壓縮檔…>          「解壓縮到」對話框
awayzip --extract-here <壓縮檔…>     解壓縮到壓縮檔所在的資料夾
awayzip --register | --unregister    安裝／移除右鍵選單

# 自動化與測試用
awayzip --cli-list <壓縮檔> [密碼]
awayzip --cli-test <壓縮檔> [密碼]
awayzip --cli-extract <壓縮檔> <目的地> [密碼]
awayzip --cli-compress <zip|7z|tar|tar.gz|tar.bz2|tar.xz|tar.zst> <等級0-5> <輸出> <來源…> [--password 密碼] [--split 位元組]
awayzip --cli-delete <壓縮檔> <項目…>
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
  fonts.rs             載入中文字型
  shell_integration.rs 右鍵選單安裝（Windows / Linux / macOS）
  archive/
    mod.rs             格式判斷、共用工具、安全路徑處理
    zipfmt.rs  sevenz.rs  tarfmt.rs  rar.rs  iso.rs  multivol.rs
shell_ext/             Windows 右鍵選單 DLL（IContextMenu）
  examples/menu_test.rs  不透過檔案總管直接測試 DLL
```

## 安全性

解壓縮時會擋下 `../` 路徑穿越、絕對路徑和磁碟代號，所有檔案一定會寫在目的資料夾裡面。

## 授權注意事項

- RAR 解壓縮使用 RARLAB 的 unRAR 原始碼（透過 `unrar` crate）。它的授權允許解壓縮，但禁止用來開發 RAR 壓縮器，而且與 GPL 不相容。
- 其他格式與使用的程式庫都是開放格式，採用 MIT、BSD、Apache 或 Public Domain 等寬鬆授權。
