use gilrs::{Axis, Button, Event, EventType, Gilrs};
use launcher_core::GlyphStyle;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tracing::{debug, info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Controller,
    Pointer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    PrevTab,
    NextTab,
    ContextMenu,
    Search,
    QuickPower,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControllerBrand {
    Xbox,
    PlayStation,
    SteamDeck,
    #[default]
    Generic,
}

impl ControllerBrand {
    pub fn resolve(self, preference: GlyphStyle) -> ControllerBrand {
        match preference {
            GlyphStyle::Auto => self,
            GlyphStyle::Xbox => ControllerBrand::Xbox,
            GlyphStyle::PlayStation => ControllerBrand::PlayStation,
            GlyphStyle::SteamDeck => ControllerBrand::SteamDeck,
        }
    }

    pub fn confirm_label(self) -> &'static str {
        match self {
            ControllerBrand::PlayStation => "Cross",
            _ => "A",
        }
    }

    pub fn back_label(self) -> &'static str {
        match self {
            ControllerBrand::PlayStation => "Circle",
            _ => "B",
        }
    }

    pub fn context_label(self) -> &'static str {
        match self {
            ControllerBrand::PlayStation => "Square",
            _ => "X",
        }
    }

    pub fn search_label(self) -> &'static str {
        match self {
            ControllerBrand::PlayStation => "Triangle",
            _ => "Y",
        }
    }

    pub fn prev_tab_label(self) -> &'static str {
        match self {
            ControllerBrand::PlayStation => "L1",
            _ => "LB",
        }
    }

    pub fn next_tab_label(self) -> &'static str {
        match self {
            ControllerBrand::PlayStation => "R1",
            _ => "RB",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            ControllerBrand::PlayStation => "Options",
            ControllerBrand::SteamDeck => "Menu",
            _ => "Menu",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ControllerStatus {
    pub connected_count: usize,
    pub active_name: Option<String>,
    pub brand: ControllerBrand,
}

#[derive(Debug, Clone)]
pub enum GamepadEvent {
    Action(NavAction),
    StatusChanged(ControllerStatus),
}

pub fn detect_brand(name: &str, vendor_id: Option<u16>) -> ControllerBrand {
    let lower = name.to_ascii_lowercase();
    if vendor_id == Some(0x28de)
        || lower.contains("steam deck")
        || lower.contains("steam virtual")
        || lower.contains("valve")
    {
        ControllerBrand::SteamDeck
    } else if vendor_id == Some(0x054c)
        || lower.contains("playstation")
        || lower.contains("dualsense")
        || lower.contains("dualshock")
        || lower.contains("ps4")
        || lower.contains("ps5")
    {
        ControllerBrand::PlayStation
    } else if vendor_id == Some(0x045e)
        || lower.contains("xbox")
        || lower.contains("xinput")
    {
        ControllerBrand::Xbox
    } else {
        ControllerBrand::Generic
    }
}

#[derive(Debug, Clone, Copy)]
struct RepeatState {
    next_fire: Instant,
    repeats: u32,
}

#[derive(Debug, Default)]
struct StickState {
    x: f32,
    y: f32,
    dir: Option<NavAction>,
}

const STICK_DEADZONE: f32 = 0.42;
const INITIAL_REPEAT_DELAY: Duration = Duration::from_millis(340);
const FAST_REPEAT_DELAY: Duration = Duration::from_millis(120);
const TURBO_REPEAT_DELAY: Duration = Duration::from_millis(75);

pub struct GamepadManager {
    tx: broadcast::Sender<GamepadEvent>,
    _thread: Option<std::thread::JoinHandle<()>>,
}

impl GamepadManager {
    pub fn start() -> Self {
        let (tx, _) = broadcast::channel(128);
        let thread_tx = tx.clone();
        let handle = std::thread::Builder::new()
            .name("gamepad-poll".into())
            .spawn(move || poll_loop(thread_tx))
            .ok();
        Self {
            tx,
            _thread: handle,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GamepadEvent> {
        self.tx.subscribe()
    }
}

fn poll_loop(tx: broadcast::Sender<GamepadEvent>) {
    let mut gilrs = match Gilrs::new() {
        Ok(g) => g,
        Err(err) => {
            warn!("Gamepad initialization failed (running without controller support): {err}");
            return;
        }
    };

    let mut dpad_held: HashMap<NavAction, RepeatState> = HashMap::new();
    let mut sticks: HashMap<gilrs::GamepadId, StickState> = HashMap::new();
    let mut last_status = compute_status(&gilrs);
    let _ = tx.send(GamepadEvent::StatusChanged(last_status.clone()));
    info!(
        "Gamepad polling started ({} controller(s) connected)",
        last_status.connected_count
    );

    loop {
        let now = Instant::now();
        let mut status_dirty = false;

        while let Some(Event { id, event, .. }) = gilrs.next_event() {
            match event {
                EventType::Connected => {
                    debug!("Controller connected: {}", gilrs.gamepad(id).name());
                    status_dirty = true;
                }
                EventType::Disconnected => {
                    debug!("Controller disconnected: {:?}", id);
                    sticks.remove(&id);
                    dpad_held.clear();
                    status_dirty = true;
                }
                EventType::ButtonPressed(button, _) => {
                    status_dirty = true;
                    if let Some(dir) = button_to_direction(button) {
                        let _ = tx.send(GamepadEvent::Action(dir));
                        dpad_held.insert(
                            dir,
                            RepeatState {
                                next_fire: now + INITIAL_REPEAT_DELAY,
                                repeats: 0,
                            },
                        );
                    } else if let Some(action) = button_to_action(button) {
                        let _ = tx.send(GamepadEvent::Action(action));
                    }
                }
                EventType::ButtonReleased(button, _) => {
                    if let Some(dir) = button_to_direction(button) {
                        dpad_held.remove(&dir);
                    }
                }
                EventType::AxisChanged(axis, value, _) => {
                    let entry = sticks.entry(id).or_default();
                    match axis {
                        Axis::LeftStickX => entry.x = value,
                        Axis::LeftStickY => entry.y = value,
                        Axis::DPadX => {
                            if value < -0.5 {
                                trigger_stick_dir(&tx, &mut dpad_held, entry, Some(NavAction::Left), now);
                            } else if value > 0.5 {
                                trigger_stick_dir(&tx, &mut dpad_held, entry, Some(NavAction::Right), now);
                            } else {
                                trigger_stick_dir(&tx, &mut dpad_held, entry, None, now);
                            }
                            continue;
                        }
                        Axis::DPadY => {
                            if value > 0.5 {
                                trigger_stick_dir(&tx, &mut dpad_held, entry, Some(NavAction::Up), now);
                            } else if value < -0.5 {
                                trigger_stick_dir(&tx, &mut dpad_held, entry, Some(NavAction::Down), now);
                            } else {
                                trigger_stick_dir(&tx, &mut dpad_held, entry, None, now);
                            }
                            continue;
                        }
                        _ => continue,
                    }

                    let new_dir = stick_direction(entry.x, entry.y);
                    trigger_stick_dir(&tx, &mut dpad_held, entry, new_dir, now);
                }
                _ => {}
            }
        }

        if status_dirty {
            let status = compute_status(&gilrs);
            if status != last_status {
                last_status = status.clone();
                let _ = tx.send(GamepadEvent::StatusChanged(status));
            }
        }

        // Process key-repeat acceleration for held D-Pad or analog stick directions.
        for (dir, state) in dpad_held.iter_mut() {
            if now >= state.next_fire {
                let _ = tx.send(GamepadEvent::Action(*dir));
                state.repeats = state.repeats.saturating_add(1);
                let interval = if state.repeats >= 6 {
                    TURBO_REPEAT_DELAY
                } else {
                    FAST_REPEAT_DELAY
                };
                state.next_fire = now + interval;
            }
        }

        std::thread::sleep(Duration::from_millis(8));
    }
}

fn trigger_stick_dir(
    tx: &broadcast::Sender<GamepadEvent>,
    held: &mut HashMap<NavAction, RepeatState>,
    stick: &mut StickState,
    new_dir: Option<NavAction>,
    now: Instant,
) {
    if stick.dir == new_dir {
        return;
    }
    if let Some(prev) = stick.dir {
        held.remove(&prev);
    }
    stick.dir = new_dir;
    if let Some(dir) = new_dir {
        let _ = tx.send(GamepadEvent::Action(dir));
        held.insert(
            dir,
            RepeatState {
                next_fire: now + INITIAL_REPEAT_DELAY,
                repeats: 0,
            },
        );
    }
}

fn stick_direction(x: f32, y: f32) -> Option<NavAction> {
    if x.abs() < STICK_DEADZONE && y.abs() < STICK_DEADZONE {
        return None;
    }
    if x.abs() >= y.abs() {
        if x > 0.0 {
            Some(NavAction::Right)
        } else {
            Some(NavAction::Left)
        }
    } else if y > 0.0 {
        Some(NavAction::Up)
    } else {
        Some(NavAction::Down)
    }
}

fn button_to_direction(button: Button) -> Option<NavAction> {
    match button {
        Button::DPadUp => Some(NavAction::Up),
        Button::DPadDown => Some(NavAction::Down),
        Button::DPadLeft => Some(NavAction::Left),
        Button::DPadRight => Some(NavAction::Right),
        _ => None,
    }
}

fn button_to_action(button: Button) -> Option<NavAction> {
    match button {
        Button::South => Some(NavAction::Confirm),
        Button::East => Some(NavAction::Back),
        Button::West => Some(NavAction::ContextMenu),
        Button::North => Some(NavAction::Search),
        Button::LeftTrigger => Some(NavAction::PrevTab),
        Button::RightTrigger => Some(NavAction::NextTab),
        Button::Start | Button::Mode => Some(NavAction::QuickPower),
        _ => None,
    }
}

fn compute_status(gilrs: &Gilrs) -> ControllerStatus {
    let mut connected_count = 0usize;
    let mut active_name = None;
    let mut brand = ControllerBrand::Generic;

    for (_id, gamepad) in gilrs.gamepads() {
        if gamepad.is_connected() {
            connected_count += 1;
            if active_name.is_none() {
                let name = gamepad.name().to_string();
                brand = detect_brand(&name, gamepad.vendor_id());
                active_name = Some(name);
            }
        }
    }

    ControllerStatus {
        connected_count,
        active_name,
        brand,
    }
}
