//! Per-PC configuration model and TOML-compatible reader/writer for the port.
//!
//! Needs only the input crate, so it compiles fast and can be reused by
//! the launcher, renderer, input layer, and future in-game settings menu.

use nl_input::{Bindings, Device};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowMode {
    #[default]
    Windowed,
    Borderless,
    Fullscreen,
}

impl WindowMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Windowed => "windowed",
            Self::Borderless => "borderless",
            Self::Fullscreen => "fullscreen",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "windowed" => Some(Self::Windowed),
            "borderless" => Some(Self::Borderless),
            "fullscreen" => Some(Self::Fullscreen),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VsyncMode {
    Off,
    #[default]
    On,
    Half,
}

impl VsyncMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Half => "half",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "false" => Some(Self::Off),
            "on" | "true" => Some(Self::On),
            "half" => Some(Self::Half),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FpsCounter {
    #[default]
    Off,
    On,
    Dev,
}

impl FpsCounter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Dev => "dev",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "false" => Some(Self::Off),
            "on" | "true" => Some(Self::On),
            "dev" => Some(Self::Dev),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::On,
            Self::On => Self::Dev,
            Self::Dev => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GamepadLayout {
    #[default]
    Window,
    Corner,
    Swap,
}

impl GamepadLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Corner => "corner",
            Self::Swap => "swap",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "window" => Some(Self::Window),
            "corner" | "pip" => Some(Self::Corner),
            "swap" => Some(Self::Swap),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Window => Self::Corner,
            Self::Corner => Self::Swap,
            Self::Swap => Self::Window,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureFiltering {
    #[default]
    Game,
    Linear,
}

impl TextureFiltering {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Linear => "linear",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "game" | "auto" => Some(Self::Game),
            "linear" => Some(Self::Linear),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundMode {
    #[default]
    Run,
    Pause,
    Mute,
}

impl BackgroundMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Pause => "pause",
            Self::Mute => "mute",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "run" => Some(Self::Run),
            "pause" => Some(Self::Pause),
            "mute" => Some(Self::Mute),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Auto,
    En,
    Fr,
    Es,
    Pt,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::Pt => "pt",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "en" | "english" => Some(Self::En),
            "fr" | "french" => Some(Self::Fr),
            "es" | "spanish" => Some(Self::Es),
            "pt" | "portuguese" => Some(Self::Pt),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplaySettings {
    pub window_mode: WindowMode,
    pub vsync: VsyncMode,
    pub fps_counter: FpsCounter,
    /// `0` means uncapped; positive values cap frames per second.
    pub frame_cap: u32,
    /// Holds the game to its own speed and draws pictures between its frames
    /// for screens that show more.
    pub interpolation: bool,
    pub gamepad_layout: GamepadLayout,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            window_mode: WindowMode::Windowed,
            vsync: VsyncMode::On,
            fps_counter: FpsCounter::Off,
            frame_cap: 0,
            interpolation: true,
            gamepad_layout: GamepadLayout::Window,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsSettings {
    pub render_scale_percent: u32,
    pub gamepad_render_scale_percent: u32,
    pub sharpening_percent: u32,
    pub anisotropy: u32,
    pub texture_filtering: TextureFiltering,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            render_scale_percent: 100,
            gamepad_render_scale_percent: 100,
            sharpening_percent: 0,
            anisotropy: 1,
            texture_filtering: TextureFiltering::Game,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioSettings {
    pub master_volume: u32,
    pub music_volume: u32,
    pub effects_volume: u32,
    /// Preferred playback device name, or empty for the system default.
    pub output_device: String,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master_volume: 100,
            music_volume: 80,
            effects_volume: 100,
            output_device: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlSettings {
    /// Whose the keyboard and mouse are, from 1 to 5.
    pub keyboard_player: u32,
    pub vibration: bool,
    pub vibration_strength: u32,
    pub stick_deadzone_percent: u32,
    pub trigger_threshold_percent: u32,
    pub pointer_speed: u32,
    pub pointer_invert_y: bool,
    pub swap_a_b: bool,
    pub turn_to_point: bool,
    pub touchpad_pointer: bool,
    pub shake: bool,
    pub tilt_to_steer: bool,
}

impl Default for ControlSettings {
    fn default() -> Self {
        Self {
            keyboard_player: 1,
            vibration: true,
            vibration_strength: 100,
            stick_deadzone_percent: 15,
            trigger_threshold_percent: 50,
            pointer_speed: 100,
            pointer_invert_y: false,
            swap_a_b: false,
            turn_to_point: true,
            touchpad_pointer: true,
            shake: true,
            tilt_to_steer: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameSettings {
    pub background_mode: BackgroundMode,
    pub language: Language,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub display: DisplaySettings,
    pub graphics: GraphicsSettings,
    pub audio: AudioSettings,
    pub controls: ControlSettings,
    pub game: GameSettings,
    pub gamepad_bindings: Bindings,
    pub remote_bindings: Bindings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            display: DisplaySettings::default(),
            graphics: GraphicsSettings::default(),
            audio: AudioSettings::default(),
            controls: ControlSettings::default(),
            game: GameSettings::default(),
            gamepad_bindings: Bindings::gamepad(),
            remote_bindings: Bindings::remote(),
        }
    }
}

/// The sections that assign keys and buttons, each for one device.
const BINDING_SECTIONS: [(&str, Device); 4] = [
    ("gamepad_keys", Device::KeyboardAndMouse),
    ("gamepad_buttons", Device::Controller),
    ("remote_keys", Device::KeyboardAndMouse),
    ("remote_buttons", Device::Controller),
];

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn unquote(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

impl Settings {
    pub fn clamp(&mut self) {
        self.graphics.render_scale_percent = self.graphics.render_scale_percent.clamp(50, 800);
        self.graphics.gamepad_render_scale_percent =
            self.graphics.gamepad_render_scale_percent.clamp(50, 800);
        self.graphics.sharpening_percent = self.graphics.sharpening_percent.clamp(0, 100);
        self.graphics.anisotropy = self.graphics.anisotropy.clamp(1, 16);
        self.audio.master_volume = self.audio.master_volume.clamp(0, 100);
        self.audio.music_volume = self.audio.music_volume.clamp(0, 100);
        self.audio.effects_volume = self.audio.effects_volume.clamp(0, 100);
        self.controls.vibration_strength = self.controls.vibration_strength.clamp(0, 100);
        self.controls.stick_deadzone_percent = self.controls.stick_deadzone_percent.clamp(0, 90);
        self.controls.trigger_threshold_percent =
            self.controls.trigger_threshold_percent.clamp(0, 100);
        self.controls.pointer_speed = self.controls.pointer_speed.clamp(10, 300);
    }

    /// Disables settings that would desynchronize an online lockstep session.
    pub fn apply_online_lock(&mut self) {
        if self.game.background_mode == BackgroundMode::Pause {
            self.game.background_mode = BackgroundMode::Run;
        }
    }

    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        let mut section = String::new();
        for raw in text.lines() {
            let line = strip_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = name.trim().to_ascii_lowercase();
                continue;
            }
            let Some((key, raw_value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = unquote(raw_value);
            if let Some((name, device)) = BINDING_SECTIONS.iter().find(|s| s.0 == section) {
                let bindings = settings.bindings_mut(name);
                bindings.assign(*device, &key, value);
                continue;
            }
            match (section.as_str(), key.as_str()) {
                ("display", "window_mode") => {
                    if let Some(v) = WindowMode::parse(value) {
                        settings.display.window_mode = v;
                    }
                }
                ("display", "vsync") => {
                    if let Some(v) = VsyncMode::parse(value) {
                        settings.display.vsync = v;
                    }
                }
                ("display", "fps_counter") => {
                    if let Some(v) = FpsCounter::parse(value) {
                        settings.display.fps_counter = v;
                    }
                }
                ("display", "frame_cap") => {
                    if let Ok(v) = value.parse() {
                        settings.display.frame_cap = v;
                    }
                }
                ("display", "interpolation") => {
                    if let Some(v) = parse_bool(value) {
                        settings.display.interpolation = v;
                    }
                }
                ("display", "gamepad_layout") => {
                    if let Some(v) = GamepadLayout::parse(value) {
                        settings.display.gamepad_layout = v;
                    }
                }
                ("graphics", "render_scale_percent") => {
                    if let Ok(v) = value.parse() {
                        settings.graphics.render_scale_percent = v;
                    }
                }
                ("graphics", "gamepad_render_scale_percent") => {
                    if let Ok(v) = value.parse() {
                        settings.graphics.gamepad_render_scale_percent = v;
                    }
                }
                ("graphics", "sharpening_percent") => {
                    if let Ok(v) = value.parse() {
                        settings.graphics.sharpening_percent = v;
                    }
                }
                ("graphics", "anisotropy") => {
                    if let Ok(v) = value.parse() {
                        settings.graphics.anisotropy = v;
                    }
                }
                ("graphics", "texture_filtering") => {
                    if let Some(v) = TextureFiltering::parse(value) {
                        settings.graphics.texture_filtering = v;
                    }
                }
                ("audio", "master_volume") => {
                    if let Ok(v) = value.parse() {
                        settings.audio.master_volume = v;
                    }
                }
                ("audio", "music_volume") => {
                    if let Ok(v) = value.parse() {
                        settings.audio.music_volume = v;
                    }
                }
                ("audio", "effects_volume") => {
                    if let Ok(v) = value.parse() {
                        settings.audio.effects_volume = v;
                    }
                }
                ("audio", "output_device") => {
                    settings.audio.output_device = value.to_owned();
                }
                ("controls", "keyboard_player") => {
                    if let Ok(v) = value.parse() {
                        settings.controls.keyboard_player = v;
                    }
                }
                ("controls", "vibration") => {
                    if let Some(v) = parse_bool(value) {
                        settings.controls.vibration = v;
                    }
                }
                ("controls", "vibration_strength") => {
                    if let Ok(v) = value.parse() {
                        settings.controls.vibration_strength = v;
                    }
                }
                ("controls", "stick_deadzone_percent") => {
                    if let Ok(v) = value.parse() {
                        settings.controls.stick_deadzone_percent = v;
                    }
                }
                ("controls", "trigger_threshold_percent") => {
                    if let Ok(v) = value.parse() {
                        settings.controls.trigger_threshold_percent = v;
                    }
                }
                ("controls", "pointer_speed") => {
                    if let Ok(v) = value.parse() {
                        settings.controls.pointer_speed = v;
                    }
                }
                ("controls", "pointer_invert_y") => {
                    if let Some(v) = parse_bool(value) {
                        settings.controls.pointer_invert_y = v;
                    }
                }
                ("controls", "swap_a_b") => {
                    if let Some(v) = parse_bool(value) {
                        settings.controls.swap_a_b = v;
                    }
                }
                ("controls", "turn_to_point") => {
                    if let Some(v) = parse_bool(value) {
                        settings.controls.turn_to_point = v;
                    }
                }
                ("controls", "touchpad_pointer") => {
                    if let Some(v) = parse_bool(value) {
                        settings.controls.touchpad_pointer = v;
                    }
                }
                ("controls", "shake") => {
                    if let Some(v) = parse_bool(value) {
                        settings.controls.shake = v;
                    }
                }
                ("controls", "tilt_to_steer") => {
                    if let Some(v) = parse_bool(value) {
                        settings.controls.tilt_to_steer = v;
                    }
                }
                ("game", "background_mode") => {
                    if let Some(v) = BackgroundMode::parse(value) {
                        settings.game.background_mode = v;
                    }
                }
                ("game", "language") => {
                    if let Some(v) = Language::parse(value) {
                        settings.game.language = v;
                    }
                }
                _ => {}
            }
        }
        settings.clamp();
        settings
    }

    pub fn format(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "[display]");
        let _ = writeln!(
            out,
            "window_mode = \"{}\"",
            self.display.window_mode.as_str()
        );
        let _ = writeln!(out, "vsync = \"{}\"", self.display.vsync.as_str());
        let _ = writeln!(
            out,
            "fps_counter = \"{}\"",
            self.display.fps_counter.as_str()
        );
        let _ = writeln!(out, "frame_cap = {}", self.display.frame_cap);
        let _ = writeln!(out, "interpolation = {}", self.display.interpolation);
        let _ = writeln!(
            out,
            "gamepad_layout = \"{}\"",
            self.display.gamepad_layout.as_str()
        );

        let _ = writeln!(out, "\n[graphics]");
        let _ = writeln!(
            out,
            "render_scale_percent = {}",
            self.graphics.render_scale_percent
        );
        let _ = writeln!(
            out,
            "gamepad_render_scale_percent = {}",
            self.graphics.gamepad_render_scale_percent
        );
        let _ = writeln!(
            out,
            "sharpening_percent = {}",
            self.graphics.sharpening_percent
        );
        let _ = writeln!(out, "anisotropy = {}", self.graphics.anisotropy);
        let _ = writeln!(
            out,
            "texture_filtering = \"{}\"",
            self.graphics.texture_filtering.as_str()
        );

        let _ = writeln!(out, "\n[audio]");
        let _ = writeln!(out, "master_volume = {}", self.audio.master_volume);
        let _ = writeln!(out, "music_volume = {}", self.audio.music_volume);
        let _ = writeln!(out, "effects_volume = {}", self.audio.effects_volume);
        let _ = writeln!(
            out,
            "output_device = \"{}\"",
            self.audio.output_device.replace(['\\', '"'], "")
        );

        let _ = writeln!(out, "\n[controls]");
        let _ = writeln!(out, "vibration = {}", self.controls.vibration);
        let _ = writeln!(
            out,
            "vibration_strength = {}",
            self.controls.vibration_strength
        );
        let _ = writeln!(
            out,
            "stick_deadzone_percent = {}",
            self.controls.stick_deadzone_percent
        );
        let _ = writeln!(
            out,
            "trigger_threshold_percent = {}",
            self.controls.trigger_threshold_percent
        );
        let _ = writeln!(out, "pointer_speed = {}", self.controls.pointer_speed);
        let _ = writeln!(out, "pointer_invert_y = {}", self.controls.pointer_invert_y);
        let _ = writeln!(out, "swap_a_b = {}", self.controls.swap_a_b);
        let _ = writeln!(out, "turn_to_point = {}", self.controls.turn_to_point);
        let _ = writeln!(out, "touchpad_pointer = {}", self.controls.touchpad_pointer);
        let _ = writeln!(out, "keyboard_player = {}", self.controls.keyboard_player);
        let _ = writeln!(out, "shake = {}", self.controls.shake);
        let _ = writeln!(out, "tilt_to_steer = {}", self.controls.tilt_to_steer);

        let _ = writeln!(out, "\n[game]");
        let _ = writeln!(
            out,
            "background_mode = \"{}\"",
            self.game.background_mode.as_str()
        );
        let _ = writeln!(out, "language = \"{}\"", self.game.language.as_str());
        for (section, device) in BINDING_SECTIONS {
            let _ = writeln!(out, "\n[{section}]");
            for (control, inputs) in self.bindings(section).assigned(device) {
                let _ = writeln!(out, "{control} = \"{inputs}\"");
            }
        }
        out
    }

    fn bindings(&self, section: &str) -> &Bindings {
        if section.starts_with("gamepad") {
            &self.gamepad_bindings
        } else {
            &self.remote_bindings
        }
    }

    fn bindings_mut(&mut self, section: &str) -> &mut Bindings {
        if section.starts_with("gamepad") {
            &mut self.gamepad_bindings
        } else {
            &mut self.remote_bindings
        }
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let mut copy = self.clone();
        copy.clamp();
        fs::write(path, copy.format())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_cleanly() {
        let defaults = Settings::default();
        let text = defaults.format();
        assert_eq!(Settings::parse(&text), defaults);
    }

    #[test]
    fn parses_custom_values_comments_and_ignores_unknowns() {
        let text = r#"
# user config
[display]
window_mode = "borderless" # trailing comment
vsync = "half"
fps_counter = "dev"
frame_cap = 60
interpolation = false
gamepad_layout = "corner"
future_flag = true

[graphics]
render_scale_percent = 200
gamepad_render_scale_percent = 150
sharpening_percent = 35
anisotropy = 16
texture_filtering = "linear"

[audio]
master_volume = 75
music_volume = 50
effects_volume = 90

[controls]
vibration = false
vibration_strength = 40
stick_deadzone_percent = 25
trigger_threshold_percent = 70
pointer_speed = 150
pointer_invert_y = true
swap_a_b = true
turn_to_point = false
touchpad_pointer = false
shake = false
keyboard_player = 2
tilt_to_steer = false

[game]
background_mode = "pause"
language = "es"
"#;
        let mut parsed = Settings::parse(text);
        assert_eq!(parsed.display.window_mode, WindowMode::Borderless);
        assert_eq!(parsed.display.vsync, VsyncMode::Half);
        assert_eq!(parsed.display.fps_counter, FpsCounter::Dev);
        assert_eq!(parsed.display.frame_cap, 60);
        assert!(!parsed.display.interpolation);
        assert_eq!(parsed.display.gamepad_layout, GamepadLayout::Corner);
        assert_eq!(parsed.graphics.render_scale_percent, 200);
        assert_eq!(parsed.graphics.gamepad_render_scale_percent, 150);
        assert_eq!(parsed.graphics.sharpening_percent, 35);
        assert_eq!(parsed.graphics.anisotropy, 16);
        assert_eq!(parsed.graphics.texture_filtering, TextureFiltering::Linear);
        assert_eq!(parsed.audio.master_volume, 75);
        assert_eq!(parsed.audio.music_volume, 50);
        assert_eq!(parsed.audio.effects_volume, 90);
        assert!(!parsed.controls.vibration);
        assert_eq!(parsed.controls.vibration_strength, 40);
        assert_eq!(parsed.controls.stick_deadzone_percent, 25);
        assert_eq!(parsed.controls.trigger_threshold_percent, 70);
        assert_eq!(parsed.controls.pointer_speed, 150);
        assert!(parsed.controls.pointer_invert_y);
        assert!(parsed.controls.swap_a_b);
        assert!(!parsed.controls.turn_to_point);
        assert_eq!(parsed.game.background_mode, BackgroundMode::Pause);
        assert_eq!(parsed.game.language, Language::Es);

        parsed.apply_online_lock();
        assert_eq!(parsed.game.background_mode, BackgroundMode::Run);
    }

    #[test]
    fn clamps_out_of_range_and_falls_back_on_invalid_enums() {
        let text = r#"
[display]
window_mode = "invalid"
vsync = "nope"
[graphics]
render_scale_percent = 9999
gamepad_render_scale_percent = 10
sharpening_percent = 500
anisotropy = 0
[audio]
master_volume = 150
music_volume = 250
[controls]
stick_deadzone_percent = 120
trigger_threshold_percent = 200
pointer_speed = 1
"#;
        let parsed = Settings::parse(text);
        assert_eq!(parsed.display.window_mode, WindowMode::Windowed);
        assert_eq!(parsed.display.vsync, VsyncMode::On);
        assert_eq!(parsed.graphics.render_scale_percent, 800);
        assert_eq!(parsed.graphics.gamepad_render_scale_percent, 50);
        assert_eq!(parsed.graphics.sharpening_percent, 100);
        assert_eq!(parsed.graphics.anisotropy, 1);
        assert_eq!(parsed.audio.master_volume, 100);
        assert_eq!(parsed.audio.music_volume, 100);
        assert_eq!(parsed.controls.stick_deadzone_percent, 90);
        assert_eq!(parsed.controls.trigger_threshold_percent, 100);
        assert_eq!(parsed.controls.pointer_speed, 10);
    }

    #[test]
    fn gamepad_layout_cycles_through_all_modes() {
        assert_eq!(GamepadLayout::Window.next(), GamepadLayout::Corner);
        assert_eq!(GamepadLayout::Corner.next(), GamepadLayout::Swap);
        assert_eq!(GamepadLayout::Swap.next(), GamepadLayout::Window);
    }

    #[test]
    fn audio_output_device_round_trips() {
        let mut settings = Settings::default();
        settings.audio.output_device = "Headphones".to_owned();
        let parsed = Settings::parse(&settings.format());
        assert_eq!(parsed.audio.output_device, "Headphones");
    }

    #[test]
    fn assigned_keys_and_buttons_round_trip() {
        let text = "[gamepad_keys]\nzr = \"mouse back, t\"\n[remote_buttons]\nTWO = \"\"\n";
        let settings = Settings::parse(text);
        let mut expected = Settings::default();
        let keys = Device::KeyboardAndMouse;
        expected
            .gamepad_bindings
            .assign(keys, "zr", "mouse back, t");
        expected
            .remote_bindings
            .assign(Device::Controller, "two", "");
        assert_eq!(settings, expected);
        assert_ne!(settings, Settings::default());
        assert_eq!(Settings::parse(&settings.format()), settings);
    }
}
