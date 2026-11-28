//! The F1 settings menu. F1 shows and hides it while our window has the
//! focus; Up/Down pick a setting, Left/Right change it, Enter runs the line
//! picked (save, save and restart, preload shaders, reset, close), Esc
//! closes. Preloading saves, ends this run and has the launcher make every
//! shader before the title starts again (`VICTORY_PRELOAD=1`, `victory
//! preload`); it asks for a second Enter first. While it is
//! shown the title sees no keyboard (`crate::SETTINGS_MENU_OPEN`, read by the
//! input module); a pad still works.
//!
//! The settings are read once at start, so a change is saved at once (as well as by the save
//! lines) to the file
//! `VICTORY_MENU_FILE` names (`scripts\play-foxhound.ps1` sets it to
//! `victory-settings.txt` in the repository's folder and applies it at every
//! start) and takes effect at the next start; "SAVE AND RESTART" starts the
//! launcher again (`VICTORY_MENU_PLAY`, with `VICTORY_MENU_ARGS`) and ends
//! this run. The `VICTORY_MENU_...` settings are the launcher's own choices
//! (DLSS mode, frame generation, frame rate, console, picture size), which it
//! turns into the layer's switches; the others are the switches themselves.
//!
//! In every build, as the stats panel is. Drawn as
//! that panel is: white text on a black box, copied onto the swap chain's
//! buffer, in the middle of the picture.
//!
//! With `VICTORY_SETTINGS_MENU=1` (ticket 254) our menu (`settings_menu.rs`: tabs laid out like
//! the launcher, 174's look) takes this box's place: F1 and F6 open it, this box never draws and
//! its key thread never starts. Its values, file, saving and actions stay this menu's, so the file
//! and its keys are the same; MFG UNLOCKER and the Series X picture have no row there, and a save
//! leaves out a `VICTORY_MFG_UNLOCKER` line.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::font::{colours, glyph};
use super::settings_menu::{self as ours, Does, Key, Layout, Nav, Repeater};
use super::{Host, HostList, transition};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const COLUMNS: u32 = 60;
/// Lines of the box: a title, a help line, a blank, the settings shown, a
/// blank, what the line picked does (`ABOUT`, else blank), a note and the
/// repository's link.
const ROWS: usize = 20;
const LINES: u32 = ROWS as u32 + 9;
/// The action that preloads shaders, and what is said of it while it is picked.
const PRELOAD: usize = 2;
pub(super) const ABOUT_PRELOAD: [&str; 3] = [
    "MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN.",
    "TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE.",
    "A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD.",
];
/// The actions that export and import the game's save (`crate::save_share`), and what is said
/// of them while they are picked.
const EXPORT: usize = 4;
const IMPORT: usize = 5;
pub(super) const ABOUT_EXPORT: [&str; 3] = [
    "MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF",
    "GAME_SCARLETT_MASTER.EXE. SEND THAT ZIP TO SHARE IT.",
    "YOUR SAVE STAYS AS IT IS. GAME SETTINGS ARE LEFT OUT.",
];
pub(super) const ABOUT_IMPORT: [&str; 3] = [
    "PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF",
    "GAME_SCARLETT_MASTER.EXE, THEN PRESS ENTER HERE AND",
    "PICK IT FROM THE LIST. YOUR GAME SETTINGS ARE KEPT.",
];
/// The list IMPORT SAVE opens: the saves in `Saves`, then a line back to the settings.
const PICK_TITLE: &str = "IMPORT SAVE                       ESC GOES BACK";
const PICK_HELP: &str = "UP/DOWN PICK  ENTER TWICE IMPORTS IT";
const PICK_NONE: &str = "  NONE YET: PUT A SAVE ZIP INTO SAVES IN THE GAME FOLDER";
const PICK_BACK: &str = "BACK TO THE SETTINGS";
const ABOUT_PICK: [&str; 3] = [
    "THE SAVE ZIPS IN SAVES, IN THE GAME FOLDER, NEWEST FIRST.",
    "ENTER TWICE: THE GAME RESTARTS WITH THE SAVE PICKED.",
    "YOUR OLD SAVE IS ZIPPED INTO SAVES FIRST, SO IT IS KEPT.",
];
/// The note after the first Enter on a save in the list: the second one imports it.
const CONFIRM_IMPORT: &str = "ENTER AGAIN: IMPORT IT AND RESTART THE GAME";
/// The longest save name shown in the list.
const IMPORT_NAME: usize = 56;

/// A save's file name as the menu's letters can show it.
fn shown_name(name: &str) -> String {
    name.chars()
        .map(|c| c.to_ascii_uppercase())
        .map(|c| if c.is_ascii() && glyph(c as u8) != glyph(b'#') { c } else { '-' })
        .take(IMPORT_NAME)
        .collect()
}

/// The setting that turns MFG Unlocker on, and what is said of it while it is picked.
const MFG: &str = "VICTORY_MFG_UNLOCKER";
const ABOUT_MFG: [&str; 3] = [
    "A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS.",
    "ON: DOWNLOADED FROM ITS GITHUB AT THE NEXT START, THEN RUN.",
    "NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF.",
];
/// The DLSS setting, and what is said while it is picked on in a start without NVIDIA's files.
const DLSS: &str = "VICTORY_MENU_DLSS";
const ABOUT_NO_DLSS: [&str; 3] = [
    "THE NVIDIA DLSS FILES ARE NOT ON THIS PC YET: THEY ARE",
    "DOWNLOADED FROM NVIDIA ON GITHUB AT THE NEXT START",
    "(ABOUT 70 MB, ONCE). SAVE AND RESTART NOW DOES IT.",
];
/// Frame generation that this run did not start with: it is made ready only at a start with it
/// on (a start with it ready but off held some PCs at 14 fps, #515, #574), so turning it on takes
/// a restart; a run started with it on changes it, or turns it off, live.
const ABOUT_FRAMEGEN_RESTART: [&str; 3] = [
    "RESTART REQUIRED TO ENABLE FRAME GENERATION: THIS RUN",
    "STARTED WITHOUT IT. SAVE AND RESTART NOW TURNS IT ON.",
    "AFTER THAT IT CHANGES, OR TURNS OFF, LIVE.",
];
const FRAMEGEN: &str = "VICTORY_MENU_FRAMEGEN";
/// The console, and the picture row of each: only the one of the console picked is shown.
const CONSOLE: &str = "VICTORY_MENU_CONSOLE";
const X_RES: &str = "VICTORY_MENU_RES";
const S_RES: &str = "VICTORY_MENU_S_RES";
/// The Series S scene sizes and the DLSS mode of each (the picture is 1920x1080). Only DLSS
/// changes it: the title's own FidelityFX path from 540 stopped it at the start (0xc0000094,
/// a division by zero in the title, 2026-11-28), so with DLSS off the scene stays at 720.
const S_MODES: [(&str, &str); 4] = [("1080", "dlaa"), ("720", "quality"), ("626", "balanced"), ("540", "performance")];
pub(super) const ABOUT_S_RES: [&str; 3] = [
    "THE SIZE THE GAME RENDERS AT. THE PICTURE IS 1920X1080.",
    "OTHER THAN 720 NEEDS DLSS: THIS SETS ITS MODE (1080 IS",
    "DLAA, 720 QUALITY, 626 BALANCED, 540 PERFORMANCE).",
];
/// The note after the first Enter on it: the second one does it.
const CONFIRM_PRELOAD: &str = "ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD";
/// The last line of the box: where this build comes from.
const REPO: &str = "GITHUB.COM/TRUSTNO1-CODER/VICTORY-NVIDIA";
const RIM: u32 = 4;
const UPLOADS: usize = 4;

/// A setting: the variable, its name in the menu, the values it takes
/// (`""`: not set, the build's own default), and whether a change applies at once.
struct Item {
    var: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    live: bool,
}

const ON_UNSET: &[(&str, &str)] = &[("1", "ON"), ("", "OFF")];
const UNSET_ON: &[(&str, &str)] = &[("", "OFF"), ("1", "ON")];
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 OFF")];

/// The first value of each is what the launcher starts with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // The launcher's own choices.
    Item { var: "VICTORY_MENU_DLSS", label: "DLSS", values: &[("quality", "QUALITY"), ("balanced", "BALANCED"), ("performance", "PERFORMANCE"), ("dlaa", "DLAA (NATIVE)"), ("off", "OFF")], live: false },
    Item { var: "VICTORY_MENU_FRAMEGEN", label: "FRAME GENERATION", values: &[("0", "OFF"), ("2", "2X"), ("3", "3X"), ("4", "4X"), ("5", "5X"), ("6", "6X (MOST)")], live: false },
    // DLSS Frame Generation where it runs (RTX 40 and later), else AMD's FSR 3 (2X only).
    Item { var: "VICTORY_MENU_FG_TYPE", label: "FRAME GEN TYPE", values: &[("auto", "AUTO"), ("dlss", "DLSS"), ("fsr", "FSR 3 (OLDER CARDS)")], live: false },
    // Someone else's mod (apps\victory\src\play.rs): downloaded at the next start, then loaded.
    Item { var: MFG, label: "MFG UNLOCKER (MOD, RTX 20/30)", values: UNSET_ON, live: false },
    Item { var: "VICTORY_MENU_FPS", label: "FRAME RATE CAP", values: &[("1000", "NONE"), ("120", "120"), ("60", "60"), ("30", "30 (THE GAME)")], live: false },
    Item { var: "VICTORY_FPS_LINE", label: "FPS AT THE TOP", values: &[("1", "ON"), ("0", "OFF")], live: true },
    Item { var: "VICTORY_PANEL", label: "STATS PANEL (F3)", values: &[("0", "OFF"), ("1", "ON")], live: true },
    Item { var: "VICTORY_FULLSCREEN", label: "FULLSCREEN (NO BORDER)", values: UNSET_ON, live: false },
    Item { var: "VICTORY_MOUSE_CAPTURE", label: "MOUSE CAPTURE", values: UNSET_ON, live: false },
    Item { var: "VICTORY_IME_ENGLISH", label: "ENGLISH KEYBOARD", values: UNSET_ON, live: false },
    Item { var: "VICTORY_MENU_CONSOLE", label: "CONSOLE", values: &[("series-x", "SERIES X"), ("series-s", "SERIES S (FASTER)")], live: false },
    Item { var: X_RES, label: "SERIES X PICTURE", values: &[("1440", "2560X1440"), ("1080to1440", "1080P TO 1440P"), ("4k", "3840X2160")], live: false },
    // In place of SERIES X PICTURE when CONSOLE is Series S.
    Item { var: S_RES, label: "SERIES S PICTURE", values: &[("1080", "1920X1080 (DLAA)"), ("720", "1280X720 (THE GAME)"), ("626", "1113X626"), ("540", "960X540 (FASTEST)")], live: false },
    // The layer's switches.
    Item { var: "VICTORY_DLSS_PRESET", label: "DLSS MODEL", values: &[("", "DEFAULT"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")], live: false },
    Item { var: "VICTORY_AMBIENT", label: "LIGHT ESTIMATE", values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "OFF")], live: false },
    Item { var: "VICTORY_AMBIENT_SPECULAR", label: "REFLECTION ESTIMATE", values: ON_UNSET, live: false },
    Item { var: "VICTORY_AMBIENT_AIR", label: "FOG CAP", values: &[("1.5", "1.5"), ("1", "1"), ("2", "2"), ("", "NONE")], live: false },
    Item { var: "VICTORY_BVH_BUILDER", label: "RAY TRACING (SLOW, BROKEN)", values: UNSET_ON, live: false },
    // On unless "0": a file saved by an earlier version holds an empty value (its OFF) or "1",
    // and both start it on, so nobody keeps it off from before by accident (2026-11-27).
    Item { var: "VICTORY_WATER_LIGHT", label: "WATER LIGHT", values: &[("", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_LEAVE_OUT", label: "HEAT HAZE AND DECAL DEFRAG", values: &[("02384a60fda6f2d0,731a39171b568298", "LEFT OUT"), ("", "RUN (SLOWER, SMEARS)")], live: false },
    Item { var: "VICTORY_EARLY_DEPTH", label: "EARLY DEPTH TEST", values: ON_UNSET, live: false },
    Item { var: "VICTORY_WC_NO_BACK", label: "SKIP BIG COPY-BACKS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_SOFT_VIEWS", label: "SOFT VIEWS (NO CUT FREEZES)", values: &[("copies", "ON"), ("", "OFF")], live: false },
    Item { var: "VICTORY_TEXTURE_NO_WAIT", label: "TEXTURE NO WAIT", values: ON_UNSET, live: false },
    Item { var: "VICTORY_RELAY", label: "RELAY (SPEED, TRIANGLES)", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_STEPS", label: "CARD STEPS", values: STAGES, live: false },
    Item { var: "VICTORY_INDIRECT_BATCH", label: "INDIRECT BATCH", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_BUFFERS_MIN_KB", label: "CARD COMPARES FROM (KB)", values: &[("64", "64"), ("1024", "1024")], live: false },
    Item { var: "VICTORY_PORT_CONSTANTS", label: "CONSTANTS HEAP IN PLACE", values: UNSET_ON, live: false },
    // THIN records the title's list calls on our threads. On an RTX 5080 with a 6-core CPU heads did not
    // draw with it and frames were slower (14 a second with it, 21 to 28 without): switches for it and for
    // what goes with it. Frame generation needs the line of submissions: without THIN, ASYNC SUBMIT gives it.
    Item { var: "VICTORY_THIN", label: "THIN LISTS (HEADS MAY BE MISSING)", values: ON_UNSET, live: false },
    Item { var: "VICTORY_JOIN_PARTS", label: "JOIN PARTS", values: &[("8", "8"), ("", "1 (OFF)")], live: false },
    Item { var: "VICTORY_ASYNC_SUBMIT", label: "ASYNC SUBMIT (FRAME GEN WITHOUT THIN)", values: UNSET_ON, live: false },
    // Memory: the skornuta stack (play.rs starts it on), then the t1opt2 switches, each off
    // unless set: their first value is what the t1opt2 play launcher sets (`OUR_LAUNCHER` in
    // the tests). All are read once at the start.
    Item { var: "VICTORY_SLOT_EVICT", label: "MEM: TEXTURE SLOT EVICT", values: ON_UNSET, live: false },
    Item { var: "VICTORY_ALLOCATOR_TRIM", label: "MEM: ALLOCATOR TRIM", values: ON_UNSET, live: false },
    Item { var: "VICTORY_ALLOCATOR_TRIM_S", label: "MEM: ALLOCATOR TRIM (S)", values: &[("", "30"), ("120", "120")], live: false },
    Item { var: "VICTORY_BUDGET_PACK", label: "MEM: PACK SMALL BUFFERS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_TEXTURE_DROP_MIPS", label: "MEM: TEXTURE LEVELS DROPPED", values: &[("1", "1"), ("2", "2"), ("0", "0 OFF (FULL)")], live: false },
    Item { var: "VICTORY_MAPPED_TRIM", label: "MEM: MAPPED TRIM (S)", values: &[("30", "30"), ("120", "120"), ("", "OFF")], live: false },
    Item { var: "VICTORY_PORT_SECTIONS_MB", label: "MEM: BIG REGIONS OPEN (MB)", values: &[("3072", "3072"), ("2048", "2048"), ("1024", "1024")], live: false },
    Item { var: "VICTORY_PORT_WINDOWS", label: "MEM: WINDOWS IN PLACE", values: ON_UNSET, live: false },
    Item { var: "VICTORY_WINDOW_KEEP", label: "MEM: WINDOWS GO BY BYTES", values: ON_UNSET, live: false },
    Item { var: "VICTORY_WINDOW_BUDGET_MB", label: "MEM: WINDOW BUDGET (MB)", values: &[("", "OFF (AUTO)"), ("1024", "1024"), ("2048", "2048")], live: false },
    Item { var: "VICTORY_WINDOWS_BAR_MB", label: "MEM: WINDOWS IN CARD (MB)", values: &[("", "OFF"), ("2048", "2048"), ("1024", "1024")], live: false },
    // A/B pending: off until measured.
    Item { var: "VICTORY_PRESSURE_KEEP", label: "MEM: PRESSURE KEEP (A/B)", values: UNSET_ON, live: false },
    Item { var: "VICTORY_GUARD_COMMIT_MB", label: "MEM: COMMIT GUARD (MB, A/B)", values: &[("", "OFF (4096)"), ("1536", "1536"), ("2048", "2048")], live: false },
    // The texture looks and the submit thread: t1opt2 switches, each off unless set.
    Item { var: "VICTORY_RECHECK_LONG", label: "TEX: LATE TEXTURE LOOKS", values: &[("1", "ON (600 FRAMES)"), ("", "OFF")], live: false },
    Item { var: "VICTORY_RECHECK_VOLATILE", label: "TEX: RECHECK VOLATILE", values: ON_UNSET, live: false },
    Item { var: "VICTORY_JOIN_BARRIERS", label: "SPEED: JOIN BARRIERS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_WAIT_ONCE", label: "SPEED: WAIT ONCE", values: ON_UNSET, live: false },
    Item { var: "VICTORY_ASK_SPREAD", label: "SPEED: SPREAD KERNEL ASKS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_FRONT_PLAN_WIDE", label: "SPEED: PLAN BESIDE SUBMIT", values: ON_UNSET, live: false },
    Item { var: "VICTORY_STEPS_HOLDER_INDEX", label: "SPEED: STEPS HOLDER INDEX", values: ON_UNSET, live: false },
    Item { var: "VICTORY_STEPS_READS_JOIN", label: "SPEED: STEPS READS JOIN", values: ON_UNSET, live: false },
];
/// The lines after the settings.
const ACTIONS: [&str; 7] = [
    "SAVE AND RESTART NOW",
    "SAVE FOR NEXT START",
    "PRELOAD SHADERS (RESTARTS THE GAME)",
    "RESET ALL TO PLAY DEFAULTS",
    "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)",
    "IMPORT SAVE (PICK FROM SAVES)",
    "CLOSE",
];

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Where the menu saves: the file `VICTORY_MENU_FILE` names (`victory play` sets it); else,
/// however the game was started (a script, another launcher), the one `victory play` reads at
/// every start, `victory-settings.txt` in `VICTORY_HOME` or `%LOCALAPPDATA%\victory`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VICTORY_MENU_FILE")
        .or_else(|| set("VICTORY_HOME").map(|home| home.join("victory-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory").join("victory-settings.txt")))
}

/// The first start of a new victory.exe: the seconds it plays before it starts
/// again by itself (`VICTORY_WARMUP_RESTART`, set by the launcher while the exe
/// has no mark under `%LOCALAPPDATA%\victory\warmed`). On the RTX 5070, every
/// new build's first run stayed at a flat 14 fps (Present ~40 ms) for as long as
/// it ran, and every later run was normal (27-29 fps), even after a first run of
/// 45 seconds; a copy of an exe already run was fast at once (2026-11-27). Likely
/// the driver's cache of the program; not ours to fix, so it is run through once.
/// Draws in a frame from which the warm-up's time counts: the game's scenes
/// (loading into the world: about 300, in the world: thousands), not its
/// title screen and menus (about 10).
const SCENE_DRAWS: u64 = 100;

pub(crate) fn warmup_seconds() -> Option<u64> {
    get("VICTORY_WARMUP_RESTART").parse().ok().filter(|s| *s > 0)
}

/// Marks this victory.exe as warmed up, whether it went down. Only a
/// written mark can end the warm-up: the launcher arms a new one whenever
/// none exists (`apps/victory/src/play.rs`, `warmup_mark`), so the write's
/// result is what decides whether the restart is safe to do.
fn mark_written(mark: &std::path::Path) -> bool {
    if let Some(dir) = mark.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(mark, "this victory.exe was warmed up (its first start, then a restart)\r\n").is_ok()
}

/// The start's notice lines for the warm-up start ([`warmup_seconds`]).
pub(crate) fn warmup_notice(seconds: u64) -> Vec<String> {
    vec![
        "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP".to_owned(),
        format!("THE GAME RESTARTS BY ITSELF {seconds} SECONDS AFTER IT"),
        "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)".to_owned(),
        "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:".to_owned(),
        "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS".to_owned(),
        String::new(),
    ]
}

/// Starts `command_line` in a console window of its own, with that console's input and output.
/// (`std::process::Command` always hands its child this process's standard handles: the restarted
/// launcher then wrote into the old launcher's pipe and log, not its own window, and kept the old
/// launcher waiting on that pipe.)
fn new_console(command_line: &str) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited; this
    // process's environment and folder.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Whether a change of `item` shows at once. Frame generation does when this run started with
/// it ready (the launcher asks for that whenever Streamline is there).
fn live(item: &Item) -> bool {
    item.live || (item.var == "VICTORY_MENU_FRAMEGEN" && crate::streamline::framegen_live())
}

/// Whether the frame-rate line is shown at the top while the menu is closed
/// (`VICTORY_FPS_LINE=0`: not; the menu changes it).
fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("VICTORY_FPS_LINE").is_none_or(|v| v != "0")))
}

/// That line: the frames rendered a second and, while frame generation shows more, those shown.
fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    Some(match crate::streamline::shown_per_frame() {
        1 => format!("FPS: {fps:.1}"),
        per => format!("FPS: {fps:.1}  FG: {:.1}", fps * f64::from(per)),
    })
}

/// The index of `value` among the item's values (an unknown value: shown as
/// itself, at the end).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    item.values.iter().position(|(v, _)| *v == value)
}

/// What the menu shows for `value`: its label, an unknown value as itself,
/// and a value the launcher did not set (a start without play.ps1) as
/// "NOT SET" rather than a blank.
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) => item.values[i].1.to_owned(),
        None if value.is_empty() => "NOT SET".to_owned(),
        None => value.to_ascii_uppercase(),
    }
}

/// Keys pressed, gathered on a thread of their own every 10 ms: a frame
/// lasts 50 ms and more, and a short press would fall between two frames.
fn keys() -> &'static Mutex<Vec<u16>> {
    static KEYS: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 7] = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE];
            let mut was = [false; WATCHED.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] {
                        keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
                    }
                    was[i] = down;
                }
            }
        });
        Mutex::new(Vec::new())
    })
}

/// The box's size in pixels.
const fn size(scale: u32) -> (u32, u32) {
    ((COLUMNS * CELL.0 + 2 * RIM) * scale, (LINES * CELL.1 + 2 * RIM) * scale)
}

fn lit(lines: &[String], x: u32, y: u32) -> bool {
    let (Some(x), Some(y)) = (x.checked_sub(RIM), y.checked_sub(RIM)) else {
        return false;
    };
    if x % CELL.0 >= GLYPH.0 || y % CELL.1 >= GLYPH.1 || x / CELL.0 >= COLUMNS {
        return false;
    }
    let Some(&c) = lines.get((y / CELL.1) as usize).and_then(|l| l.as_bytes().get((x / CELL.0) as usize)) else {
        return false;
    };
    (glyph(c.to_ascii_uppercase())[(y % CELL.1) as usize] >> (GLYPH.0 - 1 - x % CELL.0)) & 1 != 0
}

fn painted(lines: &[String], scale: u32, colours: [&[u8]; 2], pitch: usize) -> Vec<u8> {
    let (width, height) = size(scale);
    let bytes = colours[0].len();
    let mut out = vec![0; pitch * height as usize];
    for y in 0..height / scale {
        let top = pitch * (y * scale) as usize;
        for x in 0..width / scale {
            let colour = colours[usize::from(lit(lines, x, y))];
            for i in 0..scale {
                let at = top + (x * scale + i) as usize * bytes;
                out[at..at + bytes].copy_from_slice(colour);
            }
        }
        for i in 1..scale as usize {
            out.copy_within(top..top + pitch, top + i * pitch);
        }
    }
    out
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    /// The box's size in pixels (this menu's: [`size`]; ours: its own).
    size: (u32, u32),
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    /// The card's buffer was copied into before (it is in the copy-source state;
    /// at first it is in the common state, promoted by the first copy).
    used: bool,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        Buffers::sized(host, format, scale, size(scale))
    }

    /// For a box of that many pixels.
    fn sized(host: &Host, format: DXGI_FORMAT, scale: u32, (width, height): (u32, u32)) -> Option<Buffers> {
        let pitch = (width * colours(format)?[0].len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, size: (width, height), uploads, card: card?, turn: 0, fresh: false, used: false })
    }

    fn write(&mut self, lines: &[String]) {
        let Some(colours) = colours(self.format) else { return };
        let picture = painted(lines, self.scale, colours, self.pitch as usize);
        self.put(&picture);
    }

    /// A picture of rows of the pitch, the box's height.
    fn put(&mut self, picture: &[u8]) {
        debug_assert_eq!(picture.len(), self.pitch as usize * self.size.1 as usize);
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of the picture's size, which the card read frames ago.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }

    /// Records the copy of `(w, h)` of the box onto `back` (in the copy-destination state) at
    /// `(x, y)`; first, a picture put since the last one into the card's buffer.
    fn copy_onto(&mut self, list: &HostList, back: &ID3D12Resource, (x, y): (u32, u32), (w, h): (u32, u32)) {
        let list = &list.list;
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut self.fresh) {
                if std::mem::replace(&mut self.used, true) {
                    list.ResourceBarrier(&[transition(&self.card, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                list.CopyResource(&self.card, &self.uploads[self.turn].0);
                list.ResourceBarrier(&[transition(&self.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: self.format, Width: self.size.0, Height: self.size.1, Depth: 1, RowPitch: self.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The settings file of this test thread's saves, in place of the one of the environment.
    static TEST_FILE: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Our menu's part (`VICTORY_SETTINGS_MENU=1`, [`ours`]): where it is, whether its picture is
/// to be made again, and its own box's buffers.
#[derive(Default)]
struct Ours {
    nav: Nav,
    dirty: bool,
    buffers: Option<Buffers>,
    failed: bool,
}

/// Whether there are presses of our menu's waiting ([`our_keys`]): all a frame does with the
/// menu closed and no F1/F6 is load this, relaxed (ticket 274).
static OUR_PENDING: AtomicBool = AtomicBool::new(false);

/// Our menu's presses since the last frame.
fn our_keys() -> &'static Mutex<Vec<Key>> {
    static KEYS: Mutex<Vec<Key>> = Mutex::new(Vec::new());
    &KEYS
}

fn push_our_presses(presses: &[Key]) {
    our_keys().lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(presses);
    OUR_PENDING.store(true, Ordering::Release);
}

/// Whether one of our windows is in front.
fn ours_in_front() -> bool {
    let mut process = 0;
    // SAFETY: plain queries; room for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

/// The thread that reads our menu's keys while it is open; parked while it is closed.
static OUR_POLL: OnceLock<std::thread::Thread> = OnceLock::new();

/// The menu was opened: the key thread reads the keys again.
fn wake_our_keys() {
    if let Some(thread) = OUR_POLL.get() {
        thread.unpark();
    }
}

/// Starts our menu's key threads, once (ticket 274: closed, they cost nothing):
/// - a keyboard hook for F1/F6 ([`toggle_hook`]): the system calls it on key events, nothing
///   polls; its thread otherwise sleeps in `GetMessageW`;
/// - the thread that reads the menu's keys every 10 ms (held arrows repeat), and the pad's
///   ([`crate::SETTINGS_MENU_PAD`]), only while the menu is open; closed, it is parked.
///
/// Should the hook not go in, the key thread watches F1/F6 itself every 10 ms while the menu is
/// closed too (as ticket 254 did), so the menu still opens.
fn start_our_keys() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let hooked = toggle_hook();
        if !hooked {
            tracing::warn!("settings menu: no keyboard hook for F1/F6; their keys are looked at every 10 ms instead");
        }
        let spawned = std::thread::Builder::new().name("our settings menu keys".into()).spawn(move || {
            let open = || crate::SETTINGS_MENU_OPEN.load(Ordering::Acquire);
            let start = std::time::Instant::now();
            let now = || start.elapsed().as_millis() as u64;
            // With the hook, F1/F6 are its; without, ours (and the only keys while closed).
            let down = || {
                let keys = if ours_in_front() {
                    ours::KEYBOARD
                        .iter()
                        .filter(|(_, key)| !hooked || *key != Key::Toggle)
                        // SAFETY: a plain query.
                        .filter(|(vk, _)| unsafe { GetAsyncKeyState(i32::from(*vk)) } < 0)
                        .fold(0, |down, (_, key)| down | key.bit())
                } else {
                    0
                };
                // The pad's, while the menu is open (the input module writes them).
                keys | ours::pad_keys(crate::SETTINGS_MENU_PAD.load(Ordering::Relaxed))
            };
            let mut repeat = Repeater::default();
            loop {
                if hooked {
                    // Closed: nothing until it opens ([`wake_our_keys`]).
                    while !open() {
                        std::thread::park();
                    }
                    repeat.seed(down());
                }
                while !hooked || open() {
                    std::thread::sleep(Duration::from_millis(10));
                    let mut presses = repeat.poll(down(), now());
                    // Closed, only F1/F6 count: the title's own arrows and Q/E wake nothing of ours.
                    if !open() {
                        presses.retain(|k| *k == Key::Toggle);
                    }
                    if !presses.is_empty() {
                        push_our_presses(&presses);
                    }
                }
            }
        });
        if let Ok(handle) = spawned {
            let _ = OUR_POLL.set(handle.thread().clone());
        }
    });
}

/// Puts in a low-level keyboard hook on a thread of its own, for F1/F6 ([`ours::ToggleWatch`]);
/// whether it went in. Every other key is passed on at once, and F1/F6 are passed on too (the
/// input module keeps them from the title).
fn toggle_hook() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, SetWindowsHookExW, WH_KEYBOARD_LL};
    let (sender, receiver) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().name("our settings menu F1/F6".into()).spawn(move || {
        // SAFETY: this exe's module; the procedure lives as long as the process.
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(toggle_key), GetModuleHandleW(std::ptr::null()), 0) };
        let _ = sender.send(!hook.is_null());
        if hook.is_null() {
            return;
        }
        // The hook is called from this thread's message wait; nothing is ever posted to it.
        // SAFETY: room for a message.
        let mut message: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {}
    });
    spawned.is_ok() && receiver.recv().unwrap_or(false)
}

/// The keyboard hook: a press of F1 or F6 with one of our windows in front opens or closes our
/// menu. Anything else returns at once.
unsafe extern "system" fn toggle_key(code: i32, wparam: usize, lparam: isize) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, HC_ACTION, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_SYSKEYDOWN};
    static WATCH: Mutex<ours::ToggleWatch> = Mutex::new(ours::ToggleWatch::new());
    if code == HC_ACTION as i32 {
        // SAFETY: the system's description of this key event.
        let vk = unsafe { (*(lparam as *const KBDLLHOOKSTRUCT)).vkCode };
        if ours::toggles(vk) {
            let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let in_front = down && ours_in_front();
            if WATCH.lock().unwrap_or_else(|e| e.into_inner()).event(vk, down, in_front) {
                push_our_presses(&[Key::Toggle]);
            }
        }
    }
    // SAFETY: passed on as the system asks.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// How a swap chain's format lays out a pixel, for our box's colours.
fn layout(format: DXGI_FORMAT) -> Option<Layout> {
    Some(match format {
        DXGI_FORMAT_R8G8B8A8_UNORM => Layout::Rgba8,
        DXGI_FORMAT_B8G8R8A8_UNORM => Layout::Bgra8,
        DXGI_FORMAT_R10G10B10A2_UNORM => Layout::Rgb10a2,
        DXGI_FORMAT_R16G16B16A16_FLOAT => Layout::Rgba16f,
        _ => return None,
    })
}

/// The text a value has in our box: as the F1 menu shows it, cut to the room between the arrows.
fn our_value(item: &Item, value: &str) -> String {
    shown_value(item, value).chars().map(|c| if c.is_ascii() && ours::has_glyph(c as u8) { c } else { '-' }).take(ours::VALUE_COLUMNS as usize).collect()
}

/// The switch line of our box: `VICTORY_X=value`, cut to the box.
fn switch_line(var: &str, value: &str) -> String {
    let line = if value.is_empty() { format!("{var} NOT SET") } else { format!("{var}={value}") };
    line.chars().take(ours::COLUMNS as usize).collect()
}

/// The menu of a presenter.
pub(super) struct Menu {
    /// The values chosen, by item (as at start until changed).
    values: Vec<String>,
    /// The values at start.
    started: Vec<String>,
    /// The line picked: an item, or an action after them.
    at: usize,
    note: String,
    changed: bool,
    /// What the buffer holds: the frame-rate line, or (none) the menu's lines.
    painted: Option<String>,
    buffers: Option<Buffers>,
    failed: bool,
    /// The saves in `Saves` that can be imported (read when the menu opens), and the line
    /// picked in their list (`imports.len()`: the line back), shown while `picking`.
    imports: Vec<String>,
    import_at: usize,
    picking: bool,
    /// Our menu in place of this one's box and keys (`VICTORY_SETTINGS_MENU=1`).
    ours: Option<Ours>,
}

impl Menu {
    pub(super) fn new() -> Menu {
        let ours = crate::settings_menu_on().then(|| {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::info!("settings menu: ours (VICTORY_SETTINGS_MENU=1): F1 or F6 opens it; the F1 box is not shown"));
            Ours { dirty: true, ..Ours::default() }
        });
        // Start the key thread now: F1 must be seen while the menu is closed. With ours, its own
        // thread, and the F1 menu's is never started.
        if ours.is_some() {
            start_our_keys();
        } else {
            let _ = keys();
        }
        // `VICTORY_MENU_OPEN=1`: shown from the start (to look at it in a run nobody presses keys in).
        if std::env::var_os("VICTORY_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
            wake_our_keys();
        }
        let values: Vec<String> = ITEMS.iter().map(|i| get(i.var)).collect();
        let mut menu = Menu { started: values.clone(), values, at: 0, note: String::new(), changed: true, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours };
        menu.fix_ours();
        menu
    }

    /// With ours: the settings kept at one value for now ([`ours::FIXED`]) hold it, as at the
    /// start (the launcher sets the console to Series S).
    fn fix_ours(&mut self) {
        if self.ours.is_none() {
            return;
        }
        for (var, value, _) in ours::FIXED {
            if let Some(i) = ITEMS.iter().position(|i| i.var == var) {
                value.clone_into(&mut self.values[i]);
                value.clone_into(&mut self.started[i]);
            }
        }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    /// The value of the setting `var` as the menu holds it now.
    fn value(&self, var: &str) -> &str {
        ITEMS.iter().position(|i| i.var == var).map_or("", |i| self.values[i].as_str())
    }

    /// Row `row` is left out: the picture row of the console not picked.
    fn hidden(&self, row: usize) -> bool {
        let series_s = self.value(CONSOLE) == "series-s";
        ITEMS.get(row).is_some_and(|i| if series_s { i.var == X_RES } else { i.var == S_RES })
    }

    /// The rows shown, settings then actions.
    fn rows(&self) -> Vec<usize> {
        (0..ITEMS.len() + ACTIONS.len()).filter(|r| !self.hidden(*r)).collect()
    }

    /// The row shown `step` (+1 / -1) from the one picked, round the ends.
    fn step(&self, step: isize) -> usize {
        let rows = self.rows();
        let n = rows.len() as isize;
        match rows.iter().position(|r| *r == self.at) {
            Some(p) => rows[(p as isize + step).rem_euclid(n) as usize],
            None => rows.iter().copied().find(|r| *r > self.at).unwrap_or(rows[0]),
        }
    }

    fn lines(&self) -> Vec<String> {
        if self.picking {
            return self.pick_lines();
        }
        let rows = self.rows();
        let total = rows.len();
        let at = rows.iter().position(|r| *r == self.at).unwrap_or(0);
        let first = at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        let mut out = vec![
            "SETTINGS                       F1 OR ESC CLOSES".to_owned(),
            "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT".to_owned(),
            String::new(),
        ];
        for &row in &rows[first..(first + ROWS).min(total)] {
            let cursor = if row == self.at { '>' } else { ' ' };
            let line = if let Some(item) = ITEMS.get(row) {
                let value = &self.values[row];
                let shown = shown_value(item, value);
                let mark = if *value != self.started[row] { if live(item) { " *LIVE" } else { " *" } } else if live(item) { " LIVE" } else { "" };
                format!("{cursor} {:<27} < {shown} >{mark}", item.label)
            } else {
                format!("{cursor} {}", ACTIONS[row - ITEMS.len()])
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        let about = if self.at == ITEMS.len() + PRELOAD {
            ABOUT_PRELOAD
        } else if self.at == ITEMS.len() + EXPORT {
            ABOUT_EXPORT
        } else if self.at == ITEMS.len() + IMPORT {
            ABOUT_IMPORT
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == MFG) {
            ABOUT_MFG
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == S_RES) {
            ABOUT_S_RES
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == DLSS)
            && !matches!(self.values[self.at].as_str(), "" | "off")
            && std::env::var_os("VICTORY_STREAMLINE_DIR").is_none()
        {
            ABOUT_NO_DLSS
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == FRAMEGEN && !live(i))
            && !matches!(self.values[self.at].as_str(), "" | "0")
        {
            ABOUT_FRAMEGEN_RESTART
        } else {
            [""; 3]
        };
        out.extend(about.iter().map(|l| (*l).to_owned()));
        out.push(if self.note.is_empty() { "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE".to_owned() } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// The list IMPORT SAVE opens, in the box's lines.
    fn pick_lines(&self) -> Vec<String> {
        let mut out = vec![PICK_TITLE.to_owned(), PICK_HELP.to_owned(), String::new()];
        if self.imports.is_empty() {
            out.push(PICK_NONE.to_owned());
        }
        let rows = ROWS - (out.len() - 3);
        let total = self.imports.len() + 1;
        let first = self.import_at.saturating_sub(rows / 2).min(total.saturating_sub(rows));
        for row in first..(first + rows).min(total) {
            let cursor = if row == self.import_at { '>' } else { ' ' };
            let name = self.imports.get(row).map_or_else(|| PICK_BACK.to_owned(), |n| shown_name(n));
            out.push(format!("{cursor} {name}").chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(ABOUT_PICK.iter().map(|l| (*l).to_owned()));
        out.push(if self.note.is_empty() { format!("{} IN SAVES", self.imports.len()) } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// Changes item `i` by `step` (+1 / -1) through its values.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values.len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        self.values[i] = item.values[next as usize].0.to_owned();
        if live(item) {
            self.apply_live(i);
        }
        self.note.clear();
        if item.var == FRAMEGEN && !live(item) && !matches!(self.values[i].as_str(), "" | "0") {
            "RESTART REQUIRED TO ENABLE FRAME GENERATION".clone_into(&mut self.note);
        }
        self.match_series_s(item.var);
    }

    /// On Series S the scene's size and DLSS's mode are one choice: a change of either
    /// (`changed`) sets the other. DLSS off is the game's 720, and 720 picked leaves it off.
    fn match_series_s(&mut self, changed: &str) {
        let (Some(dlss), Some(res)) = (ITEMS.iter().position(|i| i.var == DLSS), ITEMS.iter().position(|i| i.var == S_RES)) else {
            return;
        };
        if self.value(CONSOLE) != "series-s" {
            return;
        }
        let off = matches!(self.values[dlss].as_str(), "" | "off");
        if changed == DLSS {
            let size = S_MODES.iter().find(|(_, m)| *m == self.values[dlss]).map_or("720", |(s, _)| *s);
            size.clone_into(&mut self.values[res]);
        } else if changed == S_RES
            && !(off && self.values[res] == "720")
            && let Some((_, mode)) = S_MODES.iter().find(|(s, _)| *s == self.values[res])
        {
            (*mode).clone_into(&mut self.values[dlss]);
        }
    }

    /// A setting the build reads at each use: changed in this run's environment at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        // SAFETY: the variables changed here are read by this build with
        // std::env::var at each use; Windows' environment block is locked by
        // the process heap's routines, and std holds its own lock.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            // Off (0) or the frames shown for each one rendered, from the next present on.
            "VICTORY_MENU_FRAMEGEN" => crate::streamline::set_framegen(value.parse().unwrap_or(0)),
            "VICTORY_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "VICTORY_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            _ => {}
        }
    }

    /// Writes the changed values over those in the settings file.
    fn save(&mut self) -> bool {
        #[cfg(test)]
        if let Some(path) = TEST_FILE.with(|f| f.borrow().clone()) {
            return self.save_to(&path);
        }
        let Some(path) = settings_file() else {
            self.note = "NO FOLDER FOR THE SETTINGS FILE".to_owned();
            return false;
        };
        self.save_to(&path)
    }

    /// The settings file's text: the `VICTORY_` lines of `old`, those changed since the start
    /// over them. With ours, a `VICTORY_MFG_UNLOCKER` line is left out (its row is gone: the
    /// mod it turns on is downloaded at the next start, and game runs never reach the network).
    fn saved_text(&self, old: &str) -> String {
        let mut kept: Vec<(String, String)> = old
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("VICTORY_"))
            .collect();
        if self.ours.is_some() {
            kept.retain(|(k, _)| k != MFG);
        }
        for (i, item) in ITEMS.iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            kept.push((item.var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        text
    }

    /// [`Menu::save`] to `path`.
    fn save_to(&mut self, path: &std::path::Path) -> bool {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = self.saved_text(&std::fs::read_to_string(path).unwrap_or_default());
        match std::fs::write(path, text) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = if std::env::var_os("VICTORY_MENU_FILE").is_some() {
                    "SAVED. APPLIES AT THE NEXT START"
                } else {
                    // Started some other way (a script, another launcher): the file `victory play`
                    // reads at every start, which this start did not.
                    "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME"
                }
                .to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = "COULD NOT SAVE THE SETTINGS FILE".to_owned();
                false
            }
        }
    }

    /// Starts the launcher again in a new console, a few seconds on, and ends this run.
    /// `preload`: the launcher makes every shader first (`VICTORY_PRELOAD=1`, for that start alone).
    fn restart(&mut self, preload: bool) {
        let Some(play) = std::env::var_os("VICTORY_MENU_PLAY") else {
            self.note = "SAVED. START THE LAUNCHER AGAIN YOURSELF".to_owned();
            return;
        };
        let play = play.to_string_lossy().replace('\'', "''");
        let args = get("VICTORY_MENU_ARGS");
        // The preload is asked by VICTORY_PRELOAD=1, which both launchers read (victory.exe's is
        // `--preload`, the script's `-Preload`: the script's flag given to victory.exe was refused,
        // and the window closed before it could be read, 2026-11-27). A launcher that fails keeps
        // its window until Enter.
        let command = format!(
            "Start-Sleep 3; {}& '{play}' {args}; if ($LASTEXITCODE) {{ Read-Host 'The start failed (see above). Press Enter to close this window' }}",
            if preload { "$env:VICTORY_PRELOAD='1'; " } else { "" }
        );
        match new_console(&format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"", command.replace('"', "\\\""))) {
            Ok(()) => {
                tracing::info!(command, preload, "settings menu: restarting");
                // Ended at once: std::process::exit runs the DLLs' unloading, which with
                // Streamline loaded did not come back (a windowless leftover process).
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = "SAVED, BUT THE RESTART FAILED".to_owned();
            }
        }
    }

    /// The warm-up start ([`warmup_seconds`]): once the game has drawn whole
    /// scenes for that long, this exe is marked as warmed up
    /// (`VICTORY_WARMUP_MARK`) and the game starts again. The time counts
    /// from the first frame of [`SCENE_DRAWS`] draws or more, not from the
    /// start: a player who waited on the title screen ("press A", about ten
    /// draws a frame) was restarted after 20 seconds and still had the 14 fps
    /// first run after it (2026-11-27).
    fn warmup(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(seconds) = warmup_seconds() else { return };
        if DONE.load(Ordering::Relaxed) {
            return;
        }
        let ever = crate::list::draws_ever();
        let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
        if BEGAN.get().is_none() && this_frame < SCENE_DRAWS {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(seconds) {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        let mark = std::path::PathBuf::from(get("VICTORY_WARMUP_MARK"));
        let marked = mark.as_os_str().is_empty() || mark_written(&mark);
        if marked {
            tracing::info!(seconds, mark = %mark.display(), "first start of this victory.exe: warmed up; the game starts again");
            self.restart(false);
        } else {
            // The launcher arms a warm-up whenever no mark exists: one the
            // host could not write would have the game come back here for
            // ever, so this start goes on at its slow pace instead.
            tracing::warn!(mark = %mark.display(), "first start: the warmed mark could not be written; the game goes on, no restart");
            self.note = "WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON".to_owned();
        }
    }

    /// Reads which saves `Saves` holds, keeping the one picked if it is still there.
    fn read_imports(&mut self) {
        let picked = self.imports.get(self.import_at).cloned();
        self.imports = crate::save_share::share().map(|s| crate::save_share::exports(&s)).unwrap_or_default();
        self.import_at = picked.and_then(|p| self.imports.iter().position(|n| *n == p)).unwrap_or(0);
    }

    /// Writes the game's save into a new zip in `Saves`.
    fn export_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "SAVE FOLDERS NOT KNOWN IN THIS START".to_owned();
            return;
        };
        let name = format!("save {}", crate::save_share::stamp());
        match crate::save_share::export(&data, &share, &name) {
            Ok(to) => {
                tracing::info!(to = %to.display(), "settings menu: save exported");
                self.note = format!("EXPORTED TO SAVES: {}.ZIP", shown_name(&name));
                self.read_imports();
            }
            Err(e) => {
                tracing::warn!(error = %e, share = %share.display(), "settings menu: save not exported");
                self.note = if e.kind() == std::io::ErrorKind::NotFound {
                    "NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET"
                } else {
                    "EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN"
                }
                .to_owned();
            }
        }
    }

    /// Stages the save picked to be put in place at the next start, and starts the game again.
    fn import_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "SAVE FOLDERS NOT KNOWN IN THIS START".to_owned();
            return;
        };
        let Some(name) = self.imports.get(self.import_at).cloned() else {
            self.note = "NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST".to_owned();
            return;
        };
        if let Err(e) = crate::save_share::stage(&data, &share, &name) {
            tracing::warn!(error = %e, name, "settings menu: save import not staged");
            self.note = if e.kind() == std::io::ErrorKind::NotFound {
                "IMPORT FAILED: NO SAVE IN THAT ZIP"
            } else {
                "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE"
            }
            .to_owned();
            return;
        }
        tracing::info!(name, "settings menu: save import staged; put in place at the next start");
        if std::env::var_os("VICTORY_MENU_PLAY").is_some() {
            self.restart(false);
        } else {
            self.note = "IMPORTED: CLOSE THE GAME AND START IT AGAIN".to_owned();
        }
    }

    /// Removes the settings file: the launcher's own settings at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = "RESET. PLAY DEFAULTS AT THE NEXT START".to_owned();
    }

    /// Changes a setting and saves it at once: many players changed settings and closed the
    /// menu without the save lines, and lost them. The save lines stay (and restart, preload).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && live(&ITEMS[i]) {
            self.note = "SAVED. ON NOW".to_owned();
        }
    }

    /// A frame was presented: the keys pressed since the last one.
    pub(super) fn frame(&mut self) {
        self.warmup();
        if self.ours.is_some() {
            self.our_frame();
            return;
        }
        let pressed = std::mem::take(&mut *keys().lock().unwrap_or_else(|e| e.into_inner()));
        if pressed.is_empty() {
            return;
        }
        for vk in pressed {
            let open = Self::open();
            // Esc in the list of saves goes back to the settings.
            if open && self.picking && vk == VK_ESCAPE {
                self.picking = false;
                self.note.clear();
                self.changed = true;
                continue;
            }
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.picking = false;
                if !open {
                    self.read_imports();
                }
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            // Only an Enter right after the first one starts a preload or an import.
            let confirmed = self.note == CONFIRM_PRELOAD || self.note == CONFIRM_IMPORT;
            if confirmed {
                self.note.clear();
            }
            if self.picking {
                self.pick_key(vk, confirmed);
                self.changed = true;
                continue;
            }
            match vk {
                VK_UP => self.at = self.step(-1),
                VK_DOWN => self.at = self.step(1),
                VK_LEFT if self.at < ITEMS.len() => self.change_and_save(self.at, -1),
                VK_RIGHT if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN => self.act(self.at - ITEMS.len(), confirmed),
                _ => {}
            }
            self.changed = true;
        }
    }

    /// A key in the list IMPORT SAVE opens (Up, Down or Enter).
    fn pick_key(&mut self, vk: u16, confirmed: bool) {
        let (n, back) = (self.imports.len() + 1, self.import_at >= self.imports.len());
        match vk {
            VK_UP => self.import_at = (self.import_at + n - 1) % n,
            VK_DOWN => self.import_at = (self.import_at + 1) % n,
            VK_RETURN if back => self.picking = false,
            VK_RETURN if !confirmed => self.note = CONFIRM_IMPORT.to_owned(),
            VK_RETURN => self.import_save(),
            _ => {}
        }
    }

    /// Runs action `action` of [`ACTIONS`] (Enter on it); `confirmed`: right after a first Enter.
    fn act(&mut self, action: usize, confirmed: bool) {
        match action {
            0 => {
                if self.save() {
                    self.restart(false);
                }
            }
            1 => {
                self.save();
            }
            PRELOAD if !confirmed => self.note = CONFIRM_PRELOAD.to_owned(),
            PRELOAD => {
                if self.save() {
                    self.restart(true);
                }
            }
            3 => self.reset(),
            EXPORT => self.export_save(),
            IMPORT => {
                self.read_imports();
                self.import_at = 0;
                self.picking = true;
            }
            _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
        }
    }

    /// Our menu's part of a frame: the presses since the last one, if any. With none (closed,
    /// always, but for the frame after F1/F6), one relaxed atomic load and nothing else.
    fn our_frame(&mut self) {
        if !OUR_PENDING.load(Ordering::Relaxed) {
            return;
        }
        #[cfg(test)]
        tests::OUR_FRAME_WORK.with(|n| n.set(n.get() + 1));
        if !OUR_PENDING.swap(false, Ordering::Acquire) {
            return;
        }
        let presses = std::mem::take(&mut *our_keys().lock().unwrap_or_else(|e| e.into_inner()));
        for key in presses {
            if self.our_key(key)
                && let Some(ours) = &mut self.ours
            {
                ours.dirty = true;
            }
        }
    }

    /// A press in our menu; whether it changed what the box shows.
    fn our_key(&mut self, key: Key) -> bool {
        let Some(mut nav) = self.ours.as_ref().map(|o| o.nav) else { return false };
        let open = Self::open();
        // Esc (B) in the list of saves goes back to the settings.
        if open && self.picking && key == Key::Back {
            self.picking = false;
            self.note.clear();
            return true;
        }
        if key == Key::Toggle || (open && key == Key::Back) {
            crate::SETTINGS_MENU_OPEN.store(!open && key == Key::Toggle, Ordering::Relaxed);
            self.note.clear();
            self.picking = false;
            if !open {
                self.read_imports();
                wake_our_keys();
            }
            // (The F1 menu's buffer holds the frame-rate line: painted again once, on a key.)
            self.changed = true;
            return true;
        }
        if !open {
            return false;
        }
        let confirmed = self.note == CONFIRM_PRELOAD || self.note == CONFIRM_IMPORT;
        if confirmed {
            self.note.clear();
        }
        if self.picking {
            let vk = match key {
                Key::Up => VK_UP,
                Key::Down => VK_DOWN,
                Key::Enter => VK_RETURN,
                _ => return confirmed,
            };
            self.pick_key(vk, confirmed);
            return true;
        }
        let step = if key == Key::Left { -1 } else { 1 };
        match key {
            Key::Up => nav.up(),
            Key::Down => nav.down(),
            Key::TabLeft => nav.tab(-1, true),
            Key::TabRight => nav.tab(1, true),
            Key::Left | Key::Right if nav.row.is_none() => nav.tab(step, false),
            Key::Enter if nav.row.is_none() => nav.down(),
            Key::Left | Key::Right | Key::Enter => match nav.picked().map(|r| r.does) {
                Some(Does::Set(var)) => {
                    let Some(i) = ITEMS.iter().position(|i| i.var == var) else { return confirmed };
                    if let Some((_, _, why)) = ours::FIXED.iter().find(|(v, ..)| *v == var) {
                        (*why).clone_into(&mut self.note);
                    } else {
                        self.change_and_save(i, step);
                    }
                }
                Some(Does::Act(action)) if key == Key::Enter => self.act(action, confirmed),
                _ => return confirmed,
            },
            _ => return confirmed,
        }
        if let Some(ours) = &mut self.ours {
            ours.nav = nav;
        }
        true
    }

    /// What our box shows now.
    fn our_view(&self, nav: &Nav) -> ours::View {
        if self.picking {
            return self.our_pick_view();
        }
        let tab = &ours::TABS[nav.tab];
        let item = |var: &str| ITEMS.iter().position(|i| i.var == var);
        let rows = tab
            .rows
            .iter()
            .enumerate()
            .skip(nav.first)
            .take(ours::SHOWN)
            .map(|(r, row)| {
                let mut shown = ours::RowView { label: row.label.to_owned(), picked: nav.row == Some(r), ..Default::default() };
                match row.does {
                    Does::Set(var) => {
                        if let Some(i) = item(var) {
                            shown.value = Some(our_value(&ITEMS[i], &self.values[i]));
                            shown.fixed = ours::FIXED.iter().any(|(v, ..)| *v == var);
                            shown.changed = self.values[i] != self.started[i];
                            shown.live = live(&ITEMS[i]);
                        }
                    }
                    Does::Act(_) => shown.action = true,
                }
                shown
            })
            .collect();
        let selected = match nav.picked() {
            None => ours::Selected {
                heading: "TAB".into(),
                title: tab.name.into(),
                about: tab.about.map(str::to_owned),
                switch: "LEFT/RIGHT: THE TAB BEFORE OR AFTER. DOWN: ITS ROWS.".into(),
                ..Default::default()
            },
            Some(row) => match row.does {
                Does::Set(var) => {
                    let i = item(var).unwrap_or(0);
                    let it = &ITEMS[i];
                    let about = self.about_now(i).unwrap_or(row.about);
                    // Recommended: the first value (the F1 menu's rule), a fixed one's own, and for
                    // the Series S picture the size of the DLSS mode recommended (they are one choice).
                    let recommended = match ours::FIXED.iter().find(|(v, ..)| *v == var) {
                        Some((_, value, _)) => value,
                        None if var == S_RES => ITEMS
                            .iter()
                            .find(|i| i.var == DLSS)
                            .and_then(|d| S_MODES.iter().find(|(_, mode)| *mode == d.values[0].0))
                            .map_or(it.values[0].0, |(size, _)| size),
                        None => it.values[0].0,
                    };
                    ours::Selected {
                        heading: "SELECTED SETTING".into(),
                        title: row.label.into(),
                        about: about.map(str::to_owned),
                        recommended: Some(our_value(it, recommended)),
                        applies: Some(live(it)),
                        tested: Some(row.tested.into()),
                        enter: false,
                        switch: switch_line(var, &self.values[i]),
                    }
                }
                Does::Act(action) => {
                    let about = match action {
                        PRELOAD => ABOUT_PRELOAD,
                        EXPORT => ABOUT_EXPORT,
                        IMPORT => ABOUT_IMPORT,
                        _ => row.about,
                    };
                    ours::Selected {
                        heading: "SELECTED ACTION".into(),
                        title: row.label.into(),
                        about: about.map(str::to_owned),
                        tested: Some(row.tested.into()),
                        enter: true,
                        ..Default::default()
                    }
                }
            },
        };
        ours::View {
            tab: nav.tab,
            strip: nav.row.is_none(),
            rows,
            first: nav.first,
            total: tab.rows.len(),
            selected,
            note: self.note.chars().take(ours::COLUMNS as usize).collect(),
        }
    }

    /// What is said of setting `i` now in place of its description, as the F1 box says it:
    /// DLSS picked on without NVIDIA's files, frame generation that needs a restart.
    fn about_now(&self, i: usize) -> Option<[&'static str; 3]> {
        let (item, value) = (&ITEMS[i], self.values[i].as_str());
        if item.var == DLSS && !matches!(value, "" | "off") && std::env::var_os("VICTORY_STREAMLINE_DIR").is_none() {
            Some(ABOUT_NO_DLSS)
        } else if item.var == FRAMEGEN && !live(item) && !matches!(value, "" | "0") {
            Some(ABOUT_FRAMEGEN_RESTART)
        } else {
            None
        }
    }

    /// Our box while the list IMPORT SAVE opens is shown: the saves, then the line back.
    fn our_pick_view(&self) -> ours::View {
        let total = self.imports.len() + 1;
        let first = self.import_at.saturating_sub(ours::SHOWN / 2).min(total.saturating_sub(ours::SHOWN));
        let rows = (first..(first + ours::SHOWN).min(total))
            .map(|row| ours::RowView {
                label: self.imports.get(row).map_or_else(|| PICK_BACK.to_owned(), |n| shown_name(n)),
                picked: row == self.import_at,
                ..Default::default()
            })
            .collect();
        let note = if self.note.is_empty() {
            if self.imports.is_empty() { PICK_NONE.trim().to_owned() } else { format!("{} IN SAVES. ESC OR B GOES BACK", self.imports.len()) }
        } else {
            self.note.clone()
        };
        ours::View {
            tab: ours::TABS.len() - 1,
            strip: false,
            rows,
            first,
            total,
            selected: ours::Selected {
                heading: "IMPORT SAVE".into(),
                title: self.imports.get(self.import_at).map_or_else(|| PICK_BACK.to_owned(), |n| shown_name(n)),
                about: ABOUT_PICK.map(str::to_owned),
                enter: true,
                ..Default::default()
            },
            note: note.chars().take(ours::COLUMNS as usize).collect(),
        }
    }

    /// Records the copy of the box onto `back` (in the copy-destination state).
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        let open = Self::open();
        // Ours open: our box in place of this one's. Closed, the frame-rate line as without ours
        // (the same one load of the open flag: nothing of ours runs).
        if open && self.ours.is_some() {
            self.our_draw(host, list, back, (width, height), format);
            return;
        }
        if self.failed {
            return;
        }
        // Closed: the frame-rate line in the top left corner, if it is wanted and there is a rate.
        let line = if open { None } else { fps_line() };
        if !open && line.is_none() {
            return;
        }
        // Our own copies are not part of a recorded frame (the recorder is in diagnostics builds).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let scale = (height / 540).max(1);
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        if self.painted != line {
            self.painted = line.clone();
            self.changed = true;
        }
        let lines = if self.changed { Some(line.as_ref().map_or_else(|| self.lines(), |l| vec![l.clone()])) } else { None };
        let Some(buffers) = &mut self.buffers else { return };
        if let Some(lines) = lines {
            self.changed = false;
            buffers.write(&lines);
        }
        // The whole box in the middle, or of it the first line's part in the corner.
        let (w, h) = match &line {
            Some(l) => ((l.len() as u32 * CELL.0 + 2 * RIM) * scale, (CELL.1 + 2 * RIM) * scale),
            None => size(scale),
        };
        let (w, h) = (w.min(width), h.min(height));
        let (x, y) = if line.is_some() { (0, 0) } else { ((width - w) / 2, (height - h) / 2) };
        buffers.copy_onto(list, back, (x, y), (w, h));
    }

    /// Our box, in the middle of the picture: painted again only when a key changed something
    /// (or its buffers are new); every frame it is open, a copy from the card's buffer.
    fn our_draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        let Some(layout) = layout(format) else { return };
        let scale = (height / 540).max(1);
        let dots = ours::box_size();
        {
            let Some(ours) = &mut self.ours else { return };
            if ours.failed {
                return;
            }
            if ours.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
                // (What the card may still read stays, as for the F1 box's own.)
                std::mem::forget(ours.buffers.take());
                ours.buffers = Buffers::sized(host, format, scale, (dots.0 * scale, dots.1 * scale));
                ours.failed = ours.buffers.is_none();
                ours.dirty = true;
            }
        }
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let picture = match &self.ours {
            Some(o) if o.dirty => Some(ours::picture(&self.our_view(&o.nav))),
            _ => None,
        };
        let Some(ours) = &mut self.ours else { return };
        let Some(buffers) = &mut ours.buffers else { return };
        if let Some(picture) = picture {
            ours.dirty = false;
            buffers.put(&picture.scaled(scale, &ours::pixels(layout), buffers.pitch as usize));
        }
        let (w, h) = (buffers.size.0.min(width), buffers.size.1.min(height));
        buffers.copy_onto(list, back, ((width - w) / 2, (height - h) / 2), (w, h));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mark that lands ends the warm-up; one that cannot (here, beside a
    /// file of the same name) does not: the launcher arms a new warm-up
    /// whenever no mark exists, and a restart without one would come back
    /// here for ever.
    #[test]
    fn a_mark_that_cannot_be_written_does_not_end_the_warm_up() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("a file");
        std::fs::write(&blocked, b"not a folder").unwrap();
        assert!(mark_written(&dir.path().join("warmed").join("mark")));
        assert!(!mark_written(&blocked.join("mark")));
    }

    #[test]
    fn a_change_is_saved_at_once_however_the_game_was_started() {
        let home = std::env::temp_dir().join(format!("victory-menu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // SAFETY: no other test in this crate reads these two.
        unsafe {
            std::env::remove_var("VICTORY_MENU_FILE");
            std::env::set_var("VICTORY_HOME", &home);
        }
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours: None };
        menu.started = menu.values.clone();
        let dlss = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_DLSS").expect("in the menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).expect("saved without a save line");
        assert!(text.contains("VICTORY_MENU_DLSS=quality"), "{text}");
        assert_eq!(menu.note, "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME");
        // Every note fits the box and has its letters.
        for note in [menu.note.as_str(), "SAVED. ON NOW", "SAVED. APPLIES AT THE NEXT START", "NO FOLDER FOR THE SETTINGS FILE"] {
            assert!(note.len() <= COLUMNS as usize, "{note}");
            assert!(note.bytes().all(|c| glyph(c) != glyph(b'#')), "{note}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn every_line_fits_and_every_character_has_a_picture() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours: None };
        menu.started = menu.values.clone();
        for at in 0..ITEMS.len() + ACTIONS.len() {
            menu.at = at;
            for line in menu.lines() {
                assert!(line.len() <= COLUMNS as usize, "{line}");
                for c in line.bytes() {
                    assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
                }
            }
        }
    }

    #[test]
    fn the_link_is_always_right_under_the_note() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours: None };
        menu.started = menu.values.clone();
        for note in ["", "SAVED"] {
            menu.note = note.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let lines = menu.lines();
                assert_eq!(lines.len(), LINES as usize);
                let n = lines.len();
                assert!(lines[n - 2].starts_with("* = CHANGED") || lines[n - 2] == note, "{}", lines[n - 2]);
                assert_eq!(lines[n - 1], REPO);
                // What a preload costs, and what MFG Unlocker is, is said while it is picked, and only then.
                let about = &lines[n - 5..n - 2];
                if at == ITEMS.len() + PRELOAD {
                    assert_eq!(about, ABOUT_PRELOAD);
                } else if at == ITEMS.len() + EXPORT {
                    assert_eq!(about, ABOUT_EXPORT);
                } else if at == ITEMS.len() + IMPORT {
                    assert_eq!(about, ABOUT_IMPORT);
                } else if at < ITEMS.len() && ITEMS[at].var == MFG {
                    assert_eq!(about, ABOUT_MFG);
                } else if at < ITEMS.len() && ITEMS[at].var == S_RES {
                    assert_eq!(about, ABOUT_S_RES);
                } else {
                    assert!(about.iter().all(String::is_empty), "{about:?}");
                }
            }
        }
        assert_eq!(ACTIONS[PRELOAD], "PRELOAD SHADERS (RESTARTS THE GAME)");
        assert!(CONFIRM_PRELOAD.len() <= COLUMNS as usize);
        assert_eq!(ACTIONS[EXPORT], "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)");
        assert_eq!(ACTIONS[IMPORT], "IMPORT SAVE (PICK FROM SAVES)");
        let pick = [PICK_TITLE, PICK_HELP, PICK_NONE, PICK_BACK, CONFIRM_IMPORT, "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE"];
        for line in ABOUT_EXPORT.iter().chain(&ABOUT_IMPORT).chain(&ABOUT_PICK).chain(&pick) {
            assert!(line.len() <= COLUMNS as usize, "{line}");
            assert!(line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        assert!(ABOUT_MFG.iter().all(|l| l.len() <= COLUMNS as usize));
        for line in ABOUT_NO_DLSS {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        // DLSS picked on where NVIDIA's files are missing (no VICTORY_STREAMLINE_DIR in tests): said so.
        let dlss = ITEMS.iter().position(|i| i.var == DLSS).expect("in the menu");
        menu.at = dlss;
        menu.values[dlss] = "quality".to_owned();
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_NO_DLSS);
        menu.values[dlss] = "off".to_owned();
        let lines = menu.lines();
        assert!(lines[lines.len() - 5..lines.len() - 2].iter().all(String::is_empty));
        assert_eq!(ITEMS.iter().filter(|i| i.var == MFG).count(), 1);
        // Frame generation turned on in a run started without it (no Streamline in tests): a
        // restart is required, and the menu says so; OFF needs no word.
        for line in ABOUT_FRAMEGEN_RESTART {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        let fg = ITEMS.iter().position(|i| i.var == FRAMEGEN).expect("in the menu");
        menu.at = fg;
        menu.values[fg] = "0".to_owned();
        menu.change(fg, 1);
        assert_eq!(menu.values[fg], "2");
        assert_eq!(menu.note, "RESTART REQUIRED TO ENABLE FRAME GENERATION");
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_FRAMEGEN_RESTART);
        menu.change(fg, -1);
        assert!(menu.note.is_empty());
        let lines = menu.lines();
        assert!(lines[lines.len() - 5..lines.len() - 2].iter().all(String::is_empty));
    }

    #[test]
    fn the_picture_line_is_the_consoles() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours: None };
        menu.started = menu.values.clone();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("in the menu");
        let (console, x, s, dlss) = (at(CONSOLE), at(X_RES), at(S_RES), at(DLSS));
        let shown = |menu: &Menu, label: &str| menu.lines().iter().any(|l| l.contains(label));
        "series-x".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, "SERIES X PICTURE") && !shown(&menu, "SERIES S PICTURE"));
        // down from the console: the Series X line, never the hidden one
        menu.at = console;
        assert_eq!(menu.step(1), x);
        assert!(!menu.rows().contains(&s));
        "series-s".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, "SERIES S PICTURE") && !shown(&menu, "SERIES X PICTURE"));
        assert_eq!(menu.step(1), s);
        assert_eq!(menu.step(-1), console - 1);
        // the size and DLSS's mode follow each other on Series S
        "quality".clone_into(&mut menu.values[dlss]);
        "720".clone_into(&mut menu.values[s]);
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("626", "balanced"));
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("540", "performance"));
        menu.change(dlss, -2);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "quality"));
        // DLSS off is 720, and 720 leaves it off; another size turns DLSS on at its mode
        menu.change(dlss, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(s, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("1080", "dlaa"));
        "off".clone_into(&mut menu.values[dlss]);
        "626".clone_into(&mut menu.values[s]);
        menu.change(s, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(s, 2);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("540", "performance"));
        menu.at = s;
        assert_eq!(&menu.lines()[menu.lines().len() - 5..menu.lines().len() - 2], ABOUT_S_RES);
        for line in ABOUT_S_RES {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|b| glyph(b) != glyph(b'#') || b == b'#'), "{line}");
        }
    }

    /// What `tools\play-launchers\jon-t1opt2-notwin.ps1` (victory-lap) sets of the menu's rows:
    /// the t1opt2 switches are off unless set, and it turns them on, so a row's first value
    /// (what RESET ALL TO PLAY DEFAULTS gives there) is the launcher's. Keep in step with it.
    /// (Its `VICTORY_PANEL=1` is left out: the stats panel is the player's, off at a reset.)
    const OUR_LAUNCHER: &[(&str, &str)] = &[
        ("VICTORY_AMBIENT_AIR", "1.5"),
        ("VICTORY_TEXTURE_NO_WAIT", "1"),
        ("VICTORY_RELAY", "2"),
        ("VICTORY_CARD_STEPS", "2"),
        ("VICTORY_INDIRECT_BATCH", "2"),
        ("VICTORY_AMBIENT", "0.8"),
        ("VICTORY_THIN", "1"),
        ("VICTORY_JOIN_PARTS", "8"),
        ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
        ("VICTORY_SLOT_EVICT", "1"),
        ("VICTORY_ALLOCATOR_TRIM", "1"),
        ("VICTORY_BUDGET_PACK", "1"),
        ("VICTORY_TEXTURE_DROP_MIPS", "1"),
        ("VICTORY_MAPPED_TRIM", "30"),
        ("VICTORY_WINDOW_KEEP", "1"),
        ("VICTORY_PORT_WINDOWS", "1"),
        ("VICTORY_PORT_SECTIONS_MB", "3072"),
        ("VICTORY_RECHECK_LONG", "1"),
        ("VICTORY_RECHECK_VOLATILE", "1"),
        ("VICTORY_JOIN_BARRIERS", "1"),
        ("VICTORY_WAIT_ONCE", "1"),
        ("VICTORY_ASK_SPREAD", "1"),
        ("VICTORY_FRONT_PLAN_WIDE", "1"),
        ("VICTORY_STEPS_HOLDER_INDEX", "1"),
        ("VICTORY_STEPS_READS_JOIN", "1"),
    ];

    /// The rows the player sets for the picture, not the play settings: their first value is
    /// the build's own (the line at the top on, the panel off).
    const DISPLAY: [&str; 2] = ["VICTORY_FPS_LINE", "VICTORY_PANEL"];

    /// `victory play`'s settings table (`apps/victory/src/play.rs`, `SETTINGS`).
    fn play_settings() -> Vec<(String, String)> {
        let text = include_str!("../../../../apps/victory/src/play.rs");
        let start = text.find("const SETTINGS: &[(&str, &str)] = &[").expect("play.rs has its settings table");
        let table = &text[start..];
        let table = &table[..table.find("\n];").expect("the table ends")];
        let pairs: Vec<(String, String)> = table
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("(\"VICTORY_"))
            .map(|l| {
                let parts: Vec<&str> = l.split('"').collect();
                (parts[1].to_owned(), parts[3].to_owned())
            })
            .collect();
        assert!(pairs.len() > 20, "{pairs:?}");
        pairs
    }

    #[test]
    fn every_row_is_its_own_switch_with_values_that_fit() {
        for (i, item) in ITEMS.iter().enumerate() {
            assert!(item.var.starts_with("VICTORY_"), "{}", item.var);
            assert!(ITEMS[i + 1..].iter().all(|o| o.var != item.var), "{} twice", item.var);
            assert!(ITEMS[i + 1..].iter().all(|o| o.label != item.label), "{} twice", item.label);
            assert!(item.values.len() >= 2, "{}", item.var);
            for (j, (value, shown)) in item.values.iter().enumerate() {
                assert!(item.values[j + 1..].iter().all(|(v, s)| v != value && s != shown), "{}: {value} {shown}", item.var);
                assert!(!shown.is_empty() && shown.bytes().all(|c| glyph(c.to_ascii_uppercase()) != glyph(b'#')), "{}: {shown}", item.var);
                assert_eq!(value.trim(), *value, "{}", item.var);
            }
            // The rows added for the memory and speed switches: plain words in his column.
            if ["MEM: ", "TEX: ", "SPEED: "].iter().any(|p| item.label.starts_with(p)) {
                assert!(item.label.len() <= 27, "{}", item.label);
                assert!(!item.live, "{} is read once at the start", item.var);
                // A switch on only at `1`, off unset: the values it has are those two, or a number.
                for (value, _) in item.values {
                    assert!(value.is_empty() || value.parse::<u64>().is_ok(), "{}: {value}", item.var);
                }
            }
        }
        // Each value shown, picked, fits the box.
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours: None };
        menu.started = menu.values.clone();
        for (i, item) in ITEMS.iter().enumerate() {
            menu.at = i;
            for (value, _) in item.values {
                (*value).clone_into(&mut menu.values[i]);
                for line in menu.lines() {
                    assert!(line.len() <= COLUMNS as usize, "{line}");
                    assert!(line.bytes().all(|c| glyph(c.to_ascii_uppercase()) != glyph(b'#')), "{line}");
                }
            }
            menu.values[i].clear();
        }
    }

    #[test]
    fn a_rows_first_value_is_what_the_play_launchers_start_with() {
        let play = play_settings();
        let of = |list: &[(String, String)], var: &str| list.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone());
        let ours: Vec<(String, String)> = OUR_LAUNCHER.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        for item in ITEMS.iter().filter(|i| !i.var.starts_with("VICTORY_MENU_") && !DISPLAY.contains(&i.var)) {
            let (launcher, table) = (of(&ours[..], item.var), of(&play[..], item.var));
            // Where both set a row, they agree (the launcher keeps trustno1's defaults).
            if let (Some(l), Some(t)) = (&launcher, &table) {
                assert_eq!(l, t, "{}: the t1opt2 launcher and play.rs differ", item.var);
            }
            let expected = launcher.or(table).unwrap_or_default();
            assert_eq!(item.values[0].0, expected, "{}: the first value is not the play default", item.var);
        }
        // Every row of the launcher's is a row of the menu.
        for (var, _) in OUR_LAUNCHER {
            assert!(ITEMS.iter().any(|i| i.var == *var), "{var} has no row");
        }
        // The A/B rows and the sizes left as the build has them start unset (off).
        for var in ["VICTORY_PRESSURE_KEEP", "VICTORY_GUARD_COMMIT_MB", "VICTORY_WINDOW_BUDGET_MB", "VICTORY_WINDOWS_BAR_MB", "VICTORY_ALLOCATOR_TRIM_S"] {
            let item = ITEMS.iter().find(|i| i.var == var).expect("in the menu");
            assert_eq!(item.values[0].0, "", "{var}");
        }
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = Menu { values: ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours: None };
        menu.started = menu.values.clone();
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }

    #[test]
    fn a_shared_save_name_is_shown_in_letters_the_menu_has() {
        let names = vec!["save 2026-11-27 23-45-10.zip".to_owned(), "Jason's boat ~ 100% [\u{e9}] and a very long name that goes on and on.zip".to_owned()];
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: ITEMS.len() + IMPORT, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: names, import_at: 0, picking: true, ours: None };
        menu.started = menu.values.clone();
        let check = |menu: &Menu| {
            let lines = menu.lines();
            assert_eq!(lines.len(), LINES as usize);
            assert_eq!(lines[lines.len() - 1], REPO);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_PICK);
            for line in &lines {
                assert!(line.len() <= COLUMNS as usize, "{line}");
                assert!(line.bytes().all(|c| glyph(c.to_ascii_uppercase()) != glyph(b'#')), "{line}");
            }
            lines
        };
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == "> SAVE 2026-11-27 23-45-10.ZIP"), "{lines:?}");
        assert!(lines.iter().any(|l| l == &format!("  {PICK_BACK}")), "{lines:?}");
        menu.import_at = 1;
        check(&menu);
        menu.import_at = 2;
        assert!(check(&menu).iter().any(|l| l == &format!("> {PICK_BACK}")));
        // Many saves: the list scrolls and the box keeps its size.
        menu.imports = (0..50).map(|i| format!("save {i}.zip")).collect();
        for at in [0, 25, 49, 50] {
            menu.import_at = at;
            let lines = check(&menu);
            let picked = if at == 50 { format!("> {PICK_BACK}") } else { format!("> SAVE {at}.ZIP") };
            assert!(lines.contains(&picked), "{at}: {lines:?}");
        }
        menu.imports.clear();
        menu.import_at = 0;
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == PICK_NONE));
        assert!(lines.iter().any(|l| l == &format!("> {PICK_BACK}")));
    }

    // ---- Ours (`VICTORY_SETTINGS_MENU=1`, ticket 254) ----

    /// The tests that open and close the menu (one atomic for the process) take turns.
    fn open_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Jon's menu file today (`C:\layer-data\t1-home\victory-settings.txt`, 2026-11-28), with a
    /// line of the mod a menu without ours could have saved.
    const JONS_FILE: &str = "# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\nVICTORY_PANEL=1\r\nVICTORY_MENU_DLSS=off\r\nVICTORY_MFG_UNLOCKER=1\r\n";

    /// What his launcher (`jon-t1opt3-notwin.ps1` through `t1-menu.ps1`) starts the game with,
    /// of the menu's rows, for that file: its launcher choices and the play set.
    const JONS_START: &[(&str, &str)] = &[
        ("VICTORY_MENU_CONSOLE", "series-s"),
        ("VICTORY_MENU_S_RES", "720"),
        ("VICTORY_MENU_DLSS", "off"),
        ("VICTORY_MENU_FRAMEGEN", "0"),
        ("VICTORY_MENU_FG_TYPE", "auto"),
        ("VICTORY_MENU_FPS", "1000"),
        ("VICTORY_PANEL", "1"),
        ("VICTORY_MFG_UNLOCKER", "1"),
        ("VICTORY_THIN", "1"),
        ("VICTORY_JOIN_PARTS", "8"),
        ("VICTORY_RELAY", "2"),
        ("VICTORY_CARD_STEPS", "2"),
        ("VICTORY_AMBIENT", "0.8"),
        ("VICTORY_AMBIENT_AIR", "1.5"),
        ("VICTORY_TEXTURE_DROP_MIPS", "1"),
        ("VICTORY_MAPPED_TRIM", "30"),
        ("VICTORY_PORT_SECTIONS_MB", "3072"),
    ];

    fn ours_started(values: &[(&str, &str)]) -> Menu {
        let values = ITEMS.iter().map(|i| values.iter().find(|(v, _)| *v == i.var).map_or_else(String::new, |(_, x)| (*x).to_owned())).collect::<Vec<_>>();
        let mut menu = Menu { started: values.clone(), values, at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, ours: Some(Ours::default()) };
        menu.fix_ours();
        menu
    }

    fn nav(menu: &Menu) -> Nav {
        menu.ours.as_ref().expect("ours").nav
    }

    /// The file's lines as `t1-menu.ps1` reads them: `^(VICTORY_[A-Z0-9_]+)=(.*)$`, the value
    /// trimmed, a later line over an earlier one.
    fn as_t1_menu_reads(text: &str) -> Vec<(String, String)> {
        let mut read: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            if !key.starts_with("VICTORY_") || !key.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_') {
                continue;
            }
            read.retain(|(k, _)| k != key);
            read.push((key.to_owned(), value.trim().to_owned()));
        }
        read
    }

    #[test]
    fn our_tabs_hold_every_setting_once_but_the_mod_and_the_series_x_picture() {
        let rows: Vec<&ours::Row> = ours::TABS.iter().flat_map(|t| t.rows.iter()).collect();
        for item in ITEMS {
            let n = rows.iter().filter(|r| r.does == Does::Set(item.var)).count();
            let expected = usize::from(item.var != MFG && item.var != X_RES);
            assert_eq!(n, expected, "{}: in {n} rows", item.var);
        }
        for row in &rows {
            if let Does::Set(var) = row.does {
                assert!(ITEMS.iter().any(|i| i.var == var), "{var} is not a setting of the menu");
            }
        }
        // His actions, each once, all on the last tab.
        let game = &ours::TABS[ours::TABS.len() - 1];
        for action in 0..ACTIONS.len() {
            assert_eq!(rows.iter().filter(|r| r.does == Does::Act(action)).count(), 1, "{}", ACTIONS[action]);
            assert!(game.rows.iter().any(|r| r.does == Does::Act(action)));
        }
        // No row says MFG; the ray tracing row keeps its note and starts off.
        assert!(rows.iter().all(|r| !r.label.contains("MFG") && r.about.iter().all(|l| !l.contains("MFG"))));
        let rt = rows.iter().find(|r| r.does == Does::Set("VICTORY_BVH_BUILDER")).expect("ray tracing row");
        assert!(rt.label.contains("SLOW, BROKEN") && rt.about[0].contains("LEAVE IT OFF"));
        let item = ITEMS.iter().find(|i| i.var == "VICTORY_BVH_BUILDER").expect("in the menu");
        assert_eq!(item.values[0], ("", "OFF"), "recommended (the first value) is off");
    }

    #[test]
    fn our_rows_are_live_only_where_the_value_is_read_each_frame() {
        let menu = ours_started(JONS_START);
        let live: Vec<&str> = ours::TABS
            .iter()
            .flat_map(|t| t.rows.iter())
            .filter_map(|r| if let Does::Set(var) = r.does { Some(var) } else { None })
            .filter(|var| ITEMS.iter().find(|i| i.var == *var).is_some_and(live))
            .collect();
        // Frame generation too when the run started with it ready (not in tests: no Streamline).
        assert_eq!(live, ["VICTORY_FPS_LINE", "VICTORY_PANEL"]);
        for (t, tab) in ours::TABS.iter().enumerate() {
            for (r, row) in tab.rows.iter().enumerate() {
                let view = menu.our_view(&Nav { tab: t, row: Some(r), first: r.saturating_sub(ours::SHOWN - 1) });
                if let Does::Set(var) = row.does {
                    let now = live.contains(&var);
                    assert_eq!(view.selected.applies, Some(now), "{var}");
                    assert!(view.rows.iter().any(|v| v.picked && v.live == now), "{var}");
                }
            }
        }
    }

    #[test]
    fn every_view_of_ours_fits_its_box_with_every_value() {
        let mut menu = ours_started(JONS_START);
        let fits = |view: &ours::View| {
            for row in &view.rows {
                assert!(row.value.as_ref().is_none_or(|v| v.len() <= ours::VALUE_COLUMNS as usize), "{:?}", row.value);
                assert!(row.label.bytes().all(ours::has_glyph), "{}", row.label);
            }
            let s = &view.selected;
            for text in [&s.heading, &s.title, &s.switch, &view.note].into_iter().chain(&s.about).chain(&s.recommended).chain(&s.tested) {
                assert!(text.len() <= ours::COLUMNS as usize, "{text}");
                assert!(text.bytes().all(ours::has_glyph), "{text}");
            }
            assert!(view.rows.len() <= ours::SHOWN);
            let _ = ours::picture(view);
        };
        for (t, tab) in ours::TABS.iter().enumerate() {
            fits(&menu.our_view(&Nav { tab: t, row: None, first: 0 }));
            for (r, row) in tab.rows.iter().enumerate() {
                let nav = Nav { tab: t, row: Some(r), first: r.saturating_sub(ours::SHOWN - 1) };
                let Does::Set(var) = row.does else {
                    fits(&menu.our_view(&nav));
                    continue;
                };
                let i = ITEMS.iter().position(|i| i.var == var).expect("in the menu");
                let was = menu.values[i].clone();
                for (value, _) in ITEMS[i].values {
                    (*value).clone_into(&mut menu.values[i]);
                    fits(&menu.our_view(&nav));
                }
                // A value of the launcher's none of the row's: shown as itself, cut to fit.
                "SOMETHING-ELSE-ENTIRELY-AND-LONG".clone_into(&mut menu.values[i]);
                fits(&menu.our_view(&nav));
                menu.values[i] = was;
            }
        }
        // Every note the F1 menu writes fits.
        for note in [CONFIRM_PRELOAD, CONFIRM_IMPORT, "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME", "RESTART REQUIRED TO ENABLE FRAME GENERATION"] {
            menu.note = note.to_owned();
            fits(&menu.our_view(&Nav::default()));
        }
        // The list of saves.
        menu.picking = true;
        menu.imports = vec!["save 2026-11-28 07-10-00.zip".into()];
        fits(&menu.our_view(&Nav::default()));
        assert_eq!(menu.our_view(&Nav::default()).rows.len(), 2);
    }

    thread_local! {
        /// The frames of this test thread in which our menu went past its one atomic load.
        pub(super) static OUR_FRAME_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// Ticket 274: closed, a frame of ours loads one atomic and does nothing else: no lock, no
    /// paint, no change, no thread started; only the frame after F1/F6 does more.
    #[test]
    fn a_closed_menu_does_no_work_in_a_frame() {
        let _turn = open_lock();
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        OUR_PENDING.store(false, Ordering::Relaxed);
        our_keys().lock().unwrap().clear();
        let mut menu = ours_started(JONS_START);
        menu.ours.as_mut().unwrap().dirty = false;
        let (values, note) = (menu.values.clone(), menu.note.clone());
        let work = || OUR_FRAME_WORK.with(std::cell::Cell::get);
        let before = work();
        for _ in 0..10_000 {
            menu.frame();
        }
        assert_eq!(work(), before, "a closed frame went past the load");
        assert!(!Menu::open() && !menu.changed && !menu.ours.as_ref().unwrap().dirty);
        assert_eq!((menu.values.clone(), menu.note.clone(), nav(&menu)), (values, note, Nav::default()));
        // F1 (the hook's press): that frame opens it; F1 again closes it; then nothing again.
        push_our_presses(&[Key::Toggle]);
        menu.frame();
        assert!(Menu::open());
        push_our_presses(&[Key::Toggle]);
        menu.frame();
        assert!(!Menu::open());
        assert_eq!(work(), before + 2);
        for _ in 0..10_000 {
            menu.frame();
        }
        assert_eq!(work(), before + 2, "a closed frame went past the load after closing");
        assert!(our_keys().lock().unwrap().is_empty());
    }

    #[test]
    fn our_keys_open_move_through_tabs_change_and_close() {
        let _turn = open_lock();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        std::fs::write(&file, JONS_FILE).unwrap();
        TEST_FILE.with(|f| *f.borrow_mut() = Some(file.clone()));
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        let mut menu = ours_started(JONS_START);
        // Closed: only F1/F6 do anything, and nothing is painted for the others.
        for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Enter, Key::Back, Key::TabLeft, Key::TabRight] {
            assert!(!menu.our_key(key), "{key:?} while closed");
        }
        assert!(menu.our_key(Key::Toggle) && Menu::open());
        assert_eq!(nav(&menu), Nav::default());
        // The console is kept at Series S: Left/Right say so and change nothing.
        let console = ours::TABS[0].rows.iter().position(|r| r.does == Does::Set(CONSOLE)).expect("console row");
        for _ in 0..console {
            menu.our_key(Key::Down);
        }
        assert_eq!(nav(&menu).row, Some(console));
        menu.our_key(Key::Right);
        assert_eq!(menu.value(CONSOLE), "series-s");
        assert_eq!(menu.note, "FIXED AT SERIES S FOR NOW");
        // E: UPSCALING at its first row, DLSS. Right from OFF goes round to QUALITY, and the
        // Series S picture follows (his rule): 720; again, BALANCED and 626.
        menu.our_key(Key::TabRight);
        assert_eq!((nav(&menu).tab, nav(&menu).row), (1, Some(0)));
        menu.our_key(Key::Right);
        assert_eq!((menu.value(DLSS), menu.value(S_RES)), ("quality", "720"));
        menu.our_key(Key::Right);
        assert_eq!((menu.value(DLSS), menu.value(S_RES)), ("balanced", "626"));
        assert_eq!(menu.note, "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME");
        // Up to the strip, Left/Right there switch tabs; Enter goes into the rows.
        menu.our_key(Key::Up);
        assert_eq!(nav(&menu).row, None);
        menu.our_key(Key::Right);
        menu.our_key(Key::Right);
        menu.our_key(Key::Right);
        assert_eq!((ours::TABS[nav(&menu).tab].name, nav(&menu).row), ("MEMORY", None));
        menu.our_key(Key::Enter);
        assert_eq!(nav(&menu).row, Some(0));
        let trim = ours::TABS[4].rows.iter().position(|r| r.does == Does::Set("VICTORY_MAPPED_TRIM")).expect("mapped trim row");
        while nav(&menu).row != Some(trim) {
            menu.our_key(Key::Down);
        }
        menu.our_key(Key::Right);
        assert_eq!(menu.value("VICTORY_MAPPED_TRIM"), "120");
        // On an action Left/Right do nothing (nothing to paint); Q from the first tab goes round.
        menu.our_key(Key::TabRight);
        menu.our_key(Key::TabRight);
        assert_eq!(ours::TABS[nav(&menu).tab].name, "GAME");
        assert!(!menu.our_key(Key::Left));
        // PRELOAD asks for a second Enter first.
        menu.our_key(Key::Down);
        menu.our_key(Key::Down);
        assert_eq!(nav(&menu).picked().map(|r| r.does), Some(Does::Act(PRELOAD)));
        menu.our_key(Key::Enter);
        assert_eq!(menu.note, CONFIRM_PRELOAD);
        menu.our_key(Key::Up);
        assert!(menu.note.is_empty(), "any other key drops the question");
        // Esc closes; F6 opens again where it was.
        assert!(menu.our_key(Key::Back) && !Menu::open());
        menu.our_key(Key::Toggle);
        assert!(Menu::open());
        assert_eq!(ours::TABS[nav(&menu).tab].name, "GAME");
        // CLOSE closes.
        while nav(&menu).picked().map(|r| r.does) != Some(Does::Act(ACTIONS.len() - 1)) {
            menu.our_key(Key::Down);
        }
        menu.our_key(Key::Enter);
        assert!(!Menu::open());
        TEST_FILE.with(|f| *f.borrow_mut() = None);
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);

        // The file: his keys and format, read the way t1-menu.ps1 reads it.
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("# Saved by the F1 menu;"), "{text}");
        assert!(text.lines().skip(1).all(|l| l.split_once('=').is_some_and(|(k, _)| k.starts_with("VICTORY_"))), "{text}");
        assert!(text.ends_with("\r\n"));
        let read = as_t1_menu_reads(&text);
        let get = |k: &str| read.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("VICTORY_PANEL"), Some("1"), "a line it had is kept");
        assert_eq!(get("VICTORY_MENU_DLSS"), Some("balanced"));
        assert_eq!(get("VICTORY_MENU_S_RES"), Some("626"));
        assert_eq!(get("VICTORY_MAPPED_TRIM"), Some("120"));
        assert_eq!(get(MFG), None, "the mod's line is dropped");
        assert_eq!(get(CONSOLE), None, "the console was never changed");
        // Values t1-menu.ps1 takes: its DLSS modes and Series S sizes.
        assert!(["off", "dlaa", "quality", "balanced", "performance"].contains(&get("VICTORY_MENU_DLSS").unwrap()));
        assert!(["1080", "720", "626", "540"].contains(&get("VICTORY_MENU_S_RES").unwrap()));
        assert_eq!(read.len(), 4, "{read:?}");

        // The next start (the launcher puts the file's lines over its set): the menu shows them.
        let mut next: Vec<(&str, &str)> = JONS_START.iter().copied().filter(|(k, _)| *k != MFG && read.iter().all(|(r, _)| r != k)).collect();
        next.extend(read.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        let again = ours_started(&next);
        assert_eq!((again.value(DLSS), again.value(S_RES), again.value("VICTORY_MAPPED_TRIM")), ("balanced", "626", "120"));
        let view = again.our_view(&Nav { tab: 1, row: Some(0), first: 0 });
        assert_eq!(view.rows[0].value.as_deref(), Some("BALANCED"));
        assert_eq!(view.selected.switch, "VICTORY_MENU_DLSS=balanced");
        assert_eq!(view.selected.recommended.as_deref(), Some("QUALITY"));
        assert_eq!(view.selected.applies, Some(false));
        // The Series S picture recommended is DLSS quality's: 720.
        let view = again.our_view(&Nav { tab: 1, row: Some(1), first: 0 });
        assert_eq!(view.selected.recommended.as_deref(), Some("1280X720 (THE GAME)"));
        // Saved again with nothing changed: the same lines.
        assert_eq!(as_t1_menu_reads(&again.saved_text(&text)), read);
    }

    #[test]
    fn without_ours_the_file_keeps_the_mods_line_as_before() {
        let mut his = ours_started(JONS_START);
        his.ours = None;
        assert!(his.saved_text(JONS_FILE).contains("VICTORY_MFG_UNLOCKER=1"));
        let ours = ours_started(JONS_START);
        assert!(!ours.saved_text(JONS_FILE).contains("MFG"));
    }

    /// A PNG of `d` at `scale` (RGB, stored without compression).
    fn png(d: &ours::Dots, scale: u32) -> Vec<u8> {
        fn crc(bytes: &[u8]) -> u32 {
            let mut c = !0u32;
            for &b in bytes {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        }
        let (w, h) = (d.w * scale, d.h * scale);
        let mut raw = Vec::new();
        for y in 0..h {
            raw.push(0);
            for x in 0..w {
                raw.extend_from_slice(&ours::PALETTE[usize::from(d.at(x / scale, y / scale))]);
            }
        }
        let mut z = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
        for (i, block) in blocks.iter().enumerate() {
            z.push(u8::from(i + 1 == blocks.len()));
            let n = block.len() as u16;
            z.extend_from_slice(&n.to_le_bytes());
            z.extend_from_slice(&(!n).to_le_bytes());
            z.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &x in &raw {
            a = (a + u32::from(x)) % 65521;
            b = (b + a) % 65521;
        }
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc(&body).to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        chunk(b"IDAT", &z);
        chunk(b"IEND", &[]);
        out
    }

    /// `VICTORY_MENU_PREVIEW=<folder>`: our box for each tab as Jon's launcher starts it, at 1080
    /// lines (2 pixels a dot), as PNG files, to look at without the game.
    #[test]
    #[ignore = "writes pictures: VICTORY_MENU_PREVIEW=<folder>"]
    fn a_preview_of_our_box() {
        let Some(dir) = std::env::var_os("VICTORY_MENU_PREVIEW").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let mut menu = ours_started(JONS_START);
        let dlss = ITEMS.iter().position(|i| i.var == DLSS).expect("in the menu");
        "quality".clone_into(&mut menu.values[dlss]);
        for (t, tab) in ours::TABS.iter().enumerate() {
            let row = if tab.name == "MEMORY" { 12 } else { 1.min(tab.rows.len() - 1) };
            let nav = Nav { tab: t, row: Some(row), first: row.saturating_sub(ours::SHOWN - 1) };
            let view = menu.our_view(&nav);
            std::fs::write(dir.join(format!("{}-{}.png", t + 1, tab.name.to_ascii_lowercase())), png(&ours::picture(&view), 2)).unwrap();
        }
        menu.note = CONFIRM_PRELOAD.to_owned();
        let view = menu.our_view(&Nav { tab: 0, row: None, first: 0 });
        std::fs::write(dir.join("0-strip.png"), png(&ours::picture(&view), 2)).unwrap();
    }

    #[test]
    fn the_list_of_saves_opens_from_import_and_esc_goes_back() {
        let _turn = open_lock();
        crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        let mut menu = ours_started(JONS_START);
        menu.picking = true;
        menu.imports = vec!["a.zip".into(), "b.zip".into()];
        assert!(menu.our_key(Key::Down));
        assert_eq!(menu.import_at, 1);
        assert_eq!(menu.our_view(&nav(&menu)).selected.title, "B.ZIP");
        menu.our_key(Key::Enter);
        assert_eq!(menu.note, CONFIRM_IMPORT);
        assert!(menu.our_key(Key::Back));
        assert!(!menu.picking && Menu::open(), "Esc in the list goes back, the menu stays");
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
    }
}
