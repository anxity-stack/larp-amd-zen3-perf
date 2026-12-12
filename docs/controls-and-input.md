# Controls, Mouse & Keyboard, DualSense & Trainer Guide

---

## 1. Mouse & Keyboard (`LARP_CONTROLS=auto|mnk|pad`)

Stock `larp` only supported keyboard-as-gamepad buttons with no mouse input. Our **Enhanced Fork (v2+)** adds Raw Input (`WM_INPUT`) mouse camera look, mouse triggers, scroll-wheel cycling, PC keyboard key-cap prompts, and customizable `controls.ini` keybinds.

### Capturing & Releasing the Mouse
- **Capture mouse:** Wait for startup shader compilation to finish, then **left-click inside the game window** (when no controller is active, or anytime when `LARP_CONTROLS=mnk`).
- **Release mouse:** Press **`F10`** (opens the settings overlay) or **`Alt+Tab`** out of the window.

### Default PC Keyboard & Mouse Bindings

| Action | Default Key / Mouse Button | Xbox Equivalent |
|---|---|---|
| **Move / Steer** | `W` `A` `S` `D` | Left Stick |
| **Camera Look / Aim** | **Mouse Movement** *(or `I` `J` `K` `L`)* | Right Stick |
| **Shoot / Accelerate (Gas)** | **Left Mouse Button** *(or `X`)* | Right Trigger (`RT`) |
| **Aim / Brake / Reverse** | **Right Mouse Button** *(or `Z`)* | Left Trigger (`LT`) |
| **Sprint** | `Left Shift` | `A` |
| **Confirm / Accept** | `Enter` | `A` |
| **Jump / Handbrake** | `Space` | `X` |
| **Reload / Cancel / Back** | `R` / `Backspace` | `B` |
| **Enter / Exit Vehicle** | `F` | `Y` |
| **Interact / Context** | `E` | D-Pad Right |
| **Weapon Wheel** | `Tab` / **Mouse Side Button 4** | Left Bumper (`LB`) |
| **Take Cover** | `Q` / **Mouse Side Button 5** | Right Bumper (`RB`) |
| **Cycle Weapons / D-Pad Left-Right** | **Mouse Scroll Wheel** | D-Pad Left / Right |
| **Crouch / Stealth** | `Left Ctrl` | Left Stick Click (`L3`) |
| **Look Behind** | `C` / **Middle Mouse Click** | Right Stick Click (`R3`) |
| **Phone / D-Pad** | `1` `2` `3` `4` *(or Arrow Keys)* | D-Pad Up / Down / Left / Right |
| **Camera Mode / View** | `V` (`Long.View = V`: a press holds View, which GTA VI's camera change needs; a tap of View opens its map) | View held |
| **Pause / Map** | `Esc` / `P` / `M` | Menu / Start |
| **Larp Settings Menu** | **`F10`** | — |
| **Larp Performance Overlay** | **`F9`** | — |
| **Borderless Window Toggle** | **`Alt + Enter`** | — |

### Customizing Keybinds & Sensitivity (`controls.ini`)
`controls.ini` is **optional** (defaults work automatically without creating it). To customize bindings or sensitivity:
1. Copy [`docs/controls.example.ini`](controls.example.ini) into your main **`Larp\`** folder and rename it to **`controls.ini`** (next to `options.ini`).
2. Edit any key or sensitivity value and restart the game.

### Native mouse camera (`darner_mouse = on`): settings in `bindings.ini`

With `darner_mouse = on` (`options.ini`, the F10 menu, or `LARP_MNK=1`) the mouse turns the
game's camera directly, as the PC GTA games do: Windows raw input counts times a
sensitivity, with no stick emulation, no deadzone, no acceleration and no smoothing.
Keys and these settings come from `bindings.ini` beside `series-x.cmd` (read at the start).
Every line is optional; a wrong value makes the whole file fall back to the defaults (logged
in `logs\play.log`).

| Setting | Default | Meaning |
|---|---|---|
| `MouseSensitivity` | `0.0015` | Radians the camera turns per mouse count (times the game's own zoom scale when zoomed in). `[` and `]` change it by 15% while playing; the log prints the new value to copy here. `LARP_MOUSE_SENS` overrides. |
| `MouseAimScale` | `1.0` | Times the sensitivity while aiming (right mouse / LT held) on foot or as a passenger (0.05 to 10). |
| `MouseVehicleScale` | `1.0` | Times the sensitivity in a car's driver or passenger seat. |
| `MouseAircraftScale` | `1.0` | Times the sensitivity piloting a helicopter or plane. |
| `MouseInvertX` | `off` | Mouse right turns the camera left. |
| `MouseInvertY` | `off` | Mouse up looks down. `LARP_MOUSE_INVERT_Y=1` overrides. |
| `MouseWheelInvert` | `off` | Swap `WheelUp` and `WheelDown`. |
| `MouseWheelPulseMs` | `50` | How long one wheel notch holds its button, and the pause before the next (10 to 500). Keep it above one frame (33 ms at 30 fps). |
| `MouseRadialSensitivity` | `0.004` | The weapon wheel's stick per mouse count (0.0005 to 0.1; `LARP_WHEEL_SENS` overrides it). While the wheel is open the mouse moves a point inside the stick's circle, as in GTA V: it stays where you leave it, selects once it is 70 counts from the middle, and goes back to the middle when the wheel closes. Lower it if the selection jumps between sectors, raise it to select with less motion. |
| `MouseDriveFireTapMs` | `80` | Driving, left mouse (RB, drive-by fire) held presses RB in taps this long with as long a pause between, because GTA VI opens a wheel while RB is held. `0` holds RB as long as the button (10 to 200, or 0). |
| `MouseRawThread` | `on` | Read the raw mouse on a thread of its own, so a frame's motion reaches the camera that frame instead of whenever the game's window messages are handled. `off` goes back to the window's messages. |

Bindings can also name `Mouse4`, `Mouse5` (side buttons), `WheelUp` and `WheelDown`, and
`Drive.<button> = keys` binds keys for the driver's seat only (the key then does nothing else
while driving).

While a radial wheel is open, two more sets apply (a key in them does nothing else then):

| Wheel | Held open with | Section | Default with no line of that section |
|---|---|---|---|
| Radio | D-pad left (in a car: hold `,` or `Left`) | `Radio.<button> = keys` | `E` and wheel down = RB (next station), `Q` and wheel up = LB (previous station) |
| Weapons and items | LB (`Tab`) | `Wheel.<button> = keys` | `E` = A (use the item: a mask, ...), wheel down = RB, wheel up = LB |

GTA VI steps through the radio's stations with LB and RB. The radio menu is a row of stations,
not a wheel: there the mouse flicks the right stick, one step for each 125 counts of motion
(at the default `MouseRadialSensitivity`), held for `MouseWheelPulseMs` and then let go. A
flick up or down switches Vehicle, Radio and On Demand; a flick sideways steps a station.
`Space` (A) turns the radio off.

In any wheel, left and right mouse are RT and LT in every seat (the weapon wheel steps
through a slot's weapons with them, as its LMB / RMB prompts show), and every click is held
at least 60 ms so the game sees it.

In the pilot's seat of a plane or a helicopter (`AircraftKeys = on`, the default), the keys
are GTA V PC's: `W` / `S` throttle (RT / LT), `A` / `D` yaw (LB / RB), numpad `8` / `5` nose
down / up and `4` / `6` roll (the left stick, num lock on); the mouse buttons stop pressing
the triggers, which piloting are the throttle. larp tells the pilot's seat from the vehicle's
type: the log's `vehicle seat changed` line shows `veh_type`, and if a plane or a helicopter
shows as `seat=Driver`, put its numbers in `LARP_AIRCRAFT_TYPES` (for example
`LARP_AIRCRAFT_TYPES=1,5,6` in `tools-zen3\extra-env.txt`).

When the camera holds still (the game has not asked larp's camera hook for the mouse for
200 ms, as in the hotwiring minigame, whose right ring is the right stick), the mouse is the
right stick, as in the weapon wheel: it moves a point inside the stick's circle, so circling
the mouse circles the stick. The log says `the camera is still; the mouse is the right stick`
and `the camera takes the mouse again`. `I` / `J` / `K` / `L` press the right stick too.

GTA VI opens the weapon wheel when X is held. With `TapButtons = X` (and `TapMs`, 30 to
500, default 100), a key that presses X gives it only a tap that long on foot, however long
the key is held, so holding the melee key (`X = R`) fights instead of opening the wheel.

While the phone is open, `Phone.<button> = keys` binds keys there; with no such line, the
mouse wheel moves through it as the D-pad does (wheel up = D-pad up, down = D-pad down).
The phone is recognised by guessed names of its HUD component: if larp's log never says
`mouse and keyboard: phone open=true`, start once with `LARP_HUD_TRACE=1` (for example in
`tools-zen3\extra-env.txt`); the log then names each HUD component that shows or hides
(`HUD: shown hash=...`), which is how the phone's and the map's are found. Whether the bumpers also step
through the weapon wheel's items is not confirmed; `Space` (A) still uses an item too.

Example, in the style of GTA V on PC:

```ini
MouseAimScale = 0.75
DpadLeft = Left, WheelUp      ; wheel cycles like the d-pad
DpadRight = Right, WheelDown
LB = Tab, Mouse4
Drive.RB = Space              ; Space presses RB (GTA V's pad handbrake) while driving
```

### The world map with the mouse (`darner_mouse = on`)

On the map (P, or from the pause menu) the mouse is let go and drives the map as on PC:

| Mouse | On the map |
|---|---|
| Move | The map's cursor ring follows the pointer (the Windows arrow hides over the map) |
| Left click | A waypoint where the cursor is, or the blip under it (A) |
| Left or middle drag | Pans the map under the cursor |
| Wheel | Zooms around the cursor; in an interior, wheel down leaves the interior view |
| Right click | Back (B) |
| Middle click | X |
| Mouse4 / Mouse5 | LB / RB |

Switches: `LARP_MAP_MOUSE=0` turns it off; `LARP_MAP_MOUSE=wheel` keeps only the wheel zoom (the mouse stays captured, no cursor); `LARP_MAP_DRAG_SENS` (default 2.5), `LARP_MAP_DRAG_INVERT=1` and `LARP_MAP_WHEEL_INVERT=1`. Game build 1.0.2.1 only. Ported from upstream larp's `mapmouse` (from Darner, TrustNo1).

### Compared with GTA V and GTA IV on PC (`darner_mouse = on`)

larp's keys press the Xbox pad, so a GTA V PC key can only be copied where the pad
button does the same thing in GTA VI. **Same**: larp already matches. **Now default**:
changed in larp's built-in defaults (used when there is no `bindings.ini`; an existing
`bindings.ini` wins, so add the line there yourself). **Proposal**: the pad button's
meaning in GTA VI is not confirmed, so the line is in
[`bindings.example.ini`](bindings.example.ini), commented out. **No pad equivalent**:
nothing on the Xbox pad to press.

| Context | Action | GTA V PC (GTA IV PC) | larp default | Status |
|---|---|---|---|---|
| On foot | Move | `W` `A` `S` `D` | `W` `A` `S` `D` (left stick) | Same |
| On foot | Look | Mouse | Mouse (camera, 1:1) | Same |
| On foot | Sprint | `Left Shift` | `Shift` (A) | Same |
| On foot | Jump | `Space` | `Space` (X) | Same |
| On foot | Enter / exit vehicle | `F` | `F` (Y) | Same |
| On foot | Reload / light melee | `R` | `R` (B) | Same |
| On foot | Take cover | `Q` | `Q` (RB) | Same |
| On foot | Weapon wheel (hold) | `Tab` | `Tab` (LB) | Same |
| On foot | Stealth / crouch | `Left Ctrl` (IV: `C`) | `Ctrl` (LS click) | Same as V |
| On foot | Look behind | `C` | middle mouse (RS click); `C` fired (RT) | **Now default**: `C` = RS |
| On foot | Camera view | `V` | `V` (View) | Same |
| On foot | Phone | `Up` | `Up` (D-pad up) | Same |
| On foot | Context action / pick up | `E` | `E` (RB, from Darner's table) | Differs: proposal `E` = D-pad right |
| On foot | Next / previous weapon | Mouse wheel | none | Proposal: wheel = D-pad left/right |
| On foot | Weapon slots | `1` to `9` | `1` to `4` unbound | No pad equivalent |
| On foot | Special ability | `Caps Lock` | none | Proposal: `Caps` on both LS and RS (L3+R3 on the pad) |
| On foot | Character switch (hold) | `Left Alt` | none | Proposal: `Alt` = D-pad down |
| Aiming | Aim / fire | Right / left mouse | Right / left mouse (LT / RT) | Same |
| Aiming | Next / previous weapon | Mouse wheel | none | Proposal, as on foot |
| Driving | Throttle / brake, reverse | `W` / `S` | `W` / `S` (RT / LT) | Same |
| Driving | Steer | `A` / `D` | `A` / `D` | Same |
| Driving | Handbrake | `Space` | left mouse (RB); `Space` = X | Proposal: `Drive.RB = Space` |
| Driving | Horn | `E` | `Ctrl` (LS click) | Proposal: `Drive.LS = E` |
| Driving | Headlights | `H` | `H` (RS click, Darner's table) | Differs: proposal `Drive.DpadRight = H` |
| Driving | Next / previous radio station | `.` / `,`, mouse wheel | in the radio wheel: `E` / `Q`, mouse wheel (RB / LB) | **Now default** inside the wheel (`Radio.`) |
| Driving | Radio wheel (hold) | `Q` | D-pad left (`Left`; `,` with `Drive.DpadLeft = Comma`) | Differs: GTA VI opens it with D-pad left |
| Driving | Drive-by / vehicle weapon | Right / left mouse | right mouse = LB, left = RB (Darner) | Differs; left as Darner set it |
| Driving | Look behind | `C` | `C` (RS) | **Now default** |
| Driving | Exit vehicle | `F` | `F` (Y) | Same |
| Aircraft | Throttle up / down | `W` / `S` | `W` / `S` (RT / LT) | Same (`AircraftKeys = on`) |
| Aircraft | Yaw | `A` / `D` | `A` / `D` (LB / RB) | Same |
| Aircraft | Pitch / roll | Numpad `8` `5` / `4` `6` | Numpad `8` `5` / `4` `6` (left stick; num lock on) | Same; the mouse buttons leave the throttle alone |
| Menus | Pause | `Esc`, `P` | `Esc` (Menu) | **Now default**: `P` = Menu too |
| Menus | Accept / back | `Enter` / `Backspace`, `Esc` | `Enter` (A) / `Backspace` (B) | Same |
| Menus | Map | from the pause menu | from the pause menu | Same |
| Menus | Interaction menu (hold) | `M` | none | Proposal: `M` = View (Back held) |

Aircraft could take the GTA V layout once there is a pilot-only binding section like
`Drive.`; that is not in this change.

### The mouse as the right stick (`MouseStick = keys`)

`MouseStick = Mouse4, X` in `bindings.ini`: while one of these keys is held, the mouse moves the right stick instead of the camera (the point stays where the mouse leaves it; let go and the stick centres). For GTA VI's stick minigames (picking a lock, the arcs drawn around R) where the camera still takes the mouse. The keys press nothing else while held. Without a hold, I / J / K / L push the right stick too.

### Keys in the pause menu (`Pause.<button> = keys`)

`Pause.LB = Q` and `Pause.RB = E`: while the title's pause menu (or another menu that pauses it) is open, Q and E switch its tabs (LB, RB) and press nothing else; in the world Q stays cover and E interact. None by default. A right-stick prompt shows the `MouseStick` key's cap (M4) where one is bound.

### Long presses (`Long.<button> = keys`)

`Long.View = V` in `bindings.ini`: one press of V holds the pad's View for `LongMs` (700 ms; 200 to 2000), so a tap of the key does what GTA VI does on the button held. GTA VI changes the camera on View held and opens the map on View tapped, so `View = M` (map) and `Long.View = V` (camera) live side by side. Any pad button works the same way; the keys are left out of everything else while nothing is open over the world.

### Showing PC Key-Cap Button Prompts In-Game
To replace in-game Xbox controller icons with PC Keyboard key caps, set in `Larp\bin\launch.ps1`:
```powershell
$env:LARP_PROMPTS = 'keys'
```

---

## 2. PlayStation DualSense / DualSense Edge / DualShock 4

Enhanced `larp.exe` includes **native HID support** over **both USB and Bluetooth** — no third-party remappers needed!

1. **Close DS4Windows and Steam completely** before launching! Both tools intercept or create virtual Xbox controllers that conflict with native HID polling.
2. Connect your DualSense or DualShock 4 via USB or Bluetooth and launch `series-s.cmd` or `series-x.cmd`.
3. **PlayStation Prompts** (`Cross`, `Circle`, `Square`, `Triangle`, `L1`–`R2`, `Touchpad`) activate **automatically** when `LARP_PROMPTS=auto` detects a PlayStation controller.
4. **Adaptive Triggers** (`LARP_DS_TRIGGERS=1`) are enabled by default in `launch.ps1`.
5. **Optional Customization** (in `Larp\bin\launch.ps1`):
   - `$env:LARP_DS_LIGHTBAR = 'FF0080'` (hex RGB color, or `'off'` to turn off the LED bar)
   - `$env:LARP_DS_TRIGGER_RUMBLE = '1'` (mirrors game rumble motors onto adaptive triggers)
   - `$env:LARP_PROMPTS = 'xbox'` (if you prefer Xbox ABXY icons on a PlayStation pad)

---

## 3. Native `mods\` Loader & Trainers (WorldSmith / Z-ROX / Kerosene)

Enhanced `larp.exe` loads `.dll` and `.asi` mods natively at startup — no `xinput1_4.dll` proxy needed:

1. Create a **`mods`** folder inside your `Larp\` folder (`Larp\mods\`).
2. Drop your trainer `.dll` or `.asi` (e.g., `worldsmith.dll`) into `Larp\mods\`.
3. **Z-ROX Controller Hold (`LARP_TRAINER=1`):** When `LARP_TRAINER=1` is set, `larp.exe` maps the shared Z-ROX memory page (`0x5A52_4F58_0000`) so navigating the Z-ROX menu on a gamepad pauses D-Pad / A / B / LB / RB inputs in-game automatically.
4. Set `$env:LARP_NO_MODS = '1'` if you want to temporarily boot with all mods disabled.
