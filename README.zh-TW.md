# Mojidori

[English](README.md)

快速、輕量的開源文字編輯器。以 Mac 為主、跨平台，並把文字編碼放在第一位。

## 為什麼做這個

打開文字檔應該是一瞬間的事，舊編碼的檔案應該直接就能看，而且 App 用起來要像是你那台電腦原生的，不像從別的地方搬過來的。

Mojidori 就是「文字鳥」的意思。它守住三個承諾：

- **快。** 從啟動到可以打字遠不到一秒，打開文字檔比啟動 IDE 還快。
- **編碼優先。** 可靠地偵測編碼，並明確、無損地轉換 UTF-8（有無 BOM 皆可）、UTF-16、Big5、Shift_JIS、GB18030 等編碼。沒有亂碼，也不會默默弄壞內容。換行格式（LF、CRLF 與混用）會偵測、顯示，也可以轉換。
- **原生手感。** 選單、快速鍵和操作習慣符合 macOS 與 Windows 各自的慣例，不是兩邊都遷就的折衷介面。

## 適合誰

需要一個可靠的日常編輯器，用來處理文字檔、log、CSV 匯出檔、設定檔和簡單改程式碼的人，尤其是工作上還常遇到舊編碼（Big5、Shift_JIS、GB18030）的人。

## 目前狀態

🚧 **1.0 之前的 alpha 版，持續開發中。** 最初的 MVP 之後已經完成好幾輪功能。接下來的計畫與明確不做的事見 [ROADMAP.md](ROADMAP.md)，目前的安裝檔見下方[安裝](#安裝)。

現在已經有：

- 多分頁編輯，會還原上次的工作階段（開啟的檔案、游標位置、視窗大小）；還沒存檔的內容（包括未命名的分頁）會持續備份，下次啟動時還原
- 以編碼為核心：自動偵測（BOM＋統計），也可以從 26 種編碼中指定重新開啟或轉換（UTF-8、UTF-16、Big5、Shift_JIS、GB18030、windows-125x／ISO-8859／KOI8 系列等，[哪些能自動偵測](docs/encoding-detection.md)）；解碼錯誤一定會告訴你，不會默默顯示成亂碼
- 亂碼修復精靈、不同編碼並排預覽，以及存檔時的位元組保真：沒動到的內容維持原樣，無法避免的差異會在發生前先告知
- 整個資料夾的批次編碼與換行轉換、尋找與取代（支援正規表示式），寫入前都能先預覽
- 大檔模式：超過 10 MB 的檔案立刻就能打開，以唯讀方式邊捲動邊載入；跳到指定行、書籤、整個檔案的取代與編碼轉換都能用在還沒載入的範圍（「尋找」目前只找得到已載入的部分）
- 字元層級的檢查工具：查看字元的碼位與位元組、標示看不見或容易混淆的字元，以及會先確認能否表示才動手的 Unicode 正規化（NFC／NFD）
- 日常編輯功能：多游標、程式碼摺疊、縮排輔助線與偵測、行操作（排序、去重複、去除空白、大小寫、移動、複製）、正規表示式尋找與取代、拖曳排序分頁
- macOS 與 Windows 的原生整合（選單、快速鍵、檔案關聯）、淺色／深色／護眼主題，介面提供英文、繁體中文、日文與簡體中文

每個編碼與大檔功能的選單位置、快速鍵與行為細節見 [docs/features.md](docs/features.md)（英文）。

## 平台支援

| 平台 | 等級 | 說明 |
|---|---|---|
| macOS | 1 | 主要開發平台 |
| Windows | 1 | 目標是完整支援；由 CI 驗證 |
| Linux | 2 | 盡力支援；歡迎回報 issue |

## 技術

- **外殼：**[Tauri 2](https://tauri.app/)，程式檔小、使用系統的 WebView，不另外打包瀏覽器引擎
- **核心：**Rust，負責檔案讀寫、編碼偵測與轉換（[encoding_rs](https://github.com/hsivonen/encoding_rs)＋[chardetng](https://github.com/hsivonen/chardetng)）與搜尋
- **編輯區：**[CodeMirror 6](https://codemirror.net/)，隔在一層薄介面後面，之後可以替換

完整架構見 [ARCHITECTURE.md](ARCHITECTURE.md)（英文）。

## 安裝

Mojidori 以預覽版的形式發布在 [GitHub Releases](https://github.com/hungchenhsu/mojidori/releases)。目前還沒有穩定的 1.0，各個 alpha 之間可能會有變動。

從最新版本的 Assets 下載適合你平台的檔案。macOS：`.dmg`（Apple 晶片選 `aarch64`，Intel 選 `x64`）；Windows：`.msi` 或 `.exe`。想從原始碼建置請見[開發](#開發)。

- **macOS：**安裝檔已簽章並經 Apple 公證，直接打開即可。
- **Windows：**安裝檔還沒有簽章，SmartScreen 會顯示「Windows 已保護您的電腦」。點**其他資訊**，再點**仍要執行**。

Mojidori 會在啟動時檢查更新，也可以從選單的**檢查更新…**手動檢查；一定會先問過你才安裝。不會傳送任何使用資料。

## 開發

需要 [Node.js](https://nodejs.org/) ≥ 20、[Rust](https://rustup.rs/)（stable），以及你的作業系統所需的 [Tauri 前置套件](https://tauri.app/start/prerequisites/)。各平台的完整設定見 [docs/dev-setup.md](docs/dev-setup.md)（英文）。

```sh
npm install
npm run build          # 執行任何 cargo 指令前要先跑一次（tauri::generate_context! 需要 dist/）
npm run tauri dev      # 以開發模式執行
npm run tauri build    # 產生安裝檔
```

測試：

```sh
npm test                     # 前端單元測試（vitest）
cd src-tauri && cargo test   # Rust 核心測試
```

## 參與貢獻

歡迎貢獻，請見 [CONTRIBUTING.md](CONTRIBUTING.md)（英文）。送出程式碼前請先讀其中的授權政策。資安問題請依 [SECURITY.md](SECURITY.md) 私下回報。

## 授權

[MIT](LICENSE)
