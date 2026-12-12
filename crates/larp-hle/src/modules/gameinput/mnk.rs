//! Mouse and keyboard as one gamepad (`LARP_MNK=1`; off unless set).
//!
//! Ported from Darner (GPL-3.0, TrustNo1, git.gtahub.st/trustno1/Darner,
//! release v2026.12.04.01: `crates/darner-hle/src/modules/gameinput.rs` and
//! `mnk.rs`, `crates/darner-core/src/pad.rs`), so a player gets the same keys
//! and the same mouse as there:
//!
//! - the mouse turns the title's camera 1:1 (`crate::mousehook`): Windows raw
//!   input, no pointer speed or acceleration, `LARP_MOUSE_SENS` radians per
//!   count (default 0.0015) times the title's own zoom scale, `[` and `]` a
//!   step of 15% down and up while playing (logged, not saved),
//!   `LARP_MOUSE_INVERT_Y=1` turns up and down around;
//! - the mouse is captured (hidden, kept in the window) while the world is
//!   played, and let go on pause menus, the map, the F10 menu, the title's
//!   own menus, when the window loses focus, and with F6 (F6 again, or a
//!   click in the window, takes it back);
//! - the mouse buttons by seat: on foot, as a passenger and flying, left =
//!   RT (fire), right = LT (aim); driving, left = RB, right = LB; middle = R3
//!   everywhere;
//! - the keys: Darner's stand-in table (WASD move, I/J/K/L look, Z/C
//!   triggers, Space, R, Shift and Ctrl, the letters by where they are on
//!   the keyboard) plus `bindings.ini` (`LARP_MNK_BINDINGS`, Darner's file
//!   format; unset: `bindings.ini` in the package's folder or `bin\`, else
//!   Darner's own default): a key the file binds drives
//!   only what the file says. `LARP_BINDINGS_ONLY=1`: the file's keys alone.
//!   In the driver's seat W and S are throttle and brake (RT, LT);
//! - the weapon wheel: while it is open the mouse moves a point inside the
//!   right stick's circle, as in GTA V on PC: the point stays where the mouse
//!   left it (no drift back to the middle), the stick points at it once it is
//!   past a deadzone, and it goes back to the middle when the wheel closes
//!   (`MouseRadialSensitivity`, `LARP_WHEEL_SENS`, default 0.004 a count).
//!
//! As in the PC GTA games, `bindings.ini` also holds the mouse's settings
//! (all optional; [`MouseSettings`]): `MouseSensitivity` (radians per count),
//! `MouseAimScale`, `MouseVehicleScale` and `MouseAircraftScale` (times the
//! sensitivity while aiming on foot or as a passenger, in a car's driver or
//! passenger seat, piloting an aircraft), `MouseInvertX`, `MouseInvertY`,
//! `MouseWheelInvert`, `MouseWheelPulseMs` and `MouseRawThread`. No
//! acceleration and no smoothing: the counts Windows' raw input reports turn
//! the camera as they are. The wheel (`WheelUp`, `WheelDown`) and the side
//! buttons (`Mouse4`, `Mouse5`) can be bound to buttons; `Drive.<button> = keys`
//! binds keys for the driver's seat only (`Drive.RB = Space`: Space is RB
//! while driving, and only that). While a radial wheel is open, `Radio.<button>
//! = keys` binds keys for the radio's (held open with D-pad left) and
//! `Wheel.<button> = keys` for the weapon and item wheel's (held with LB); with
//! no such line, the defaults: on the radio E and the wheel down are RB (next
//! station), Q and the wheel up LB (previous); on the item wheel E is A (use
//! the item: a mask), the wheel down RB and up LB.
//!
//! The raw mouse is read on a thread of its own (`MouseRawThread = on`, the
//! default), not by the title's window messages: the title takes those when it
//! gets to them, once a frame, so the motion of a frame could reach the camera a
//! frame late, or two frames' motion at once.
//!
//! The world map's cursor, clicks, drag and wheel are `crate::mapmouse`'s (upstream larp's port
//! of Darner's), routed by `lifecycle`; their pad buttons join here ([`with_map_clicks`]).
//!
//! Left out from Darner: mouse hover
//! and clicks in the title's menus, the vehicle camera auto-center bypass and
//! the F1 settings rows. The keyboard keeps pressing the pad when a host pad
//! is in use as well.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

use larp_core::pad::{PadControl, letter_in_layout};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, UP, VIEW, X, Y,
};
use crate::mousehook::{self, VehicleSeat};

const DEFAULT_MOUSE_SENS: f32 = 0.0015;
const MIN_MOUSE_SENS: f32 = 0.00005;
const MAX_MOUSE_SENS: f32 = 0.05;
/// The radial wheel's stick per mouse count: 250 counts from the middle to the
/// edge (Darner's 0.008, 125 counts, let a hand's tremor turn the stick by a sector).
const DEFAULT_WHEEL_SENS: f32 = 0.004;
const MIN_WHEEL_SENS: f32 = 0.0005;
const MAX_WHEEL_SENS: f32 = 0.1;
const WHEEL_DEADZONE: f32 = 0.28;
/// How long the wheel still counts as open after the title's HUD check last saw
/// it: the check can miss it for a poll or two, which put the stick back in the
/// middle and let the camera take the mouse in between.
const WHEEL_GRACE_US: u64 = 150_000;
/// The key that lets the mouse go and takes it back (F7 to F10 are the layer's own).
pub(crate) const VK_TOGGLE: u32 = 0x75; // F6
pub(crate) const VK_SENS_DOWN: u32 = 0xDB; // [
pub(crate) const VK_SENS_UP: u32 = 0xDD; // ]

fn var_is(name: &str, value: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v == value)
}

fn var_f32(name: &str) -> Option<f32> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
}

/// Mouse and keyboard is on: `LARP_MNK=1` at the start, then the F10 menu's switch
/// ([`set_enabled`]).
static ON: LazyLock<std::sync::atomic::AtomicBool> =
    LazyLock::new(|| std::sync::atomic::AtomicBool::new(var_is("LARP_MNK", "1")));
/// The mouse may turn the camera while mouse and keyboard is on (`LARP_NATIVE_MOUSE=0` never).
static NATIVE_MOUSE_ALLOWED: LazyLock<bool> = LazyLock::new(|| !var_is("LARP_NATIVE_MOUSE", "0"));
static BINDINGS_ONLY: LazyLock<bool> = LazyLock::new(|| var_is("LARP_BINDINGS_ONLY", "1"));
/// The mouse's settings: `bindings.ini`'s, `LARP_MOUSE_SENS` and `LARP_MOUSE_INVERT_Y` over them.
static MOUSE: LazyLock<MouseSettings> = LazyLock::new(|| {
    let mut s = BINDINGS.mouse;
    if let Some(sens) = var_f32("LARP_MOUSE_SENS") {
        s.sensitivity = Some(sens);
    }
    if let Some(v) = std::env::var_os("LARP_MOUSE_INVERT_Y") {
        s.invert_y = v == "1";
    }
    tracing::info!(?s, "mouse and keyboard: mouse settings");
    s
});
static MOUSE_SENS_BITS: LazyLock<AtomicU32> = LazyLock::new(|| {
    let sens = MOUSE
        .sensitivity
        .unwrap_or(DEFAULT_MOUSE_SENS)
        .clamp(MIN_MOUSE_SENS, MAX_MOUSE_SENS);
    AtomicU32::new(sens.to_bits())
});
/// The sensitivity's factor for what the player does now (on foot, aiming, in a
/// vehicle), set by each input poll ([`pad`]).
static LOOK_SCALE_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0
static WHEEL_SENS: LazyLock<f32> = LazyLock::new(|| {
    var_f32("LARP_WHEEL_SENS")
        .or(MOUSE.radial_sensitivity)
        .unwrap_or(DEFAULT_WHEEL_SENS)
        .clamp(MIN_WHEEL_SENS, MAX_WHEEL_SENS)
});

/// Mouse and keyboard is on (`LARP_MNK=1`, or the F10 menu's switch).
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The F10 menu's switch: mouse and keyboard on or off while the title runs. Off lets the
/// mouse go at once; the camera hook and the raw mouse input stay in place and only act
/// while it is on.
pub fn set_enabled(on: bool) {
    if ON.swap(on, Ordering::SeqCst) == on {
        return;
    }
    if !on {
        on_focus_lost();
    }
    tracing::info!(on, "mouse and keyboard: switched in the menu");
}

/// The mouse turns the camera (on with mouse and keyboard; `LARP_NATIVE_MOUSE=0` off).
pub fn native_mouse_enabled() -> bool {
    enabled() && *NATIVE_MOUSE_ALLOWED
}

/// Whether the camera hook and the raw mouse input are put in place at the start, so the
/// menu's switch can turn mouse and keyboard on later (`LARP_NATIVE_MOUSE=0`: not).
pub(crate) fn native_mouse_allowed() -> bool {
    *NATIVE_MOUSE_ALLOWED
}

pub fn mouse_sensitivity() -> f32 {
    f32::from_bits(MOUSE_SENS_BITS.load(Ordering::Relaxed))
}

pub fn mouse_invert_y() -> bool {
    MOUSE.invert_y
}

pub fn mouse_invert_x() -> bool {
    MOUSE.invert_x
}

/// The sensitivity's factor for now: `MouseAimScale`, `MouseVehicleScale`,
/// `MouseAircraftScale` or 1 on foot.
pub fn mouse_look_scale() -> f32 {
    f32::from_bits(LOOK_SCALE_BITS.load(Ordering::Relaxed))
}

/// Sensitivity times `factor` (`[`, `]`), within its bounds; logged.
pub fn adjust_mouse_sensitivity(factor: f32) -> f32 {
    let next = (mouse_sensitivity() * factor).clamp(MIN_MOUSE_SENS, MAX_MOUSE_SENS);
    MOUSE_SENS_BITS.store(next.to_bits(), Ordering::Relaxed);
    tracing::info!(
        sensitivity = format_args!("{next:.5}"),
        "mouse and keyboard: mouse sensitivity now (to keep it: MouseSensitivity in bindings.ini)"
    );
    next
}

// ---------------------------------------------------------------------------
// The mouse's settings (`bindings.ini`).
// ---------------------------------------------------------------------------

/// The mouse's settings from `bindings.ini` (each line optional).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MouseSettings {
    /// `MouseSensitivity`: radians the camera turns per mouse count, times the
    /// title's own zoom scale (unset: 0.0015).
    pub sensitivity: Option<f32>,
    /// `MouseAimScale`: times the sensitivity while aiming (LT) on foot or as a passenger.
    pub aim_scale: f32,
    /// `MouseVehicleScale`: times the sensitivity in a car's driver or passenger seat.
    pub vehicle_scale: f32,
    /// `MouseAircraftScale`: times the sensitivity piloting a helicopter or plane.
    pub aircraft_scale: f32,
    /// `MouseInvertX`: the mouse right turns the camera left.
    pub invert_x: bool,
    /// `MouseInvertY`: the mouse up turns the camera down.
    pub invert_y: bool,
    /// `MouseWheelInvert`: wheel up is `WheelDown` and down `WheelUp`.
    pub wheel_invert: bool,
    /// `MouseWheelPulseMs`: how long a wheel notch holds its button, and the
    /// pause before the next one (at 30 fps a frame lasts 33 ms).
    pub wheel_pulse_ms: u32,
    /// `MouseRawThread`: read the raw mouse on a thread of its own.
    pub raw_thread: bool,
    /// `MouseDriveFireTapMs`: driving, the left button (RB, drive-by fire) held
    /// presses RB in taps this long with as long a pause between, so the title
    /// never sees RB held (held, it opens a wheel); 0 holds RB as long as the
    /// button (10 to 200, or 0).
    pub drive_fire_tap_ms: u32,
    /// `MouseRadialSensitivity`: the weapon wheel's stick per mouse count
    /// (unset: 0.004, the edge 250 counts from the middle).
    pub radial_sensitivity: Option<f32>,
    /// `TapButtons = X, ...`: pad buttons the keys press as a tap only, at
    /// most `TapMs` however long the key is held, on foot with nothing open
    /// over the world. GTA VI opens the weapon wheel when X is held, so a held melee
    /// key (`X = R`) opened the wheel instead of fighting. None by default.
    pub tap_buttons: u32,
    /// `TapMs`: how long a `TapButtons` press lasts (30 to 500; 100, three
    /// frames at 30 fps).
    pub tap_ms: u32,
    /// `LongMs`: how long a `Long.` key holds its button (200 to 2000; 700, past
    /// the title's hold on View).
    pub long_ms: u32,
    /// `AircraftKeys`: piloting, GTA V PC's keys ([`aircraft_pad`]): W and S
    /// throttle (RT, LT), A and D yaw (LB, RB), numpad 8 / 5 pitch and 4 / 6
    /// roll (the left stick), and the mouse buttons off the triggers. On by
    /// default; off, the pilot's seat is as on foot.
    pub aircraft_keys: bool,
    /// `MouseDriveRightButton`: driving, the right button presses LB (GTA V's
    /// drive-by aim). GTA VI opens the weapon wheel while LB is held in a car,
    /// so it is off by default.
    pub drive_right_button: bool,
}

impl Default for MouseSettings {
    fn default() -> Self {
        MouseSettings {
            sensitivity: None,
            aim_scale: 1.0,
            vehicle_scale: 1.0,
            aircraft_scale: 1.0,
            invert_x: false,
            invert_y: false,
            wheel_invert: false,
            wheel_pulse_ms: 50,
            raw_thread: true,
            drive_fire_tap_ms: 80,
            radial_sensitivity: None,
            tap_buttons: 0,
            tap_ms: 100,
            long_ms: 700,
            aircraft_keys: true,
            drive_right_button: false,
        }
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn parse_scale(v: &str) -> Option<f32> {
    v.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && (0.05..=10.0).contains(v))
}

impl MouseSettings {
    /// Takes `name = value` when `name` is one of the settings: `None` for
    /// another name, `Some(false)` for a value it does not take.
    fn set(&mut self, name: &str, value: &str) -> Option<bool> {
        let n = name.to_ascii_lowercase();
        let ok = match n.as_str() {
            "mousesensitivity" => value
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && (MIN_MOUSE_SENS..=MAX_MOUSE_SENS).contains(v))
                .map(|v| self.sensitivity = Some(v))
                .is_some(),
            "mouseaimscale" => parse_scale(value).map(|v| self.aim_scale = v).is_some(),
            "mousevehiclescale" => parse_scale(value).map(|v| self.vehicle_scale = v).is_some(),
            "mouseaircraftscale" => parse_scale(value)
                .map(|v| self.aircraft_scale = v)
                .is_some(),
            "mouseinvertx" => parse_bool(value).map(|v| self.invert_x = v).is_some(),
            "mouseinverty" => parse_bool(value).map(|v| self.invert_y = v).is_some(),
            "mousewheelinvert" => parse_bool(value).map(|v| self.wheel_invert = v).is_some(),
            "mousewheelpulsems" => value
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|v| (10..=500).contains(v))
                .map(|v| self.wheel_pulse_ms = v)
                .is_some(),
            "mouserawthread" => parse_bool(value).map(|v| self.raw_thread = v).is_some(),
            "mousedrivefiretapms" => value
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|v| *v == 0 || (10..=200).contains(v))
                .map(|v| self.drive_fire_tap_ms = v)
                .is_some(),
            "mouseradialsensitivity" => value
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && (MIN_WHEEL_SENS..=MAX_WHEEL_SENS).contains(v))
                .map(|v| self.radial_sensitivity = Some(v))
                .is_some(),
            "tapbuttons" => value
                .split(',')
                .map(|name| {
                    let name = name.split(['#', ';']).next().unwrap_or("").trim();
                    BUTTON_NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, bit)| bit)
                })
                .try_fold(0, |all, bit| bit.map(|b| all | b))
                .map(|bits| self.tap_buttons = bits)
                .is_some(),
            "mousedriverightbutton" => parse_bool(value).map(|v| self.drive_right_button = v).is_some(),
            "aircraftkeys" => parse_bool(value).map(|v| self.aircraft_keys = v).is_some(),
            "longms" => value
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|v| (200..=2000).contains(v))
                .map(|v| self.long_ms = v)
                .is_some(),
            "tapms" => value
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|v| (30..=500).contains(v))
                .map(|v| self.tap_ms = v)
                .is_some(),
            _ => return None,
        };
        Some(ok)
    }

    /// The sensitivity's factor in `seat`, aiming or not.
    fn look_scale(&self, seat: VehicleSeat, aiming: bool) -> f32 {
        match seat {
            // Driving, LT is the brake: never aiming.
            VehicleSeat::Driver => self.vehicle_scale,
            VehicleSeat::AircraftPilot => self.aircraft_scale,
            VehicleSeat::Passenger if aiming => self.aim_scale,
            VehicleSeat::Passenger => self.vehicle_scale,
            VehicleSeat::None if aiming => self.aim_scale,
            VehicleSeat::None => 1.0,
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_us() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_micros() as u64
}

// ---------------------------------------------------------------------------
// Keys: Darner's stand-in table and `bindings.ini`.
// ---------------------------------------------------------------------------

const VK_ESCAPE: u8 = 0x1B;
const VK_TAB: u8 = 0x09;
const VK_RETURN: u8 = 0x0D;
const VK_BACK: u8 = 0x08;
const VK_UP: u8 = 0x26;
const VK_DOWN: u8 = 0x28;
const VK_LEFT: u8 = 0x25;
const VK_RIGHT: u8 = 0x27;

/// The stand-in pad's keys (Darner's table): key, button. The letters are
/// read by where they are on the keyboard ([`pad_key`]).
const FALLBACK_BUTTONS: [(u8, u32); 20] = [
    (VK_ESCAPE, MENU),
    (VK_TAB, VIEW),
    (VK_RETURN, A),
    (VK_BACK, B),
    (b'X', X),
    (b'Y', Y),
    (VK_UP, UP),
    (VK_DOWN, DOWN),
    (VK_LEFT, LEFT),
    (VK_RIGHT, RIGHT),
    (b'Q', LEFT_SHOULDER),
    (b'E', RIGHT_SHOULDER),
    (b'F', LEFT_STICK),
    (b'H', RIGHT_STICK),
    (0x20, A),           // Space
    (b'R', B),           // reload / back
    (0xA0, LEFT_STICK),  // LShift
    (0xA1, LEFT_STICK),  // RShift
    (0xA2, RIGHT_STICK), // LCtrl
    (0xA3, RIGHT_STICK), // RCtrl
];
const KEY_LT: u8 = b'Z';
const KEY_RT: u8 = b'C';
const KEY_MOVE_UP: u8 = b'W';
const KEY_MOVE_DOWN: u8 = b'S';
const KEY_MOVE_LEFT: u8 = b'A';
const KEY_MOVE_RIGHT: u8 = b'D';
const KEY_LOOK_UP: u8 = b'I';
const KEY_LOOK_DOWN: u8 = b'K';
const KEY_LOOK_LEFT: u8 = b'J';
const KEY_LOOK_RIGHT: u8 = b'L';

/// Where the table's letters are (scan code, set 1) and the letter a US
/// layout prints there: the same keys under the fingers on every layout.
const LETTER_POSITIONS: [(u32, u8); 17] = [
    (0x10, b'Q'),
    (0x11, b'W'),
    (0x12, b'E'),
    (0x13, b'R'),
    (0x15, b'Y'),
    (0x17, b'I'),
    (0x1E, b'A'),
    (0x1F, b'S'),
    (0x20, b'D'),
    (0x21, b'F'),
    (0x23, b'H'),
    (0x24, b'J'),
    (0x25, b'K'),
    (0x26, b'L'),
    (0x2C, b'Z'),
    (0x2D, b'X'),
    (0x2E, b'C'),
];

/// Which of the table's keys `key` is: a letter by its place, other keys by
/// their virtual key; 0 for a letter in none of the table's places.
fn pad_key(key: &KeyState) -> u8 {
    match LETTER_POSITIONS
        .iter()
        .find(|(scan, _)| *scan == key.scan_code)
    {
        Some(&(_, letter)) => letter,
        None if key.virtual_key.is_ascii_uppercase() => 0,
        None => key.virtual_key,
    }
}

/// Whether a held key is the one a binding names: the same key, or the left
/// or right one of a binding to plain Shift, Ctrl or Alt.
fn same_key(bound: u8, held: u8) -> bool {
    bound == held
        || matches!(
            (bound, held),
            (0x10, 0xA0 | 0xA1) | (0x11, 0xA2 | 0xA3) | (0x12, 0xA4 | 0xA5)
        )
}

/// Whether `key` is the key a `bindings.ini` binding `bound` names. A key at one of the
/// table's letter places is read by its place only ([`pad_key`]): on AZERTY the key printed Q
/// sits at the US A place and is A, not also the Q a binding like `RB = Q` names (issue 741:
/// moving left took cover too). Other keys (M, V, G, ...) by the layout's virtual key, and
/// Shift, Ctrl and Alt either side ([`same_key`]).
fn binding_held(bound: u8, key: &KeyState) -> bool {
    if LETTER_POSITIONS.iter().any(|(scan, _)| *scan == key.scan_code) {
        pad_key(key) == bound
    } else {
        same_key(bound, key.virtual_key)
    }
}

const BUTTON_NAMES: &[(&str, u32)] = &[
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("LB", LEFT_SHOULDER),
    ("RB", RIGHT_SHOULDER),
    ("LS", LEFT_STICK),
    ("RS", RIGHT_STICK),
    ("Menu", MENU),
    ("View", VIEW),
    ("DpadUp", UP),
    ("DpadDown", DOWN),
    ("DpadLeft", LEFT),
    ("DpadRight", RIGHT),
];
/// The triggers, the left stick's four ways, the right stick's.
const AXES: [&str; 10] = [
    "LT",
    "RT",
    "MoveLeft",
    "MoveRight",
    "MoveDown",
    "MoveUp",
    "LookLeft",
    "LookRight",
    "LookDown",
    "LookUp",
];

/// The defaults, for when there is no `bindings.ini` (`LARP_MNK_BINDINGS` names none):
/// Darner's own, with two more keys from GTA V on PC where the pad button does the
/// same in every GTA: P pauses (Menu), C looks behind (RS; it no longer presses RT
/// through the stand-in table, the left mouse button fires). See
/// `docs/controls-and-input.md` for the comparison with GTA V and IV.
const DEFAULT_BINDINGS: &str = "\
Sensitivity = 0.135
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
RT = Mouse1
LT = Mouse2
A = Shift, Enter
B = R, Backspace
X = Space
Y = F
LB = Tab
RB = Q
LS = Ctrl
RS = Mouse3, C
Menu = Esc, P
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = Right
";

/// The keys the mouse's side buttons and wheel stand for in bindings (`Mouse4`,
/// `Mouse5`, `WheelUp`, `WheelDown`): the side buttons' virtual keys, the wheel's
/// two unassigned ones.
const VK_MOUSE4: u8 = 0x05;
const VK_MOUSE5: u8 = 0x06;
const VK_WHEEL_UP: u8 = 0x0E;
const VK_WHEEL_DOWN: u8 = 0x0F;

#[derive(Default)]
struct Bindings {
    buttons: Vec<(u8, u32)>,
    axes: [Vec<u8>; 10],
    /// `Drive.<button> = keys`: in the driver's seat these keys press their button only.
    drive_buttons: Vec<(u8, u32)>,
    /// `Wheel.<button> = keys`: while the weapon and item wheel is open these keys
    /// press their button only (none in the file: [`DEFAULT_WHEEL_BUTTONS`]).
    wheel_buttons: Option<Vec<(u8, u32)>>,
    /// `Radio.<button> = keys`: the same while the radio's wheel is open (none in
    /// the file: [`DEFAULT_RADIO_BUTTONS`]).
    radio_buttons: Option<Vec<(u8, u32)>>,
    /// `Phone.<button> = keys`: the same while the phone is open (none in the
    /// file: [`DEFAULT_PHONE_BUTTONS`]).
    phone_buttons: Option<Vec<(u8, u32)>>,
    /// `Pause.<button> = keys`: the same while the title's pause menu (or another
    /// menu that pauses it) is open: `Pause.LB = Q`, `Pause.RB = E` switch its tabs
    /// while Q stays cover and E interact in the world. None by default.
    pause_buttons: Vec<(u8, u32)>,
    /// `Long.<button> = keys`: a press of these keys holds their button for `LongMs`
    /// however briefly the key is pressed: GTA VI changes the camera on View held
    /// (View tapped opens the map), so `Long.View = V` is GTA V PC's camera key.
    long_buttons: Vec<(u8, u32)>,
    /// `MouseStick = keys`: while one is held the mouse is the right stick (as when
    /// the camera holds still), for the title's stick minigames (lock picking, the
    /// arcs it draws around R) while its camera still takes the mouse.
    mouse_stick: Vec<u8>,
    mouse: MouseSettings,
}

/// While the radio's wheel is open (D-pad left held), with no `Radio.` line in
/// the file: GTA VI steps through the stations with LB and RB; E and the wheel
/// down next (RB), Q and the wheel up previous (LB).
const DEFAULT_RADIO_BUTTONS: [(u8, u32); 4] = [
    (b'E', RIGHT_SHOULDER),
    (VK_WHEEL_DOWN, RIGHT_SHOULDER),
    (b'Q', LEFT_SHOULDER),
    (VK_WHEEL_UP, LEFT_SHOULDER),
];

/// While the phone is open, with no `Phone.` line in the file: the mouse wheel
/// moves through it as the D-pad does (GTA V on PC scrolls its phone so).
const DEFAULT_PHONE_BUTTONS: [(u8, u32); 2] = [(VK_WHEEL_UP, UP), (VK_WHEEL_DOWN, DOWN)];

/// While the weapon and item wheel is open, with no `Wheel.` line in the file:
/// E uses the item pointed at (A: a mask, ...), the wheel steps with the bumpers.
const DEFAULT_WHEEL_BUTTONS: [(u8, u32); 3] = [
    (b'E', A),
    (VK_WHEEL_DOWN, RIGHT_SHOULDER),
    (VK_WHEEL_UP, LEFT_SHOULDER),
];

fn key(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        return u8::from_str_radix(hex, 16)
            .ok()
            .filter(|v| *v > 0 && *v < 255);
    }
    Some(match name.as_str() {
        // Mouse1 to Mouse3 are the seat's (see the module) and accepted so
        // Darner's file loads as it is; Mouse4, Mouse5 and the wheel press what
        // they are bound to.
        "MOUSE1" => 1,
        "MOUSE2" => 2,
        "MOUSE3" => 4,
        "MOUSE4" => 5,
        "MOUSE5" => 6,
        "WHEELUP" => 0x0E,
        "WHEELDOWN" => 0x0F,
        "BACKSPACE" => 8,
        "TAB" => 9,
        "ENTER" => 13,
        "SHIFT" => 16,
        "CTRL" => 17,
        "ALT" => 18,
        "ESC" => 27,
        "SPACE" => 32,
        "LEFT" => 37,
        "UP" => 38,
        "RIGHT" => 39,
        "DOWN" => 40,
        "CAPSLOCK" | "CAPS" => 0x14,
        "COMMA" => 0xBC,
        "PERIOD" => 0xBE,
        _ => return None,
    })
}

fn parse(file: &str) -> Result<Bindings, String> {
    let mut b = Bindings::default();
    let mut pause: Option<Vec<(u8, u32)>> = None;
    // A byte-order mark (Notepad, PowerShell 5's `Set-Content -Encoding utf8`) is no binding.
    let file = file.strip_prefix('\u{feff}').unwrap_or(file);
    for (i, line) in file.lines().enumerate() {
        let line = line.split(['#', ';']).next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let err = || format!("line {}: {}", i + 1, line);
        let (out, input) = line.split_once('=').ok_or_else(err)?;
        let out = out.trim();
        // The old stick mode's setting; the native mouse has its own.
        if out.eq_ignore_ascii_case("Sensitivity") {
            continue;
        }
        match b.mouse.set(out, input) {
            Some(true) => continue,
            Some(false) => return Err(err()),
            None => {}
        }
        let keys = input
            .split(',')
            .map(|k| key(k).ok_or_else(err))
            .collect::<Result<Vec<_>, _>>()?;
        if out.eq_ignore_ascii_case("MouseStick") {
            b.mouse_stick.extend(keys);
            continue;
        }
        let button = |name: &str| {
            BUTTON_NAMES
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, bit)| *bit)
        };
        if let Some(drive) = out
            .get(..6)
            .filter(|p| p.eq_ignore_ascii_case("Drive."))
            .map(|_| &out[6..])
        {
            let bit = button(drive.trim()).ok_or_else(err)?;
            b.drive_buttons.extend(keys.into_iter().map(|k| (k, bit)));
        } else if let Some(long) = out
            .get(..5)
            .filter(|p| p.eq_ignore_ascii_case("Long."))
            .map(|_| &out[5..])
        {
            let bit = button(long.trim()).ok_or_else(err)?;
            b.long_buttons.extend(keys.into_iter().map(|k| (k, bit)));
        } else if let Some((list, name)) = [
            ("Wheel.", &mut b.wheel_buttons),
            ("Radio.", &mut b.radio_buttons),
            ("Phone.", &mut b.phone_buttons),
            ("Pause.", &mut pause),
        ]
        .into_iter()
        .find_map(|(prefix, list)| {
            out.get(..prefix.len())
                .filter(|p| p.eq_ignore_ascii_case(prefix))
                .map(|_| (list, &out[prefix.len()..]))
        }) {
            let bit = button(name.trim()).ok_or_else(err)?;
            list.get_or_insert_with(Vec::new)
                .extend(keys.into_iter().map(|k| (k, bit)));
        } else if let Some(bit) = button(out) {
            b.buttons.extend(keys.into_iter().map(|k| (k, bit)));
        } else {
            let index = AXES
                .iter()
                .position(|s| s.eq_ignore_ascii_case(out))
                .ok_or_else(err)?;
            b.axes[index].extend(keys);
        }
    }
    b.pause_buttons = pause.unwrap_or_default();
    Ok(b)
}

static BINDINGS: LazyLock<Bindings> = LazyLock::new(|| {
    let (from, text) = match std::env::var_os("LARP_MNK_BINDINGS") {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => (path.to_string_lossy().into_owned(), text),
            Err(e) => {
                tracing::warn!(path = %path.to_string_lossy(), error = %e, "mouse and keyboard: bindings file not read, Darner's defaults used");
                ("the defaults".to_owned(), DEFAULT_BINDINGS.to_owned())
            }
        },
        // Unset: `bindings.ini` in the package's folder (beside `series-x.cmd`), then in
        // `bin\`, if there is one; else Darner's defaults.
        None => std::env::current_exe()
            .ok()
            .and_then(|exe| {
                let bin = exe.parent()?.to_path_buf();
                let root = bin.parent().map(std::path::Path::to_path_buf);
                root.into_iter().chain(Some(bin)).map(|dir| dir.join("bindings.ini")).find(|f| f.is_file())
            })
            .and_then(|file| std::fs::read_to_string(&file).ok().map(|text| (file.display().to_string(), text)))
            .unwrap_or_else(|| ("the defaults".to_owned(), DEFAULT_BINDINGS.to_owned())),
    };
    match parse(&text) {
        Ok(b) => {
            tracing::info!(
                from,
                buttons = b.buttons.len(),
                bindings_only = *BINDINGS_ONLY,
                "mouse and keyboard: key bindings"
            );
            b
        }
        Err(e) => {
            tracing::warn!(
                from,
                error = e,
                "mouse and keyboard: a binding is wrong, Darner's defaults used"
            );
            parse(DEFAULT_BINDINGS).unwrap_or_default()
        }
    }
});

/// The keys bound to each gamepad control, first choice first, for the keyboard
/// prompts (`larp_game::prompts::use_bound_keys`); `None` while mouse and keyboard
/// is off. The right stick is the mouse, so a look way without a key has none.
/// Ported from Darner (`mnk::prompt_keys`).
pub fn prompt_keys() -> Option<Vec<(PadControl, Vec<u8>)>> {
    enabled().then(|| bound_controls(&BINDINGS))
}

/// [`prompt_keys`] for one set of bindings.
fn bound_controls(b: &Bindings) -> Vec<(PadControl, Vec<u8>)> {
    const BUTTON_CONTROLS: [(u32, PadControl); 14] = [
        (A, PadControl::A),
        (B, PadControl::B),
        (X, PadControl::X),
        (Y, PadControl::Y),
        (LEFT_SHOULDER, PadControl::LeftShoulder),
        (RIGHT_SHOULDER, PadControl::RightShoulder),
        (LEFT_STICK, PadControl::LeftStick),
        (RIGHT_STICK, PadControl::RightStick),
        (MENU, PadControl::Menu),
        (VIEW, PadControl::View),
        (UP, PadControl::Up),
        (DOWN, PadControl::Down),
        (LEFT, PadControl::Left),
        (RIGHT, PadControl::Right),
    ];
    // In `AXES`' order.
    const AXIS_CONTROLS: [PadControl; 10] = [
        PadControl::LeftTrigger,
        PadControl::RightTrigger,
        PadControl::LeftStickLeft,
        PadControl::LeftStickRight,
        PadControl::LeftStickDown,
        PadControl::LeftStickUp,
        PadControl::RightStickLeft,
        PadControl::RightStickRight,
        PadControl::RightStickDown,
        PadControl::RightStickUp,
    ];
    let buttons = BUTTON_CONTROLS.iter().map(|&(bit, control)| {
        let keys = b
            .buttons
            .iter()
            .filter(|&&(_, on)| on == bit)
            .map(|&(key, _)| key);
        (control, keys.collect())
    });
    let axes = AXIS_CONTROLS
        .iter()
        .zip(&b.axes)
        .enumerate()
        .map(|(i, (&control, keys))| {
            // The right stick with no keys of its own is the mouse; with a
            // `MouseStick` key, its prompts show that key (held, the mouse
            // moves the stick: the title's stick minigames).
            if i >= 6 && keys.is_empty() { (i, control, b.mouse_stick.clone()) } else { (i, control, keys.clone()) }
        })
        .filter(|(i, _, keys)| *i < 6 || !keys.is_empty())
        .map(|(_, control, keys)| (control, keys));
    buttons.chain(axes).collect()
}

/// For the keyboard prompts: the letter the player's layout prints where the US
/// layout has each of A to Z (Z for W on AZERTY). From Darner.
pub fn printed_letters() -> [u8; 26] {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayout, MAPVK_VSC_TO_VK, MapVirtualKeyExW,
    };
    // SAFETY: plain queries of the calling thread's layout; no pointers.
    let layout = unsafe { GetKeyboardLayout(0) };
    std::array::from_fn(|i| {
        letter_in_layout(b'A' + i as u8, |scan| unsafe {
            MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK, layout)
        })
    })
}

/// The pad from `bindings.ini` alone (`LARP_BINDINGS_ONLY=1`). Driving, MoveUp
/// and MoveDown also press the right and left triggers.
fn bound_only_pad(keys: &[KeyState], b: &Bindings, driving: bool) -> PadState {
    let held = |vk: u8| {
        keys.iter()
            .any(|k| binding_held(vk, k))
    };
    let axis = |i: usize| -> f32 {
        if b.axes[i].iter().any(|&vk| held(vk)) {
            1.0
        } else {
            0.0
        }
    };
    let buttons = b
        .buttons
        .iter()
        .fold(0, |all, &(vk, bit)| if held(vk) { all | bit } else { all });
    let (lt, rt, left_x, up, down) = (axis(0), axis(1), axis(3) - axis(2), axis(5), axis(4));
    let (left_trigger, right_trigger, left_y) = if driving {
        (lt.max(down), rt.max(up), 0.0)
    } else {
        (lt, rt, up - down)
    };
    PadState {
        buttons,
        left_trigger,
        right_trigger,
        left_x,
        left_y,
        right_x: axis(7) - axis(6),
        right_y: axis(9) - axis(8),
    }
}

/// The keys' pad: the table, and the file's buttons, a key the file binds
/// driving only that. Driving: W and S are the triggers, Shift and Ctrl
/// pitch (the table's stick clicks on them are off).
fn stand_in_pad(keys: &[KeyState], seat: VehicleSeat, menu: Menu) -> PadState {
    pad_in(keys, &BINDINGS, seat, menu, *BINDINGS_ONLY)
}

/// What is open over the world, for the keys that apply only there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    None,
    /// A radial wheel (weapons and items, or the radio's menu).
    Wheel,
    /// The phone.
    Phone,
    /// The title's pause menu, or another menu that pauses it.
    Pause,
}

/// [`pad_in`] with a radial wheel open or nothing.
#[cfg(test)]
fn pad_for(
    keys: &[KeyState],
    b: &Bindings,
    seat: VehicleSeat,
    wheel_open: bool,
    bindings_only: bool,
) -> PadState {
    let menu = if wheel_open { Menu::Wheel } else { Menu::None };
    pad_in(keys, b, seat, menu, bindings_only)
}

/// [`stand_in_pad`] for one set of bindings: while a radial wheel is open a key
/// a `Radio.` binding names (the radio's wheel: a key of D-pad left held) or a
/// `Wheel.` one (the weapon and item wheel), or their defaults, presses that
/// button and nothing else; so does one a `Phone.` binding names (or
/// [`DEFAULT_PHONE_BUTTONS`]) while the phone is open; else in the driver's
/// seat one a `Drive.` binding names.
fn pad_in(
    keys: &[KeyState],
    b: &Bindings,
    seat: VehicleSeat,
    menu: Menu,
    bindings_only: bool,
) -> PadState {
    let driving = seat == VehicleSeat::Driver;
    let wheel: &[(u8, u32)] = match menu {
        Menu::Wheel if radio_held(keys, b, driving) => {
            b.radio_buttons.as_deref().unwrap_or(&DEFAULT_RADIO_BUTTONS)
        }
        Menu::Wheel => b.wheel_buttons.as_deref().unwrap_or(&DEFAULT_WHEEL_BUTTONS),
        Menu::Phone => b.phone_buttons.as_deref().unwrap_or(&DEFAULT_PHONE_BUTTONS),
        Menu::Pause => &b.pause_buttons,
        Menu::None => &[],
    };
    let drive: &[(u8, u32)] = if driving { &b.drive_buttons } else { &[] };
    let bits_of = |list: &[(u8, u32)], k: &KeyState| {
        list.iter()
            .filter(|&&(vk, _)| binding_held(vk, k))
            .fold(0, |all, &(_, bit)| all | bit)
    };
    let mut held = 0;
    let mut rest = Vec::with_capacity(keys.len());
    for k in keys {
        // The wheel's keys first, then the driver's seat's.
        let bits = match bits_of(wheel, k) {
            0 => bits_of(drive, k),
            bits => bits,
        };
        if bits == 0 {
            rest.push(*k);
        }
        held |= bits;
    }
    let mut pad = if bindings_only {
        bound_only_pad(&rest, b, driving)
    } else {
        table_pad(&rest, b, driving)
    };
    pad.buttons |= held;
    pad
}

/// Whether a key that presses D-pad left is held (the radio's wheel is held open
/// with it): the file's (and, driving, `Drive.`) bindings, else the Left arrow.
fn radio_held(keys: &[KeyState], b: &Bindings, driving: bool) -> bool {
    let drive: &[(u8, u32)] = if driving { &b.drive_buttons } else { &[] };
    let mut left = b
        .buttons
        .iter()
        .chain(drive)
        .filter(|&&(_, bit)| bit == LEFT)
        .map(|&(vk, _)| vk)
        .peekable();
    if left.peek().is_none() {
        return keys.iter().any(|k| k.virtual_key == VK_LEFT);
    }
    left.any(|vk| keys.iter().any(|k| binding_held(vk, k)))
}

/// The table's pad and the file's buttons (see [`stand_in_pad`]).
fn table_pad(keys: &[KeyState], b: &Bindings, driving: bool) -> PadState {
    let on_key = |vk: u8| -> f32 {
        if keys.iter().any(|k| pad_key(k) == vk) {
            1.0
        } else {
            0.0
        }
    };
    let rebound = |vk: u8| b.buttons.iter().any(|&(key, _)| same_key(key, vk));
    let on = |vk: u8| if rebound(vk) { 0.0 } else { on_key(vk) };
    let buttons = FALLBACK_BUTTONS
        .iter()
        .filter(|&&(vk, _)| {
            !(driving && matches!(vk, 0xA0..=0xA3)) && !rebound(vk) && on_key(vk) != 0.0
        })
        .fold(0, |all, (_, bit)| all | bit);
    let buttons = b.buttons.iter().fold(buttons, |all, &(vk, bit)| {
        if keys
            .iter()
            .any(|k| binding_held(vk, k))
        {
            all | bit
        } else {
            all
        }
    });
    let (left_trigger, right_trigger, left_y) = if driving {
        (
            on(KEY_LT).max(on(KEY_MOVE_DOWN)),
            on(KEY_RT).max(on(KEY_MOVE_UP)),
            on_key(0xA0) - on_key(0xA2),
        )
    } else {
        (on(KEY_LT), on(KEY_RT), on(KEY_MOVE_UP) - on(KEY_MOVE_DOWN))
    };
    PadState {
        buttons,
        left_trigger,
        right_trigger,
        left_x: on(KEY_MOVE_RIGHT) - on(KEY_MOVE_LEFT),
        left_y,
        right_x: on(KEY_LOOK_RIGHT) - on(KEY_LOOK_LEFT),
        right_y: on(KEY_LOOK_UP) - on(KEY_LOOK_DOWN),
    }
}

// ---------------------------------------------------------------------------
// The mouse.
// ---------------------------------------------------------------------------

static GAME_HWND: AtomicUsize = AtomicUsize::new(0);
static RAW_DX: AtomicI32 = AtomicI32::new(0);
static RAW_DY: AtomicI32 = AtomicI32::new(0);
static CAPTURED: AtomicBool = AtomicBool::new(false);
/// The player has not let the mouse go with F6.
static USER_WANTS: AtomicBool = AtomicBool::new(true);
/// The mouse buttons the window's messages have seen down (bit = virtual key 1, 2, 4).
static LATCHED: AtomicU32 = AtomicU32::new(0);
/// When each mouse button last went down (µs, by bit as in [`LATCHED`]): a click
/// shorter than [`MIN_CLICK_US`] is held that long, so the title sees it.
static CLICK_DOWN: Mutex<[u64; 5]> = Mutex::new([0; 5]);
/// The shortest press a mouse click gives the pad (two of the title's frames at 30 fps).
const MIN_CLICK_US: u64 = 60_000;
/// Buttons held when the mouse was taken: not given to the title until let go.
static SWALLOWED: AtomicU32 = AtomicU32::new(0);
/// The block and time of the last delta handed out, and the delta: both of
/// the title's look cameras may ask within one frame.
static BLEND_LATCH: Mutex<(usize, u64, i32, i32)> = Mutex::new((0, 0, 0, 0));
/// The weapon wheel's stick, from the mouse.
static WHEEL: Mutex<WheelStick> = Mutex::new(WheelStick::new());
/// The weapon wheel is open, as [`WheelStick`] holds it (for the camera hook).
static WHEEL_OPEN: AtomicBool = AtomicBool::new(false);
/// The side buttons held, from raw input (bit = virtual key 5, 6).
static RAW_XBUTTONS: AtomicU32 = AtomicU32::new(0);
/// The mouse wheel's motion not yet handed to the pad (120 a notch, up positive).
static WHEEL_UNITS: AtomicI32 = AtomicI32::new(0);
/// The wheel's notches turned into button presses.
static WHEEL_PULSE: Mutex<WheelPulse> = Mutex::new(WheelPulse::new());
/// The raw mouse is read on its own thread ([`start_raw_thread`]).
static RAW_THREAD: AtomicBool = AtomicBool::new(false);
/// Driving: when the left button went down (µs, +1 so 0 is "up").
static DRIVE_FIRE_SINCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

const VK_NUMPAD4: u8 = 0x64;
const VK_NUMPAD5: u8 = 0x65;
const VK_NUMPAD6: u8 = 0x66;
const VK_NUMPAD8: u8 = 0x68;

/// Piloting a plane or a helicopter with GTA V PC's keys, from the pad the
/// keys made as on foot (`k`) and the keys held: what moved the left stick
/// forward and back (W, S) is the throttle (RT) and its decrease (LT), left
/// and right (A, D) the yaw (LB, RB, GTA's rudder on the pad); the left
/// stick is the numpad's: 8 nose down (forward), 5 nose up, 4 and 6 roll
/// (num lock on). Bound triggers and bumpers (Tab, Q) still press theirs.
fn aircraft_pad(k: PadState, keys: &[KeyState]) -> PadState {
    let held = |vk: u8| if keys.iter().any(|key| key.virtual_key == vk) { 1.0 } else { 0.0 };
    let mut buttons = k.buttons;
    if k.left_x < 0.0 {
        buttons |= LEFT_SHOULDER;
    }
    if k.left_x > 0.0 {
        buttons |= RIGHT_SHOULDER;
    }
    PadState {
        buttons,
        left_trigger: k.left_trigger.max(if k.left_y < 0.0 { 1.0 } else { 0.0 }),
        right_trigger: k.right_trigger.max(if k.left_y > 0.0 { 1.0 } else { 0.0 }),
        left_x: held(VK_NUMPAD6) - held(VK_NUMPAD4),
        left_y: held(VK_NUMPAD8) - held(VK_NUMPAD5),
        ..k
    }
}

/// `Long.` presses: the bits whose keys were down last time, and until when (µs)
/// each bit is held.
static LONG_PRESS: Mutex<(u32, [u64; 32])> = Mutex::new((0, [0; 32]));

/// The bits of `long` presses held now: a key's press (its bits down now, up last
/// time) holds its bit until `hold_us` later, however soon the key comes up.
fn long_press(down: u32, state: &mut (u32, [u64; 32]), now: u64, hold_us: u64) -> u32 {
    let (last, until) = state;
    let pressed = down & !*last;
    *last = down;
    let mut out = 0;
    for (i, until) in until.iter_mut().enumerate() {
        let bit = 1u32 << i;
        if pressed & bit != 0 {
            *until = now + hold_us;
        }
        if now < *until {
            out |= bit;
        }
    }
    out
}

/// When each `TapButtons` button went down (µs, +1 so 0 is "up"), by bit.
static TAP_SINCE: Mutex<[u64; 32]> = Mutex::new([0; 32]);

/// `buttons` with each of `taps` held longer than `tap_us` let go (`since`:
/// when each went down, kept between calls; `now` +1 so it is never 0).
fn tap_only(buttons: u32, taps: u32, since: &mut [u64; 32], now: u64, tap_us: u64) -> u32 {
    let mut out = buttons;
    for i in 0..32 {
        let bit = 1u32 << i;
        if taps & bit == 0 {
            continue;
        }
        if buttons & bit == 0 {
            since[i] = 0;
            continue;
        }
        if since[i] == 0 {
            since[i] = now;
        }
        if now.saturating_sub(since[i]) >= tap_us {
            out &= !bit;
        }
    }
    out
}

/// Driving with the left button held `held_us`: whether RB is down now, in taps
/// of `tap_us` with as long a pause between (`tap_us` 0: held throughout).
fn drive_fire_down(held_us: u64, tap_us: u64) -> bool {
    tap_us == 0 || (held_us / tap_us).is_multiple_of(2)
}

/// Turns wheel notches into presses of `WheelUp` / `WheelDown`, one notch a
/// press held `pulse` long, then `pulse` let go, so a title that reads the pad
/// once a frame sees each.
struct WheelPulse {
    /// Units short of a notch (smooth-scrolling wheels send less than 120).
    remainder: i32,
    /// Notches still to press: up positive.
    pending: i32,
    /// The key held and until when (µs).
    held: Option<(u8, u64)>,
    /// No press before this (µs).
    gap_until: u64,
}

impl WheelPulse {
    const MAX_PENDING: i32 = 3;

    const fn new() -> Self {
        WheelPulse {
            remainder: 0,
            pending: 0,
            held: None,
            gap_until: 0,
        }
    }

    /// Takes `units` more of the wheel's motion; the wheel's key held at `now`.
    fn step(&mut self, units: i32, now: u64, pulse: u64) -> Option<u8> {
        self.remainder += units;
        let notches = self.remainder / 120;
        self.remainder -= notches * 120;
        if notches != 0 {
            // Turning back drops the notches still to press the other way.
            if self.pending.signum() == -notches.signum() {
                self.pending = 0;
            }
            self.pending = (self.pending + notches).clamp(-Self::MAX_PENDING, Self::MAX_PENDING);
        }
        if let Some((key, until)) = self.held {
            if now < until {
                return Some(key);
            }
            self.held = None;
            self.gap_until = now + pulse;
        }
        if now < self.gap_until || self.pending == 0 {
            return None;
        }
        let key = if self.pending > 0 {
            VK_WHEEL_UP
        } else {
            VK_WHEEL_DOWN
        };
        self.pending -= self.pending.signum();
        self.held = Some((key, now + pulse));
        Some(key)
    }
}

/// What [`WheelStick::seen`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WheelChange {
    Opened,
    /// Closed, after `blips` polls the title's check missed it while it was open.
    Closed {
        blips: u32,
    },
    Same,
}

/// The radial wheel's stick from the mouse, as in GTA V on PC: the mouse moves
/// a point inside the stick's circle (held on its edge); the point stays where
/// the mouse left it; past [`WHEEL_DEADZONE`] the stick points at it all the way;
/// it goes back to the middle when the wheel closes. The wheel stays open
/// [`WHEEL_GRACE_US`] after the title's check last saw it.
struct WheelStick {
    x: f32,
    y: f32,
    open: bool,
    /// When the title's check last saw the wheel (µs).
    seen_us: u64,
    /// The check is missing it now (counted once a gap).
    missing: bool,
    blips: u32,
    /// The radio's menu: the stick's flick and until when it is held (µs).
    flick: (f32, f32, u64),
}

impl WheelStick {
    const fn new() -> Self {
        WheelStick {
            x: 0.0,
            y: 0.0,
            open: false,
            seen_us: 0,
            missing: false,
            blips: 0,
            flick: (0.0, 0.0, 0),
        }
    }

    /// One poll: whether the title shows the wheel now.
    fn seen(&mut self, shown: bool, now: u64) -> WheelChange {
        if shown {
            self.seen_us = now;
            self.missing = false;
            if !self.open {
                *self = WheelStick {
                    open: true,
                    seen_us: now,
                    ..WheelStick::new()
                };
                return WheelChange::Opened;
            }
            return WheelChange::Same;
        }
        if !self.open {
            return WheelChange::Same;
        }
        if now.saturating_sub(self.seen_us) <= WHEEL_GRACE_US {
            if !self.missing {
                self.missing = true;
                self.blips += 1;
            }
            return WheelChange::Same;
        }
        let blips = self.blips;
        *self = WheelStick::new();
        WheelChange::Closed { blips }
    }

    /// Moves the point by mouse counts (`dy` down positive) and gives the stick
    /// (up positive): the middle inside the deadzone, else full toward the point.
    fn moved(&mut self, dx: i32, dy: i32, sens: f32) -> (f32, f32) {
        let (mut x, mut y) = (self.x + dx as f32 * sens, self.y - dy as f32 * sens);
        let len = (x * x + y * y).sqrt();
        if len > 1.0 {
            (x, y) = (x / len, y / len);
        }
        (self.x, self.y) = (x, y);
        let len = len.min(1.0);
        if len >= WHEEL_DEADZONE {
            (x / len, y / len)
        } else {
            (0.0, 0.0)
        }
    }

    /// The radio's menu (a row of stations; the stick up and down switches
    /// vehicle, radio and on demand): the mouse flicks the stick, one step a
    /// [`FLICK_LEN`] of motion, held `pulse` µs then let go `pulse` µs, so a
    /// title that reads it once a frame takes one step, not one each frame.
    fn flicked(&mut self, dx: i32, dy: i32, sens: f32, now: u64, pulse: u64) -> (f32, f32) {
        let (fx, fy, until) = self.flick;
        if now < until {
            return (fx, fy);
        }
        if until != 0 && now < until + pulse {
            // The pause after a step: what the mouse did then is no step.
            (self.x, self.y) = (0.0, 0.0);
            return (0.0, 0.0);
        }
        (self.x, self.y) = (self.x + dx as f32 * sens, self.y - dy as f32 * sens);
        let (x, y) = (self.x, self.y);
        let dir = if y.abs() >= FLICK_LEN && y.abs() >= x.abs() {
            (0.0, y.signum())
        } else if x.abs() >= FLICK_LEN {
            (x.signum(), 0.0)
        } else {
            return (0.0, 0.0);
        };
        (self.x, self.y) = (0.0, 0.0);
        self.flick = (dir.0, dir.1, now + pulse);
        dir
    }
}

/// When the title's camera last asked the look hook for the mouse (µs, +1;
/// 0: never, as with no hook).
static LOOK_SEEN_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The camera has not asked for the mouse this long: the title shows
/// something with the camera held (the hotwiring minigame's two stick rings),
/// and the mouse is the right stick instead ([`STILL_CAMERA_STICK`]).
const CAMERA_STILL_US: u64 = 200_000;
/// The right stick from the mouse while the camera is still, as in the weapon
/// wheel: a point inside the stick's circle that stays where the mouse left
/// it, so circling the mouse circles the stick; back to the middle when the
/// camera asks again.
static STILL_CAMERA_STICK: Mutex<WheelStick> = Mutex::new(WheelStick::new());

/// Whether the camera is still: the look hook has run (so it is in) and has
/// not been asked for `CAMERA_STILL_US`.
fn camera_still(seen_us: u64, now: u64) -> bool {
    seen_us != 0 && now.saturating_sub(seen_us) >= CAMERA_STILL_US
}

/// The mouse's motion for one flick in the radio's menu (in stick units: 125
/// counts at the default `MouseRadialSensitivity`).
const FLICK_LEN: f32 = 0.5;

/// Whether the phone is open: the title's check, logged when it changes.
fn phone_open() -> bool {
    static WAS: AtomicBool = AtomicBool::new(false);
    let open = mousehook::is_phone_open();
    if WAS.swap(open, Ordering::Relaxed) != open {
        tracing::info!(open, "mouse and keyboard: phone");
    }
    open
}

/// The weapon wheel is open (or the title's check missed it only for a moment):
/// the mouse is its stick then, not the camera.
pub fn radial_wheel_open() -> bool {
    WHEEL_OPEN.load(Ordering::Relaxed)
}

pub fn mouse_captured() -> bool {
    CAPTURED.load(Ordering::Relaxed)
}

/// The mouse's motion since the last call, for the look hook; repeated for
/// the second camera that asks within 1.5 ms.
pub fn take_mouse_delta_for_block(block: usize) -> (i32, i32) {
    LOOK_SEEN_US.store(now_us() + 1, Ordering::Relaxed);
    if !mouse_captured() {
        RAW_DX.store(0, Ordering::Relaxed);
        RAW_DY.store(0, Ordering::Relaxed);
        return (0, 0);
    }
    let now = now_us();
    let mut latch = lock(&BLEND_LATCH);
    let (last_block, last_us, last_dx, last_dy) = *latch;
    if block != 0 && last_block != 0 && block != last_block && now.saturating_sub(last_us) < 1_500 {
        return (last_dx, last_dy);
    }
    let dx = RAW_DX.swap(0, Ordering::AcqRel);
    let dy = RAW_DY.swap(0, Ordering::AcqRel);
    *latch = (block, now, dx, dy);
    (dx, dy)
}

/// Whether the raw mouse is read on a thread of its own: then the title's window
/// gets no `WM_INPUT` (the old mouse, `super::mouse`, takes its motion from here).
pub(crate) fn raw_thread_active() -> bool {
    RAW_THREAD.load(Ordering::Acquire)
}

/// The raw mouse thread's window procedure.
unsafe extern "system" fn raw_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == wm::WM_INPUT {
        on_raw_input(lparam);
    }
    // SAFETY: the default for every message; for `WM_INPUT` it frees the input.
    unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Reads the raw mouse on a thread of its own, with a message-only window as
/// the target (raw input is the process's: the title's window gets none then).
/// The motion is then counted as it comes, not when the title's thread gets
/// to its window messages, once a frame. True when it runs.
fn start_raw_thread() -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
    use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RegisterRawInputDevices};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return raw_thread_active();
    }
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let spawned = std::thread::Builder::new()
        .name("larp: raw mouse".into())
        .spawn(move || {
            larp_tracy::thread_name("larp: raw mouse");
            let class: Vec<u16> = "larp raw mouse\0".encode_utf16().collect();
            // SAFETY: registers a class and creates a message-only window of it on
            // this thread, then runs the thread's message loop.
            unsafe {
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let instance = GetModuleHandleW(std::ptr::null());
                let wc = wm::WNDCLASSEXW {
                    cbSize: size_of::<wm::WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(raw_window_proc),
                    hInstance: instance,
                    lpszClassName: class.as_ptr(),
                    ..Default::default()
                };
                wm::RegisterClassExW(&wc);
                let hwnd = wm::CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    wm::HWND_MESSAGE,
                    std::ptr::null_mut(),
                    instance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    let _ = tx.send(Err(format!(
                        "CreateWindowExW: {}",
                        std::io::Error::last_os_error()
                    )));
                    return;
                }
                let rid = RAWINPUTDEVICE {
                    usUsagePage: 0x01,
                    usUsage: 0x02,
                    // Also while another window of the process is in front (the
                    // title's): the motion counts only while the mouse is captured.
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                };
                if RegisterRawInputDevices(&rid, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
                    let _ = tx.send(Err(format!(
                        "RegisterRawInputDevices: {}",
                        std::io::Error::last_os_error()
                    )));
                    wm::DestroyWindow(hwnd);
                    return;
                }
                RAW_THREAD.store(true, Ordering::Release);
                let _ = tx.send(Ok(()));
                let mut msg = wm::MSG::default();
                while wm::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    wm::DispatchMessageW(&msg);
                }
                RAW_THREAD.store(false, Ordering::Release);
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "mouse and keyboard: no raw mouse thread");
        return false;
    }
    match rx.recv_timeout(std::time::Duration::from_secs(2)) {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            tracing::warn!(error = e, "mouse and keyboard: no raw mouse thread");
            false
        }
        Err(_) => {
            tracing::warn!("mouse and keyboard: the raw mouse thread did not start in time");
            false
        }
    }
}

/// Asks for raw mouse input: on a thread of its own (`MouseRawThread`, the
/// default), else on the title's window (its own thread).
pub(crate) fn register_raw_mouse(hwnd: HWND) {
    use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RegisterRawInputDevices};
    if !native_mouse_allowed() || hwnd.is_null() {
        return;
    }
    // SAFETY: a plain query.
    if !unsafe { wm::GetParent(hwnd) }.is_null() {
        return;
    }
    GAME_HWND.store(hwnd as usize, Ordering::Relaxed);
    if MOUSE.raw_thread && start_raw_thread() {
        tracing::info!("mouse and keyboard: raw mouse input on a thread of its own");
        return;
    }
    let rid = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x02,
        dwFlags: 0,
        hwndTarget: hwnd,
    };
    // SAFETY: one valid entry for `hwnd`.
    if unsafe { RegisterRawInputDevices(&rid, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
        tracing::warn!(error = %std::io::Error::last_os_error(), "mouse and keyboard: RegisterRawInputDevices failed");
    } else {
        tracing::info!("mouse and keyboard: raw mouse input on the title's window");
    }
}

/// `WM_INPUT`: the mouse's motion, while captured.
pub(crate) fn on_raw_input(lparam: isize) {
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTHEADER, RID_INPUT,
        RIM_TYPEMOUSE,
    };
    let mut buf = [0u64; 8];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: a buffer large enough for a mouse's `RAWINPUT` (48 bytes).
    let read = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            buf.as_mut_ptr().cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || (read as usize) < size_of::<RAWINPUTHEADER>() {
        return;
    }
    // SAFETY: 8-byte aligned, holds at least the header.
    let raw = unsafe { &*(buf.as_ptr() as *const RAWINPUT) };
    if raw.header.dwType != RIM_TYPEMOUSE {
        return;
    }
    // SAFETY: a mouse's data.
    let mouse = unsafe { &raw.data.mouse };
    // SAFETY: the button flags and data, as the union's two halves.
    let (flags, data) = unsafe {
        (
            u32::from(mouse.Anonymous.Anonymous.usButtonFlags),
            mouse.Anonymous.Anonymous.usButtonData as i16,
        )
    };
    // Absolute pointers (tablets, remote desktop) give positions, not motion: left out.
    let relative = (mouse.usFlags & MOUSE_MOVE_ABSOLUTE) == 0;
    on_raw_mouse(relative, mouse.lLastX, mouse.lLastY, flags, data);
}

/// One raw mouse report: motion (when `relative`), the side buttons and the wheel.
/// Counted only while the mouse is captured (raw input also comes while the
/// title's window is behind another when read on [`start_raw_thread`]'s thread).
fn on_raw_mouse(relative: bool, dx: i32, dy: i32, flags: u32, wheel: i16) {
    if !enabled() {
        // The old mouse (`super::mouse`) while mouse and keyboard is off.
        if relative && raw_thread_active() {
            super::mouse::add_raw_motion(dx, dy);
        }
        return;
    }
    // Let go always, pressed only while captured.
    for (up, bit) in [
        (wm::RI_MOUSE_BUTTON_4_UP, 1 << VK_MOUSE4),
        (wm::RI_MOUSE_BUTTON_5_UP, 1 << VK_MOUSE5),
    ] {
        if flags & up != 0 {
            RAW_XBUTTONS.fetch_and(!bit, Ordering::Relaxed);
        }
    }
    if !mouse_captured() {
        return;
    }
    for (down, bit) in [
        (wm::RI_MOUSE_BUTTON_4_DOWN, 1 << VK_MOUSE4),
        (wm::RI_MOUSE_BUTTON_5_DOWN, 1 << VK_MOUSE5),
    ] {
        if flags & down != 0 {
            RAW_XBUTTONS.fetch_or(bit, Ordering::Relaxed);
        }
    }
    if relative {
        RAW_DX.fetch_add(dx, Ordering::Relaxed);
        RAW_DY.fetch_add(dy, Ordering::Relaxed);
    }
    if flags & wm::RI_MOUSE_WHEEL != 0 {
        let units = i32::from(wheel);
        WHEEL_UNITS.fetch_add(
            if MOUSE.wheel_invert { -units } else { units },
            Ordering::Relaxed,
        );
    }
}

/// Keeps the cursor inside the window's client area (1 px in).
pub(crate) fn refresh_cursor_clip(hwnd: HWND) {
    if !mouse_captured() || hwnd.is_null() {
        return;
    }
    let mut rect = RECT::default();
    // SAFETY: plain queries on a live window.
    unsafe {
        if wm::GetClientRect(hwnd, &mut rect) == 0 {
            return;
        }
        let mut tl = POINT {
            x: rect.left,
            y: rect.top,
        };
        let mut br = POINT {
            x: rect.right,
            y: rect.bottom,
        };
        if ClientToScreen(hwnd, &mut tl) == 0 || ClientToScreen(hwnd, &mut br) == 0 {
            return;
        }
        if br.x - tl.x > 4 && br.y - tl.y > 4 {
            tl.x += 1;
            tl.y += 1;
            br.x -= 1;
            br.y -= 1;
        }
        wm::ClipCursor(&RECT {
            left: tl.x,
            top: tl.y,
            right: br.x,
            bottom: br.y,
        });
    }
}

/// Asks the window's thread to set its cursor again (hidden while captured).
fn notify_window_cursor(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: a posted message to a window of ours.
    unsafe {
        wm::PostMessageW(
            hwnd,
            wm::WM_SETCURSOR,
            hwnd as usize,
            (wm::HTCLIENT as isize) | ((wm::WM_MOUSEMOVE as isize) << 16),
        );
    }
}

/// Takes the mouse or lets it go.
fn apply_capture(capture: bool) {
    let capture = capture && native_mouse_enabled();
    if CAPTURED.swap(capture, Ordering::SeqCst) == capture {
        return;
    }
    RAW_DX.store(0, Ordering::Relaxed);
    RAW_DY.store(0, Ordering::Relaxed);
    RAW_XBUTTONS.store(0, Ordering::Relaxed);
    WHEEL_UNITS.store(0, Ordering::Relaxed);
    *lock(&WHEEL_PULSE) = WheelPulse::new();
    let hwnd = GAME_HWND.load(Ordering::Relaxed) as HWND;
    if capture {
        // Buttons already down (the click that took it) stay the player's own.
        SWALLOWED.store(LATCHED.load(Ordering::Relaxed), Ordering::Relaxed);
        refresh_cursor_clip(hwnd);
        tracing::info!("mouse and keyboard: mouse captured");
    } else {
        SWALLOWED.store(0, Ordering::Relaxed);
        // SAFETY: lets the cursor go.
        unsafe { wm::ClipCursor(std::ptr::null()) };
        tracing::info!(
            cause = mousehook::menu_or_paused_cause(),
            "mouse and keyboard: mouse let go"
        );
    }
    notify_window_cursor(hwnd);
}

fn focused() -> bool {
    let hwnd = GAME_HWND.load(Ordering::Relaxed);
    // SAFETY: a plain query.
    hwnd != 0 && unsafe { wm::GetForegroundWindow() } as usize == hwnd
}

/// The window's mouse button messages (the title's thread). Returns true
/// for a click the title is not to see: the one that takes the mouse back.
pub(crate) fn on_button(message: u32) -> bool {
    let (bit, down) = match message {
        wm::WM_LBUTTONDOWN => (1 << 1, true),
        wm::WM_LBUTTONUP => (1 << 1, false),
        wm::WM_RBUTTONDOWN => (1 << 2, true),
        wm::WM_RBUTTONUP => (1 << 2, false),
        wm::WM_MBUTTONDOWN => (1 << 4, true),
        wm::WM_MBUTTONUP => (1 << 4, false),
        _ => return false,
    };
    if down {
        LATCHED.fetch_or(bit, Ordering::Relaxed);
        lock(&CLICK_DOWN)[bit.trailing_zeros() as usize] = now_us() + 1;
    } else {
        LATCHED.fetch_and(!bit, Ordering::Relaxed);
        SWALLOWED.fetch_and(!bit, Ordering::Relaxed);
    }
    // A left click in the window while the player let the mouse go takes it back.
    if message == wm::WM_LBUTTONDOWN && !mouse_captured() && !USER_WANTS.load(Ordering::Relaxed) {
        USER_WANTS.store(true, Ordering::Relaxed);
        return true;
    }
    false
}

/// The window lost the focus: no button-up messages are coming.
pub(crate) fn on_focus_lost() {
    LATCHED.store(0, Ordering::Relaxed);
    apply_capture(false);
}

/// F6: let the mouse go, or take it back.
pub(crate) fn toggle_capture() {
    let wants = !USER_WANTS.load(Ordering::Relaxed);
    USER_WANTS.store(wants, Ordering::Relaxed);
    tracing::info!(wants, "mouse and keyboard: F6");
}

/// The mouse buttons as the pad, by seat, and the weapon wheel's stick.
fn mouse_pad(seat: VehicleSeat, radio: bool) -> PadState {
    let mut pad = PadState::default();
    let shown = mouse_captured() && mousehook::is_radial_wheel_active();
    let wheel = {
        let mut w = lock(&WHEEL);
        match w.seen(shown, now_us()) {
            WheelChange::Opened => tracing::debug!("mouse and keyboard: weapon wheel open"),
            WheelChange::Closed { blips } => {
                // What the mouse did on the wheel does not turn the camera.
                RAW_DX.store(0, Ordering::Relaxed);
                RAW_DY.store(0, Ordering::Relaxed);
                tracing::debug!(blips, "mouse and keyboard: weapon wheel closed");
            }
            WheelChange::Same => {}
        }
        if w.open && mouse_captured() {
            let (dx, dy) = (
                RAW_DX.swap(0, Ordering::AcqRel),
                RAW_DY.swap(0, Ordering::AcqRel),
            );
            (pad.right_x, pad.right_y) = if radio {
                let pulse = u64::from(MOUSE.wheel_pulse_ms) * 1_000;
                w.flicked(dx, dy, *WHEEL_SENS, now_us(), pulse)
            } else {
                w.moved(dx, dy, *WHEEL_SENS)
            };
        }
        WHEEL_OPEN.store(w.open, Ordering::Relaxed);
        w.open
    };
    if !mouse_captured() {
        return pad;
    }
    let now = now_us() + 1;
    let clicked = lock(&CLICK_DOWN)
        .iter()
        .enumerate()
        .filter(|&(_, &t)| t != 0 && now.saturating_sub(t) < MIN_CLICK_US)
        .fold(0, |all, (i, _)| all | 1 << i);
    let held = (LATCHED.load(Ordering::Relaxed) | clicked) & !SWALLOWED.load(Ordering::Relaxed);
    let (lmb, rmb, mmb) = (held & 1 << 1 != 0, held & 1 << 2 != 0, held & 1 << 4 != 0);
    if mmb {
        pad.buttons |= RIGHT_STICK;
    }
    if wheel {
        // In a wheel the buttons are the triggers in every seat: the weapon
        // wheel steps through a slot's weapons with them (its prompts: LMB, RMB).
        DRIVE_FIRE_SINCE.store(0, Ordering::Relaxed);
        pad.left_trigger = if rmb { 1.0 } else { 0.0 };
        pad.right_trigger = if lmb { 1.0 } else { 0.0 };
    } else if seat == VehicleSeat::Driver {
        if rmb && MOUSE.drive_right_button {
            pad.buttons |= LEFT_SHOULDER;
        }
        // Drive-by fire in taps: RB held opens a wheel.
        let since = if lmb {
            match DRIVE_FIRE_SINCE.load(Ordering::Relaxed) {
                0 => {
                    let now = now_us() + 1;
                    DRIVE_FIRE_SINCE.store(now, Ordering::Relaxed);
                    now
                }
                t => t,
            }
        } else {
            0
        };
        if since != 0 {
            let held = (now_us() + 1).saturating_sub(since);
            if drive_fire_down(held, u64::from(MOUSE.drive_fire_tap_ms) * 1_000) {
                pad.buttons |= RIGHT_SHOULDER;
            }
        }
        if !lmb {
            DRIVE_FIRE_SINCE.store(0, Ordering::Relaxed);
        }
    } else {
        DRIVE_FIRE_SINCE.store(0, Ordering::Relaxed);
        pad.left_trigger = if rmb { 1.0 } else { 0.0 };
        pad.right_trigger = if lmb { 1.0 } else { 0.0 };
    }
    pad
}

/// One poll's stand-in pad from the keys and the mouse; also takes the mouse
/// or lets it go for what is on the screen.
pub(super) fn pad(keys: &[KeyState]) -> PadState {
    // On the world map the mouse is let go: `crate::mapmouse` moves the map's cursor with it.
    let on_map = crate::mapmouse::is_map_active();
    let in_menu = mousehook::is_menu_or_paused() || crate::settings::is_open() || on_map;
    apply_capture(USER_WANTS.load(Ordering::Relaxed) && focused() && !in_menu);
    let seat = mousehook::vehicle_seat();
    // The side buttons and the wheel's pulses, as keys for the bindings.
    let mut keys = keys.to_vec();
    let wheel = lock(&WHEEL_PULSE).step(
        WHEEL_UNITS.swap(0, Ordering::AcqRel),
        now_us(),
        u64::from(MOUSE.wheel_pulse_ms) * 1_000,
    );
    if mouse_captured() {
        let xb = RAW_XBUTTONS.load(Ordering::Relaxed);
        let mouse_key = |virtual_key| KeyState {
            virtual_key,
            ..Default::default()
        };
        keys.extend(
            [VK_MOUSE4, VK_MOUSE5]
                .into_iter()
                .filter(|vk| xb & (1 << vk) != 0)
                .chain(wheel)
                .map(mouse_key),
        );
    }
    let wheel_open = radial_wheel_open();
    let radio = wheel_open && radio_held(&keys, &BINDINGS, seat == VehicleSeat::Driver);
    mousehook::trace_hud();
    let menu = if wheel_open {
        Menu::Wheel
    } else if mouse_captured() && phone_open() {
        Menu::Phone
    } else if !BINDINGS.pause_buttons.is_empty() && mousehook::is_menu_or_paused() {
        Menu::Pause
    } else {
        Menu::None
    };
    // `Long.` keys: taken out of the keys (no stand-in table press of theirs) and
    // pressed as a long hold of their button, with nothing open over the world.
    let long_down = if BINDINGS.long_buttons.is_empty() {
        0
    } else {
        let mut down = 0;
        if menu == Menu::None {
            keys.retain(|k| {
                let bits = BINDINGS
                    .long_buttons
                    .iter()
                    .filter(|&&(vk, _)| binding_held(vk, k))
                    .fold(0, |all, &(_, bit)| all | bit);
                down |= bits;
                bits == 0
            });
        }
        long_press(down, &mut lock(&LONG_PRESS), now_us() + 1, u64::from(MOUSE.long_ms) * 1_000)
    };
    // `MouseStick` keys: taken out of the keys; held, the mouse is the right stick.
    let mut stick_held = false;
    if !BINDINGS.mouse_stick.is_empty() && menu == Menu::None {
        keys.retain(|k| {
            let bound = BINDINGS.mouse_stick.iter().any(|&vk| binding_held(vk, k));
            stick_held |= bound;
            !bound
        });
    }
    let mut k = stand_in_pad(&keys, seat, menu);
    let mut m = mouse_pad(seat, radio);
    {
        let mut still = lock(&STILL_CAMERA_STICK);
        let on = menu == Menu::None
            && mouse_captured()
            && native_mouse_enabled()
            && (stick_held || camera_still(LOOK_SEEN_US.load(Ordering::Relaxed), now_us() + 1));
        if on {
            let (dx, dy) = (RAW_DX.swap(0, Ordering::AcqRel), RAW_DY.swap(0, Ordering::AcqRel));
            if !still.open {
                *still = WheelStick { open: true, ..WheelStick::new() };
                if stick_held {
                    tracing::info!("mouse and keyboard: MouseStick held; the mouse is the right stick");
                } else {
                    tracing::info!("mouse and keyboard: the camera is still; the mouse is the right stick");
                }
            }
            (m.right_x, m.right_y) = still.moved(dx, dy, *WHEEL_SENS);
        } else if still.open {
            *still = WheelStick::new();
            tracing::info!("mouse and keyboard: the camera takes the mouse again");
        }
    }
    if seat == VehicleSeat::AircraftPilot && MOUSE.aircraft_keys && menu == Menu::None {
        k = aircraft_pad(k, &keys);
        // The mouse buttons are the triggers, which piloting are the throttle.
        m.left_trigger = 0.0;
        m.right_trigger = 0.0;
    }
    let further = |a: f32, b: f32| if b.abs() > a.abs() { b } else { a };
    let mut buttons = k.buttons | m.buttons | long_down;
    if MOUSE.tap_buttons != 0 {
        let taps = if menu == Menu::None && seat == VehicleSeat::None { MOUSE.tap_buttons } else { 0 };
        let tap_us = u64::from(MOUSE.tap_ms) * 1_000;
        buttons = tap_only(buttons, taps, &mut lock(&TAP_SINCE), now_us() + 1, tap_us);
    }
    let pad = PadState {
        buttons,
        left_trigger: further(k.left_trigger, m.left_trigger),
        right_trigger: further(k.right_trigger, m.right_trigger),
        left_x: k.left_x,
        left_y: k.left_y,
        right_x: further(k.right_x, m.right_x),
        right_y: further(k.right_y, m.right_y),
    };
    let scale = MOUSE.look_scale(seat, pad.left_trigger >= 0.5);
    LOOK_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
    if on_map { with_map_clicks(pad, crate::mapmouse::pad()) } else { pad }
}

/// The map's clicks (`crate::mapmouse`) as pad buttons: a click A (a waypoint, or the blip under
/// the cursor), right B (back), middle X, the side buttons LB and RB.
fn with_map_clicks(mut pad: PadState, map: crate::mapmouse::MapPad) -> PadState {
    for (on, bit) in [
        (map.a, A),
        (map.b, B),
        (map.x, X),
        (map.left_shoulder, LEFT_SHOULDER),
        (map.right_shoulder, RIGHT_SHOULDER),
    ] {
        if on {
            pad.buttons |= bit;
        }
    }
    if map.left_trigger {
        pad.left_trigger = 1.0;
    }
    if map.right_trigger {
        pad.right_trigger = 1.0;
    }
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_button_held_is_let_go_after_the_tap() {
        let mut since = [0; 32];
        // X goes down at 1: held for 99 ms it stays, at 100 ms it is let go.
        assert_eq!(tap_only(X | A, X, &mut since, 1, 100_000), X | A);
        assert_eq!(tap_only(X | A, X, &mut since, 99_001, 100_000), X | A);
        assert_eq!(tap_only(X | A, X, &mut since, 100_001, 100_000), A);
        assert_eq!(tap_only(X, X, &mut since, 900_000, 100_000), 0);
        // Let go and pressed again: a new tap.
        assert_eq!(tap_only(0, X, &mut since, 900_100, 100_000), 0);
        assert_eq!(tap_only(X, X, &mut since, 900_200, 100_000), X);
        // A button not named passes as it is; none named, nothing changes.
        assert_eq!(tap_only(A, X, &mut since, 5_000_000, 100_000), A);
        assert_eq!(tap_only(X, 0, &mut since, 9_000_000, 100_000), X);
    }

    #[test]
    fn bindings_with_a_byte_order_mark_are_read() {
        let with = format!("\u{feff}{DEFAULT_BINDINGS}");
        let a = parse(&with).expect("read with a byte-order mark");
        let b = parse(DEFAULT_BINDINGS).expect("the defaults");
        assert_eq!(a.buttons.len(), b.buttons.len());
    }

    fn held(vks: &[u8]) -> Vec<KeyState> {
        vks.iter()
            .map(|&vk| KeyState {
                virtual_key: vk,
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn darners_default_file_parses() {
        let b = parse(DEFAULT_BINDINGS).unwrap();
        assert!(b.buttons.contains(&(0x20, X)));
        assert_eq!(b.axes[5], vec![b'W']);
    }

    #[test]
    fn gta_pc_keys_in_the_defaults() {
        let b = parse(DEFAULT_BINDINGS).unwrap();
        let c = [KeyState {
            scan_code: 0x2E,
            virtual_key: b'C',
            ..Default::default()
        }];
        // C looks behind (RS) and no longer fires (RT).
        let pad = pad_for(&c, &b, VehicleSeat::None, false, false);
        assert_eq!((pad.buttons, pad.right_trigger), (RIGHT_STICK, 0.0));
        // P pauses.
        let pad = pad_for(&held(&[b'P']), &b, VehicleSeat::None, false, false);
        assert_eq!(pad.buttons, MENU);
        assert_eq!(key("Comma"), Some(0xBC));
        assert_eq!(key("period"), Some(0xBE));
    }

    #[test]
    fn the_sample_bindings_match_the_defaults_and_every_proposal_reads() {
        let sample = include_str!("../../../../../docs/bindings.example.ini");
        let (s, d) = (parse(sample).unwrap(), parse(DEFAULT_BINDINGS).unwrap());
        assert_eq!((s.buttons, s.axes), (d.buttons, d.axes));
        // Each commented-out setting and proposal, uncommented, is a binding.
        let after = sample.split("# --- The mouse").nth(1).unwrap();
        for line in after.lines().filter_map(|l| l.trim().strip_prefix("# ")) {
            if line.contains('=') && !line.starts_with("---") {
                assert!(parse(line).is_ok(), "{line}");
            }
        }
    }

    #[test]
    fn a_bound_key_drives_only_its_binding() {
        // Space is A in the table and X in the file: X alone.
        let pad = stand_in_pad(&held(&[0x20]), VehicleSeat::None, Menu::None);
        assert_eq!(pad.buttons, X);
    }

    #[test]
    fn azerty_keys_match_bindings_by_place_only() {
        let key = |scan_code, vk: u8| KeyState { scan_code, virtual_key: vk, ..Default::default() };
        // AZERTY: printed Q at the US A place, printed A at the US Q place.
        assert!(binding_held(b'A', &key(0x1E, b'Q')));
        assert!(!binding_held(b'Q', &key(0x1E, b'Q')));
        assert!(binding_held(b'Q', &key(0x10, b'A')));
        // A letter outside the places goes by what the layout prints; Shift either side.
        assert!(binding_held(b'M', &key(0x27, b'M')));
        assert!(binding_held(0x10, &key(0x2A, 0xA0)));
    }

    #[test]
    fn mouse_settings_are_read_from_the_file() {
        let b = parse(
            "MouseSensitivity = 0.002\nMouseAimScale = 0.6 ; slower aiming\n\
             MouseVehicleScale=1.5\nMouseAircraftScale = 2\nMouseInvertX = off\n\
             mouseinverty = on\nMouseWheelInvert = yes\nMouseWheelPulseMs = 40\n\
             MouseRawThread = 0\n[Keys]\nX = Space\n",
        )
        .unwrap();
        let m = b.mouse;
        assert_eq!(m.sensitivity, Some(0.002));
        assert_eq!(
            (m.aim_scale, m.vehicle_scale, m.aircraft_scale),
            (0.6, 1.5, 2.0)
        );
        assert!(!m.invert_x && m.invert_y && m.wheel_invert && !m.raw_thread);
        assert_eq!(m.wheel_pulse_ms, 40);
        assert!(b.buttons.contains(&(0x20, X)));
        // The defaults: no file line, no change from before.
        let defaults = parse(DEFAULT_BINDINGS).unwrap().mouse;
        assert_eq!(defaults, MouseSettings::default());
    }

    #[test]
    fn a_wrong_mouse_setting_is_an_error() {
        assert!(parse("MouseAimScale = fast\n").is_err());
        assert!(parse("MouseSensitivity = 5\n").is_err());
        assert!(parse("MouseInvertY = maybe\n").is_err());
    }

    #[test]
    fn look_scale_by_seat_and_aim() {
        let m = MouseSettings {
            aim_scale: 0.5,
            vehicle_scale: 2.0,
            aircraft_scale: 3.0,
            ..Default::default()
        };
        assert_eq!(m.look_scale(VehicleSeat::None, false), 1.0);
        assert_eq!(m.look_scale(VehicleSeat::None, true), 0.5);
        assert_eq!(m.look_scale(VehicleSeat::Passenger, false), 2.0);
        assert_eq!(m.look_scale(VehicleSeat::Passenger, true), 0.5);
        // Driving, LT is the brake.
        assert_eq!(m.look_scale(VehicleSeat::Driver, true), 2.0);
        assert_eq!(m.look_scale(VehicleSeat::AircraftPilot, false), 3.0);
    }

    #[test]
    fn wheel_and_side_buttons_bind_to_buttons() {
        let file = "DpadLeft = Left, WheelUp\nDpadRight = Right, WheelDown\nLB = Mouse4\n";
        let b = parse(file).unwrap();
        let keys = held(&[VK_WHEEL_UP, VK_MOUSE4]);
        let pad = pad_for(&keys, &b, VehicleSeat::None, false, false);
        assert_eq!(pad.buttons, LEFT | LEFT_SHOULDER);
        let pad = pad_for(&held(&[VK_WHEEL_DOWN]), &b, VehicleSeat::None, false, true);
        assert_eq!(pad.buttons, RIGHT);
    }

    #[test]
    fn drive_bindings_hold_only_in_the_drivers_seat() {
        let b = parse(&format!("{DEFAULT_BINDINGS}Drive.RB = Space\n")).unwrap();
        let space = held(&[0x20]);
        let buttons = |seat, only| pad_for(&space, &b, seat, false, only).buttons;
        assert_eq!(buttons(VehicleSeat::None, false), X);
        assert_eq!(buttons(VehicleSeat::Passenger, false), X);
        assert_eq!(buttons(VehicleSeat::Driver, false), RIGHT_SHOULDER);
        assert_eq!(buttons(VehicleSeat::Driver, true), RIGHT_SHOULDER);
        // `Drive.` takes buttons only.
        assert!(parse("Drive.MoveUp = W\n").is_err());
    }

    #[test]
    fn the_radial_wheel_stick_stays_where_the_mouse_left_it() {
        let sens = DEFAULT_WHEEL_SENS;
        let mut w = WheelStick::new();
        assert_eq!(w.seen(true, 0), WheelChange::Opened);
        // Inside the deadzone: the middle.
        assert_eq!(w.moved(20, 0, sens), (0.0, 0.0));
        // Past it: full right, and it stays so with no motion.
        assert_eq!(w.moved(100, 0, sens), (1.0, 0.0));
        for t in 1..=50 {
            assert_eq!(w.seen(true, t * 8_000), WheelChange::Same);
            assert_eq!(w.moved(0, 0, sens), (1.0, 0.0));
        }
        // Up (the mouse's -y) from the right: toward the upper right.
        let (x, y) = w.moved(0, -300, sens);
        assert!(
            x > 0.0 && y > 0.0 && (x * x + y * y - 1.0).abs() < 1e-4,
            "{x} {y}"
        );
        // Held on the edge: a big push up ends up, not beyond.
        let (x, y) = w.moved(0, -10_000, sens);
        assert!(x.abs() < 0.05 && (y - 1.0).abs() < 1e-3, "{x} {y}");
        assert!((w.x * w.x + w.y * w.y).sqrt() <= 1.0 + 1e-5);
        // A small wobble on the edge turns the stick a few degrees, not a sector.
        let (x, _) = w.moved(10, 0, sens);
        assert!(x.atan2(1.0).to_degrees() < 3.0, "{x}");
    }

    #[test]
    fn the_radial_wheel_bridges_a_missed_check_and_resets_when_closed() {
        let sens = DEFAULT_WHEEL_SENS;
        let mut w = WheelStick::new();
        assert_eq!(w.seen(false, 0), WheelChange::Same);
        assert!(!w.open);
        assert_eq!(w.seen(true, 1_000), WheelChange::Opened);
        assert_eq!(w.moved(0, 200, sens), (0.0, -1.0));
        // The check misses it for two polls: still open, the same stick.
        assert_eq!(w.seen(false, 9_000), WheelChange::Same);
        assert_eq!(w.seen(false, 17_000), WheelChange::Same);
        assert!(w.open);
        assert_eq!(w.moved(0, 0, sens), (0.0, -1.0));
        assert_eq!(w.seen(true, 25_000), WheelChange::Same);
        // Closed for good: back to the middle.
        assert_eq!(w.seen(false, 33_000), WheelChange::Same);
        assert_eq!(
            w.seen(false, 33_000 + WHEEL_GRACE_US + 1),
            WheelChange::Closed { blips: 2 }
        );
        assert!(!w.open && w.x == 0.0 && w.y == 0.0);
        // Opened again: from the middle.
        assert_eq!(w.seen(true, 400_000), WheelChange::Opened);
        assert_eq!(w.moved(0, 0, sens), (0.0, 0.0));
    }

    #[test]
    fn the_radial_sensitivity_is_read_from_the_file() {
        let b = parse("MouseRadialSensitivity = 0.006\n").expect("read");
        assert_eq!(b.mouse.radial_sensitivity, Some(0.006));
        assert!(parse("MouseRadialSensitivity = 5\n").is_err());
    }

    #[test]
    fn keys_in_an_open_radial_wheel() {
        let b = parse(&format!("{DEFAULT_BINDINGS}Drive.DpadLeft = Comma\n")).unwrap();
        let buttons = |vks: &[u8], seat, wheel| pad_for(&held(vks), &b, seat, wheel, false).buttons;
        const COMMA: u8 = 0xBC;
        // The radio (D-pad left held, the comma driving): E and the wheel down
        // are RB only (not Y, not the horn), Q and the wheel up LB.
        let radio = |vk| buttons(&[COMMA, vk], VehicleSeat::Driver, true);
        assert_eq!(radio(b'E'), LEFT | RIGHT_SHOULDER);
        assert_eq!(radio(VK_WHEEL_DOWN), LEFT | RIGHT_SHOULDER);
        assert_eq!(radio(b'Q'), LEFT | LEFT_SHOULDER);
        assert_eq!(radio(VK_WHEEL_UP), LEFT | LEFT_SHOULDER);
        let arrow = buttons(&[VK_LEFT, b'E'], VehicleSeat::None, true);
        assert_eq!(arrow, LEFT | RIGHT_SHOULDER);
        // The weapon and item wheel (Tab, LB, held): E uses the item (A), the
        // wheel steps; Q stays cover's RB.
        let items = |vk| buttons(&[VK_TAB, vk], VehicleSeat::None, true);
        assert_eq!(items(b'E'), LEFT_SHOULDER | A);
        assert_eq!(items(VK_WHEEL_DOWN), LEFT_SHOULDER | RIGHT_SHOULDER);
        assert_eq!(items(b'Q'), LEFT_SHOULDER | RIGHT_SHOULDER);
        // Closed: as before (Q is RB, the wheel unbound).
        assert_eq!(buttons(&[b'Q'], VehicleSeat::None, false), RIGHT_SHOULDER);
        assert_eq!(buttons(&[VK_WHEEL_DOWN], VehicleSeat::None, false), 0);
        // The file's own lines replace the defaults.
        let own = parse(&format!(
            "{DEFAULT_BINDINGS}Wheel.A = G\nRadio.RB = Period\n"
        ))
        .unwrap();
        let pad = |vks: &[u8]| pad_for(&held(vks), &own, VehicleSeat::None, true, false).buttons;
        assert_eq!(pad(&[VK_TAB, b'G']), LEFT_SHOULDER | A);
        assert_eq!(pad(&[VK_TAB, VK_WHEEL_UP]), LEFT_SHOULDER);
        assert_eq!(pad(&[VK_LEFT, 0xBE]), LEFT | RIGHT_SHOULDER);
        assert!(parse("Wheel.MoveUp = W\n").is_err());
        assert!(parse("Radio.Nothing = W\n").is_err());
    }

    #[test]
    fn the_mouse_flicks_the_radio_menu_one_step_at_a_time() {
        let (sens, pulse) = (DEFAULT_WHEEL_SENS, 50_000);
        let mut w = WheelStick::new();
        // Up 100 counts: not yet a step; 30 more: up, held for the pulse.
        assert_eq!(w.flicked(0, -100, sens, 0, pulse), (0.0, 0.0));
        assert_eq!(w.flicked(0, -30, sens, 1_000, pulse), (0.0, 1.0));
        assert_eq!(w.flicked(0, -500, sens, 40_000, pulse), (0.0, 1.0));
        // Then let go, whatever the mouse does in the pause.
        assert_eq!(w.flicked(0, -500, sens, 60_000, pulse), (0.0, 0.0));
        // The motion in the pause made no step; a new flick down does.
        assert_eq!(w.flicked(0, 0, sens, 110_000, pulse), (0.0, 0.0));
        assert_eq!(w.flicked(10, 200, sens, 120_000, pulse), (0.0, -1.0));
        // Sideways, after the pause: right.
        assert_eq!(w.flicked(200, 20, sens, 230_000, pulse), (1.0, 0.0));
    }

    #[test]
    fn the_mouse_wheel_moves_through_the_phone() {
        let b = parse(DEFAULT_BINDINGS).unwrap();
        let pad = |vk, menu| pad_in(&held(&[vk]), &b, VehicleSeat::None, menu, false).buttons;
        assert_eq!(pad(VK_WHEEL_UP, Menu::Phone), UP);
        assert_eq!(pad(VK_WHEEL_DOWN, Menu::Phone), DOWN);
        assert_eq!(pad(VK_WHEEL_UP, Menu::None), 0);
        // The arrows stay the D-pad.
        assert_eq!(pad(VK_UP, Menu::Phone), UP);
        let own = parse(&format!("{DEFAULT_BINDINGS}Phone.A = Mouse4\n")).unwrap();
        let mouse4 = held(&[VK_MOUSE4]);
        let pad = pad_in(&mouse4, &own, VehicleSeat::None, Menu::Phone, false);
        assert_eq!(pad.buttons, A);
    }

    #[test]
    fn pause_keys_press_their_button_only_in_the_pause_menu() {
        let b = parse("RB = Q\nY = E\nPause.LB = Q\nPause.RB = E\n").unwrap();
        assert_eq!(b.pause_buttons, vec![(b'Q', LEFT_SHOULDER), (b'E', RIGHT_SHOULDER)]);
        let q = [KeyState { virtual_key: b'Q', ..Default::default() }];
        let e = [KeyState { virtual_key: b'E', ..Default::default() }];
        assert_eq!(pad_in(&q, &b, VehicleSeat::None, Menu::Pause, true).buttons, LEFT_SHOULDER);
        assert_eq!(pad_in(&e, &b, VehicleSeat::None, Menu::Pause, true).buttons, RIGHT_SHOULDER);
        assert_eq!(pad_in(&q, &b, VehicleSeat::None, Menu::None, true).buttons, RIGHT_SHOULDER);
        assert_eq!(pad_in(&e, &b, VehicleSeat::None, Menu::None, true).buttons, Y);
    }

    #[test]
    fn mouse_stick_keys_are_read() {
        let b = parse("MouseStick = Mouse4, X\n").unwrap();
        assert_eq!(b.mouse_stick, vec![VK_MOUSE4, b'X']);
        // The right stick's prompts name the MouseStick key.
        let bound = bound_controls(&b);
        assert!(bound.contains(&(PadControl::RightStickDown, vec![VK_MOUSE4, b'X'])));
        assert!(!bound_controls(&parse("A = Space\n").unwrap()).iter().any(|(c, _)| *c == PadControl::RightStickDown));
        assert!(b.buttons.is_empty());
        assert!(parse("MouseStick = Nothing\n").is_err());
    }

    #[test]
    fn a_long_key_holds_its_button_past_a_short_press() {
        let b = parse("Long.View = V\nLongMs = 700\n").unwrap();
        assert_eq!(b.long_buttons, vec![(b'V', VIEW)]);
        assert_eq!(b.mouse.long_ms, 700);
        assert!(parse("LongMs = 50\n").is_err());
        assert!(parse("Long.Nothing = V\n").is_err());
        let mut st = (0, [0; 32]);
        let hold = 700_000;
        // Pressed at 1 ms and let go at 50 ms: View stays down until 701 ms.
        assert_eq!(long_press(VIEW, &mut st, 1_000, hold), VIEW);
        assert_eq!(long_press(0, &mut st, 50_000, hold), VIEW);
        assert_eq!(long_press(0, &mut st, 700_000, hold), VIEW);
        assert_eq!(long_press(0, &mut st, 701_000, hold), 0);
        // Held down throughout: one press, not a new one each frame.
        assert_eq!(long_press(VIEW, &mut st, 800_000, hold), VIEW);
        assert_eq!(long_press(VIEW, &mut st, 2_000_000, hold), 0);
    }

    #[test]
    fn drive_by_fire_comes_in_taps() {
        let tap = 80_000;
        // Pressed at once, let go after one tap, again after the pause.
        assert!(drive_fire_down(0, tap));
        assert!(drive_fire_down(79_999, tap));
        assert!(!drive_fire_down(80_000, tap));
        assert!(!drive_fire_down(159_999, tap));
        assert!(drive_fire_down(160_000, tap));
        // 0: held as long as the button.
        assert!(drive_fire_down(5_000_000, 0));
        assert!(!MouseSettings::default().drive_right_button);
        assert!(parse("MouseDriveRightButton = on\n").unwrap().mouse.drive_right_button);
        let b = parse("TapButtons = X, lb\nTapMs = 120\n").unwrap();
        assert_eq!(b.mouse.tap_buttons, X | LEFT_SHOULDER);
        assert_eq!(b.mouse.tap_ms, 120);
        assert_eq!(MouseSettings::default().tap_buttons, 0);
        assert!(parse("TapButtons = Z\n").is_err());
        assert!(parse("TapMs = 5\n").is_err());
        let b = parse("MouseDriveFireTapMs = 0\n").unwrap();
        assert_eq!(b.mouse.drive_fire_tap_ms, 0);
        assert_eq!(MouseSettings::default().drive_fire_tap_ms, 80);
        assert!(parse("MouseDriveFireTapMs = 5\n").is_err());
    }

    #[test]
    fn wheel_notches_become_separate_presses() {
        let mut w = WheelPulse::new();
        let pulse = 50_000;
        // Two notches up at once: pressed, let go, pressed, let go.
        assert_eq!(w.step(240, 0, pulse), Some(VK_WHEEL_UP));
        assert_eq!(w.step(0, 40_000, pulse), Some(VK_WHEEL_UP));
        assert_eq!(w.step(0, 50_000, pulse), None);
        assert_eq!(w.step(0, 99_000, pulse), None);
        assert_eq!(w.step(0, 100_000, pulse), Some(VK_WHEEL_UP));
        assert_eq!(w.step(0, 150_000, pulse), None);
        assert_eq!(w.step(0, 300_000, pulse), None);
        // A smooth-scrolling wheel: a notch's worth in parts.
        assert_eq!(w.step(-60, 400_000, pulse), None);
        assert_eq!(w.step(-60, 401_000, pulse), Some(VK_WHEEL_DOWN));
        // Turning back drops the notches still to press, and at most 3 wait.
        let mut w = WheelPulse::new();
        assert_eq!(w.step(120 * 10, 0, pulse), Some(VK_WHEEL_UP));
        assert_eq!(w.pending, WheelPulse::MAX_PENDING - 1);
        w.step(-120, 10_000, pulse);
        assert_eq!(w.pending, -1);
    }

    #[test]
    fn the_mouse_is_the_right_stick_while_the_camera_is_still() {
        // No hook (never asked): never.
        assert!(!camera_still(0, 10_000_000));
        // Asked 100 ms ago: the camera has it; 200 ms: still.
        assert!(!camera_still(1_000_000, 1_100_000));
        assert!(camera_still(1_000_000, 1_200_000));
        // The point circles with the mouse and stays on the edge.
        let mut s = WheelStick::new();
        assert_eq!(s.moved(300, 0, 0.004), (1.0, 0.0));
        let (x, y) = s.moved(-250, -250, 0.004);
        assert!(x.abs() < 0.01 && (y - 1.0).abs() < 0.01, "{x} {y}");
    }

    #[test]
    fn piloting_has_gta_v_pc_keys() {
        let key = |scan_code, virtual_key| KeyState { scan_code, virtual_key, ..Default::default() };
        let on_foot = |keys: &[KeyState]| stand_in_pad(keys, VehicleSeat::None, Menu::None);
        let w = [key(0x11, b'W')];
        let p = aircraft_pad(on_foot(&w), &w);
        assert_eq!((p.right_trigger, p.left_trigger, p.left_y), (1.0, 0.0, 0.0));
        let s = [key(0x1F, b'S')];
        let p = aircraft_pad(on_foot(&s), &s);
        assert_eq!((p.right_trigger, p.left_trigger, p.left_y), (0.0, 1.0, 0.0));
        let a = [key(0x1E, b'A')];
        let p = aircraft_pad(on_foot(&a), &a);
        assert_eq!((p.buttons & LEFT_SHOULDER, p.left_x), (LEFT_SHOULDER, 0.0));
        let d = [key(0x20, b'D')];
        assert_ne!(aircraft_pad(on_foot(&d), &d).buttons & RIGHT_SHOULDER, 0);
        let num = [key(0x48, VK_NUMPAD8), key(0x4D, VK_NUMPAD6)];
        let p = aircraft_pad(on_foot(&num), &num);
        assert_eq!((p.left_y, p.left_x), (1.0, 1.0));
        let num = [key(0x4C, VK_NUMPAD5), key(0x4B, VK_NUMPAD4)];
        let p = aircraft_pad(on_foot(&num), &num);
        assert_eq!((p.left_y, p.left_x), (-1.0, -1.0));
    }

    #[test]
    fn driving_w_is_the_throttle() {
        let w = [KeyState {
            scan_code: 0x11,
            virtual_key: b'W',
            ..Default::default()
        }];
        let on_foot = stand_in_pad(&w, VehicleSeat::None, Menu::None);
        assert_eq!((on_foot.left_y, on_foot.right_trigger), (1.0, 0.0));
        let driving = stand_in_pad(&w, VehicleSeat::Driver, Menu::None);
        assert_eq!((driving.left_y, driving.right_trigger), (0.0, 1.0));
    }
}
