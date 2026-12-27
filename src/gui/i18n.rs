//! UI translations for the two original AK820 Pro languages: English and
//! Simplified Chinese. Polish is intentionally absent from the interface.
//!
//! English literals are the canonical lookup keys; every key used through
//! `tr!` / `trf!` must have a non-empty Chinese entry (checked by tests).

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::settings::KeyboardLanguage;

macro_rules! tr {
    ($lang:expr, $text:literal $(,)?) => {
        $crate::gui::i18n::t($lang, $text)
    };
    ($lang:expr, $text:expr $(,)?) => {
        $crate::gui::i18n::t($lang, $text)
    };
}

macro_rules! trf {
    ($lang:expr, $text:literal $(, $arg:expr)* $(,)?) => {
        $crate::gui::i18n::format($crate::gui::i18n::t($lang, $text), &[$((&$arg).to_string()),*])
    };
}

pub(crate) use tr;
pub(crate) use trf;

fn table() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| ALL_TRANSLATIONS.iter().copied().collect())
}

pub fn t(lang: KeyboardLanguage, english: &'static str) -> &'static str {
    match lang {
        KeyboardLanguage::English => english,
        KeyboardLanguage::Chinese => table().get(english).copied().unwrap_or(english),
    }
}

/// Replaces each `{}` placeholder with the corresponding argument in order.
pub fn format(template: &str, args: &[String]) -> String {
    let mut out =
        String::with_capacity(template.len() + args.iter().map(String::len).sum::<usize>());
    let mut rest = template;
    let mut index = 0;
    while let Some(pos) = rest.find("{}") {
        out.push_str(&rest[..pos]);
        if let Some(arg) = args.get(index) {
            out.push_str(arg);
        } else {
            out.push_str("{}");
        }
        index += 1;
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    out
}

/// Localizes action summaries produced by `model::KeyAction::summary`.
pub fn localize_summary(lang: KeyboardLanguage, summary: &str) -> String {
    if let Some(rest) = summary.strip_prefix("Mouse: ") {
        return format!("{}: {}", t(lang, "Mouse"), rest);
    }
    if let Some(rest) = summary.strip_prefix("Macro: ") {
        return format!("{}: {}", t(lang, "Macro"), rest);
    }
    if summary == "Disabled" {
        return t(lang, "Disabled key").to_owned();
    }
    summary.to_owned()
}

/// Every translated UI string: `(English canonical key, Simplified Chinese)`.
pub const ALL_TRANSLATIONS: &[(&str, &str)] = &[
    ("Overview", "概览"),
    ("Lighting", "灯光"),
    ("Per-Key RGB", "单键 RGB"),
    ("Keys & Macros", "按键与宏"),
    ("TFT Screen", "小屏幕"),
    ("Settings", "设置"),
    ("Diagnostics", "诊断"),
    ("About", "关于"),
    ("Studio", "工作室"),
    ("Connected", "已连接"),
    ("Not detected", "未检测到"),
    ("No device", "无设备"),
    ("No device detected", "未检测到设备"),
    ("Connected · {}", "已连接 · {}"),
    ("Not detected · 0C45:8009", "未检测到 · 0C45:8009"),
    ("Apply to keyboard", "应用到键盘"),
    ("Unsaved changes", "未保存的更改"),
    ("Saved", "已保存"),
    ("Profile", "配置文件"),
    ("Dry-run", "试运行"),
    ("Ready.", "就绪。"),
    ("Dry-run enabled: frames are previewed only, nothing is sent.", "已启用试运行：仅预览数据帧，不会发送任何内容。"),
    ("Dry-run disabled: frames will be sent to the keyboard.", "已关闭试运行：数据帧将发送到键盘。"),
    ("Configuration error: {}", "配置错误：{}"),
    ("Started: {}", "已启动：{}"),
    ("Profile: {}", "配置文件：{}"),
    ("Ajazz AK820 Pro · 75%", "Ajazz AK820 Pro · 75%"),
    ("Connected ({})", "已连接（{}）"),
    ("Device not detected", "未检测到设备"),
    ("Refresh", "刷新"),
    ("Refresh status", "刷新状态"),
    ("Copy frames", "复制数据帧"),
    ("Copy diagnostic report", "复制诊断报告"),
    ("Frames copied to clipboard.", "数据帧已复制到剪贴板。"),
    ("Diagnostic report copied to clipboard.", "诊断报告已复制到剪贴板。"),
    ("Dry-run frame preview", "试运行数据帧预览"),
    ("No frame preview — pick a frame category above or run an action in dry-run.", "暂无数据帧预览——请选择上方的帧类别，或在试运行模式下执行操作。"),
    ("Save profile", "保存配置文件"),
    ("Save configuration", "保存配置"),
    ("Apply now", "立即应用"),
    ("Apply", "应用"),
    ("Profile saved", "配置文件已保存"),
    ("Saved profile", "已保存配置文件"),
    ("Saved config: {}", "已保存配置：{}"),
    ("Invalid profile: {}", "配置文件无效：{}"),
    ("Saved current profile", "已保存当前配置文件"),
    ("Switched to profile: {}", "已切换到配置文件：{}"),
    ("Profile '{}' already exists.", "配置文件“{}”已存在。"),
    ("Profile already named '{}'.", "配置文件名称已经是“{}”。"),
    ("Renamed profile: {} -> {}", "已重命名配置文件：{} -> {}"),
    ("Added profile '{}' (copy of current)", "已添加配置文件“{}”（当前配置的副本）"),
    ("Exported JSON: {}", "已导出 JSON：{}"),
    ("Exported TOML: {}", "已导出 TOML：{}"),
    ("Imported JSON profile", "已导入 JSON 配置文件"),
    ("Imported TOML configuration", "已导入 TOML 配置"),
    ("Cannot write {}: {}", "无法写入 {}：{}"),
    ("Cannot read {}: {}", "无法读取 {}：{}"),
    ("Invalid colour (expected #RRGGBB).", "颜色无效（应为 #RRGGBB）。"),
    ("Profile applied", "配置文件已应用"),
    ("Cannot run again: {}", "无法重新运行：{}"),
    ("Checking for updates…", "正在检查更新…"),
    ("Downloading update…", "正在下载更新…"),
    ("Update available: {}", "有可用更新：{}"),
    ("Updates checked.", "已检查更新。"),
    ("Could not check for updates.", "无法检查更新。"),
    ("Update complete.", "更新完成。"),
    ("Update installation failed.", "更新安装失败。"),
    ("Connection status, quick controls and TFT clock synchronization.", "连接状态、快捷控制与 TFT 时钟同步。"),
    ("Device", "设备"),
    ("75% · knob · 128×128 TFT screen · 0C45:8009 / 800A / FDFD", "75% · 旋钮 · 128×128 TFT 屏幕 · 0C45:8009 / 800A / FDFD"),
    ("Mode", "模式"),
    ("{} (active)", "{}（活动）"),
    ("TFT slot", "TFT 槽位"),
    ("{} · HID interfaces: {}", "{} · HID 接口：{}"),
    ("Battery", "电池"),
    ("No data (HID does not report battery level)", "无数据（HID 不上报电量）"),
    ("Connect the keyboard via USB cable or the 2.4 GHz dongle (udev rule).", "请通过 USB 线或 2.4 GHz 接收器连接键盘（udev 规则）。"),
    ("Quick actions", "快捷操作"),
    ("Sync time now", "立即同步时间"),
    ("Devices and services refreshed.", "已刷新设备与服务。"),
    ("Profile:", "配置文件："),
    ("Brightness", "亮度"),
    ("Effect", "效果"),
    ("{} / 5", "{} / 5"),
    ("Clock synchronization", "时钟同步"),
    ("ak820-sync.timer: {}", "ak820-sync.timer：{}"),
    ("active", "活动"),
    ("inactive", "未活动"),
    ("disabled", "已禁用"),
    ("Clock sync at session startup (oneshot timer 5 s after login) and when the keyboard is plugged in (udev). The keyboard RTC keeps time on its own.", "会话启动时（登录后 5 秒的单次定时器）以及键盘插入时（udev）同步时钟。键盘 RTC 会自动计时。"),
    ("Enable timer", "启用定时器"),
    ("Disable timer", "禁用定时器"),
    ("systemd --user service status refreshed.", "已刷新 systemd --user 服务状态。"),
    ("Shortcuts", "快捷入口"),
    ("RGB effects and directions", "RGB 效果与方向"),
    ("Per-key colours", "单键颜色"),
    ("Remapping and macros", "按键重映射与宏"),
    ("128×128 PNG/GIF editor", "128×128 PNG/GIF 编辑器"),
    ("Device, application, profiles", "设备、应用、配置文件"),
    ("HID, frames and tests", "HID、数据帧与测试"),
    ("Version and updates", "版本与更新"),
    ("Live preview, all effects, colour (Colorful / single colour) and lighting direction.", "实时预览、全部效果、颜色（彩色 / 单色）与灯光方向。"),
    ("Effect modes", "效果模式"),
    ("Live preview", "实时预览"),
    ("Reactive mode — click a key", "响应模式——点击按键"),
    ("Animated", "动画中"),
    ("Static", "静态"),
    ("{} · mode {:02} ({}) · brightness {}/5 · speed {}/5 · direction {}", "{} · 模式 {:02}（{}）· 亮度 {}/5 · 速度 {}/5 · 方向 {}"),
    ("Corrected preview (white balance + gamma).", "校正预览（白平衡 + 伽马）。"),
    ("Raw preview. Per-key colours override the preview for saved keys.", "原始预览。已保存按键的单键颜色会覆盖预览。"),
    ("Live from keyboard", "键盘实时颜色"),
    ("Waiting for live GET_FEATURE", "等待实时 GET_FEATURE"),
    ("OFFLINE FALLBACK", "离线回退"),
    ("Connected, live GET_FEATURE error: {}", "已连接，实时 GET_FEATURE 错误：{}"),
    (
        "Connected — waiting for live GET_FEATURE (requests {}, raw {}; 04 F5 colour read cycle in progress).",
        "已连接——等待实时 GET_FEATURE（请求 {}，原始 {}；正在执行 04 F5 颜色读取循环）。",
    ),
    ("Connected — waiting for live GET_FEATURE colour frames.", "已连接——等待实时 GET_FEATURE 颜色帧。"),
    ("OFFLINE FALLBACK: simulated effect palette, not device colours.", "离线回退：模拟效果色板，并非设备颜色。"),
    ("Parameters", "参数"),
    ("Effect: {:02} — {}", "效果：{:02} — {}"),
    ("Speed", "速度"),
    ("Colour mode", "颜色模式"),
    ("Colorful (RGB)", "彩色 (RGB)"),
    ("Single color", "单色"),
    ("Colorful uses the multi-colour palette of the effect.", "彩色模式使用效果的多色色板。"),
    ("This effect only supports Colorful (RGB). Single color is unavailable.", "此效果仅支持彩色 (RGB)，单色不可用。"),
    ("Lighting Direction", "灯光方向"),
    ("Left", "左"),
    ("Right", "右"),
    ("Up", "上"),
    ("Down", "下"),
    ("< left", "< 左"),
    ("> right", "> 右"),
    ("^ up", "^ 上"),
    ("v down", "v 下"),
    ("— (mode without direction)", "—（此模式无方向）"),
    ("Apply lighting", "应用灯光"),
    ("Preview correction (WB + gamma)", "预览校正（白平衡 + 伽马）"),
    ("Show corrected preview", "显示校正预览"),
    ("Reset correction", "重置校正"),
    ("R gain", "R 增益"),
    ("G gain", "G 增益"),
    ("B gain", "B 增益"),
    ("Gamma", "伽马"),
    ("SMD LED colour simulation — does not change HID frames.", "SMD 灯珠颜色模拟——不会更改 HID 数据帧。"),
    ("Per-key colour editor: groups, drag painting, eraser and upload.", "单键颜色编辑器：分组、拖动涂色、橡皮擦与上传。"),
    ("Keyboard", "键盘"),
    ("Saved: {}/{} LED keys", "已保存：{}/{} 个 LED 按键"),
    ("Eraser: click a key to turn its LED off", "橡皮擦：点击按键关闭其 LED"),
    ("Click and drag across keys to paint with the current colour. Selected keys have an orange outline.", "在按键上点击并拖动以使用当前颜色涂色。选中的按键带橙色边框。"),
    ("Group selection and tools", "分组选择与工具"),
    ("Quick selection", "快速选择"),
    ("Select all", "全选"),
    ("Deselect", "取消选择"),
    ("WASD", "WASD"),
    ("Arrows", "方向键"),
    ("Number row", "数字行"),
    ("Function row (F1–F12)", "功能键行（F1–F12）"),
    ("Modifiers", "修饰键"),
    ("Painting tools", "涂色工具"),
    ("Eraser (LED off)", "橡皮擦（关闭 LED）"),
    ("Fill selected", "填充所选"),
    ("Clear all", "全部清除"),
    ("Current colour: {} · selected: {}", "当前颜色：{} · 已选：{}"),
    ("Send to keyboard", "发送到键盘"),
    ("Colour palette", "调色板"),
    ("Select keys (or a group) to fill.", "请选择按键（或分组）以填充。"),
    ("Filled {} keys with {}", "已用 {} 填充 {} 个按键"),
    ("Cleared per-key RGB", "已清除单键 RGB"),
    ("No saved colours — paint some keys first.", "没有已保存的颜色——请先给按键涂色。"),
    ("{} key(s)", "{} 个按键"),
    ("Eraser", "橡皮擦"),
    ("Fill", "填充"),
    ("Paint", "画笔"),
    ("Pencil", "铅笔"),
    ("Undo", "撤销"),
    ("Redo", "重做"),
    ("Clear", "清除"),
    ("Cancel", "取消"),
    ("Interactive 75% layout with knob and TFT, Base/Fn layers, recording, key list and macro editor.", "交互式 75% 布局（含旋钮与 TFT）、Base/Fn 层、录制、按键列表与宏编辑器。"),
    ("Keyboard layout", "键盘布局"),
    ("Layer:", "层："),
    ("Base layer", "基础层"),
    ("Fn layer", "Fn 层"),
    ("Restore whole keyboard", "恢复整个键盘"),
    ("Restore default key", "恢复默认按键"),
    ("Click a key to edit it. Orange dot = changed mapping.", "点击按键进行编辑。橙色圆点 = 映射已更改。"),
    ("Assignment: {} ({})", "分配：{}（{}）"),
    ("Action: {}", "动作：{}"),
    ("default key", "默认按键"),
    ("Stop recording", "停止录制"),
    ("Listening for keyboard… press a key or shortcut", "正在监听键盘……请按键或快捷键"),
    ("Record key / combo", "录制按键 / 组合键"),
    ("Restore default", "恢复默认"),
    ("The physical key press or shortcut will be captured, e.g. Ctrl+Shift+S (Esc is also a key).", "将捕获实际按键或快捷键，例如 Ctrl+Shift+S（Esc 也是按键）。"),
    ("Key / action list", "按键 / 动作列表"),
    ("Search for a key or action…", "搜索按键或动作……"),
    ("Key assignment", "按键分配"),
    ("Click a key on the layout above to select an action: record a physical key or use the list categories (Basic, Function, Numpad, Multimedia, Mouse, System / Combos, Macros, Disable key).", "点击上方布局中的按键以选择动作：录制实际按键，或使用列表分类（基础、功能、小键盘、多媒体、鼠标、系统 / 组合键、宏、禁用按键）。"),
    ("Cancel key recording.", "已取消按键录制。"),
    ("Assigned {} -> {}", "已分配 {} -> {}"),
    ("Macro editor", "宏编辑器"),
    ("Recording macro — press keys", "正在录制宏——请按键"),
    ("Event timeline: Key Down / Key Up + delay in ms after the event. Record a sequence or add/edit a key from the list. The confirmed F6 template (26 ms / 0 ms, Once) can be sent to the keyboard.", "事件时间线：Key Down / Key Up + 事件后的毫秒延迟。可录制序列，或从列表添加/编辑按键。已确认的 F6 模板（26 ms / 0 ms，Once）可发送到键盘。"),
    ("New macro:", "新宏："),
    ("macro name", "宏名称"),
    ("+ New", "+ 新建"),
    ("Import/Export:", "导入/导出："),
    ("Import", "导入"),
    ("Export", "导出"),
    ("No macros. Create the first macro.", "暂无宏。请创建第一个宏。"),
    ("{} ({} ev.)", "{}（{} 个事件）"),
    ("Name:", "名称："),
    ("Mode:", "模式："),
    ("Once", "单次"),
    ("On hold", "按住时"),
    ("Loop", "循环"),
    ("Record macro", "录制宏"),
    ("Event timeline", "事件时间线"),
    ("No events — record a macro or add an event below.", "没有事件——请录制宏或在下方添加事件。"),
    ("KEY DOWN", "KEY DOWN"),
    ("KEY UP", "KEY UP"),
    ("key…", "按键…"),
    ("-> delay", "-> 延迟"),
    ("Delete", "删除"),
    ("Add:", "添加："),
    ("+ Add", "+ 添加"),
    ("Duplicate macro", "复制宏"),
    ("Delete macro", "删除宏"),
    ("Save macros", "保存宏"),
    ("Send macro (F6 template)", "发送宏（F6 模板）"),
    ("HID send: confirmed F6 template = KEY DOWN 26 ms + KEY UP 0 ms, Once mode.", "HID 发送：已确认的 F6 模板 = KEY DOWN 26 ms + KEY UP 0 ms，Once 模式。"),
    ("Select a macro from the list on the left or create a new one.", "请从左侧列表选择宏或新建宏。"),
    ("Macro", "宏"),
    ("Macro added", "已添加宏"),
    ("Macro duplicated", "已复制宏"),
    ("Macro deleted", "已删除宏"),
    ("Macro event deleted", "已删除宏事件"),
    ("Select a key for the macro event.", "请为宏事件选择按键。"),
    ("Macro event added", "已添加宏事件"),
    ("Macros saved", "宏已保存"),
    ("Macro recorded", "宏已录制"),
    ("Macro recording finished.", "宏录制已结束。"),
    ("Recording macro: press keys in the window, then Stop.", "正在录制宏：请在窗口中按键，然后点击停止。"),
    ("Macro (confirmed F6 template)", "宏（已确认 F6 模板）"),
    ("Exported macros: {}", "已导出宏：{}"),
    ("Cannot save {}: {}", "无法保存 {}：{}"),
    ("Macro export error: {}", "宏导出错误：{}"),
    ("Invalid macro JSON: {}", "宏 JSON 无效：{}"),
    ("Imported macros ({})", "已导入宏（{}）"),
    ("No macro was imported (empty or invalid).", "未导入任何宏（为空或无效）。"),
    ("No macros saved — create a macro in the editor below.", "没有已保存的宏——请在下方编辑器创建宏。"),
    ("No key the action is assigned to.", "没有分配该动作的按键。"),
    ("Key will not generate any event.", "按键不会产生任何事件。"),
    ("No search results.", "没有搜索结果。"),
    ("Basic", "基础"),
    ("Function", "功能"),
    ("Numpad", "小键盘"),
    ("Multimedia", "多媒体"),
    ("Mouse", "鼠标"),
    ("System / Combos", "系统 / 组合键"),
    ("Macros", "宏"),
    ("Disable key", "禁用按键"),
    ("Modifiers:", "修饰键："),
    ("Colors", "颜色"),
    ("Volume up", "增大音量"),
    ("Volume down", "减小音量"),
    ("Mute", "静音"),
    ("Play / Pause", "播放 / 暂停"),
    ("Next track", "下一曲"),
    ("Previous track", "上一曲"),
    ("Stop", "停止"),
    ("Calculator", "计算器"),
    ("Browser", "浏览器"),
    ("Mail", "邮件"),
    ("Left button", "左键"),
    ("Right button", "右键"),
    ("Middle button", "中键"),
    ("Back", "后退"),
    ("Forward", "前进"),
    ("Scroll up", "向上滚动"),
    ("Scroll down", "向下滚动"),
    ("128×128 PNG/GIF editor: preview, canvas, drag timeline, tools and upload.", "128×128 PNG/GIF 编辑器：预览、画布、拖动时间线、工具与上传。"),
    ("1:1 preview", "1:1 预览"),
    ("Frames: {}", "帧数：{}"),
    ("{}×{} px", "{}×{} px"),
    ("File (PNG/GIF)", "文件（PNG/GIF）"),
    ("path to .png / .gif", ".png / .gif 路径"),
    ("New", "新建"),
    ("Crop / scale", "裁剪 / 缩放"),
    ("Fit", "适应"),
    ("Crop", "裁剪"),
    ("Stretch", "拉伸"),
    ("Preview and editor show the crop result. You can also drop a PNG/GIF onto the window.", "预览与编辑器显示裁剪结果。也可以将 PNG/GIF 拖放到窗口。"),
    ("Canvas", "画布"),
    ("Edit", "编辑"),
    ("Preview", "预览"),
    ("Grid", "网格"),
    ("Refresh preview", "刷新预览"),
    ("Frame {} / {}", "第 {} / {} 帧"),
    ("Timeline", "时间线"),
    ("drag a frame to reorder", "拖动帧以重新排序"),
    ("ms", "毫秒"),
    ("+ Frame", "+ 帧"),
    ("Duplicate", "复制"),
    ("Text", "文本"),
    ("Font size", "字号"),
    ("Add text", "添加文本"),
    ("Type text…", "输入文本……"),
    ("Colour and output", "颜色与输出"),
    ("HEX", "HEX"),
    ("invalid", "无效"),
    ("Recent:", "最近："),
    ("GIF export", "GIF 导出"),
    ("TFT slot:", "TFT 槽位："),
    ("Sync time", "同步时间"),
    ("Export GIF", "导出 GIF"),
    ("Send to screen", "发送到屏幕"),
    ("New TFT project (128×128).", "新建 TFT 项目（128×128）。"),
    ("TFT project deleted.", "已删除 TFT 项目。"),
    ("Image/GIF loaded into the TFT editor.", "图像/GIF 已载入 TFT 编辑器。"),
    ("Loaded image/GIF into the TFT editor.", "已将图像/GIF 载入 TFT 编辑器。"),
    ("TFT image reprocessed with new crop options.", "已使用新的裁剪选项重新处理 TFT 图像。"),
    ("Frame moved on the timeline.", "已在时间线上移动帧。"),
    ("Frame moved.", "已移动帧。"),
    ("Last TFT edit undone.", "已撤销上一次 TFT 编辑。"),
    ("TFT edit redone.", "已重做 TFT 编辑。"),
    ("Set {} ms for all frames.", "已将全部帧设置为 {} 毫秒。"),
    ("TFT frame deleted.", "已删除 TFT 帧。"),
    ("Type text to add it to the frame.", "请输入文本以添加到帧。"),
    ("Added text \"{}\" to the frame.", "已将文本“{}”添加到帧。"),
    ("Image options (brightness / contrast / FPS / frame limit)", "图像选项（亮度 / 对比度 / FPS / 帧数上限）"),
    ("Changing these options reprocesses the source and resets frame edits.", "更改这些选项会重新处理源文件并重置帧编辑。"),
    ("Speed / FPS:", "速度 / FPS："),
    ("Brightness:", "亮度："),
    ("Contrast:", "对比度："),
    ("Frame limit:", "帧数上限："),
    ("frames", "帧"),
    ("TFT image reprocessed with new options.", "已使用新选项重新处理 TFT 图像。"),
    ("Screen clock", "屏幕时钟"),
    ("Clock style / theme:", "时钟样式 / 主题："),
    ("Digital", "数字"),
    ("Analog", "指针"),
    ("Minimal", "极简"),
    ("Date & time", "日期与时间"),
    ("Local style (no HID frame)", "本地样式（无 HID 数据帧）"),
    ("Save style to profile", "保存样式到配置文件"),
    ("Time sync uses the confirmed RTC transaction. The clock style choice is stored locally.", "时间同步使用已确认的 RTC 事务。时钟样式选择保存在本地。"),
    ("Saved TFT clock style", "已保存 TFT 时钟样式"),
    ("TFT: {}", "TFT：{}"),
    ("TFT: cannot open screen collection (0xFF68/0xFF67).", "TFT：找不到屏幕集合（0xFF68/0xFF67）。"),
    ("TFT: sent slot {}, {} chunks ({} B).", "TFT：已发送槽位 {}，{} 个数据块（{} B）。"),
    ("TFT: error — {}", "TFT：错误——{}"),
    ("TFT: no chunks to send.", "TFT：没有可发送的数据块。"),
    ("Dry-run: TFT slot {} — {} chunks ({} B), nothing sent.", "试运行：TFT 槽位 {}——{} 个数据块（{} B），未发送。"),
    ("Device, Application and Profiles tabs — Sleep Time, Debounce, Win Lock, tray, autostart and JSON import/export.", "设备、应用与配置文件——休眠时间、按键响应、Win 锁定、托盘、自启动与 JSON 导入/导出。"),
    ("Not sent by the application", "应用未发送"),
    ("Sleep Time:", "休眠时间："),
    ("No Sleep", "不休眠"),
    ("1 min", "1 分钟"),
    ("5 min", "5 分钟"),
    ("30 min", "30 分钟"),
    ("Debounce / Key Response:", "消抖 / 按键响应："),
    ("{} Level", "{} 级"),
    ("Win key lock:", "Win 键锁定："),
    ("Locked", "已锁定"),
    ("sent immediately", "立即发送"),
    ("Send Sleep + Key Response", "发送休眠 + 按键响应"),
    ("Restore defaults (locally)", "恢复默认（本地）"),
    ("Advanced (local — no HID frame)", "高级（本地——无 HID 数据帧）"),
    ("Backlight timeout (min):", "背光超时（分钟）："),
    ("Polling rate:", "回报率："),
    ("Debounce (ms):", "消抖（毫秒）："),
    ("Application", "应用"),
    ("Close to tray on X; exit: Quit or Ctrl+Q", "按 X 关闭到托盘；退出：退出或 Ctrl+Q"),
    ("Start minimized to tray (--minimized)", "启动时最小化到托盘（--minimized）"),
    ("Launch with the system (autostart)", "随系统启动（自启动）"),
    ("Sync TFT clock when the app starts", "应用启动时同步 TFT 时钟"),
    ("Sync at login (autostart)", "登录时同步（自启动）"),
    ("Menu language:", "菜单语言："),
    ("UI language — 0 HID frames", "界面语言——0 个 HID 数据帧"),
    ("Dry-run — build and show frames, do not send", "试运行——构建并显示数据帧，不发送"),
    ("Autostart entry managed automatically.", "自启动项自动管理。"),
    ("Active: {}", "当前：{}"),
    ("New profile:", "新配置文件："),
    ("e.g. Gaming", "例如 Gaming"),
    ("Add (copy)", "添加（副本）"),
    ("Rename:", "重命名："),
    ("Rename", "重命名"),
    ("Import/export:", "导入/导出："),
    ("/path/to/profile.json or .toml", "/路径/到/配置文件.json 或 .toml"),
    ("Export JSON", "导出 JSON"),
    ("Import JSON", "导入 JSON"),
    ("Export TOML", "导出 TOML"),
    ("Import TOML", "导入 TOML"),
    ("Preview config.toml", "预览 config.toml"),
    ("Profile invalid: {}", "配置文件无效：{}"),
    ("Restored local defaults.", "已恢复本地默认设置。"),
    ("Win key lock: enabled", "Win 键锁定：已启用"),
    ("Win key lock: disabled", "Win 键锁定：已禁用"),
    ("Sleep Time {} + Key Response {} Level", "休眠时间 {} + 按键响应 {} 级"),
    ("Sent. Please fix profile settings.", "已发送。请修复配置文件设置。"),
    ("Connection tests, HID tables, systemd --user status, dry-run and readable frame preview.", "连接测试、HID 表、systemd --user 状态、试运行与可读数据帧预览。"),
    ("Connection and tests", "连接与测试"),
    ("Test connection", "测试连接"),
    ("Refresh devices", "刷新设备"),
    ("Dry-run enabled: frame sending disabled.", "已启用试运行：禁止发送数据帧。"),
    ("Dry-run disabled: frames will be sent.", "已关闭试运行：数据帧将发送。"),
    ("Sending to the device is disabled.", "已禁止向设备发送。"),
    ("Send buttons use the selected HID interface.", "发送按钮使用所选的 HID 接口。"),
    ("Refreshed HID devices and systemd services.", "已刷新 HID 设备与 systemd 服务。"),
    ("HID interfaces (/dev/hidraw*)", "HID 接口（/dev/hidraw*）"),
    ("No Ajazz AK820 Pro detected (VID 0c45, PID 8009/800a/fdfd).", "未检测到 Ajazz AK820 Pro（VID 0c45，PID 8009/800a/fdfd）。"),
    ("Check the USB connection / dongle and the udev rule.", "请检查 USB 连接 / 接收器以及 udev 规则。"),
    ("Select", "选择"),
    ("Path", "路径"),
    ("Interface", "接口"),
    ("Product", "产品"),
    ("By default the control collection is selected (0xFF13 -> 0xFF68 -> vendor). Manual selection is used when sending frames.", "默认选择控制集合（0xFF13 -> 0xFF68 -> 厂商）。发送数据帧时使用手动选择。"),
    ("systemd --user services", "systemd --user 服务"),
    ("Unit", "单元"),
    ("State (raw)", "状态（原始）"),
    ("Summary", "摘要"),
    ("active={}", "active={}"),
    ("Enable timer (enable --now)", "启用定时器（enable --now）"),
    ("Disable timer (disable --now)", "禁用定时器（disable --now）"),
    ("Clock sync: at startup (oneshot timer 5 s after session start) and when the keyboard is plugged in (udev).", "时钟同步：启动时（会话开始后 5 秒的单次定时器）以及键盘插入时（udev）。"),
    ("Frame preview", "数据帧预览"),
    ("dry-run preview", "试运行预览"),
    ("Time sync frames", "时间同步数据帧"),
    ("Lighting frames", "灯光数据帧"),
    ("Per-key RGB frames", "单键 RGB 数据帧"),
    ("Time sync frame preview: {} frames (nothing sent).", "时间同步数据帧预览：{} 帧（未发送）。"),
    ("Lighting frame preview: {} frames (nothing sent).", "灯光数据帧预览：{} 帧（未发送）。"),
    ("Per-key RGB frame preview: {} frames (nothing sent).", "单键 RGB 数据帧预览：{} 帧（未发送）。"),
    ("Invalid RGB colour in profile.", "配置文件中的 RGB 颜色无效。"),
    ("HID interfaces", "HID 接口"),
    ("Live colour sync", "实时颜色同步"),
    ("Reading colours from the keyboard", "正在从键盘读取颜色"),
    ("Live sync idle", "实时同步空闲"),
    ("frames received", "已接收帧"),
    ("keys tracked", "已跟踪按键"),
    ("Connection test OK — {} interfaces, control {} ({}).", "连接测试通过——{} 个接口，控制接口 {}（{}）。"),
    ("Connection test: no control HID collection.", "连接测试：没有控制 HID 集合。"),
    ("Connection test: no Ajazz AK820 Pro detected (0C45:8009/800A/FDFD).", "连接测试：未检测到 Ajazz AK820 Pro（0C45:8009/800A/FDFD）。"),
    ("Connection test: {}", "连接测试：{}"),
    ("Selected HID device: {}", "已选择 HID 设备：{}"),
    ("Cannot open {}: {} (install udev/99-ajazz-ak820-pro.rules or check permissions)", "无法打开 {}：{}（请安装 udev/99-ajazz-ak820-pro.rules 或检查权限）"),
    ("No Ajazz AK820 Pro interface found (check cable and udev rule)", "未找到 Ajazz AK820 Pro 接口（请检查线缆与 udev 规则）"),
    ("AK820-Linux — native Linux app for the Ajazz AK820 Pro, updates and changelog.", "AK820-Linux——Ajazz AK820 Pro 的原生 Linux 应用、更新与更新日志。"),
    ("Version {} · GPL-3.0-or-later", "版本 {} · GPL-3.0-or-later"),
    ("Ajazz AK820 Pro configurator: RGB lighting, per-key RGB, 128×128 TFT screen, keys and macros, profiles, tray, autostart and updates verified with SHA-256 and Ed25519.", "Ajazz AK820 Pro 配置工具：RGB 灯光、单键 RGB、128×128 TFT 屏幕、按键与宏、配置文件、托盘、自启动，以及使用 SHA-256 和 Ed25519 验证的更新。"),
    ("GitHub: Atom-66/AK820-Linux", "GitHub: Atom-66/AK820-Linux"),
    ("Website: ak820.atomcode.pl", "网站：ak820.atomcode.pl"),
    ("Updates (GitHub Releases)", "更新（GitHub Releases）"),
    ("auto every 6 h", "每 6 小时自动检查"),
    ("auto disabled", "自动检查已禁用"),
    ("Automatically check for updates in the background", "在后台自动检查更新"),
    ("Check now", "立即检查"),
    ("Checking…", "检查中……"),
    ("Installing…", "安装中……"),
    ("Current version: v{}", "当前版本：v{}"),
    ("Method: {}", "方式：{}"),
    ("Package: {}", "安装包：{}"),
    ("Update", "更新"),
    ("No package for this install method — download manually from GitHub Releases.", "此安装方式没有可用安装包——请从 GitHub Releases 手动下载。"),
    ("Release on GitHub", "GitHub 上的发布"),
    ("You have the latest version.", "您已是最新版本。"),
    ("Installed new version: {}", "已安装新版本：{}"),
    ("Restart now", "立即重启"),
    ("Restart to use the new version.", "重启以使用新版本。"),
    ("Package ready (verification complete):", "安装包已就绪（验证完成）："),
    ("Packages are verified with the SHA-256 checksum from SHA256SUMS and the Ed25519 signature (SHA256SUMS.sig). Download folder: {}", "安装包通过 SHA256SUMS 中的 SHA-256 校验和 Ed25519 签名（SHA256SUMS.sig）验证。下载目录：{}"),
    ("Changelog", "更新日志"),
    ("Macro: {}", "宏：{}"),
    ("Mouse: {}", "鼠标：{}"),
    ("Disabled", "已禁用"),
    ("Disabled key", "禁用按键"),
    ("Knob", "旋钮"),
    ("TFT", "TFT"),
    ("Source: {} frames", "源：{} 帧"),
    ("Blob: {} ({} frames, {} chunks 4096 B)", "数据块：{}（{} 帧，{} 个 4096 B 分块）"),
    ("Saved GIF: {}", "已保存 GIF：{}"),
    ("Export GIF: {}", "导出 GIF：{}"),
    ("Save GIF: {}", "保存 GIF：{}"),
    ("Wait for the profile to save", "等待配置文件保存"),
    ("Profile not saved", "配置文件未保存"),
    ("Unknown key: {}", "未知按键：{}"),
    ("Unknown action: {}", "未知动作：{}"),
    ("TFT menu language", "TFT 菜单语言"),
    ("English", "English"),
    ("中文", "中文"),
    ("Search", "搜索"),
    ("Please wait", "请稍候"),
    ("None", "无"),
    ("Unknown", "未知"),
    ("Active profile", "当前配置文件"),
    ("Autostart {} ({})", "自启动 {}（{}）"),
    ("Delete frame", "删除帧"),
    ("Device, Application and Profiles — Sleep Time, Debounce, Win Lock, tray, autostart and JSON import/export.", "设备、应用与配置文件——休眠时间、消抖、Win 锁定、托盘、自启动与 JSON 导入/导出。"),
    ("Dry-run: {} — {} frames, nothing sent to the device.", "试运行：{}——{} 帧，未向设备发送任何内容。"),
    ("Exported GIF: {}", "已导出 GIF：{}"),
    ("HID protocol confirmed", "HID 协议已确认"),
    ("Loaded image/GIF into the TFT editor", "已将图像/GIF 载入 TFT 编辑器"),
    ("Local only (no confirmed HID frame)", "仅本地（没有已确认的 HID 数据帧）"),
    ("Mapping saved", "映射已保存"),
    ("New macro", "新建宏"),
    ("Open AK820-Linux", "打开 AK820-Linux"),
    ("Per-Key RGB ({} keys)", "单键 RGB（{} 个按键）"),
    ("Profile and application settings are stored in the config folder.", "配置文件与应用设置保存在配置文件夹中。"),
    ("Profiles", "配置文件列表"),
    ("Quit", "退出"),
    ("Renamed profile", "已重命名配置文件"),
    ("Restored default key", "已恢复默认按键"),
    ("Restored default keyboard", "已恢复默认键盘"),
    ("Saved per-key RGB", "已保存单键 RGB"),
    ("Time sync (slot {})", "时间同步（槽位 {}）"),
    ("enabled", "已启用"),
    ("{} (copy)", "{}（副本）"),
    ("{} frames received · {} keys tracked · {} cycles", "已接收 {} 帧 · 已跟踪 {} 个按键 · {} 个周期"),
    ("{} — profile '{}' and {}", "{}——配置文件“{}”和 {}"),
    ("{}: error — {}", "{}：错误——{}"),
    ("{}: sent {} frames.", "{}：已发送 {} 帧。"),
    ("Base", "基础"),
    ("Fn", "Fn"),
    ("Orange", "橙色"),
    ("Red", "红色"),
    ("Yellow", "黄色"),
    ("Green", "绿色"),
    ("Cyan", "青色"),
    ("Blue", "蓝色"),
    ("Purple", "紫色"),
    ("White", "白色"),
    ("off", "关闭"),
    ("static", "静态"),
    ("single-on", "单键亮"),
    ("single-off", "单键灭"),
    ("glittering", "闪烁"),
    ("falling", "流星"),
    ("colourful", "多彩"),
    ("breath", "呼吸"),
    ("spectrum", "光谱"),
    ("outward", "扩散"),
    ("scrolling", "滚动"),
    ("rolling", "波浪"),
    ("rotating", "旋转"),
    ("explode", "爆炸"),
    ("launch", "发射"),
    ("ripples", "涟漪"),
    ("flowing", "流动"),
    ("pulsating", "脉动"),
    ("tilt", "倾斜"),
    ("shuttle", "穿梭"),
    ("Enabled", "已启用"),
    ("Showing profile options", "显示配置文件选项"),
    ("Read", "读取"),
    ("Write", "写入"),
    ("75% · knob · 128×128 TFT screen", "75% · 旋钮 · 128×128 TFT 屏幕"),
    ("{} · interfaces: {}", "{} · 接口：{}"),
    ("{} · mode {} ({}) · brightness {}/5 · speed {}/5 · direction {}", "{} · 模式 {}（{}）· 亮度 {}/5 · 速度 {}/5 · 方向 {}"),
    ("Effect: {} — {}", "效果：{} — {}"),
    ("Advanced (local only)", "高级（仅本地）"),
    ("UI only", "仅界面"),
    ("Dry-run — preview frames without sending", "试运行——仅预览数据帧，不发送"),
    ("PNG or GIF file", "PNG 或 GIF 文件"),
    ("Recorded key: {} -> {}", "已录制按键：{} -> {}"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn has_polish_diacritic(text: &str) -> bool {
        text.chars().any(|c| "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ".contains(c))
    }

    #[test]
    fn translation_table_is_complete_and_clean() {
        assert!(!ALL_TRANSLATIONS.is_empty());
        let mut seen_en = HashSet::new();
        for (english, chinese) in ALL_TRANSLATIONS {
            assert!(!english.trim().is_empty(), "empty English key");
            assert!(
                !chinese.trim().is_empty(),
                "empty Chinese translation for {english}"
            );
            assert!(
                !has_polish_diacritic(english),
                "Polish diacritic in English key: {english}"
            );
            assert!(
                !has_polish_diacritic(chinese),
                "Polish diacritic in Chinese value: {chinese}"
            );
            assert!(seen_en.insert(*english), "duplicate English key: {english}");
        }
    }

    fn extract_keys(source: &str, tag: &str) -> Vec<String> {
        let mut keys = Vec::new();
        for (index, _) in source.match_indices(tag) {
            let after = &source[index + tag.len()..];
            let Some(comma) = after.find(',') else {
                continue;
            };
            let rest = after[comma + 1..].trim_start();
            if !rest.starts_with('"') {
                continue;
            }
            let mut value = String::new();
            let mut escaped = false;
            for ch in rest[1..].chars() {
                if escaped {
                    value.push(match ch {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        other => other,
                    });
                    escaped = false;
                    continue;
                }
                match ch {
                    '\\' => escaped = true,
                    '"' => break,
                    _ => value.push(ch),
                }
            }
            keys.push(value);
        }
        keys
    }

    #[test]
    fn every_ui_literal_has_both_languages() {
        let sources = [
            include_str!("mod.rs"),
            include_str!("tabs.rs"),
            include_str!("keys_tab.rs"),
            include_str!("perkey.rs"),
            include_str!("tft_tab.rs"),
            include_str!("theme.rs"),
            include_str!("tray.rs"),
            include_str!("picker.rs"),
        ];
        let mut keys = Vec::new();
        for source in sources {
            for tag in ["tr!(", "trf!("] {
                keys.extend(extract_keys(source, tag));
            }
        }
        assert!(!keys.is_empty(), "no UI translation keys found");
        for key in keys {
            assert!(
                ALL_TRANSLATIONS.iter().any(|(en, _)| *en == key),
                "missing translation for: {key}"
            );
        }
    }

    #[test]
    fn format_replaces_placeholders_in_order() {
        assert_eq!(
            format("a {} b {}", &["1".to_owned(), "2".to_owned()]),
            "a 1 b 2"
        );
        assert_eq!(format("no placeholders", &[]), "no placeholders");
        assert_eq!(format("x {} y", &[]), "x {} y");
    }

    #[test]
    fn english_and_chinese_lookup_work() {
        assert_eq!(t(KeyboardLanguage::English, "Overview"), "Overview");
        assert_eq!(t(KeyboardLanguage::Chinese, "Overview"), "概览");
        assert_eq!(t(KeyboardLanguage::Chinese, "missing key"), "missing key");
    }
}
