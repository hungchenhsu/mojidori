//! Native application menu. One cross-platform definition: macOS gets the
//! standard app menu plus File/Edit/Window in the system menu bar; Windows
//! and Linux get File/Edit as a window menu. Menu accelerators own the
//! file shortcuts (CmdOrCtrl+T/O/S/W) — the frontend must not also bind them,
//! except on Windows, where they don't reach the menu (src/shortcuts.ts).
//!
//! i18n: the menu owns its own tiny en/zh-TW/ja/zh-CN label table (`LABELS`
//! below), separate from the frontend's `src/i18n.ts` dictionary, because
//! the menu is built in `setup()` before the frontend has loaded (see
//! `build`). The two are kept in sync by hand — there is no shared source,
//! but the label text mirrors the frontend's wording where the same concept
//! appears (e.g. "Theme" / "主題" matches `preferences.theme`).

use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "macos")]
use tauri::menu::AboutMetadata;

/// (id, English, Traditional Chinese, Japanese, Simplified Chinese) for
/// every menu entry this module creates with an explicit id — submenu
/// titles included, so they can be looked up and relabeled by
/// `retitle_menu`. Entries without an id (the macOS "Mojidori" app-name
/// submenu, and Tauri's OS-predefined items like Undo/Cut/About) are
/// not listed: the app name is never translated, and predefined items are
/// labeled by the OS itself in its own locale.
const LABELS: &[(&str, &str, &str, &str, &str)] = &[
    ("file", "File", "檔案", "ファイル", "文件"),
    ("new_tab", "New Tab", "新增分頁", "新規タブ", "新建标签页"),
    ("open", "Open…", "開啟…", "開く…", "打开…"),
    (
        "open_recent",
        "Open Recent…",
        "最近的檔案…",
        "最近使ったファイル…",
        "最近的文件…",
    ),
    (
        "clear_recent_files",
        "Clear Recently Opened",
        "清除最近開啟的檔案",
        "最近使ったファイルをクリア",
        "清除最近打开的文件",
    ),
    ("save", "Save", "儲存", "保存", "保存"),
    (
        "save_as",
        "Save As…",
        "另存新檔…",
        "名前を付けて保存…",
        "另存为…",
    ),
    (
        "close_tab",
        "Close Tab",
        "關閉分頁",
        "タブを閉じる",
        "关闭标签页",
    ),
    (
        "reopen_closed_tab",
        "Reopen Closed Tab",
        "重新開啟已關閉的分頁",
        "閉じたタブを再度開く",
        "重新打开关闭的标签页",
    ),
    ("print", "Print…", "列印…", "印刷…", "打印…"),
    (
        "document_info",
        "Document Info…",
        "文件資訊…",
        "ドキュメント情報…",
        "文档信息…",
    ),
    (
        "preferences",
        "Preferences…",
        "偏好設定…",
        "環境設定…",
        "首选项…",
    ),
    // Not the predefined Quit item: that one ends the process directly
    // (macOS `terminate:`, Windows `PostQuitMessage`), which skips the
    // close handler that writes hot-exit backups (main.ts
    // `onCloseRequested`). lib.rs hands this id to quit.rs.
    (
        "quit",
        "Quit Mojidori",
        "結束 Mojidori",
        "Mojidori を終了",
        "退出 Mojidori",
    ),
    // Signing + auto-update: opens the same check/prompt
    // flow the startup background check runs (src/updater.ts), but
    // synchronously surfaces "you're up to date" / "check failed" too —
    // a manual click that silently does nothing would read as broken.
    (
        "check_for_updates",
        "Check for Updates…",
        "檢查更新…",
        "アップデートを確認…",
        "检查更新…",
    ),
    ("edit", "Edit", "編輯", "編集", "编辑"),
    (
        "select_next_occurrence",
        "Select Next Occurrence",
        "選取下一個符合項目",
        "次の一致を選択",
        "选取下一个匹配项",
    ),
    (
        "select_all_occurrences",
        "Select All Occurrences",
        "選取所有符合項目",
        "すべての一致を選択",
        "选取所有匹配项",
    ),
    (
        "find",
        "Find and Replace…",
        "尋找與取代…",
        "検索と置換…",
        "查找和替换…",
    ),
    (
        "find_in_files",
        "Find in Files…",
        "在檔案中尋找…",
        "ファイル内を検索…",
        "在文件中查找…",
    ),
    (
        "goto_line",
        "Go to Line…",
        "跳至行號…",
        "行に移動…",
        "跳转到行…",
    ),
    (
        "goto_matching_bracket",
        "Go to Matching Bracket",
        "跳至對應括號",
        "対応する括弧に移動",
        "跳转到匹配括号",
    ),
    (
        "replace_in_selection",
        "Replace in Selection",
        "在選取範圍內取代",
        "選択範囲内で置換",
        "在选取范围内替换",
    ),
    (
        "replace_all_in_selection",
        "Replace All in Selection",
        "在選取範圍內全部取代",
        "選択範囲内ですべて置換",
        "在选取范围内全部替换",
    ),
    (
        "toggle_bookmark",
        "Toggle Bookmark",
        "切換書籤",
        "ブックマークを切り替え",
        "切换书签",
    ),
    (
        "next_bookmark",
        "Next Bookmark",
        "下一個書籤",
        "次のブックマーク",
        "下一个书签",
    ),
    (
        "prev_bookmark",
        "Previous Bookmark",
        "上一個書籤",
        "前のブックマーク",
        "上一个书签",
    ),
    (
        "line_ops",
        "Line Operations",
        "行操作",
        "行の操作",
        "行操作",
    ),
    (
        "sort_lines",
        "Sort Lines",
        "排序行",
        "行を並べ替え",
        "排序行",
    ),
    (
        "sort_lines_case_insensitive",
        "Sort Lines (Case-Insensitive)",
        "排序行（不分大小寫）",
        "行を並べ替え（大文字小文字を区別しない）",
        "排序行（不区分大小写）",
    ),
    (
        "sort_lines_numeric",
        "Sort Lines (Numeric)",
        "排序行（數值）",
        "行を並べ替え（数値）",
        "排序行（数值）",
    ),
    (
        "unique_lines",
        "Remove Duplicate Lines",
        "移除重複行",
        "重複行を削除",
        "删除重复行",
    ),
    (
        "reverse_lines",
        "Reverse Lines",
        "反轉行",
        "行を反転",
        "反转行",
    ),
    (
        "trim_trailing_whitespace",
        "Trim Trailing Whitespace",
        "移除行尾空白",
        "行末の空白を削除",
        "删除行尾空白",
    ),
    (
        "convert_leading_tabs_to_spaces",
        "Convert Leading Tabs to Spaces",
        "轉換前導 Tab 為空格",
        "先頭のタブをスペースに変換",
        "转换前导 Tab 为空格",
    ),
    (
        "convert_leading_spaces_to_tabs",
        "Convert Leading Spaces to Tabs",
        "轉換前導空格為 Tab",
        "先頭のスペースをタブに変換",
        "转换前导空格为 Tab",
    ),
    (
        "move_line_up",
        "Move Line Up",
        "上移一行",
        "行を上に移動",
        "上移一行",
    ),
    (
        "move_line_down",
        "Move Line Down",
        "下移一行",
        "行を下に移動",
        "下移一行",
    ),
    (
        "duplicate_line",
        "Duplicate Line",
        "複製行",
        "行を複製",
        "复制行",
    ),
    ("delete_line", "Delete Line", "刪除行", "行を削除", "删除行"),
    ("join_lines", "Join Lines", "合併行", "行を結合", "合并行"),
    (
        "uppercase",
        "UPPERCASE",
        "轉大寫",
        "大文字に変換",
        "转为大写",
    ),
    (
        "lowercase",
        "lowercase",
        "轉小寫",
        "小文字に変換",
        "转为小写",
    ),
    (
        "to_full_width",
        "Convert to Full-width",
        "轉為全形",
        "全角に変換",
        "转为全角",
    ),
    (
        "to_half_width",
        "Convert to Half-width",
        "轉為半形",
        "半角に変換",
        "转为半角",
    ),
    (
        "normalize_nfc",
        "Normalize to NFC",
        "正規化為 NFC",
        "NFC に正規化",
        "规范化为 NFC",
    ),
    (
        "normalize_nfd",
        "Normalize to NFD",
        "正規化為 NFD",
        "NFD に正規化",
        "规范化为 NFD",
    ),
    // Not part of line_ops_menu above —
    // it inserts at the cursor rather than transforming a line/selection
    // span, so it sits as its own Edit-menu entry instead (see `build`'s
    // Edit submenu below).
    (
        "insert_datetime",
        "Insert Date/Time",
        "插入日期時間",
        "日時を挿入",
        "插入日期时间",
    ),
    (
        "batch_convert",
        "Batch Encoding Conversion…",
        "批次轉換編碼…",
        "エンコーディング一括変換…",
        "批量转换编码…",
    ),
    (
        "stream_replace",
        "Replace in Large File…",
        "在大型檔案中取代…",
        "大きいファイル内で置換…",
        "在大文件中替换…",
    ),
    ("view", "View", "檢視", "表示", "视图"),
    (
        "command_palette",
        "Command Palette…",
        "命令面板…",
        "コマンドパレット…",
        "命令面板…",
    ),
    ("word_wrap", "Word Wrap", "自動換行", "折り返し", "自动换行"),
    (
        "show_invisibles",
        "Show Invisibles",
        "顯示不可見字元",
        "不可視文字を表示",
        "显示不可见字符",
    ),
    (
        "indent_guides",
        "Indent Guides",
        "縮排輔助線",
        "インデントガイド",
        "缩进参考线",
    ),
    (
        "suspicious_chars",
        "Suspicious Characters",
        "可疑字元",
        "疑わしい文字",
        "可疑字符",
    ),
    ("read_only", "Read-Only", "唯讀", "読み取り専用", "只读"),
    (
        "fold_all",
        "Fold All",
        "全部摺疊",
        "すべて折りたたむ",
        "全部折叠",
    ),
    (
        "unfold_all",
        "Unfold All",
        "全部展開",
        "すべて展開",
        "全部展开",
    ),
    ("theme", "Theme", "主題", "テーマ", "主题"),
    (
        "theme_system",
        "Follow system",
        "跟隨系統",
        "システムに従う",
        "跟随系统",
    ),
    ("theme_light", "Light", "亮色", "ライト", "浅色"),
    ("theme_dark", "Dark", "暗色", "ダーク", "深色"),
    ("theme_paper", "Paper", "紙張", "紙", "纸张"),
    ("theme_dusk", "Dusk", "黃昏", "黄昏", "黄昏"),
    ("zoom_in", "Zoom In", "放大", "拡大", "放大"),
    ("zoom_out", "Zoom Out", "縮小", "縮小", "缩小"),
    (
        "zoom_reset",
        "Actual Size",
        "實際大小",
        "実際のサイズ",
        "实际大小",
    ),
    ("window", "Window", "視窗", "ウィンドウ", "窗口"),
];

/// Keyboard shortcut per menu item id, in Tauri accelerator syntax. The
/// single source for both the native menu (`build`) and the Command
/// Palette's shortcut hints (`palette_commands`), so the two can't drift.
const ACCELERATORS: &[(&str, &str)] = &[
    ("new_tab", "CmdOrCtrl+T"),
    ("open", "CmdOrCtrl+O"),
    ("open_recent", "CmdOrCtrl+P"),
    ("save", "CmdOrCtrl+S"),
    ("save_as", "CmdOrCtrl+Shift+S"),
    ("close_tab", "CmdOrCtrl+W"),
    ("reopen_closed_tab", "CmdOrCtrl+Shift+T"),
    ("print", "CmdOrCtrl+Alt+P"),
    ("preferences", "CmdOrCtrl+,"),
    // Windows quits with Alt+F4, which the system provides.
    #[cfg(target_os = "macos")]
    ("quit", "CmdOrCtrl+Q"),
    ("find", "CmdOrCtrl+F"),
    ("find_in_files", "CmdOrCtrl+Shift+F"),
    ("goto_line", "CmdOrCtrl+L"),
    ("command_palette", "CmdOrCtrl+Shift+P"),
    // On macOS the menu gets no shortcut with Option alone: Option types
    // characters, for example a Polish letter with Z.
    #[cfg(target_os = "macos")]
    ("word_wrap", "CmdOrCtrl+Alt+Z"),
    #[cfg(not(target_os = "macos"))]
    ("word_wrap", "Alt+Z"),
    ("zoom_in", "CmdOrCtrl+="),
    ("zoom_out", "CmdOrCtrl+-"),
    ("zoom_reset", "CmdOrCtrl+0"),
];

/// Accelerator for a menu item id. Panics on an id missing from
/// `ACCELERATORS`, the same programming-error contract as `label` — the
/// `accelerator_call_sites_all_resolve` test checks every call site.
fn accel(id: &str) -> &'static str {
    accelerator(id).unwrap_or_else(|| panic!("menu.rs ACCELERATORS has no entry for id {id:?}"))
}

fn accelerator(id: &str) -> Option<&'static str> {
    ACCELERATORS
        .iter()
        .find(|(entry_id, _)| *entry_id == id)
        .map(|(_, accel)| *accel)
}

/// Look up a menu label by id and language ("en" | "zh-TW" | "ja" | "zh-CN",
/// anything else falls back to English). Panics on an unknown id — that is
/// a programming error in this module (a build()/retitle_menu() call site
/// referencing an id missing from `LABELS`), not a runtime condition to
/// degrade from.
fn label(id: &str, lang: &str) -> &'static str {
    let (_, en, zh_tw, ja, zh_cn) = LABELS
        .iter()
        .find(|(entry_id, _, _, _, _)| *entry_id == id)
        .unwrap_or_else(|| panic!("menu.rs LABELS has no entry for id {id:?}"));
    match lang {
        "zh-TW" => zh_tw,
        "ja" => ja,
        "zh-CN" => zh_cn,
        _ => en,
    }
}

/// The title of a menu in the menu bar. On Windows it gets the usual access
/// key, so that Alt+F opens File.
fn bar_label(id: &str, lang: &str) -> String {
    let title = label(id, lang);
    if cfg!(target_os = "windows") {
        with_access_key(id, title)
    } else {
        title.to_string()
    }
}

/// `&` marks the access key. A title that doesn't start with it gets it in
/// brackets, as Windows does in Chinese and Japanese.
fn with_access_key(id: &str, title: &str) -> String {
    let key = id[..1].to_uppercase();
    if title.starts_with(&key) {
        format!("&{title}")
    } else {
        format!("{title}(&{key})")
    }
}

/// Resolve a language preference ("system" | "en" | "zh-TW" | "ja" |
/// "zh-CN") to "en" | "zh-TW" | "ja" | "zh-CN". Mirrors `src/i18n.ts`
/// `effectiveLocale`/`resolveSystemLocale`: "system" (or any unrecognized
/// value) follows the OS locale.
pub fn resolve_lang(pref: &str) -> String {
    match pref {
        "en" => "en".to_string(),
        "zh-TW" => "zh-TW".to_string(),
        "ja" => "ja".to_string(),
        "zh-CN" => "zh-CN".to_string(),
        _ => resolve_system_lang(),
    }
}

/// Classify the OS locale tag the same way `src/i18n.ts`
/// `resolveSystemLocale` classifies `navigator.language`: "ja"/"ja-*" tags
/// resolve to "ja"; Traditional-Chinese-bearing tags ("zh-tw", anything
/// containing "hant", "zh-hk", "zh-mo") resolve to "zh-TW";
/// Simplified-Chinese-bearing tags ("zh-cn", anything containing "hans",
/// "zh-sg") resolve to "zh-CN"; a bare "zh" and every other language fall
/// back to "en" rather than guessing a script.
fn resolve_system_lang() -> String {
    let tag = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    if tag == "ja" || tag.starts_with("ja-") {
        return "ja".to_string();
    }
    if !tag.starts_with("zh") {
        return "en".to_string();
    }
    if tag == "zh-tw" || tag.contains("hant") || tag == "zh-hk" || tag == "zh-mo" {
        "zh-TW".to_string()
    } else if tag == "zh-cn" || tag.contains("hans") || tag == "zh-sg" {
        "zh-CN".to_string()
    } else {
        "en".to_string()
    }
}

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    // Built in setup() (not Builder::menu), so preferences (via app.path())
    // are available to decide the menu's language at startup.
    let lang = resolve_lang(&crate::prefs::current(app).language);
    let l = |id: &str| label(id, &lang);

    let file = SubmenuBuilder::with_id(app, "file", bar_label("file", &lang))
        .item(
            &MenuItemBuilder::with_id("new_tab", l("new_tab"))
                .accelerator(accel("new_tab"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("open", l("open"))
                .accelerator(accel("open"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("open_recent", l("open_recent"))
                .accelerator(accel("open_recent"))
                .build(app)?,
        )
        .separator()
        .item(
            // There is no native submenu enumerating
            // individual recent files (open_recent above opens quickopen.ts's
            // in-DOM picker instead, populated from the frontend's
            // `recentFiles` cache — see src/main.ts's `dispatchMenuCommand`
            // "open_recent" case), so this sits as a flat File-menu entry
            // right after it, separator-bracketed on both sides. Unlike
            // reopen_closed_tab below (session-local, always empty at
            // launch), recent.json is persisted, so the initial enabled
            // state can be read from disk right here instead of always
            // starting disabled; sync_clear_recent_menu (below) keeps it
            // correct afterward as add/clear run during the session.
            &MenuItemBuilder::with_id("clear_recent_files", l("clear_recent_files"))
                .enabled(!crate::recent::load_recent_files(app.clone()).is_empty())
                .build(app)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("save", l("save"))
                .accelerator(accel("save"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("save_as", l("save_as"))
                .accelerator(accel("save_as"))
                .build(app)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("close_tab", l("close_tab"))
                .accelerator(accel("close_tab"))
                .build(app)?,
        )
        .item(
            // Built disabled: the closed-tabs stack is session-local and
            // always empty at launch;
            // sync_reopen_closed_tab_menu enables the item once the
            // frontend records the first closed tab.
            &MenuItemBuilder::with_id("reopen_closed_tab", l("reopen_closed_tab"))
                .accelerator(accel("reopen_closed_tab"))
                .enabled(false)
                .build(app)?,
        )
        .separator()
        .item(
            // CmdOrCtrl+P belongs to quick open (modern editor convention).
            &MenuItemBuilder::with_id("print", l("print"))
                .accelerator(accel("print"))
                .build(app)?,
        )
        .separator()
        .item(
            // Read-only trust surface: no accelerator,
            // opens an in-DOM dialog (src/docinfo.ts), not a further native
            // flow. Always enabled, including for an untitled tab — the
            // dialog itself shows a reduced, buffer-only view rather than
            // the item being disabled (see docinfo.ts's own doc comment for
            // why that choice was made over a disabled menu item).
            &MenuItemBuilder::with_id("document_info", l("document_info")).build(app)?,
        )
        .separator()
        .item(
            // Signing + auto-update: no accelerator, matches
            // insert_datetime/document_info's own "opens a dialog, no
            // further native flow, Command Palette is enough" precedent.
            // Placed in File (not the macOS app_menu, unlike Preferences)
            // so both platforms get it from one unconditional item() call.
            &MenuItemBuilder::with_id("check_for_updates", l("check_for_updates")).build(app)?,
        );
    #[cfg(not(target_os = "macos"))]
    let file = file.separator().item(
        &MenuItemBuilder::with_id("preferences", l("preferences"))
            .accelerator(accel("preferences"))
            .build(app)?,
    );
    #[cfg(not(target_os = "macos"))]
    let file = file
        .separator()
        .item(&MenuItemBuilder::with_id("quit", l("quit")).build(app)?);
    let file = file.build()?;

    // A plain (non-checkable) submenu, unlike the View > Theme radio group
    // below: no runtime state to keep in sync, so no THEME_IDS-style const
    // array or sync_* command is needed — retitle_menu just walks these ids.
    let line_ops_menu = SubmenuBuilder::with_id(app, "line_ops", l("line_ops"))
        .item(&MenuItemBuilder::with_id("sort_lines", l("sort_lines")).build(app)?)
        .item(
            &MenuItemBuilder::with_id(
                "sort_lines_case_insensitive",
                l("sort_lines_case_insensitive"),
            )
            .build(app)?,
        )
        .item(&MenuItemBuilder::with_id("sort_lines_numeric", l("sort_lines_numeric")).build(app)?)
        .item(&MenuItemBuilder::with_id("unique_lines", l("unique_lines")).build(app)?)
        .item(&MenuItemBuilder::with_id("reverse_lines", l("reverse_lines")).build(app)?)
        .item(
            &MenuItemBuilder::with_id("trim_trailing_whitespace", l("trim_trailing_whitespace"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id(
                "convert_leading_tabs_to_spaces",
                l("convert_leading_tabs_to_spaces"),
            )
            .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id(
                "convert_leading_spaces_to_tabs",
                l("convert_leading_spaces_to_tabs"),
            )
            .build(app)?,
        )
        .separator()
        // No accelerators: CM6's own `defaultKeymap` (bundled into
        // editor.ts's `basicSetup`) already binds Alt-ArrowUp/Down,
        // Shift-Alt-ArrowUp/Down, and Shift-Mod-k inside the editor. A
        // native menu accelerator on the same keys would give the
        // shortcut two owners — the same double-fire pitfall the View
        // menu's Fold All/Unfold All items avoid below.
        .item(&MenuItemBuilder::with_id("move_line_up", l("move_line_up")).build(app)?)
        .item(&MenuItemBuilder::with_id("move_line_down", l("move_line_down")).build(app)?)
        .item(&MenuItemBuilder::with_id("duplicate_line", l("duplicate_line")).build(app)?)
        .item(&MenuItemBuilder::with_id("delete_line", l("delete_line")).build(app)?)
        .item(&MenuItemBuilder::with_id("join_lines", l("join_lines")).build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("uppercase", l("uppercase")).build(app)?)
        .item(&MenuItemBuilder::with_id("lowercase", l("lowercase")).build(app)?)
        .item(&MenuItemBuilder::with_id("to_full_width", l("to_full_width")).build(app)?)
        .item(&MenuItemBuilder::with_id("to_half_width", l("to_half_width")).build(app)?)
        .separator()
        // [danger]: whole-document transforms, like
        // sort/unique/trim above (not a selection-verbatim transform like
        // upper/lowercase or full/half-width) — see main.ts's
        // `runNormalizeFlow`, which always normalizes the entire buffer via
        // `editor.content()`/`editor.replaceContent`, never a selection.
        // No accelerator: an uncommon-enough, confirm-gated action that no
        // other editor convention already binds a key to.
        .item(&MenuItemBuilder::with_id("normalize_nfc", l("normalize_nfc")).build(app)?)
        .item(&MenuItemBuilder::with_id("normalize_nfd", l("normalize_nfd")).build(app)?)
        .build()?;

    // On macOS an Edit menu is required for clipboard and undo shortcuts to
    // reach the WebView at all; CodeMirror picks the actions up through
    // beforeinput. On other platforms it is a convenience.
    let edit = SubmenuBuilder::with_id(app, "edit", bar_label("edit", &lang))
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .separator()
        // No accelerators: @codemirror/search's `searchKeymap` (bundled into
        // editor.ts's `basicSetup`) already binds Mod-d and Mod-Shift-l
        // inside the editor. A native menu accelerator on the same keys
        // would give the shortcut two owners — the same double-fire
        // pitfall the Line Operations move/duplicate/delete items and the
        // View menu's Fold All/Unfold All avoid.
        .item(
            &MenuItemBuilder::with_id("select_next_occurrence", l("select_next_occurrence"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("select_all_occurrences", l("select_all_occurrences"))
                .build(app)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("find", l("find"))
                .accelerator(accel("find"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("find_in_files", l("find_in_files"))
                .accelerator(accel("find_in_files"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("goto_line", l("goto_line"))
                .accelerator(accel("goto_line"))
                .build(app)?,
        )
        // No accelerator: @codemirror/commands' `defaultKeymap` (bundled
        // into editor.ts's `basicSetup`) already binds Shift-Mod-\ to
        // `cursorMatchingBracket` inside the editor. A native menu
        // accelerator on the same keys would give the shortcut two
        // owners — the same double-fire pitfall the Line Operations
        // move/duplicate/delete items and select_next_occurrence/
        // select_all_occurrences above avoid.
        .item(
            &MenuItemBuilder::with_id("goto_matching_bracket", l("goto_matching_bracket"))
                .build(app)?,
        )
        // [danger]: @codemirror/search's own panel
        // has no "in selection" scope toggle, and this project deliberately
        // leaves that native panel unmodified (see replacescope.ts's module
        // comment) — these two commands run the scoped replace directly
        // against whatever query the panel currently holds
        // (@codemirror/search's `getSearchQuery`), reachable only from this
        // menu and the Command Palette. No accelerator: a brand-new
        // capability with no existing keymap entry to mirror, and picking a
        // fresh cross-platform shortcut needs a manual check in
        // both WebViews first.
        .item(
            &MenuItemBuilder::with_id("replace_in_selection", l("replace_in_selection"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("replace_all_in_selection", l("replace_all_in_selection"))
                .build(app)?,
        )
        .separator()
        .item(&MenuItemBuilder::with_id("toggle_bookmark", l("toggle_bookmark")).build(app)?)
        .item(&MenuItemBuilder::with_id("next_bookmark", l("next_bookmark")).build(app)?)
        .item(&MenuItemBuilder::with_id("prev_bookmark", l("prev_bookmark")).build(app)?)
        .separator()
        .item(&line_ops_menu)
        .separator()
        // Inserts a localized timestamp at
        // the cursor (src/insertdatetime.ts's formatInsertDateTime, via
        // editor.ts's insertTextAtCursor). Not folded into line_ops_menu
        // above — every item there transforms a line/selection span it
        // already reads back from the buffer, while this only writes new
        // text in at the cursor, so it gets its own top-level Edit entry
        // instead, right after Line Operations. No accelerator: the
        // conventional key for this on Windows-lineage editors is F5, but
        // that key already carries a reload connotation in a WebView
        // context, and this module otherwise stays conservative about
        // claiming single-key accelerators (see the Line Operations/
        // goto_matching_bracket/select_next_occurrence comments above) —
        // Command Palette and a manual click are enough for a stretch item.
        .item(&MenuItemBuilder::with_id("insert_datetime", l("insert_datetime")).build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("batch_convert", l("batch_convert")).build(app)?)
        .item(&MenuItemBuilder::with_id("stream_replace", l("stream_replace")).build(app)?)
        .build()?;

    let menu = MenuBuilder::new(app);

    // The macOS app submenu's title is always "Mojidori" — the app name is a
    // brand, never translated — but it still gets an id ("app_menu") so its
    // "Preferences…" item can be found and relabeled by `retitle_menu`.
    #[cfg(target_os = "macos")]
    let menu = menu.item(
        &SubmenuBuilder::with_id(app, "app_menu", "Mojidori")
            .about(Some(AboutMetadata::default()))
            .separator()
            .item(
                &MenuItemBuilder::with_id("preferences", l("preferences"))
                    .accelerator(accel("preferences"))
                    .build(app)?,
            )
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .item(
                &MenuItemBuilder::with_id("quit", l("quit"))
                    .accelerator(accel("quit"))
                    .build(app)?,
            )
            .build()?,
    );

    // "system" | "light" | "dark" | "paper" | "dusk" — kept in sync with
    // Preferences.themeChoices() on the frontend and prefs::Preferences::theme.
    let current_theme = crate::prefs::current(app).theme;
    let theme_menu = SubmenuBuilder::with_id(app, "theme", l("theme"))
        .item(
            &CheckMenuItemBuilder::with_id("theme_system", l("theme_system"))
                .checked(current_theme == "system")
                .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id("theme_light", l("theme_light"))
                .checked(current_theme == "light")
                .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id("theme_dark", l("theme_dark"))
                .checked(current_theme == "dark")
                .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id("theme_paper", l("theme_paper"))
                .checked(current_theme == "paper")
                .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id("theme_dusk", l("theme_dusk"))
                .checked(current_theme == "dusk")
                .build(app)?,
        )
        .build()?;

    let current_prefs = crate::prefs::current(app);
    let view = SubmenuBuilder::with_id(app, "view", bar_label("view", &lang))
        .item(
            // Command Palette: Mod+Shift+P opens a
            // fuzzy-searchable overlay (src/palette.ts) over every
            // dispatchable command in this menu -- a discoverability
            // wrapper, not a new capability. Placed first in View, the same
            // convention several other editors use for their own command
            // palette entry. A plain MenuItem, not a CheckMenuItem: there is
            // no runtime state to keep in sync (unlike read_only/theme
            // below), only a fixed label, so no dedicated sync_*_menu
            // command is needed -- same reasoning as line_ops's own header
            // comment.
            &MenuItemBuilder::with_id("command_palette", l("command_palette"))
                .accelerator(accel("command_palette"))
                .build(app)?,
        )
        .separator()
        .item(
            &CheckMenuItemBuilder::with_id("word_wrap", l("word_wrap"))
                .checked(current_prefs.word_wrap)
                .accelerator(accel("word_wrap"))
                .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id("show_invisibles", l("show_invisibles"))
                .checked(current_prefs.show_invisibles)
                .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id("indent_guides", l("indent_guides"))
                .checked(current_prefs.indent_guides)
                .build(app)?,
        )
        .item(
            // A standalone CheckMenuItem exactly
            // like word_wrap/show_invisibles/indent_guides above: a global
            // preference, native auto-toggle checkmark on click is enough,
            // no dedicated sync_* command needed (contrast read_only below,
            // which is per-tab and needs one).
            &CheckMenuItemBuilder::with_id("suspicious_chars", l("suspicious_chars"))
                .checked(current_prefs.suspicious_chars)
                .build(app)?,
        )
        .item(
            // Unlike word_wrap/show_invisibles/indent_guides above, this is
            // per-tab, not a global preference — there is no prefs.rs value
            // to read at build time (session restore happens later, in the
            // frontend), so this starts unchecked/enabled and gets
            // corrected once the initial active tab is known: main.ts's
            // showActive (via syncReadOnlyState) calls sync_read_only_menu
            // right after restoreSession, and again on every subsequent
            // tab switch or toggle.
            &CheckMenuItemBuilder::with_id("read_only", l("read_only")).build(app)?,
        )
        .separator()
        // No accelerator: CM6's own `foldKeymap` (bundled into editor.ts's
        // `basicSetup`) already binds the literal Ctrl-Alt-[ / Ctrl-Alt-]
        // (no `mac:` override, so Control — not Cmd — on macOS) inside the
        // editor. A native menu accelerator on the same keys would give the
        // shortcut two owners, same pitfall this module's header comment
        // warns about for the file shortcuts.
        .item(&MenuItemBuilder::with_id("fold_all", l("fold_all")).build(app)?)
        .item(&MenuItemBuilder::with_id("unfold_all", l("unfold_all")).build(app)?)
        .separator()
        .item(&theme_menu)
        .separator()
        .item(
            &MenuItemBuilder::with_id("zoom_in", l("zoom_in"))
                .accelerator(accel("zoom_in"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("zoom_out", l("zoom_out"))
                .accelerator(accel("zoom_out"))
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("zoom_reset", l("zoom_reset"))
                .accelerator(accel("zoom_reset"))
                .build(app)?,
        )
        .build()?;

    let menu = menu.item(&file).item(&edit).item(&view);

    #[cfg(target_os = "macos")]
    let menu = menu.item(
        &SubmenuBuilder::with_id(app, "window", l("window"))
            .minimize()
            .fullscreen()
            .build()?,
    );

    menu.build()
}

/// Ids of the View > Theme radio group, in menu order. Kept in sync with
/// `theme_menu` above and `preferences.ts` `themeChoices()`.
const THEME_IDS: [&str; 5] = [
    "theme_system",
    "theme_light",
    "theme_dark",
    "theme_paper",
    "theme_dusk",
];

/// Re-check the View > Theme entry matching `theme` and uncheck the rest.
/// `CheckMenuItem`s toggle their own native checkmark automatically when
/// clicked (that is enough for the standalone `word_wrap` item), but a
/// radio group of five needs the siblings explicitly unchecked — and the
/// theme can also change from the Preferences dialog, which never touches
/// the menu at all. Both entry points call this after applying a theme so
/// the native menu can never disagree with the frontend's applied theme.
#[tauri::command]
pub fn sync_theme_menu<R: Runtime>(app: AppHandle<R>, theme: String) -> Result<(), String> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    let Some(theme_menu) = menu
        .get("view")
        .and_then(|item| item.as_submenu().cloned())
        .and_then(|view| view.get("theme"))
        .and_then(|item| item.as_submenu().cloned())
    else {
        return Ok(());
    };

    let target = format!("theme_{theme}");
    for id in THEME_IDS {
        if let Some(item) = theme_menu
            .get(id)
            .and_then(|item| item.as_check_menuitem().cloned())
        {
            item.set_checked(id == target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Re-check (or uncheck) the View > Read-Only item and set whether it can be
/// clicked at all. Unlike `sync_theme_menu`'s radio
/// group, this is a single standalone `CheckMenuItem` whose native checkmark
/// would normally flip itself automatically on click (same as `word_wrap`) —
/// but that alone isn't enough here: the checked state must also track
/// *switching* to a different tab (a plain click never fires), so the
/// frontend always passes both values explicitly rather than relying on the
/// native auto-toggle. `enabled` is `false` for a truncated large-file
/// preview — its read-only state can never be lifted, so the item is shown
/// checked but disabled rather than left clickable with nothing a click
/// could legitimately do. Called from main.ts's `syncReadOnlyState`, itself
/// invoked on every tab switch (`showActive`) and on the toggle action
/// itself (`toggleReadOnly`).
#[tauri::command]
pub fn sync_read_only_menu<R: Runtime>(
    app: AppHandle<R>,
    checked: bool,
    enabled: bool,
) -> Result<(), String> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    let Some(item) = menu
        .get("view")
        .and_then(|item| item.as_submenu().cloned())
        .and_then(|view| view.get("read_only"))
        .and_then(|item| item.as_check_menuitem().cloned())
    else {
        return Ok(());
    };
    item.set_checked(checked).map_err(|e| e.to_string())?;
    item.set_enabled(enabled).map_err(|e| e.to_string())?;
    Ok(())
}

/// Enable or disable the File > Reopen Closed Tab item. The item is built
/// disabled — the closed-tabs stack is
/// session-local, never persisted, and therefore always empty at launch —
/// and this flips it as the frontend's stack becomes non-empty/empty
/// (main.ts's `syncReopenClosedTabState`, called after every push/pop).
/// Unlike `sync_read_only_menu`'s CheckMenuItem this is a plain MenuItem,
/// so the lookup goes through `as_menuitem` (the `retitle_menu` pattern)
/// and there is no checked state to sync.
#[tauri::command]
pub fn sync_reopen_closed_tab_menu<R: Runtime>(
    app: AppHandle<R>,
    enabled: bool,
) -> Result<(), String> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    let Some(item) = menu
        .get("file")
        .and_then(|item| item.as_submenu().cloned())
        .and_then(|file| file.get("reopen_closed_tab"))
        .and_then(|item| item.as_menuitem().cloned())
    else {
        return Ok(());
    };
    item.set_enabled(enabled).map_err(|e| e.to_string())?;
    Ok(())
}

/// Enable or disable the File > Clear Recently Opened item. Unlike
/// `sync_reopen_closed_tab_menu`'s stack — session-local
/// and therefore always empty at launch — recent.json is persisted, so
/// `build` (above) already sets the initial enabled state straight from
/// disk; this only has to run afterward, as the frontend's `recentFiles`
/// cache changes shape (main.ts's `syncClearRecentState`, called after
/// every `add_recent_file` and `clear_recent_files`). Same plain-MenuItem
/// shape as `sync_reopen_closed_tab_menu`, so `as_menuitem` not
/// `as_check_menuitem`.
#[tauri::command]
pub fn sync_clear_recent_menu<R: Runtime>(app: AppHandle<R>, enabled: bool) -> Result<(), String> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    let Some(item) = menu
        .get("file")
        .and_then(|item| item.as_submenu().cloned())
        .and_then(|file| file.get("clear_recent_files"))
        .and_then(|item| item.as_menuitem().cloned())
    else {
        return Ok(());
    };
    item.set_enabled(enabled).map_err(|e| e.to_string())?;
    Ok(())
}

/// Relabel every custom (`with_id`) menu entry to `locale`'s labels
/// ("en" | "zh-TW" | "ja" | "zh-CN", already resolved — never "system"; see
/// `resolve_lang` and the frontend's `src/i18n.ts` `effectiveLocale`).
/// Called from the Preferences dialog when the language preference changes,
/// so the native menu never needs a restart to catch up with the frontend's
/// language.
/// Best-effort like `sync_theme_menu`: a `None` at any lookup step just
/// leaves that part of the menu as it was (e.g. `preferences` only exists
/// under `file` on non-macOS, and under `app_menu` on macOS).
#[tauri::command]
pub fn retitle_menu<R: Runtime>(app: AppHandle<R>, locale: String) -> Result<(), String> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    let l = |id: &str| label(id, &locale);

    if let Some(file) = menu.get("file").and_then(|item| item.as_submenu().cloned()) {
        file.set_text(bar_label("file", &locale))
            .map_err(|e| e.to_string())?;
        for id in [
            "new_tab",
            "open",
            "open_recent",
            "clear_recent_files",
            "save",
            "save_as",
            "close_tab",
            "reopen_closed_tab",
            "print",
            "document_info",
            "check_for_updates",
            "preferences",
            "quit",
        ] {
            if let Some(item) = file.get(id).and_then(|item| item.as_menuitem().cloned()) {
                item.set_text(l(id)).map_err(|e| e.to_string())?;
            }
        }
    }

    if let Some(edit) = menu.get("edit").and_then(|item| item.as_submenu().cloned()) {
        edit.set_text(bar_label("edit", &locale))
            .map_err(|e| e.to_string())?;
        for id in [
            "select_next_occurrence",
            "select_all_occurrences",
            "find",
            "find_in_files",
            "goto_line",
            "goto_matching_bracket",
            "replace_in_selection",
            "replace_all_in_selection",
            "toggle_bookmark",
            "next_bookmark",
            "prev_bookmark",
            "insert_datetime",
            "batch_convert",
            "stream_replace",
        ] {
            if let Some(item) = edit.get(id).and_then(|item| item.as_menuitem().cloned()) {
                item.set_text(l(id)).map_err(|e| e.to_string())?;
            }
        }
        if let Some(line_ops) = edit
            .get("line_ops")
            .and_then(|item| item.as_submenu().cloned())
        {
            line_ops
                .set_text(l("line_ops"))
                .map_err(|e| e.to_string())?;
            for id in [
                "sort_lines",
                "sort_lines_case_insensitive",
                "sort_lines_numeric",
                "unique_lines",
                "reverse_lines",
                "trim_trailing_whitespace",
                "convert_leading_tabs_to_spaces",
                "convert_leading_spaces_to_tabs",
                "move_line_up",
                "move_line_down",
                "duplicate_line",
                "delete_line",
                "join_lines",
                "uppercase",
                "lowercase",
                "to_full_width",
                "to_half_width",
                "normalize_nfc",
                "normalize_nfd",
            ] {
                if let Some(item) = line_ops
                    .get(id)
                    .and_then(|item| item.as_menuitem().cloned())
                {
                    item.set_text(l(id)).map_err(|e| e.to_string())?;
                }
            }
        }
    }

    if let Some(view) = menu.get("view").and_then(|item| item.as_submenu().cloned()) {
        view.set_text(bar_label("view", &locale))
            .map_err(|e| e.to_string())?;
        if let Some(item) = view
            .get("command_palette")
            .and_then(|item| item.as_menuitem().cloned())
        {
            item.set_text(l("command_palette"))
                .map_err(|e| e.to_string())?;
        }
        for id in [
            "word_wrap",
            "show_invisibles",
            "indent_guides",
            "suspicious_chars",
            "read_only",
        ] {
            if let Some(item) = view
                .get(id)
                .and_then(|item| item.as_check_menuitem().cloned())
            {
                item.set_text(l(id)).map_err(|e| e.to_string())?;
            }
        }
        for id in ["fold_all", "unfold_all"] {
            if let Some(item) = view.get(id).and_then(|item| item.as_menuitem().cloned()) {
                item.set_text(l(id)).map_err(|e| e.to_string())?;
            }
        }
        if let Some(theme_menu) = view
            .get("theme")
            .and_then(|item| item.as_submenu().cloned())
        {
            theme_menu.set_text(l("theme")).map_err(|e| e.to_string())?;
            for id in THEME_IDS {
                if let Some(item) = theme_menu
                    .get(id)
                    .and_then(|item| item.as_check_menuitem().cloned())
                {
                    item.set_text(l(id)).map_err(|e| e.to_string())?;
                }
            }
        }
        for id in ["zoom_in", "zoom_out", "zoom_reset"] {
            if let Some(item) = view.get(id).and_then(|item| item.as_menuitem().cloned()) {
                item.set_text(l(id)).map_err(|e| e.to_string())?;
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(window) = menu
            .get("window")
            .and_then(|item| item.as_submenu().cloned())
        {
            window.set_text(l("window")).map_err(|e| e.to_string())?;
        }
        // The app submenu's title itself ("Mojidori") is never translated —
        // only its "Preferences…" item is.
        if let Some(app_menu) = menu
            .get("app_menu")
            .and_then(|item| item.as_submenu().cloned())
        {
            for id in ["preferences", "quit"] {
                if let Some(item) = app_menu
                    .get(id)
                    .and_then(|item| item.as_menuitem().cloned())
                {
                    item.set_text(l(id)).map_err(|e| e.to_string())?;
                }
            }
        }
    }

    Ok(())
}

/// Ids present in `LABELS` that must never appear as a Command Palette
/// entry: pure submenu containers with no dispatchable
/// action of their own — clicking one only opens/closes a submenu, there is
/// no `mojidori://menu` case for any of these in main.ts's `dispatchMenuCommand`
/// switch — plus the palette's own entry (opening the palette from inside
/// itself is not a useful action). Checked by
/// `palette_excluded_ids_are_all_real_labels_entries` below so a typo'd id
/// here can't silently no-op the exclusion.
const PALETTE_EXCLUDED_IDS: &[&str] = &[
    "file",
    "edit",
    "view",
    "line_ops",
    "theme",
    "window",
    "command_palette",
];

/// One entry in the Command Palette's command list:
/// `id` is the same string `main.ts`'s `dispatchMenuCommand` switches on;
/// `label` is `id`'s `LABELS` text already resolved to the caller's locale.
/// Field names are camelCase on the frontend by Tauri's default JS-binding
/// convention (mirrors every other `#[derive(Serialize)]` command-return
/// struct in this codebase, e.g. `OpenedDocument` in lib.rs).
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteCommand {
    id: String,
    label: String,
    /// The item's `ACCELERATORS` entry (Tauri syntax, e.g.
    /// "CmdOrCtrl+Shift+F"), for the palette to show as a hint; `None`
    /// when the command has no shortcut.
    accelerator: Option<String>,
}

/// List every dispatchable menu command as `(id, label, accelerator)` in `locale`,
/// for the Command Palette. `locale` is
/// already-resolved ("en" | "zh-TW" | "ja" | "zh-CN"), the same contract as
/// `retitle_menu` — the frontend passes `i18n.ts`'s `getLocale()` directly,
/// so the palette can never show a different label than what's currently in
/// the native menu. Pure and infallible: no `AppHandle` needed, since this
/// is just a filtered, relabeled read of the static `LABELS` table, not a
/// live menu query. v1 lists every remaining command with no per-command
/// enabled/disabled filtering — a documented trade-off (src/palette.ts's
/// module doc comment covers why a command reached in an invalid state from
/// the palette is still safe).
#[tauri::command]
pub fn palette_commands(locale: String) -> Vec<PaletteCommand> {
    LABELS
        .iter()
        .filter(|entry| !PALETTE_EXCLUDED_IDS.contains(&entry.0))
        .map(|entry| PaletteCommand {
            id: entry.0.to_string(),
            label: label(entry.0, &locale).to_string(),
            accelerator: accelerator(entry.0).map(str::to_string),
        })
        .collect()
}

/// Every shortcut with its menu item id, for the frontend to handle where the
/// menu doesn't get the keys (src/shortcuts.ts).
#[tauri::command]
pub fn menu_shortcuts() -> &'static [(&'static str, &'static str)] {
    ACCELERATORS
}

/// Open the menu bar's menu with this access key. While the page has the
/// keyboard focus, Windows doesn't see Alt with a letter (src/shortcuts.ts).
#[tauri::command]
pub fn open_menu_by_key(window: tauri::WebviewWindow, key: char) {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        #[link(name = "user32")]
        extern "system" {
            fn PostMessageW(window: *mut c_void, message: u32, wparam: usize, lparam: isize)
                -> i32;
        }
        const WM_SYSCOMMAND: u32 = 0x0112;
        const SC_KEYMENU: usize = 0xF100;
        if let Ok(handle) = window.hwnd() {
            // SAFETY: only queues a message; a window that is gone fails it.
            unsafe { PostMessageW(handle.0, WM_SYSCOMMAND, SC_KEYMENU, key as isize) };
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, key);
}

#[cfg(test)]
mod tests {
    use super::{
        accelerator, label, palette_commands, resolve_lang, with_access_key, ACCELERATORS, LABELS,
        PALETTE_EXCLUDED_IDS, THEME_IDS,
    };

    #[test]
    fn menu_bar_titles_get_their_access_key() {
        assert_eq!(with_access_key("file", label("file", "en")), "&File");
        assert_eq!(with_access_key("view", label("view", "en")), "&View");
        assert_eq!(with_access_key("file", label("file", "zh-TW")), "檔案(&F)");
        assert_eq!(with_access_key("edit", label("edit", "ja")), "編集(&E)");
    }

    #[test]
    fn accelerators_are_unique_and_name_real_menu_items() {
        let mut ids: Vec<&str> = ACCELERATORS.iter().map(|(id, _)| *id).collect();
        let mut keys: Vec<&str> = ACCELERATORS.iter().map(|(_, key)| *key).collect();
        for id in &ids {
            assert!(
                LABELS.iter().any(|(entry, ..)| entry == id),
                "ACCELERATORS id {id:?} has no LABELS entry"
            );
        }
        ids.sort_unstable();
        ids.dedup();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            ids.len(),
            ACCELERATORS.len(),
            "duplicate id in ACCELERATORS"
        );
        assert_eq!(
            keys.len(),
            ACCELERATORS.len(),
            "two commands share a shortcut"
        );
    }

    #[test]
    fn accelerator_call_sites_all_resolve() {
        // `accel` panics on an unknown id while the menu is being built at
        // startup, which unit tests never run — so check every call site in
        // this file's source instead. The needle is split so this test's own
        // text never matches it.
        let source = include_str!("menu.rs");
        let needle = concat!("acc", "el(\"");
        let mut found = 0;
        for (index, _) in source.match_indices(needle) {
            let rest = &source[index + needle.len()..];
            let id = &rest[..rest.find('"').expect("closing quote")];
            // Only macOS binds Quit, but this reads the source of every
            // platform.
            let bound_elsewhere = id == "quit" && cfg!(not(target_os = "macos"));
            assert!(
                accelerator(id).is_some() || bound_elsewhere,
                "accel({id:?}) has no ACCELERATORS entry"
            );
            found += 1;
        }
        assert!(
            found >= ACCELERATORS.len(),
            "expected every shortcut to be used, found {found}"
        );
    }

    /// The predefined Quit item ends the process without closing the window,
    /// so the frontend's close handler never writes its hot-exit backups.
    #[test]
    fn quit_goes_through_the_window_close_path() {
        let source = include_str!("menu.rs");
        assert!(
            !source.contains(concat!(".quit", "()")),
            "use the custom \"quit\" item, not the predefined one"
        );
        let expected = cfg!(target_os = "macos").then_some("CmdOrCtrl+Q");
        assert_eq!(accelerator("quit"), expected);
    }

    #[test]
    fn palette_commands_carry_their_shortcuts() {
        let commands = palette_commands("en".to_string());
        let find = |id: &str| commands.iter().find(|c| c.id == id).expect(id);
        assert_eq!(
            find("find_in_files").accelerator.as_deref(),
            Some("CmdOrCtrl+Shift+F")
        );
        assert_eq!(
            find("word_wrap").accelerator.as_deref(),
            accelerator("word_wrap")
        );
        assert_eq!(find("sort_lines").accelerator, None);
    }

    #[test]
    fn theme_ids_match_the_preferences_theme_values() {
        // Every id is "theme_" + one of prefs::Preferences::theme's valid
        // values, and the set matches preferences.ts themeChoices() exactly.
        let values: Vec<&str> = THEME_IDS
            .iter()
            .map(|id| id.strip_prefix("theme_").expect("theme_ prefix"))
            .collect();
        assert_eq!(values, ["system", "light", "dark", "paper", "dusk"]);
    }

    #[test]
    fn labels_has_no_duplicate_ids() {
        let mut ids: Vec<&str> = LABELS.iter().map(|(id, _, _, _, _)| *id).collect();
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), before, "LABELS has a duplicate id");
    }

    #[test]
    fn labels_has_a_non_empty_string_for_every_language_and_id() {
        for (id, en, zh_tw, ja, zh_cn) in LABELS {
            assert!(!en.is_empty(), "empty English label for {id:?}");
            assert!(!zh_tw.is_empty(), "empty zh-TW label for {id:?}");
            assert!(!ja.is_empty(), "empty Japanese label for {id:?}");
            assert!(!zh_cn.is_empty(), "empty zh-CN label for {id:?}");
        }
    }

    #[test]
    fn label_falls_back_to_english_for_an_unrecognized_language() {
        assert_eq!(label("save", "fr-FR"), "Save");
    }

    #[test]
    fn label_returns_the_zh_tw_entry_for_zh_tw() {
        assert_eq!(label("save", "zh-TW"), "儲存");
    }

    #[test]
    fn label_returns_the_ja_entry_for_ja() {
        assert_eq!(label("open", "ja"), "開く…");
    }

    #[test]
    fn label_returns_the_zh_cn_entry_for_zh_cn() {
        assert_eq!(label("open", "zh-CN"), "打开…");
    }

    // Reopen closed tab: the File menu's new
    // "reopen_closed_tab" item id, pinned across all four languages — same
    // rationale as read_only's dedicated test below.
    // Document Info dialog: the File menu's new
    // "document_info" item id, pinned across all four languages — same
    // rationale as read_only's dedicated test below.
    #[test]
    fn label_returns_the_correct_document_info_text_for_every_language() {
        assert_eq!(label("document_info", "en"), "Document Info…");
        assert_eq!(label("document_info", "zh-TW"), "文件資訊…");
        assert_eq!(label("document_info", "ja"), "ドキュメント情報…");
        assert_eq!(label("document_info", "zh-CN"), "文档信息…");
    }

    #[test]
    fn label_returns_the_correct_reopen_closed_tab_text_for_every_language() {
        assert_eq!(label("reopen_closed_tab", "en"), "Reopen Closed Tab");
        assert_eq!(label("reopen_closed_tab", "zh-TW"), "重新開啟已關閉的分頁");
        assert_eq!(label("reopen_closed_tab", "ja"), "閉じたタブを再度開く");
        assert_eq!(label("reopen_closed_tab", "zh-CN"), "重新打开关闭的标签页");
    }

    // Per-tab read-only mode: the View menu's new
    // "read_only" CheckMenuItem id, pinned across all four languages —
    // labels_has_a_non_empty_string_for_every_language_and_id above only
    // checks non-emptiness, not the actual text, so this catches a typo'd
    // translation the generic sweep wouldn't.
    #[test]
    fn label_returns_the_correct_read_only_text_for_every_language() {
        assert_eq!(label("read_only", "en"), "Read-Only");
        assert_eq!(label("read_only", "zh-TW"), "唯讀");
        assert_eq!(label("read_only", "ja"), "読み取り専用");
        assert_eq!(label("read_only", "zh-CN"), "只读");
    }

    // Invisible/ambiguous character audit: the View
    // menu's new "suspicious_chars" CheckMenuItem id, pinned across all four
    // languages — same rationale as read_only's dedicated test above.
    #[test]
    fn label_returns_the_correct_suspicious_chars_text_for_every_language() {
        assert_eq!(label("suspicious_chars", "en"), "Suspicious Characters");
        assert_eq!(label("suspicious_chars", "zh-TW"), "可疑字元");
        assert_eq!(label("suspicious_chars", "ja"), "疑わしい文字");
        assert_eq!(label("suspicious_chars", "zh-CN"), "可疑字符");
    }

    // Indentation tools: the Edit > Line Operations
    // submenu's two new leading-indentation conversion items, pinned across
    // all four languages — same rationale as read_only/suspicious_chars's
    // dedicated tests above.
    #[test]
    fn label_returns_the_correct_convert_leading_tabs_to_spaces_text_for_every_language() {
        assert_eq!(
            label("convert_leading_tabs_to_spaces", "en"),
            "Convert Leading Tabs to Spaces"
        );
        assert_eq!(
            label("convert_leading_tabs_to_spaces", "zh-TW"),
            "轉換前導 Tab 為空格"
        );
        assert_eq!(
            label("convert_leading_tabs_to_spaces", "ja"),
            "先頭のタブをスペースに変換"
        );
        assert_eq!(
            label("convert_leading_tabs_to_spaces", "zh-CN"),
            "转换前导 Tab 为空格"
        );
    }

    #[test]
    fn label_returns_the_correct_convert_leading_spaces_to_tabs_text_for_every_language() {
        assert_eq!(
            label("convert_leading_spaces_to_tabs", "en"),
            "Convert Leading Spaces to Tabs"
        );
        assert_eq!(
            label("convert_leading_spaces_to_tabs", "zh-TW"),
            "轉換前導空格為 Tab"
        );
        assert_eq!(
            label("convert_leading_spaces_to_tabs", "ja"),
            "先頭のスペースをタブに変換"
        );
        assert_eq!(
            label("convert_leading_spaces_to_tabs", "zh-CN"),
            "转换前导空格为 Tab"
        );
    }

    // Full-width/half-width conversion: the Edit >
    // Line Operations submenu's two new ids, pinned across all four
    // languages -- same rationale as convert_leading_tabs_to_spaces/
    // convert_leading_spaces_to_tabs's dedicated tests above.
    #[test]
    fn label_returns_the_correct_to_full_width_text_for_every_language() {
        assert_eq!(label("to_full_width", "en"), "Convert to Full-width");
        assert_eq!(label("to_full_width", "zh-TW"), "轉為全形");
        assert_eq!(label("to_full_width", "ja"), "全角に変換");
        assert_eq!(label("to_full_width", "zh-CN"), "转为全角");
    }

    #[test]
    fn label_returns_the_correct_to_half_width_text_for_every_language() {
        assert_eq!(label("to_half_width", "en"), "Convert to Half-width");
        assert_eq!(label("to_half_width", "zh-TW"), "轉為半形");
        assert_eq!(label("to_half_width", "ja"), "半角に変換");
        assert_eq!(label("to_half_width", "zh-CN"), "转为半角");
    }

    // Unicode normalization [danger]: the Edit >
    // Line Operations submenu's two new ids, pinned across all four
    // languages -- same rationale as to_full_width/to_half_width's own
    // dedicated tests above.
    #[test]
    fn label_returns_the_correct_normalize_nfc_text_for_every_language() {
        assert_eq!(label("normalize_nfc", "en"), "Normalize to NFC");
        assert_eq!(label("normalize_nfc", "zh-TW"), "正規化為 NFC");
        assert_eq!(label("normalize_nfc", "ja"), "NFC に正規化");
        assert_eq!(label("normalize_nfc", "zh-CN"), "规范化为 NFC");
    }

    #[test]
    fn label_returns_the_correct_normalize_nfd_text_for_every_language() {
        assert_eq!(label("normalize_nfd", "en"), "Normalize to NFD");
        assert_eq!(label("normalize_nfd", "zh-TW"), "正規化為 NFD");
        assert_eq!(label("normalize_nfd", "ja"), "NFD に正規化");
        assert_eq!(label("normalize_nfd", "zh-CN"), "规范化为 NFD");
    }

    #[test]
    fn resolve_lang_uses_the_explicit_preference_when_recognized() {
        assert_eq!(resolve_lang("en"), "en");
        assert_eq!(resolve_lang("zh-TW"), "zh-TW");
        assert_eq!(resolve_lang("ja"), "ja");
        assert_eq!(resolve_lang("zh-CN"), "zh-CN");
    }

    // "system" (and any other value) falls through to the OS locale via
    // `sys_locale::get_locale()`, which is environment-dependent — not
    // pinned here (see src/i18n.test.ts `resolveSystemLocale` for the tag
    // classification logic this function mirrors, tested directly there).

    // Command Palette: the View menu's new
    // "command_palette" item id, pinned across all four languages — same
    // rationale as read_only/document_info's dedicated tests above.
    #[test]
    fn label_returns_the_correct_command_palette_text_for_every_language() {
        assert_eq!(label("command_palette", "en"), "Command Palette…");
        assert_eq!(label("command_palette", "zh-TW"), "命令面板…");
        assert_eq!(label("command_palette", "ja"), "コマンドパレット…");
        assert_eq!(label("command_palette", "zh-CN"), "命令面板…");
    }

    // Join lines / reverse lines: the Edit > Line
    // Operations submenu's two new ids, pinned across all four languages --
    // same rationale as convert_leading_tabs_to_spaces/
    // convert_leading_spaces_to_tabs's dedicated tests above.
    #[test]
    fn label_returns_the_correct_join_lines_text_for_every_language() {
        assert_eq!(label("join_lines", "en"), "Join Lines");
        assert_eq!(label("join_lines", "zh-TW"), "合併行");
        assert_eq!(label("join_lines", "ja"), "行を結合");
        assert_eq!(label("join_lines", "zh-CN"), "合并行");
    }

    #[test]
    fn label_returns_the_correct_reverse_lines_text_for_every_language() {
        assert_eq!(label("reverse_lines", "en"), "Reverse Lines");
        assert_eq!(label("reverse_lines", "zh-TW"), "反轉行");
        assert_eq!(label("reverse_lines", "ja"), "行を反転");
        assert_eq!(label("reverse_lines", "zh-CN"), "反转行");
    }

    // Sort variants: the Edit > Line Operations submenu's
    // two new ids, pinned across all four languages -- same rationale as
    // join_lines/reverse_lines's dedicated tests above.
    #[test]
    fn label_returns_the_correct_sort_lines_case_insensitive_text_for_every_language() {
        assert_eq!(
            label("sort_lines_case_insensitive", "en"),
            "Sort Lines (Case-Insensitive)"
        );
        assert_eq!(
            label("sort_lines_case_insensitive", "zh-TW"),
            "排序行（不分大小寫）"
        );
        assert_eq!(
            label("sort_lines_case_insensitive", "ja"),
            "行を並べ替え（大文字小文字を区別しない）"
        );
        assert_eq!(
            label("sort_lines_case_insensitive", "zh-CN"),
            "排序行（不区分大小写）"
        );
    }

    #[test]
    fn label_returns_the_correct_sort_lines_numeric_text_for_every_language() {
        assert_eq!(label("sort_lines_numeric", "en"), "Sort Lines (Numeric)");
        assert_eq!(label("sort_lines_numeric", "zh-TW"), "排序行（數值）");
        assert_eq!(label("sort_lines_numeric", "ja"), "行を並べ替え（数値）");
        assert_eq!(label("sort_lines_numeric", "zh-CN"), "排序行（数值）");
    }

    // Clear recent files: the File menu's new
    // "clear_recent_files" item id, pinned across all four languages --
    // same rationale as join_lines/reverse_lines's dedicated tests above.
    #[test]
    fn label_returns_the_correct_clear_recent_files_text_for_every_language() {
        assert_eq!(label("clear_recent_files", "en"), "Clear Recently Opened");
        assert_eq!(label("clear_recent_files", "zh-TW"), "清除最近開啟的檔案");
        assert_eq!(
            label("clear_recent_files", "ja"),
            "最近使ったファイルをクリア"
        );
        assert_eq!(label("clear_recent_files", "zh-CN"), "清除最近打开的文件");
    }

    // Go to matching bracket: the Edit menu's new
    // "goto_matching_bracket" item id, pinned across all four languages --
    // same rationale as clear_recent_files's dedicated test above.
    #[test]
    fn label_returns_the_correct_goto_matching_bracket_text_for_every_language() {
        assert_eq!(
            label("goto_matching_bracket", "en"),
            "Go to Matching Bracket"
        );
        assert_eq!(label("goto_matching_bracket", "zh-TW"), "跳至對應括號");
        assert_eq!(label("goto_matching_bracket", "ja"), "対応する括弧に移動");
        assert_eq!(label("goto_matching_bracket", "zh-CN"), "跳转到匹配括号");
    }

    // Insert date/time: the Edit menu's new
    // "insert_datetime" item id, pinned across all four languages -- same
    // rationale as goto_matching_bracket's dedicated test above.
    #[test]
    fn label_returns_the_correct_insert_datetime_text_for_every_language() {
        assert_eq!(label("insert_datetime", "en"), "Insert Date/Time");
        assert_eq!(label("insert_datetime", "zh-TW"), "插入日期時間");
        assert_eq!(label("insert_datetime", "ja"), "日時を挿入");
        assert_eq!(label("insert_datetime", "zh-CN"), "插入日期时间");
    }

    // Find/replace in selection: the Edit menu's
    // new "replace_in_selection"/"replace_all_in_selection" item ids,
    // pinned across all four languages -- same rationale as
    // goto_matching_bracket's dedicated test above.
    #[test]
    fn label_returns_the_correct_replace_in_selection_text_for_every_language() {
        assert_eq!(label("replace_in_selection", "en"), "Replace in Selection");
        assert_eq!(label("replace_in_selection", "zh-TW"), "在選取範圍內取代");
        assert_eq!(label("replace_in_selection", "ja"), "選択範囲内で置換");
        assert_eq!(label("replace_in_selection", "zh-CN"), "在选取范围内替换");
    }

    #[test]
    fn label_returns_the_correct_replace_all_in_selection_text_for_every_language() {
        assert_eq!(
            label("replace_all_in_selection", "en"),
            "Replace All in Selection"
        );
        assert_eq!(
            label("replace_all_in_selection", "zh-TW"),
            "在選取範圍內全部取代"
        );
        assert_eq!(
            label("replace_all_in_selection", "ja"),
            "選択範囲内ですべて置換"
        );
        assert_eq!(
            label("replace_all_in_selection", "zh-CN"),
            "在选取范围内全部替换"
        );
    }

    // Signing + auto-update: the File menu's new
    // "check_for_updates" item id, pinned across all four languages --
    // same rationale as insert_datetime's dedicated test above.
    #[test]
    fn label_returns_the_correct_check_for_updates_text_for_every_language() {
        assert_eq!(label("check_for_updates", "en"), "Check for Updates…");
        assert_eq!(label("check_for_updates", "zh-TW"), "檢查更新…");
        assert_eq!(label("check_for_updates", "ja"), "アップデートを確認…");
        assert_eq!(label("check_for_updates", "zh-CN"), "检查更新…");
    }

    #[test]
    fn palette_excluded_ids_are_all_real_labels_entries() {
        // Guards PALETTE_EXCLUDED_IDS itself against a typo'd/stale id,
        // which would silently no-op that exclusion and inflate
        // palette_commands_includes_every_non_excluded_label's count into a
        // false pass below.
        for excluded in PALETTE_EXCLUDED_IDS {
            assert!(
                LABELS.iter().any(|(id, _, _, _, _)| id == excluded),
                "PALETTE_EXCLUDED_IDS references {excluded:?}, which isn't in LABELS"
            );
        }
    }

    #[test]
    fn palette_commands_excludes_every_container_and_self_id() {
        let commands = palette_commands("en".to_string());
        let ids: Vec<&str> = commands.iter().map(|c| c.id.as_str()).collect();
        for excluded in PALETTE_EXCLUDED_IDS {
            assert!(
                !ids.contains(excluded),
                "palette should not list {excluded:?}"
            );
        }
    }

    #[test]
    fn palette_commands_includes_every_non_excluded_label() {
        let commands = palette_commands("en".to_string());
        assert_eq!(commands.len(), LABELS.len() - PALETTE_EXCLUDED_IDS.len());
    }

    #[test]
    fn palette_commands_has_no_duplicate_ids() {
        let commands = palette_commands("en".to_string());
        let mut ids: Vec<&str> = commands.iter().map(|c| c.id.as_str()).collect();
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), before, "palette_commands has a duplicate id");
    }

    #[test]
    fn palette_commands_labels_match_the_requested_locale() {
        let en = palette_commands("en".to_string());
        assert_eq!(en.iter().find(|c| c.id == "save").unwrap().label, "Save");

        let zh_tw = palette_commands("zh-TW".to_string());
        assert_eq!(zh_tw.iter().find(|c| c.id == "save").unwrap().label, "儲存");

        let ja = palette_commands("ja".to_string());
        assert_eq!(ja.iter().find(|c| c.id == "open").unwrap().label, "開く…");

        let zh_cn = palette_commands("zh-CN".to_string());
        assert_eq!(
            zh_cn.iter().find(|c| c.id == "open").unwrap().label,
            "打开…"
        );
    }

    #[test]
    fn palette_commands_falls_back_to_english_for_an_unrecognized_locale() {
        let commands = palette_commands("fr-FR".to_string());
        assert_eq!(
            commands.iter().find(|c| c.id == "save").unwrap().label,
            "Save"
        );
    }
}
