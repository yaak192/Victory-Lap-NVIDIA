//! Our settings menu on this base (`VICTORY_SETTINGS_MENU=1`, ticket 254; off unless the
//! value is `1`): the look of ticket 174's menu (its box, edge, colours and dot letters), laid
//! out like the launcher Jon approved. A tab strip (DISPLAY, UPSCALING, GRAPHICS, TEXTURES,
//! MEMORY, PERFORMANCE, GAME), rows `NAME  < VALUE >`, and under them the "selected setting"
//! box: what the row does in plain words, its recommended value, whether it was tested,
//! whether a change applies now or at the next start, and the switch it sets.
//!
//! With it on, F1 and F6 open and close this box; the F1 box (`menu.rs`) never draws and never
//! takes keys, but its values, its saving (the same file and the same `VICTORY_MENU_*` and
//! `VICTORY_*` lines, so `t1-menu.ps1` and the launchers read it unchanged) and its actions
//! (save and restart, preload, reset, export and import a save) are the ones used.
//!
//! Keys: Up/Down move through the tab strip and the rows (round the ends), Left/Right change
//! the row (on the strip: the tab), Q/E (the pad's LB/RB) go to the tab before or after,
//! Enter (A) changes the row or runs the action, Esc (B) closes. A held arrow repeats after
//! [`FIRST_REPEAT_MS`], then every [`REPEAT_MS`].
//!
//! The box is painted only when a key changed something; while it is shown each frame only
//! copies it from the card's buffer. Closed, nothing of it runs.
//!
//! What is here has no card in it: the keys, the repeat, the tabs, and the picture as dots.

use super::font;

// ---- Keys ----

/// What a key does in the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Key {
    /// F1 or F6: open or close.
    Toggle,
    Up,
    Down,
    Left,
    Right,
    /// Enter or the pad's A.
    Enter,
    /// Esc or the pad's B.
    Back,
    /// Q or the pad's LB.
    TabLeft,
    /// E or the pad's RB.
    TabRight,
}

impl Key {
    pub(super) const ALL: [Key; 9] =
        [Key::Toggle, Key::Up, Key::Down, Key::Left, Key::Right, Key::Enter, Key::Back, Key::TabLeft, Key::TabRight];

    pub(super) const fn bit(self) -> u16 {
        1 << self as u16
    }

    /// The arrows repeat while held.
    const fn repeats(self) -> bool {
        matches!(self, Key::Up | Key::Down | Key::Left | Key::Right)
    }
}

/// The keyboard's keys (virtual keys) of each, read with one of our windows in front.
pub(super) const KEYBOARD: [(u16, Key); 10] = [
    (0x70, Key::Toggle), // F1
    (0x75, Key::Toggle), // F6
    (0x26, Key::Up),
    (0x28, Key::Down),
    (0x25, Key::Left),
    (0x27, Key::Right),
    (0x0D, Key::Enter),
    (0x1B, Key::Back),
    (0x51, Key::TabLeft),  // Q
    (0x45, Key::TabRight), // E
];

/// The keys held of the first pad's buttons (`crate::SETTINGS_MENU_PAD`).
pub(super) fn pad_keys(buttons: u32) -> u16 {
    use crate::menu_pad::*;
    [(UP, Key::Up), (DOWN, Key::Down), (LEFT, Key::Left), (RIGHT, Key::Right), (A, Key::Enter), (B, Key::Back), (LB, Key::TabLeft), (RB, Key::TabRight)]
        .iter()
        .filter(|(bit, _)| buttons & bit != 0)
        .fold(0, |keys, (_, key)| keys | key.bit())
}

/// A held arrow's first repeat, and the time between the next ones.
pub(super) const FIRST_REPEAT_MS: u64 = 400;
pub(super) const REPEAT_MS: u64 = 80;

/// Presses from the keys held, looked at every few milliseconds: a key counts when it goes
/// down; the arrow pressed last, held, counts again after [`FIRST_REPEAT_MS`] and then every
/// [`REPEAT_MS`], at most once a look (a late look does not make up for the ones missed).
#[derive(Default)]
pub(super) struct Repeater {
    was: u16,
    /// The arrow that repeats, and when it next counts.
    held: Option<(Key, u64)>,
}

impl Repeater {
    /// `down`: [`Key::bit`]s held now; `now_ms`: a clock in milliseconds.
    pub(super) fn poll(&mut self, down: u16, now_ms: u64) -> Vec<Key> {
        let new = down & !self.was;
        self.was = down;
        let mut out = Vec::new();
        for key in Key::ALL {
            if new & key.bit() != 0 {
                out.push(key);
                if key.repeats() {
                    self.held = Some((key, now_ms + FIRST_REPEAT_MS));
                }
            }
        }
        if let Some((key, due)) = self.held {
            if down & key.bit() == 0 {
                self.held = None;
            } else if new & key.bit() == 0 && now_ms >= due {
                out.push(key);
                let next = if due + REPEAT_MS > now_ms { due + REPEAT_MS } else { now_ms + REPEAT_MS };
                self.held = Some((key, next));
            }
        }
        out
    }

    /// Starts from the keys held now without counting them: when the menu opens, the F1 that
    /// opened it (or an arrow held for the title) is no press of the menu's.
    pub(super) fn seed(&mut self, down: u16) {
        *self = Repeater { was: down, held: None };
    }
}

/// Whether a virtual key is one our menu opens and closes with (F1, F6).
pub(super) const fn toggles(vk: u32) -> bool {
    vk == 0x70 || vk == 0x75
}

/// F1 and F6 as a keyboard hook sees them (ticket 274): a press opens or closes the menu; the
/// key's own repeats while held, its letting go and a press while another program is in front
/// do not. Nothing polls for them: the hook is called by the system on key events only.
#[derive(Default)]
pub(super) struct ToggleWatch {
    down: [bool; 2],
}

impl ToggleWatch {
    pub(super) const fn new() -> ToggleWatch {
        ToggleWatch { down: [false; 2] }
    }

    /// A key event: `vk` went `down` (or up), with one of our windows `in_front` or not.
    /// Whether it opens or closes the menu.
    pub(super) fn event(&mut self, vk: u32, down: bool, in_front: bool) -> bool {
        let i = match vk {
            0x70 => 0,
            0x75 => 1,
            _ => return false,
        };
        let was = std::mem::replace(&mut self.down[i], down);
        down && !was && in_front
    }
}

// ---- Tabs and rows ----

/// What a row is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Does {
    /// A setting of the F1 menu's (`menu.rs` ITEMS), by its variable.
    Set(&'static str),
    /// An action of the F1 menu's, by its place in its ACTIONS.
    Act(usize),
}

/// A row: what it is for, its name, what it does in plain words, and what testing said.
pub(super) struct Row {
    pub(super) does: Does,
    pub(super) label: &'static str,
    pub(super) about: [&'static str; 3],
    pub(super) tested: &'static str,
}

pub(super) struct Tab {
    pub(super) name: &'static str,
    pub(super) about: [&'static str; 3],
    pub(super) rows: &'static [Row],
}

/// Settings kept at one value for now, and why: no left/right on them.
pub(super) const FIXED: [(&str, &str, &str); 1] = [("VICTORY_MENU_CONSOLE", "series-s", "FIXED AT SERIES S FOR NOW")];

/// The rows shown at once; a longer tab scrolls.
pub(super) const SHOWN: usize = 12;

const fn set(var: &'static str, label: &'static str, about: [&'static str; 3], tested: &'static str) -> Row {
    Row { does: Does::Set(var), label, about, tested }
}

const fn act(action: usize, label: &'static str, about: [&'static str; 3], tested: &'static str) -> Row {
    Row { does: Does::Act(action), label, about, tested }
}

/// In Jon's play set (`jon-t1opt3-notwin.ps1`, the t1opt3 runs).
const PLAY_SET: &str = "YES: ON IN JON'S PLAY SET (T1OPT3 RUNS)";
const NOT_PLAY_SET: &str = "NO: NOT IN JON'S PLAY SET";
const HIS_ACTION: &str = "YES: THE F1 MENU'S OWN, UNCHANGED";

/// The tabs and their rows. The descriptions are from the code that reads each switch (its
/// comments' measurements included), ticket 254.
pub(super) const TABS: [Tab; 7] = [
    Tab {
        name: "DISPLAY",
        about: ["THE FRAME RATE, THE COUNTERS ON THE SCREEN, THE WINDOW AND", "THE KEYBOARD.", ""],
        rows: &[
            set("VICTORY_MENU_FPS", "FRAME RATE CAP", [
                "THE MOST FRAMES A SECOND THE GAME SHOWS. NONE: NO CAP.",
                "THE LAUNCHER TURNS IT INTO VICTORY_FRAME_INTERVAL_US.",
                "30 IS THE GAME'S OWN RATE.",
            ], "YES: NONE IS WHAT JON PLAYS WITH"),
            set("VICTORY_FPS_LINE", "FPS AT THE TOP", [
                "THE FRAME RATE IN THE TOP LEFT CORNER WHILE THE MENU IS",
                "CLOSED. HIDDEN WHILE THE STATS PANEL IS SHOWN: IT SAYS THE",
                "SAME.",
            ], "YES: TRUSTNO1'S, ON UNLESS SET TO 0"),
            set("VICTORY_PANEL", "STATS PANEL (F3)", [
                "THE NUMBERS PANEL IN THE TOP LEFT CORNER: FPS, FRAME TIME,",
                "CARD TIME, RAM AND VIDEO MEMORY, MADE AGAIN TWICE A SECOND.",
                "F3 ALSO SHOWS AND HIDES IT.",
            ], PLAY_SET),
            set("VICTORY_FULLSCREEN", "FULLSCREEN (NO BORDER)", [
                "THE GAME WINDOW IS MADE A BORDERLESS WINDOW THE SIZE OF THE",
                "SCREEN.",
                "",
            ], NOT_PLAY_SET),
            set("VICTORY_MOUSE_CAPTURE", "MOUSE CAPTURE", [
                "KEEPS THE CURSOR INSIDE THE GAME WINDOW, HIDDEN, WHILE THE",
                "WINDOW IS IN FRONT, AND GIVES THE GAME ITS MOVES. LET GO",
                "WHEN ANOTHER WINDOW IS PICKED.",
            ], NOT_PLAY_SET),
            set("VICTORY_IME_ENGLISH", "ENGLISH KEYBOARD", [
                "SWITCHES TO THE US ENGLISH KEYBOARD LAYOUT WHEN THE WINDOW",
                "OPENS OR COMES TO THE FRONT, IF WINDOWS HAS THAT LAYOUT.",
                "",
            ], NOT_PLAY_SET),
            set("VICTORY_MENU_CONSOLE", "CONSOLE", [
                "THE CONSOLE THE GAME IS TOLD IT RUNS ON. FIXED AT SERIES S",
                "FOR NOW: THE GOAL AND EVERY TEST ARE ON ITS PROFILE, AND",
                "SERIES X IS OUT OF SCOPE.",
            ], "YES: SERIES S IN EVERY RUN"),
        ],
    },
    Tab {
        name: "UPSCALING",
        about: ["DLSS, THE SIZE THE GAME RENDERS AT, AND FRAME GENERATION.", "", ""],
        rows: &[
            set("VICTORY_MENU_DLSS", "DLSS", [
                "NVIDIA DLSS RENDERS SMALLER AND SCALES THE PICTURE UP TO",
                "1920X1080. OFF: THE GAME'S OWN UPSCALER. THE MODE ALSO SETS",
                "THE SERIES S PICTURE BELOW, AND THE OTHER WAY ROUND.",
            ], "NO: OFF IN JON'S FILE. THE PHASE FIX IS IN"),
            set("VICTORY_MENU_S_RES", "SERIES S PICTURE", super::menu::ABOUT_S_RES, "YES: 720 (THE GAME) IN JON'S RUNS"),
            set("VICTORY_DLSS_PRESET", "DLSS MODEL", [
                "THE DLSS MODEL NVIDIA'S FILES USE. DEFAULT: THEIR CHOICE.",
                "ONLY WITH DLSS ON.",
                "",
            ], "NO"),
            set("VICTORY_MENU_FRAMEGEN", "FRAME GENERATION", [
                "EXTRA FRAMES SHOWN BETWEEN THOSE THE GAME RENDERS, WITH DLSS",
                "ON. A RUN STARTED WITH IT CHANGES IT LIVE, OTHERWISE IT",
                "NEEDS A RESTART. RTX 30 CARDS GET AMD FSR 3 (2X ONLY).",
            ], "NO: NOT IN JON'S RUNS"),
            set("VICTORY_MENU_FG_TYPE", "FRAME GEN TYPE", [
                "WHOSE FRAME GENERATION: NVIDIA DLSS (RTX 40 AND LATER) OR",
                "AMD FSR 3. AUTO: DLSS WHERE IT RUNS, ELSE FSR 3.",
                "",
            ], "NO: NOT IN JON'S RUNS"),
        ],
    },
    Tab {
        name: "GRAPHICS",
        about: ["THE PICTURE SETTINGS OF THE TRUSTNO1 BUILD, AS HE HAS THEM.", "", ""],
        rows: &[
            set("VICTORY_AMBIENT", "LIGHT ESTIMATE", [
                "AN ESTIMATE OF THE LIGHT AROUND IN PLACE OF THE GAME'S RAY",
                "TRACED LIGHT, AT THIS SHARE OF WHAT SURFACES SEND OUT.",
                "ONLY WHILE RAY TRACING IS OFF.",
            ], "YES: 0.8 IN JON'S PLAY SET"),
            set("VICTORY_AMBIENT_SPECULAR", "REFLECTION ESTIMATE", [
                "REFLECTIONS WHOSE RAYS FIND NOTHING USE THE LIGHT ESTIMATE",
                "IN PLACE OF THE GAME'S SKY.",
                "",
            ], PLAY_SET),
            set("VICTORY_AMBIENT_AIR", "FOG CAP", [
                "HOLDS FOG AND HAZE TO THIS MANY TIMES THE LIGHT AROUND.",
                "NONE: THE GAME'S OWN.",
                "",
            ], "YES: 1.5 IN JON'S PLAY SET"),
            set("VICTORY_WATER_LIGHT", "WATER LIGHT", [
                "THE WATER'S TWO TILED LIGHT PROGRAMS. OFF LEAVES THEM OUT:",
                "DARKER, BLUER WATER AND ABOUT 15 MS OF CARD TIME SAVED. A",
                "LATER FIX TOOK AWAY THEIR DARK BLOCKS, SO THEY RUN.",
            ], "YES: ON IN JON'S RUNS"),
            set("VICTORY_LEAVE_OUT", "HEAT HAZE AND DECAL DEFRAG", [
                "LEFT OUT: TWO PASSES ARE SKIPPED, THE DECAL HEAP DEFRAG",
                "(ABOUT 12 MS OF CARD TIME A FRAME) AND THE HEAT HAZE.",
                "RUN: SLOWER, AND THE PICTURE SMEARS.",
            ], "YES: LEFT OUT IN JON'S PLAY SET"),
            set("VICTORY_EARLY_DEPTH", "EARLY DEPTH TEST", [
                "PIXEL PROGRAMS THAT TEST DEPTH FIRST ON THE CONSOLE DO SO",
                "HERE TOO: GLASS NO LONGER HIDES HAIR. CHANGING IT MAKES THE",
                "SHADERS AGAIN.",
            ], PLAY_SET),
            set("VICTORY_BVH_BUILDER", "RAY TRACING (SLOW, BROKEN)", [
                "SLOW, BROKEN: LEAVE IT OFF. BUILDS THE RAY TRACING",
                "STRUCTURES, HOLDS 3.2 GB EARLY AND TURNS THE LIGHT ESTIMATE",
                "OFF. A PROPER PORT COMES WITH THE QUALITY MILESTONE (M4).",
            ], "NO: OUT OF SCOPE UNTIL M4"),
        ],
    },
    Tab {
        name: "TEXTURES",
        about: ["HOW TEXTURES ARE KEPT, LET GO AND CHECKED AGAIN.", "", ""],
        rows: &[
            set("VICTORY_TEXTURE_DROP_MIPS", "TEXTURE LEVELS DROPPED", [
                "TEXTURES OF 512 OR MORE ON THE SHORT SIDE LEAVE OUT THEIR",
                "LARGEST LEVELS: EACH ONE DROPPED CUTS THEIR VIDEO MEMORY",
                "ABOUT 4 TIMES. 0: FULL DETAIL.",
            ], "YES: 1 IN JON'S PLAY SET"),
            set("VICTORY_SLOT_EVICT", "TEXTURE SLOT EVICT", [
                "PAST 85 PERCENT OF THE VIDEO MEMORY BUDGET, TEXTURES NOT",
                "USED LATELY ARE LET GO (AT MOST 256 MB A SWEEP, DOWN TO 75",
                "PERCENT). ONE NEEDED AGAIN SOON IS KEPT FOR A MINUTE.",
            ], PLAY_SET),
            set("VICTORY_TEXTURE_NO_WAIT", "TEXTURE NO WAIT", [
                "A TEXTURE REFRESH NO LONGER WAITS WHILE THE GAME REMAPS ITS",
                "MEMORY (WAITS OF UP TO 3.7 S WERE SEEN): IT READS ANOTHER",
                "WAY OR WAITS A FRAME, SO A TEXTURE MAY SHOW A FRAME LATE.",
            ], PLAY_SET),
            set("VICTORY_RECHECK_LONG", "LATE TEXTURE LOOKS", [
                "TEXTURES STILL SHOWN ARE CHECKED AGAIN EVERY 600 FRAMES",
                "AFTER THE USUAL CHECKS, FOR WRONG TEXTURES (PINK AND GREEN",
                "SQUARES) THAT CAME MINUTES IN. 48 KB READ A LOOK.",
            ], PLAY_SET),
            set("VICTORY_RECHECK_VOLATILE", "RECHECK CHANGING TEXTURES", [
                "A TEXTURE CAUGHT CHANGING TWICE WITHOUT NOTICE IS CHECKED",
                "EVERY FRAME FOR 2000 FRAMES (AT MOST 512 SUCH TEXTURES).",
                "",
            ], PLAY_SET),
        ],
    },
    Tab {
        name: "MEMORY",
        about: ["HOW MUCH RAM AND VIDEO MEMORY THE LAYER HOLDS, AND HOW LONG.", "", ""],
        rows: &[
            set("VICTORY_ALLOCATOR_TRIM", "ALLOCATOR TRIM", [
                "OLD COMMAND MEMORY IS SWAPPED FOR NEW NOW AND THEN: IT",
                "NEVER GIVES MEMORY BACK, AND ABOUT 1600 OF THEM HELD 2.3 GB.",
                "IDLE LISTS AND SPARE SCRATCH ARE FREED TOO.",
            ], PLAY_SET),
            set("VICTORY_ALLOCATOR_TRIM_S", "ALLOCATOR TRIM AGE (S)", [
                "HOW OLD, IN SECONDS, COMMAND MEMORY GETS BEFORE IT IS",
                "SWAPPED. ONLY WITH ALLOCATOR TRIM ON.",
                "",
            ], "YES: 30 (THE DEFAULT) IN JON'S PLAY SET"),
            set("VICTORY_BUDGET_PACK", "PACK SMALL BUFFERS", [
                "EACH COMMAND LIST'S SMALL BUFFER SHARES A 64 KB BLOCK IN",
                "PLACE OF ONE OF ITS OWN (602 LISTS HELD 37 MB).",
                "",
            ], PLAY_SET),
            set("VICTORY_MAPPED_TRIM", "MAPPED FILE TRIM (S)", [
                "EVERY 30 OR 120 SECONDS THE PAGES OF FILES THE LAYER MAPS",
                "(DRIVER CACHES, PIPELINE LIBRARY: ABOUT 3.8 GB IN RAM) ARE",
                "LET GO. THEY STAY IN WINDOWS' FILE CACHE.",
            ], "YES: 30 IN JON'S PLAY SET"),
            set("VICTORY_PORT_SECTIONS_MB", "BIG REGIONS OPEN (MB)", [
                "THE MOST MB OF THE GAME'S BIG MEMORY REGIONS USED IN PLACE",
                "AT ONCE: AN OPEN REGION IS LOCKED IN RAM. ONLY WITH WINDOWS",
                "IN PLACE ON. UNSET IT IS 1024.",
            ], "YES: 3072 IN JON'S PLAY SET"),
            set("VICTORY_PORT_WINDOWS", "WINDOWS IN PLACE", [
                "WINDOWS OF GAME MEMORY ABOVE 4 GB ARE USED WHERE THEY ARE,",
                "NOT COPIED (2.9 GB OF COPIES LAY OVER 2.8 GB OF GAME MEMORY",
                "ON THE TEST ROUTE).",
            ], PLAY_SET),
            set("VICTORY_WINDOW_KEEP", "WINDOWS GO BY BYTES", [
                "WINDOW COPIES ARE LET GO BY TOTAL SIZE, OLDEST IDLE FIRST",
                "(NEVER UNDER 30 S IDLE), NOT AFTER 10 S IDLE, AND FREED",
                "BUFFERS ARE USED AGAIN. THE OLD RULE MADE 17 GB OF THEM.",
            ], PLAY_SET),
            set("VICTORY_WINDOW_BUDGET_MB", "WINDOW BUDGET (MB)", [
                "A CAP IN MB FOR LOOSE WINDOW COPIES WHILE RAM RUNS LOW.",
                "OFF (AUTO): NO CAP.",
                "",
            ], NOT_PLAY_SET),
            set("VICTORY_WINDOWS_BAR_MB", "WINDOWS IN CARD (MB)", [
                "UP TO THIS MANY MB OF WINDOWS GO STRAIGHT INTO CARD MEMORY",
                "THE CPU WRITES OVER THE BUS, NO COPY TO SEND, WHILE A FIFTH",
                "OF THE CARD'S BUDGET IS FREE. ONE RUN: 36 MS TO 32 A FRAME.",
            ], NOT_PLAY_SET),
            set("VICTORY_PRESSURE_KEEP", "PRESSURE KEEP (A/B)", [
                "WHEN RAM RUNS LOW, TEXTURES ARE LET GO SLOWLY (30 S IDLE,",
                "AT MOST 128 MB A LOOK). WITHOUT IT LOW RAM ONCE NEVER",
                "CLEARED, AND 31 PERCENT OF TEXTURES LET GO WERE MADE AGAIN.",
            ], "NO: A/B PENDING, OFF UNTIL MEASURED"),
            set("VICTORY_GUARD_COMMIT_MB", "COMMIT GUARD (MB, A/B)", [
                "HOW MUCH COMMIT, IN MB, MAY BE LEFT BEFORE THE RAM GUARD",
                "ACTS. OFF: 4096, WHICH ACTED WITH 5 GB OF RAM STILL FREE.",
                "",
            ], "NO: A/B PENDING, OFF UNTIL MEASURED"),
            set("VICTORY_SOFT_VIEWS", "SOFT VIEWS (NO CUT FREEZES)", [
                "THE GAME'S MEMORY VIEWS ARE KEPT IN OUR OWN BOOKS, WITH NO",
                "WINDOWS VIEW UNTIL THE GAME TOUCHES THEM: SLOW MAP CALLS",
                "TOOK 52 S OF A 143 S RUN. ON: PAGE MAPPING COPIES ONLY.",
            ], PLAY_SET),
            set("VICTORY_WC_NO_BACK", "SKIP BIG COPY-BACKS", [
                "WHAT SHADERS WRITE INTO CARD COPIES OF THE GAME'S FAST-WRITE",
                "MEMORY STAYS ON THE CARD, NOT COMPARED AND FETCHED BACK",
                "(ABOUT 360 MB A FRAME). THE PLAY SET STILL FETCHES UNDER 1 MB.",
            ], PLAY_SET),
            set("VICTORY_PORT_CONSTANTS", "CONSTANTS HEAP IN PLACE", [
                "THE GAME'S 185 MB GRAPHICS HEAP IS USED IN PLACE AS CARD",
                "MEMORY: NO TRACKING, UPLOADS (ABOUT 17 MB A FRAME) OR",
                "FETCHING BACK FOR IT.",
            ], NOT_PLAY_SET),
        ],
    },
    Tab {
        name: "PERFORMANCE",
        about: ["HOW THE GAME'S WORK IS SENT TO THE GRAPHICS CARD.", "", ""],
        rows: &[
            set("VICTORY_THIN", "THIN LISTS", [
                "THE GAME'S COMMAND LIST CALLS ONLY NOTE THEIR ARGUMENTS AND",
                "OUR THREADS TRANSLATE THEM. ON A 6-CORE PC HEADS DID NOT",
                "DRAW AND IT WAS SLOWER (14 FPS WITH, 21 TO 28 WITHOUT).",
            ], PLAY_SET),
            set("VICTORY_JOIN_PARTS", "JOIN PARTS", [
                "UP TO 8 PARTS OF A SUBMISSION ARE PREPARED AS ONE (ONE RUN:",
                "51.4 MS A FRAME IN PLACE OF 54.8).",
                "",
            ], "YES: 8 IN JON'S PLAY SET"),
            set("VICTORY_ASYNC_SUBMIT", "ASYNC SUBMIT", [
                "SUBMISSIONS ARE PREPARED ON OUR OWN THREAD. FRAME",
                "GENERATION NEEDS THIS OR THIN LISTS. THIN LISTS TURN IT ON.",
                "",
            ], NOT_PLAY_SET),
            set("VICTORY_RELAY", "RELAY", [
                "WHAT SHADERS WROTE IS COPIED BACK ON A THREAD OF ITS OWN,",
                "BESIDE THE ONE THAT SUBMITS. 2, THE DEFAULT: THE FIRST",
                "ROOM'S WALLS DREW IN EVERY RUN WITH IT. 0: OFF.",
            ], "YES: 2 IN JON'S PLAY SET"),
            set("VICTORY_CARD_STEPS", "CARD STEPS", [
                "STEPS THAT READ MEMORY STILL BEING WRITTEN ARE DONE ON THE",
                "CARD IN ORDER, NOT WAITED FOR (25-30 MS OF A 105 MS FRAME).",
                "1: CONSTANTS, 2: COPIES TOO. NEEDS RELAY 2.",
            ], "YES: 2 IN JON'S PLAY SET"),
            set("VICTORY_INDIRECT_BATCH", "INDIRECT BATCH", [
                "INDIRECT DRAWS ARE CHECKED IN BATCHES, NOT ONE BY ONE (A",
                "FRAME: 84.6 MS TO 75.3). 2 ALSO KEEPS A BATCH OPEN UNTIL",
                "THE GAME WAITS FOR IT.",
            ], "YES: 2 IN JON'S PLAY SET"),
            set("VICTORY_CARD_BUFFERS_MIN_KB", "CARD COPIES FROM (KB)", [
                "THE SMALLEST GAME BUFFER, IN KB, WHOSE COPY GOES IN THE",
                "CARD'S OWN MEMORY: 64 IS NEARLY EVERY BUFFER. BUFFERS LEFT",
                "IN PC MEMORY CROSS THE BUS ON EVERY READ.",
            ], "YES: 64 IN JON'S PLAY SET"),
            set("VICTORY_JOIN_BARRIERS", "JOIN BARRIERS", [
                "BARRIER CALLS ARE HELD AND SENT AS ONE (SAVED 2.4 MS OF",
                "79.5).",
                "",
            ], PLAY_SET),
            set("VICTORY_WAIT_ONCE", "WAIT ONCE", [
                "A REPEATED WAIT FOR ALL SHADER WRITES, WITH NO SHADER WORK",
                "BETWEEN, IS DROPPED (ABOUT 800 A FRAME).",
                "",
            ], PLAY_SET),
            set("VICTORY_ASK_SPREAD", "SPREAD KERNEL ASKS", [
                "A SUBMISSION'S THOUSANDS OF WRITE-WATCH QUESTIONS TO",
                "WINDOWS RUN ON SEVERAL THREADS.",
                "",
            ], PLAY_SET),
            set("VICTORY_FRONT_PLAN_WIDE", "PLAN BESIDE SUBMIT", [
                "REFRESH PLANNING RUNS ON HELPER THREADS, NOT ONLY ON THE",
                "SUBMIT THREAD (UP TO 6 MS IN ONE SUBMISSION).",
                "",
            ], PLAY_SET),
            set("VICTORY_STEPS_HOLDER_INDEX", "STEPS HOLDER INDEX", [
                "THE WRITER OF A STRETCH OF MEMORY IS LOOKED UP ONCE, NOT",
                "ONCE A FILL (ABOUT 10,000 FILLS A FRAME, 4 TO 7 MS).",
                "",
            ], PLAY_SET),
            set("VICTORY_STEPS_READS_JOIN", "STEPS READS JOIN", [
                "NEIGHBOURING CONSTANT READS BECOME ONE COPY IN PLACE OF",
                "ABOUT 10,000 SEPARATE ONES.",
                "",
            ], PLAY_SET),
        ],
    },
    Tab {
        name: "GAME",
        about: ["SAVE, RESTART, PRELOAD SHADERS, RESET, AND SHARE A SAVE.", "", ""],
        rows: &[
            act(0, "SAVE AND RESTART NOW", [
                "SAVES, STARTS THE LAUNCHER AGAIN AND ENDS THIS RUN: EVERY",
                "NEXT START CHANGE APPLIES AT ONCE.",
                "",
            ], HIS_ACTION),
            act(1, "SAVE FOR NEXT START", [
                "WRITES THE SETTINGS FILE. EVERY CHANGE IS SAVED AT ONCE",
                "ANYWAY.",
                "",
            ], HIS_ACTION),
            act(2, "PRELOAD SHADERS (RESTARTS)", super::menu::ABOUT_PRELOAD, HIS_ACTION),
            act(3, "RESET ALL TO PLAY DEFAULTS", [
                "REMOVES THE SETTINGS FILE: THE LAUNCHER'S OWN SETTINGS AT",
                "THE NEXT START.",
                "",
            ], HIS_ACTION),
            act(4, "EXPORT SAVE", super::menu::ABOUT_EXPORT, HIS_ACTION),
            act(5, "IMPORT SAVE", super::menu::ABOUT_IMPORT, HIS_ACTION),
            act(6, "CLOSE", ["CLOSES THE MENU, AS F1, F6, ESC AND B DO.", "", ""], HIS_ACTION),
        ],
    },
];

/// Where the menu is: the tab, the row picked (none: the tab strip) and the first row shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Nav {
    pub(super) tab: usize,
    pub(super) row: Option<usize>,
    pub(super) first: usize,
}

impl Default for Nav {
    fn default() -> Nav {
        Nav { tab: 0, row: Some(0), first: 0 }
    }
}

impl Nav {
    fn count(&self) -> usize {
        TABS[self.tab].rows.len()
    }

    pub(super) fn picked(&self) -> Option<&'static Row> {
        self.row.map(|r| &TABS[self.tab].rows[r])
    }

    /// Up: the row before; from the first row the strip, from the strip the last row.
    pub(super) fn up(&mut self) {
        self.row = match self.row {
            None => self.count().checked_sub(1),
            Some(0) => None,
            Some(r) => Some(r - 1),
        };
        self.keep_in_view();
    }

    /// Down: the row after; from the last row the strip.
    pub(super) fn down(&mut self) {
        self.row = match self.row {
            None if self.count() > 0 => Some(0),
            Some(r) if r + 1 < self.count() => Some(r + 1),
            _ => None,
        };
        self.keep_in_view();
    }

    /// The tab `by` on, round; `rows`: at its first row, else on the strip.
    pub(super) fn tab(&mut self, by: isize, rows: bool) {
        self.tab = (self.tab as isize + by).rem_euclid(TABS.len() as isize) as usize;
        self.row = if rows && self.count() > 0 { Some(0) } else { None };
        self.first = 0;
    }

    fn keep_in_view(&mut self) {
        match self.row {
            None => {}
            Some(r) if r < self.first => self.first = r,
            Some(r) if r >= self.first + SHOWN => self.first = r + 1 - SHOWN,
            Some(_) => {}
        }
        self.first = self.first.min(self.count().saturating_sub(SHOWN));
    }
}

// ---- What the box shows ----

/// A row as shown.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct RowView {
    pub(super) label: String,
    /// The value between the arrows; none: an action (ENTER) or a line of a list.
    pub(super) value: Option<String>,
    pub(super) action: bool,
    /// Kept at its value (no arrows).
    pub(super) fixed: bool,
    /// Changed since this start.
    pub(super) changed: bool,
    /// A change shows at once.
    pub(super) live: bool,
    pub(super) picked: bool,
}

/// The "selected setting" box.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Selected {
    pub(super) heading: String,
    pub(super) title: String,
    pub(super) about: [String; 3],
    pub(super) recommended: Option<String>,
    /// A change applies now (true) or at the next start (false).
    pub(super) applies: Option<bool>,
    pub(super) tested: Option<String>,
    /// Enter does it (an action).
    pub(super) enter: bool,
    /// `VICTORY_X=value`.
    pub(super) switch: String,
}

/// Everything the box shows.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct View {
    pub(super) tab: usize,
    /// The tab strip is picked.
    pub(super) strip: bool,
    /// The rows shown, at most [`SHOWN`].
    pub(super) rows: Vec<RowView>,
    /// The first row shown and the tab's rows.
    pub(super) first: usize,
    pub(super) total: usize,
    pub(super) selected: Selected,
    pub(super) note: String,
}

pub(super) const HEADER_TEXT: &str = "VICTORY SETTINGS";
pub(super) const CLOSES: &str = "F1 OR F6 CLOSES";
pub(super) const HINT: &str = "HOLD AN ARROW TO REPEAT.   * CHANGED SINCE THIS START";
pub(super) const KEYS: &str = "UP/DOWN MOVE  LEFT/RIGHT CHANGE  Q/E OR LB/RB TABS  ESC/B CLOSES";

// ---- The picture, in dots: a dot is `scale` pixels each way on the screen ----

pub(super) const GLYPH: (u32, u32) = (5, 7);
pub(super) const CELL: (u32, u32) = (6, 9);

/// The arrows either side of a value, as characters of [`glyph`].
pub(super) const LEFT_ARROW: u8 = 0x11;
pub(super) const RIGHT_ARROW: u8 = 0x10;

/// The menu's letters: the F1 menu's (`font.rs`) and an apostrophe, as 174's, and the
/// launcher's two arrows. Small letters as capitals.
#[rustfmt::skip]
pub(super) fn glyph(c: u8) -> [u8; 7] {
    match c {
        RIGHT_ARROW => [0b10000, 0b11000, 0b11100, 0b11110, 0b11100, 0b11000, 0b10000],
        LEFT_ARROW => [0b00001, 0b00011, 0b00111, 0b01111, 0b00111, 0b00011, 0b00001],
        b'\'' => [0b00100, 0b00100, 0b01000, 0, 0, 0, 0],
        c => font::glyph(c.to_ascii_uppercase()),
    }
}

/// The letter has a picture (not the box of a missing one).
pub(super) fn has_glyph(c: u8) -> bool {
    glyph(c) != font::glyph(b'#')
}

/// The colours (sRGB): 174's, then the launcher's orange, green and coral. [`Dots`] holds
/// their places in this list.
pub(super) const PALETTE: [[u8; 3]; 12] = [
    [0x12, 0x08, 0x1f], // the box
    [0xff, 0x3e, 0x8a], // its edge, the picked row's bar, the picked row's arrows
    [0xff, 0x5f, 0xa2], // the header
    [0x4a, 0x15, 0x46], // the picked row
    [0xff, 0xd1, 0x66], // the picked value, the note, "next start"
    [0xf2, 0xf2, 0xf2], // text
    [0xc9, 0xa8, 0xd6], // dim text: descriptions, keys, the tabs not picked
    [0x5a, 0x2a, 0x5e], // rules, the arrows of rows not picked, the scroll track
    [0xff, 0xff, 0xff], // white
    [0xff, 0x7a, 0x3c], // the launcher's orange: headings
    [0x6e, 0xe6, 0x78], // the launcher's green: recommended, "now", LIVE
    [0xff, 0x50, 0x6e], // the launcher's coral: changed
];
pub(super) const BOX: u8 = 0;
pub(super) const EDGE: u8 = 1;
pub(super) const HEADER: u8 = 2;
pub(super) const PICKED: u8 = 3;
pub(super) const GOLD: u8 = 4;
pub(super) const TEXT: u8 = 5;
pub(super) const DIM: u8 = 6;
pub(super) const RULE: u8 = 7;
pub(super) const ORANGE: u8 = 9;
pub(super) const GREEN: u8 = 10;
pub(super) const CORAL: u8 = 11;

/// A picture of `w` by `h` dots, each a place in [`PALETTE`].
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Dots {
    pub(super) w: u32,
    pub(super) h: u32,
    dots: Vec<u8>,
}

impl Dots {
    fn new(w: u32, h: u32, colour: u8) -> Dots {
        Dots { w, h, dots: vec![colour; (w * h) as usize] }
    }

    pub(super) fn at(&self, x: u32, y: u32) -> u8 {
        self.dots[(y * self.w + x) as usize]
    }

    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, colour: u8) {
        for y in y..(y + h).min(self.h) {
            for x in x..(x + w).min(self.w) {
                self.dots[(y * self.w + x) as usize] = colour;
            }
        }
    }

    /// Capitals; what does not fit is cut. Returns the dot after the text.
    fn text(&mut self, x: u32, y: u32, text: &str, colour: u8) -> u32 {
        for (i, c) in text.bytes().enumerate() {
            let rows = glyph(c);
            let left = x + i as u32 * CELL.0;
            for (dy, row) in rows.iter().enumerate() {
                for dx in 0..GLYPH.0 {
                    let (px, py) = (left + dx, y + dy as u32);
                    if (row >> (GLYPH.0 - 1 - dx)) & 1 != 0 && px < self.w && py < self.h {
                        self.dots[(py * self.w + px) as usize] = colour;
                    }
                }
            }
        }
        x + text.len() as u32 * CELL.0
    }

    /// As rows of `pitch` bytes, a dot `scale` pixels each way, a pixel of colour `c` being
    /// `pixels[c]`.
    pub(super) fn scaled(&self, scale: u32, pixels: &[Vec<u8>], pitch: usize) -> Vec<u8> {
        let bytes = pixels[0].len();
        let (width, height) = (self.w * scale, self.h * scale);
        let mut out = vec![0; pitch * height as usize];
        for y in 0..self.h {
            let top = pitch * (y * scale) as usize;
            for x in 0..self.w {
                let colour = &pixels[usize::from(self.at(x, y))];
                for i in 0..scale {
                    let at = top + (x * scale + i) as usize * bytes;
                    out[at..at + bytes].copy_from_slice(colour);
                }
            }
            for i in 1..scale as usize {
                out.copy_within(top..top + width as usize * bytes, top + i * pitch);
            }
        }
        out
    }
}

/// Characters in a line of the box.
pub(super) const COLUMNS: u32 = 66;
const PAD: u32 = 4;
const ROW_HEIGHT: u32 = 11;
const TAB_HEIGHT: u32 = 13;
/// Lines of the "selected setting" box.
const INFO_LINES: u32 = 8;
/// The value's characters between the arrows, the longest name, and the scroll bar's dots.
pub(super) const VALUE_COLUMNS: u32 = 22;
pub(super) const LABEL_COLUMNS: u32 = 31;
const SCROLL: u32 = 2;

/// Where each part of the box starts, in dots from the top.
pub(super) const HEADER_Y: u32 = 1 + 3;
pub(super) const TABS_Y: u32 = HEADER_Y + CELL.1 + 3;
const RULE_TABS_Y: u32 = TABS_Y + TAB_HEIGHT + 1;
pub(super) const ROWS_Y: u32 = RULE_TABS_Y + 2;
const RULE_ROWS_Y: u32 = ROWS_Y + SHOWN as u32 * ROW_HEIGHT + 1;
pub(super) const INFO_Y: u32 = RULE_ROWS_Y + 3;
const RULE_INFO_Y: u32 = INFO_Y + INFO_LINES * CELL.1 + 1;
pub(super) const FOOT_Y: u32 = RULE_INFO_Y + 3;

/// The box's size in dots.
pub(super) const fn box_size() -> (u32, u32) {
    (2 + 2 * PAD + COLUMNS * CELL.0, FOOT_Y + 2 * CELL.1 + 2 + 1)
}

/// The left of the text, and the dot after its right end.
const LEFT: u32 = 1 + PAD;
const fn right() -> u32 {
    box_size().0 - 1 - PAD
}

/// A tab's width in dots, and the gap between two.
const fn tab_width(name: &str) -> u32 {
    name.len() as u32 * CELL.0 + 5
}
const TAB_GAP: u32 = 2;

/// The menu as dots.
pub(super) fn picture(view: &View) -> Dots {
    let (w, h) = box_size();
    let mut d = Dots::new(w, h, BOX);
    // The 1-dot edge (2 pixels at 1080 lines).
    d.rect(0, 0, w, 1, EDGE);
    d.rect(0, h - 1, w, 1, EDGE);
    d.rect(0, 0, 1, h, EDGE);
    d.rect(w - 1, 0, 1, h, EDGE);
    d.text(LEFT, HEADER_Y, HEADER_TEXT, HEADER);
    d.text(right() - (CLOSES.len() as u32 * CELL.0 - 1), HEADER_Y, CLOSES, DIM);

    // The tab strip: the tab picked in white over a pink line; on the strip, on the picked
    // row's ground in gold.
    let mut x = LEFT;
    for (i, tab) in TABS.iter().enumerate() {
        let tw = tab_width(tab.name);
        let colour = if i != view.tab {
            DIM
        } else if view.strip {
            d.rect(x, TABS_Y, tw, TAB_HEIGHT, PICKED);
            GOLD
        } else {
            TEXT
        };
        if i == view.tab {
            d.rect(x, TABS_Y + TAB_HEIGHT - 2, tw, 2, EDGE);
        }
        d.text(x + 3, TABS_Y + 2, tab.name, colour);
        x += tw + TAB_GAP;
    }
    d.rect(1 + 2, RULE_TABS_Y, w - 6, 1, RULE);

    // The rows: the name on the left; on the right `< value >`, then `*` when changed and
    // LIVE when a change shows at once.
    let live_x = right() - (4 * CELL.0 - 1) - SCROLL - 2;
    let star_x = live_x - 2 * CELL.0;
    let next_x = star_x - 2 * CELL.0;
    let value_x = next_x - (VALUE_COLUMNS + 1) * CELL.0;
    let back_x = value_x - 2 * CELL.0;
    for (i, row) in view.rows.iter().enumerate() {
        let y = ROWS_Y + i as u32 * ROW_HEIGHT;
        if row.picked {
            d.rect(1, y, w - 2 - SCROLL - 2, ROW_HEIGHT, PICKED);
            // The 2-dot bar (4 pixels at 1080 lines).
            d.rect(1, y, 2, ROW_HEIGHT, EDGE);
        }
        // A setting's name has its column; a line of a list (a save's name) the whole row.
        let label: String = if row.value.is_some() || row.action { row.label.chars().take(LABEL_COLUMNS as usize).collect() } else { row.label.clone() };
        d.text(LEFT + 2, y + 2, &label, TEXT);
        let centred = |text: &str| value_x + (VALUE_COLUMNS.saturating_sub(text.len() as u32)) * CELL.0 / 2;
        match &row.value {
            Some(value) => {
                let arrows = if row.picked { EDGE } else { RULE };
                if !row.fixed {
                    d.text(back_x, y + 2, "\u{11}", arrows);
                    d.text(next_x, y + 2, "\u{10}", arrows);
                }
                let colour = if row.fixed {
                    DIM
                } else if row.picked {
                    GOLD
                } else {
                    TEXT
                };
                d.text(centred(value), y + 2, value, colour);
            }
            None if row.action => _ = d.text(centred("ENTER"), y + 2, "ENTER", if row.picked { GOLD } else { DIM }),
            None => {}
        }
        if row.changed {
            d.text(star_x, y + 2, "*", CORAL);
        }
        if row.live {
            d.text(live_x, y + 2, "LIVE", GREEN);
        }
    }
    // The scroll bar, when the tab has more rows than are shown.
    if view.total > SHOWN {
        let (top, height) = (ROWS_Y, SHOWN as u32 * ROW_HEIGHT);
        let x = w - 1 - 2 - SCROLL;
        d.rect(x, top, SCROLL, height, RULE);
        let thumb = (height * SHOWN as u32 / view.total as u32).max(4);
        let at = top + (height - thumb) * view.first as u32 / (view.total - SHOWN) as u32;
        d.rect(x, at, SCROLL, thumb, EDGE);
    }
    d.rect(1 + 2, RULE_ROWS_Y, w - 6, 1, RULE);

    // The selected setting.
    let s = &view.selected;
    let line = |n: u32| INFO_Y + n * CELL.1;
    d.text(LEFT, line(0), &s.heading, ORANGE);
    d.text(LEFT, line(1), &s.title, TEXT);
    for (i, about) in s.about.iter().enumerate() {
        d.text(LEFT, line(2 + i as u32), about, DIM);
    }
    if let Some(value) = &s.recommended {
        let x = d.text(LEFT, line(5), "RECOMMENDED ", ORANGE);
        d.text(x, line(5), value, GREEN);
    } else if s.enter {
        d.text(LEFT, line(5), "ENTER DOES IT", GREEN);
    }
    if let Some(now) = s.applies {
        let (word, colour) = if now { ("NOW", GREEN) } else { ("NEXT START", GOLD) };
        let x = right() - ((8 + word.len()) as u32 * CELL.0 - 1);
        let x = d.text(x, line(5), "APPLIES ", ORANGE);
        d.text(x, line(5), word, colour);
    }
    if let Some(tested) = &s.tested {
        let x = d.text(LEFT, line(6), "TESTED ", ORANGE);
        d.text(x, line(6), tested, TEXT);
    }
    d.text(LEFT, line(7), &s.switch, DIM);
    d.rect(1 + 2, RULE_INFO_Y, w - 6, 1, RULE);

    // The note (what the last key did) or the hint, and the keys.
    if view.note.is_empty() {
        d.text(LEFT, FOOT_Y, HINT, DIM);
    } else {
        d.text(LEFT, FOOT_Y, &view.note, GOLD);
    }
    d.text(LEFT, FOOT_Y + CELL.1, KEYS, DIM);
    d
}

// ---- Pixels ----

/// How the bytes of a pixel are laid out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Layout {
    Rgba8,
    Bgra8,
    Rgb10a2,
    /// Half floats, linear (scRGB: 1 is the white of sRGB).
    Rgba16f,
}

/// A colour's bytes, opaque.
pub(super) fn pixel(layout: Layout, [r, g, b]: [u8; 3]) -> Vec<u8> {
    match layout {
        Layout::Rgba8 => vec![r, g, b, 0xFF],
        Layout::Bgra8 => vec![b, g, r, 0xFF],
        Layout::Rgb10a2 => {
            let ten = |c: u8| (u32::from(c) * 1023 + 127) / 255;
            (ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30).to_le_bytes().to_vec()
        }
        Layout::Rgba16f => {
            let mut out = Vec::with_capacity(8);
            for c in [linear(r), linear(g), linear(b), 1.0] {
                out.extend_from_slice(&half(c).to_le_bytes());
            }
            out
        }
    }
}

/// The palette's pixels.
pub(super) fn pixels(layout: Layout) -> Vec<Vec<u8>> {
    PALETTE.iter().map(|&c| pixel(layout, c)).collect()
}

fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// A half float of `v` from 0 to 65504, rounded down.
fn half(v: f32) -> u16 {
    let v = v.clamp(0.0, 65504.0);
    if v < 6.103_515_6e-5 {
        // Below the smallest normal half: steps of 2^-24.
        return (v * 16_777_216.0).round() as u16;
    }
    let bits = v.to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    ((exponent as u16) << 10) | ((bits >> 13) & 0x3ff) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Polls every 10 ms from `from` to `to` (not included) with `down` held, the presses
    /// with their times.
    fn hold(r: &mut Repeater, down: u16, from: u64, to: u64) -> Vec<(u64, Key)> {
        (from..to).step_by(10).flat_map(|t| r.poll(down, t).into_iter().map(move |k| (t, k))).collect()
    }

    #[test]
    fn a_held_arrow_repeats_after_400_ms_then_every_80() {
        let mut r = Repeater::default();
        let up = Key::Up.bit();
        let presses = hold(&mut r, up, 1000, 2000);
        let times: Vec<u64> = presses.iter().map(|(t, _)| *t).collect();
        assert!(presses.iter().all(|(_, k)| *k == Key::Up));
        // Down at 1000, then 1400, 1480, ... 1960.
        let expected: Vec<u64> = std::iter::once(1000).chain((1400..2000).step_by(80)).collect();
        assert_eq!(times, expected);
        // Let go: nothing more, and a new press counts at once.
        assert!(hold(&mut r, 0, 2000, 3000).is_empty());
        assert_eq!(r.poll(up, 3000), [Key::Up]);
        assert!(r.poll(up, 3390).is_empty());
        assert_eq!(r.poll(up, 3400), [Key::Up]);
    }

    #[test]
    fn a_late_look_counts_once_and_the_repeat_goes_on_from_it() {
        let mut r = Repeater::default();
        let right = Key::Right.bit();
        assert_eq!(r.poll(right, 0), [Key::Right]);
        // The thread was held up for a second: one press, not a dozen.
        assert_eq!(r.poll(right, 1000), [Key::Right]);
        assert!(r.poll(right, 1070).is_empty());
        assert_eq!(r.poll(right, 1080), [Key::Right]);
        // Only the arrows repeat: Enter, Esc, F1, Q and E count once.
        for key in [Key::Enter, Key::Back, Key::Toggle, Key::TabLeft, Key::TabRight] {
            let mut r = Repeater::default();
            assert_eq!(hold(&mut r, key.bit(), 0, 2000), [(0, key)]);
        }
    }

    #[test]
    fn keys_held_when_the_menu_opens_are_not_presses() {
        let mut r = Repeater::default();
        // F1 that opened it and an arrow the title had held.
        r.seed(Key::Toggle.bit() | Key::Up.bit());
        assert!(hold(&mut r, Key::Toggle.bit() | Key::Up.bit(), 0, 1000).is_empty());
        // Let go and pressed again: a press.
        assert!(r.poll(0, 1000).is_empty());
        assert_eq!(r.poll(Key::Up.bit(), 1010), [Key::Up]);
    }

    #[test]
    fn f1_and_f6_toggle_once_a_press_with_our_window_in_front() {
        let mut w = ToggleWatch::new();
        assert!(toggles(0x70) && toggles(0x75) && !toggles(0x71) && !toggles(0x1B));
        // F1 down: one toggle; the key's own repeats while held: none; up: none.
        assert!(w.event(0x70, true, true));
        assert!(!w.event(0x70, true, true));
        assert!(!w.event(0x70, true, true));
        assert!(!w.event(0x70, false, true));
        // Pressed again: a toggle. F6 the same, apart from F1.
        assert!(w.event(0x70, true, true));
        assert!(w.event(0x75, true, true));
        assert!(!w.event(0x75, true, true));
        assert!(!w.event(0x70, false, true) && !w.event(0x75, false, true));
        // Another program in front: nothing, and its letting go leaves the next press ours.
        assert!(!w.event(0x70, true, false));
        assert!(!w.event(0x70, false, false));
        assert!(w.event(0x70, true, true));
        // Any other key: nothing.
        for vk in [0x1B_u32, 0x26, 0x51, 0x71, 0x74, 0x76] {
            assert!(!w.event(vk, true, true));
        }
    }

    #[test]
    fn the_arrow_pressed_last_is_the_one_that_repeats() {
        let mut r = Repeater::default();
        let (up, left) = (Key::Up.bit(), Key::Left.bit());
        assert_eq!(r.poll(up, 0), [Key::Up]);
        assert_eq!(r.poll(up | left, 200), [Key::Left]);
        assert!(r.poll(up | left, 590).is_empty());
        assert_eq!(r.poll(up | left, 600), [Key::Left]);
        // Left let go, Up still held: it does not start again by itself.
        assert!(hold(&mut r, up, 610, 2000).is_empty());
        // Keyboard and pad held together: the same key, one press.
        assert_eq!(pad_keys(crate::menu_pad::UP | crate::menu_pad::A | crate::menu_pad::RB), Key::Up.bit() | Key::Enter.bit() | Key::TabRight.bit());
        let mut r = Repeater::default();
        assert_eq!(r.poll(Key::Up.bit() | pad_keys(crate::menu_pad::UP), 0), [Key::Up]);
    }

    #[test]
    fn up_and_down_go_round_through_the_strip_and_q_e_switch_tabs() {
        let mut nav = Nav::default();
        assert_eq!((nav.tab, nav.row), (0, Some(0)));
        nav.up();
        assert_eq!(nav.row, None, "the strip");
        nav.up();
        assert_eq!(nav.row, Some(TABS[0].rows.len() - 1), "round to the last row");
        nav.down();
        assert_eq!(nav.row, None);
        nav.down();
        assert_eq!(nav.row, Some(0));
        // Q/E: the tab before and after, at its first row, round the ends.
        nav.tab(-1, true);
        assert_eq!((nav.tab, nav.row), (TABS.len() - 1, Some(0)));
        nav.tab(1, true);
        assert_eq!((nav.tab, nav.row), (0, Some(0)));
        // Left/Right on the strip: the tab, staying on the strip.
        nav.tab(1, false);
        assert_eq!((nav.tab, nav.row, nav.first), (1, None, 0));
        assert_eq!(TABS.map(|t| t.name), ["DISPLAY", "UPSCALING", "GRAPHICS", "TEXTURES", "MEMORY", "PERFORMANCE", "GAME"]);
    }

    #[test]
    fn a_long_tab_scrolls_to_keep_the_row_picked_in_view() {
        let long = TABS.iter().position(|t| t.rows.len() > SHOWN).expect("a tab longer than the box");
        let n = TABS[long].rows.len();
        let mut nav = Nav { tab: long, row: Some(0), first: 0 };
        for r in 1..n {
            nav.down();
            assert_eq!(nav.row, Some(r));
            assert!(nav.first <= r && r < nav.first + SHOWN, "{r} {}", nav.first);
        }
        assert_eq!(nav.first, n - SHOWN);
        nav.down();
        assert_eq!(nav.row, None);
        nav.up();
        assert_eq!((nav.row, nav.first), (Some(n - 1), n - SHOWN));
        nav.tab(0, true);
        assert_eq!(nav.first, 0);
    }

    #[test]
    fn every_text_fits_and_has_its_letters() {
        let fits = |text: &str, columns: u32| {
            assert!(text.len() as u32 <= columns, "{text}: {} > {columns}", text.len());
            assert!(text.bytes().all(has_glyph), "{text}: a letter without a picture");
        };
        for tab in &TABS {
            fits(tab.name, 12);
            tab.about.iter().for_each(|l| fits(l, COLUMNS));
            assert!(!tab.rows.is_empty(), "{}", tab.name);
            for row in tab.rows {
                fits(row.label, LABEL_COLUMNS);
                row.about.iter().for_each(|l| fits(l, COLUMNS));
                assert!(!row.about[0].is_empty(), "{}: no description", row.label);
                fits(row.tested, COLUMNS - 7);
            }
        }
        for text in [HEADER_TEXT, CLOSES, HINT, KEYS] {
            fits(text, COLUMNS);
        }
        // The tab strip fits the box.
        let strip: u32 = TABS.iter().map(|t| tab_width(t.name) + TAB_GAP).sum();
        assert!(LEFT + strip <= right(), "{strip}");
        // Name, then the value between its arrows, the star and LIVE.
        const { assert!(LABEL_COLUMNS + 2 + 2 + VALUE_COLUMNS + 1 + 2 + 2 + 4 <= COLUMNS) };
        // About 810 pixels wide and 530 high at 1080 lines (2 pixels a dot).
        let (w, h) = box_size();
        assert!((780..=840).contains(&(w * 2)) && h * 2 <= 560, "{w}x{h}");
        for c in [LEFT_ARROW, RIGHT_ARROW, b'\''] {
            assert!(has_glyph(c));
        }
        assert_ne!(glyph(LEFT_ARROW), glyph(RIGHT_ARROW));
    }

    fn view() -> View {
        let rows = (0..SHOWN)
            .map(|i| RowView {
                label: format!("ROW {i}"),
                value: Some("ON".into()),
                picked: i == 2,
                changed: i == 3,
                live: i == 4,
                fixed: i == 5,
                ..Default::default()
            })
            .collect();
        View {
            tab: 1,
            strip: false,
            rows,
            first: 0,
            total: 20,
            selected: Selected {
                heading: "SELECTED SETTING".into(),
                title: "DLSS".into(),
                about: ["A".into(), String::new(), String::new()],
                recommended: Some("QUALITY".into()),
                applies: Some(false),
                tested: Some("YES".into()),
                enter: false,
                switch: "VICTORY_MENU_DLSS=quality".into(),
            },
            note: String::new(),
        }
    }

    /// The colours found in the dots of a band of rows.
    fn colours_in(d: &Dots, top: u32, height: u32) -> Vec<u8> {
        let mut found: Vec<u8> = (top..top + height).flat_map(|y| (0..d.w).map(move |x| (x, y))).map(|(x, y)| d.at(x, y)).collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    #[test]
    fn the_box_is_drawn_in_174s_colours_laid_out_like_the_launcher() {
        let v = view();
        let d = picture(&v);
        let (w, h) = box_size();
        assert_eq!((d.w, d.h), (w, h));
        assert_eq!([d.at(0, 0), d.at(w - 1, h - 1), d.at(0, h / 2)], [EDGE; 3]);
        assert_eq!(d.at(w / 2, 2), BOX);
        // The header's V, top left dot, in pink.
        assert_eq!(d.at(LEFT, HEADER_Y), HEADER);
        // The tab picked has the pink line under it; another tab none.
        let first = tab_width(TABS[0].name) + TAB_GAP;
        assert_eq!(d.at(LEFT + first + 1, TABS_Y + TAB_HEIGHT - 1), EDGE);
        assert_eq!(d.at(LEFT + 1, TABS_Y + TAB_HEIGHT - 1), BOX);
        // The picked row: its bar, its ground, gold in its value and pink arrows.
        let top = ROWS_Y + 2 * ROW_HEIGHT;
        assert_eq!(d.at(1, top + 5), EDGE);
        assert_eq!(d.at(w / 2, top), PICKED);
        let picked = colours_in(&d, top, ROW_HEIGHT);
        assert!(picked.contains(&GOLD) && picked.contains(&TEXT) && picked.contains(&EDGE), "{picked:?}");
        // Rows not picked: no gold; a changed one has coral, a live one green, a fixed one no arrows.
        assert!(!colours_in(&d, ROWS_Y, ROW_HEIGHT).contains(&GOLD));
        assert!(colours_in(&d, ROWS_Y + 3 * ROW_HEIGHT, ROW_HEIGHT).contains(&CORAL));
        assert!(colours_in(&d, ROWS_Y + 4 * ROW_HEIGHT, ROW_HEIGHT).contains(&GREEN));
        assert!(colours_in(&d, ROWS_Y, ROW_HEIGHT).contains(&RULE), "arrows of a row not picked");
        let fixed = colours_in(&d, ROWS_Y + 5 * ROW_HEIGHT, ROW_HEIGHT);
        assert!(!fixed.contains(&RULE) && fixed.contains(&DIM), "{fixed:?}");
        // The selected setting: orange heading, green recommended, gold NEXT START.
        let info = colours_in(&d, INFO_Y, INFO_LINES * CELL.1);
        assert!([ORANGE, GREEN, GOLD, DIM, TEXT].iter().all(|c| info.contains(c)), "{info:?}");
        // The scroll bar (20 rows, 12 shown).
        assert_eq!(d.at(w - 1 - 2 - SCROLL, ROWS_Y), EDGE);
        assert_eq!(d.at(w - 1 - 2 - SCROLL, ROWS_Y + SHOWN as u32 * ROW_HEIGHT - 1), RULE);
        // On the strip, the tab picked is gold on the picked row's ground.
        let strip = View { strip: true, ..view() };
        let d = picture(&strip);
        assert_eq!(d.at(LEFT + first + 1, TABS_Y), PICKED);
        assert!(colours_in(&d, TABS_Y, TAB_HEIGHT).contains(&GOLD));
        // A note is gold where the hint is dim.
        let noted = View { note: "SAVED".into(), ..view() };
        assert!(colours_in(&picture(&noted), FOOT_Y, CELL.1).contains(&GOLD));
        assert!(!colours_in(&picture(&view()), FOOT_Y, CELL.1).contains(&GOLD));
    }

    #[test]
    fn the_same_view_paints_the_same_dots() {
        assert_eq!(picture(&view()), picture(&view()));
        let mut other = view();
        other.rows[2].value = Some("OFF".into());
        assert_ne!(picture(&view()), picture(&other));
    }

    #[test]
    fn pixels_in_every_layout() {
        assert_eq!(pixel(Layout::Rgba8, [1, 2, 3]), [1, 2, 3, 0xFF]);
        assert_eq!(pixel(Layout::Bgra8, [1, 2, 3]), [3, 2, 1, 0xFF]);
        assert_eq!(pixel(Layout::Rgb10a2, [0, 0, 0]), [0, 0, 0, 0xC0]);
        assert_eq!(pixel(Layout::Rgb10a2, [255; 3]), [0xFF; 4]);
        assert_eq!(pixel(Layout::Rgba16f, [255; 3]), [0, 0x3C, 0, 0x3C, 0, 0x3C, 0, 0x3C]);
        assert_eq!(pixel(Layout::Rgba16f, [0; 3]), [0, 0, 0, 0, 0, 0, 0, 0x3C]);
        assert_eq!(half(0.5), 0x3800);
        assert!(half(linear(0x12)) > 0 && half(linear(0x12)) < 0x2400);
        assert_eq!(pixels(Layout::Bgra8).len(), PALETTE.len());
    }

    #[test]
    fn dots_are_scaled_into_rows_of_the_pitch() {
        let d = picture(&view());
        let pixels = pixels(Layout::Rgba8);
        for scale in [1, 2] {
            let pitch = (d.w * scale * 4).next_multiple_of(256) as usize;
            let out = d.scaled(scale, &pixels, pitch);
            assert_eq!(out.len(), pitch * (d.h * scale) as usize);
            let at = |x: u32, y: u32| &out[y as usize * pitch + x as usize * 4..][..4];
            assert_eq!(at(0, 0), pixels[EDGE as usize]);
            assert_eq!(at(scale * d.w - 1, scale * d.h - 1), pixels[EDGE as usize]);
            assert_eq!(at(scale * 2, scale * 2), pixels[BOX as usize]);
        }
    }
}
