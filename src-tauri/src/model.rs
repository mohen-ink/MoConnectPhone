use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub video: bool,
    pub audio: bool,
    pub window: bool,
    pub control: bool,
    pub video_source: String,
    pub max_size: String,
    pub max_fps: String,
    pub video_bit_rate: String,
    pub video_codec: String,
    pub video_encoder: String,
    pub crop: String,
    pub orientation: String,
    pub video_buffer: String,
    pub audio_source: String,
    pub audio_codec: String,
    pub audio_bit_rate: String,
    pub audio_buffer: String,
    pub audio_dup: bool,
    pub require_audio: bool,
    pub always_on_top: bool,
    pub fullscreen: bool,
    pub borderless: bool,
    pub window_title: String,
    pub window_width: String,
    pub window_height: String,
    pub disable_screensaver: bool,
    pub keyboard: String,
    pub mouse: String,
    pub clipboard: bool,
    pub show_touches: bool,
    pub stay_awake: bool,
    pub turn_screen_off: bool,
    pub power_off_on_close: bool,
    pub display_id: String,
    pub new_display: String,
    pub start_app: String,
    pub camera_id: String,
    pub record: String,
    pub record_format: String,
    pub time_limit: String,
    pub verbosity: String,
    pub extra_args: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: "standard".into(), name: "标准投屏".into(),
            video: true, audio: true, window: true, control: true,
            video_source: "display".into(), max_size: String::new(), max_fps: String::new(),
            video_bit_rate: "8M".into(), video_codec: "h264".into(), video_encoder: String::new(),
            crop: String::new(), orientation: "0".into(), video_buffer: "80".into(),
            audio_source: "output".into(), audio_codec: "opus".into(),
            audio_bit_rate: "128K".into(), audio_buffer: "80".into(),
            audio_dup: false, require_audio: false, always_on_top: false,
            fullscreen: false, borderless: false, window_title: String::new(),
            window_width: String::new(), window_height: String::new(), disable_screensaver: false,
            keyboard: "sdk".into(), mouse: "sdk".into(), clipboard: true, show_touches: false,
            stay_awake: true, turn_screen_off: false, power_off_on_close: false,
            display_id: String::new(), new_display: String::new(), start_app: String::new(),
            camera_id: String::new(), record: String::new(), record_format: String::new(),
            time_limit: String::new(), verbosity: "info".into(), extra_args: Vec::new(),
        }
    }
}

pub fn presets() -> Vec<Profile> {
    let standard = Profile::default();
    let gaming = Profile { id: "gaming".into(), name: "低延迟 / 游戏".into(),
        max_size: "1280".into(), max_fps: "60".into(), ..standard.clone() };
    let quality = Profile { id: "quality".into(), name: "高画质".into(),
        video_codec: "h265".into(), video_bit_rate: "16M".into(), max_fps: "60".into(), ..standard.clone() };
    let audio = Profile { id: "audio-only".into(), name: "纯音频".into(),
        video: false, window: false, control: false, require_audio: true,
        stay_awake: false, ..standard.clone() };
    vec![standard, gaming, quality, audio]
}

fn default_proxy_mode() -> String { "auto".into() }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub close_to_tray: bool,
    pub adb_port: u16,
    pub theme: String,
    pub recording_directory: String,
    #[serde(default = "default_proxy_mode")]
    pub update_proxy_mode: String,
    #[serde(default)]
    pub update_proxy: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self { close_to_tray: true, adb_port: 5037, theme: "dark".into(), recording_directory: String::new(),
            update_proxy_mode: default_proxy_mode(), update_proxy: String::new() }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDevice {
    pub address: String,
    pub alias: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub id: String,
    pub path: String,
    pub device_name: String,
    pub started_at: u64,
    pub finished_at: u64,
    pub audio_only: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Store {
    pub schema_version: u32,
    pub profiles: Vec<Profile>,
    pub history: Vec<HistoryDevice>,
    pub settings: Settings,
    pub recordings: Vec<Recording>,
}
impl Default for Store {
    fn default() -> Self {
        Self { schema_version: 1, profiles: presets(), history: Vec::new(), settings: Settings::default(), recordings: Vec::new() }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub serial: String,
    pub status: String,
    pub model: String,
    pub product: String,
    pub connection: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub serial: String,
    pub profile_name: String,
    pub audio_only: bool,
    pub pid: u32,
    pub started_at: u64,
    pub status: String,
    pub message: String,
    pub args: Vec<String>,
    pub record_path: Option<String>,
    pub recording_state: Option<String>,
    pub ended_at: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: u64,
    pub session_id: String,
    pub serial: String,
    pub level: String,
    pub message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MdnsService {
    pub name: String,
    pub kind: String,
    pub address: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairTicket {
    pub id: String,
    pub qr: String,
    pub expires_at: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairProgress {
    pub id: String,
    pub phase: String,
    pub message: String,
    pub address: Option<String>,
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}
