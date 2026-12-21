use crate::model::Profile;
use serde::Serialize;

#[derive(Serialize)]
pub struct Preview { pub args: Vec<String>, pub command: String }

fn numeric(name: &str, value: &str, min: u32, max: u32) -> Result<(), String> {
    if value.is_empty() { return Ok(()); }
    match value.parse::<u32>() {
        Ok(n) if (min..=max).contains(&n) => Ok(()),
        _ => Err(format!("{name} 必须在 {min}–{max} 之间")),
    }
}
fn choice(name: &str, value: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&value) { Ok(()) } else { Err(format!("{name} 的值无效：{value}")) }
}
fn bitrate(value: &str) -> Result<(), String> {
    let digits = value.trim_end_matches(['K', 'M']);
    if digits.parse::<u32>().map(|n| n > 0).unwrap_or(false) && value.len() <= 12 { Ok(()) }
    else { Err("码率格式应为正整数，例如 8M、128K".into()) }
}
fn option(args: &mut Vec<String>, key: &str, value: &str) {
    if !value.is_empty() { args.push(format!("--{key}={value}")); }
}
fn flag(args: &mut Vec<String>, key: &str, enabled: bool) {
    if enabled { args.push(format!("--{key}")); }
}

pub fn build(p: &Profile, serial: &str) -> Result<Preview, String> {
    if p.name.trim().is_empty() { return Err("方案名称不能为空".into()); }
    if serial.is_empty() || serial.starts_with('-') || serial.chars().any(char::is_control) {
        return Err("设备序列号无效".into());
    }
    if !p.video && !p.audio { return Err("视频和音频不能同时关闭".into()); }
    if p.audio_dup && (!p.audio || p.audio_source != "playback") { return Err("手机同时出声需要启用音频，并选择 playback 来源".into()); }
    if p.video && !p.window && p.record.is_empty() { return Err("视频开启但不显示窗口时，请设置录制路径；纯音频请关闭视频".into()); }
    if p.video_source == "camera" && p.control { return Err("摄像头模式不支持设备控制，请关闭“允许控制”".into()); }
    if !p.new_display.is_empty() && !p.display_id.is_empty() { return Err("已有显示器和新建显示器不能同时指定".into()); }
    for (name, value, min, max) in [
        ("分辨率上限", &p.max_size, 1, 16384), ("帧率", &p.max_fps, 1, 240),
        ("视频缓冲", &p.video_buffer, 0, 10000), ("音频缓冲", &p.audio_buffer, 0, 10000),
        ("窗口宽度", &p.window_width, 1, 16384), ("窗口高度", &p.window_height, 1, 16384),
        ("时长限制", &p.time_limit, 1, 86400), ("显示器 ID", &p.display_id, 0, 10000),
    ] { numeric(name, value, min, max)?; }
    choice("视频来源", &p.video_source, &["display", "camera"])?;
    choice("视频编码", &p.video_codec, &["h264", "h265", "av1", "vp8", "vp9"])?;
    choice("音频编码", &p.audio_codec, &["opus", "aac", "flac", "raw"])?;
    choice("音频来源", &p.audio_source, &["output", "playback", "mic", "mic-unprocessed", "mic-camcorder", "mic-voice-recognition", "mic-voice-communication", "voice-call", "voice-call-uplink", "voice-call-downlink", "voice-performance"])?;
    choice("键盘", &p.keyboard, &["disabled", "sdk", "uhid", "aoa"])?;
    choice("鼠标", &p.mouse, &["disabled", "sdk", "uhid", "aoa"])?;
    choice("方向", &p.orientation, &["0", "90", "180", "270", "flip0", "flip90", "flip180", "flip270"])?;
    choice("日志级别", &p.verbosity, &["verbose", "debug", "info", "warn", "error"])?;
    if !p.record_format.is_empty() { choice("录制格式", &p.record_format, &["mp4", "mkv", "m4a", "mka", "opus", "aac", "flac", "wav"])?; }
    if p.video { bitrate(&p.video_bit_rate)?; }
    if p.audio { bitrate(&p.audio_bit_rate)?; }
    if !p.crop.is_empty() {
        let n: Vec<_> = p.crop.split(':').map(str::parse::<u32>).collect();
        if n.len() != 4 || n.iter().any(|x| x.is_err()) || n[0].as_ref() == Ok(&0) || n[1].as_ref() == Ok(&0) {
            return Err("裁剪格式为 宽:高:X:Y，例如 1080:1920:0:0".into());
        }
    }
    let mut a = vec!["--serial".into(), serial.into(), "--pause-on-exit=false".into()];
    flag(&mut a, "no-video", !p.video);
    flag(&mut a, "no-audio", !p.audio);
    flag(&mut a, "no-window", !p.window || !p.video);
    flag(&mut a, "no-control", !p.control);
    if p.video {
        for (key, value) in [("video-source", &p.video_source), ("max-size", &p.max_size),
            ("max-fps", &p.max_fps), ("video-bit-rate", &p.video_bit_rate), ("video-codec", &p.video_codec),
            ("video-encoder", &p.video_encoder), ("crop", &p.crop), ("orientation", &p.orientation),
            ("video-buffer", &p.video_buffer), ("display-id", &p.display_id),
            ("new-display", &p.new_display), ("start-app", &p.start_app), ("camera-id", &p.camera_id)] { option(&mut a, key, value); }
    }
    if p.audio {
        for (key, value) in [("audio-source", &p.audio_source), ("audio-codec", &p.audio_codec),
            ("audio-bit-rate", &p.audio_bit_rate), ("audio-buffer", &p.audio_buffer)] { option(&mut a, key, value); }
        flag(&mut a, "audio-dup", p.audio_dup);
        flag(&mut a, "require-audio", p.require_audio);
    }
    if p.video && p.window {
        flag(&mut a, "always-on-top", p.always_on_top);
        flag(&mut a, "fullscreen", p.fullscreen);
        flag(&mut a, "window-borderless", p.borderless);
        flag(&mut a, "disable-screensaver", p.disable_screensaver);
        option(&mut a, "window-title", &p.window_title);
        option(&mut a, "window-width", &p.window_width);
        option(&mut a, "window-height", &p.window_height);
    }
    if p.control {
        option(&mut a, "keyboard", &p.keyboard);
        option(&mut a, "mouse", &p.mouse);
        flag(&mut a, "no-clipboard-autosync", !p.clipboard);
        flag(&mut a, "show-touches", p.show_touches);
        flag(&mut a, "stay-awake", p.stay_awake);
        flag(&mut a, "turn-screen-off", p.turn_screen_off);
        flag(&mut a, "power-off-on-close", p.power_off_on_close);
    } else if p.turn_screen_off || p.power_off_on_close || p.show_touches {
        return Err("熄屏、结束锁屏和显示触摸需要启用设备控制".into());
    }
    option(&mut a, "record", &p.record);
    if !p.record.is_empty() { option(&mut a, "record-format", &p.record_format); }
    option(&mut a, "time-limit", &p.time_limit);
    option(&mut a, "verbosity", if p.verbosity == "verbose" { "verbose" } else { "debug" });
    let reserved = ["serial", "select-usb", "select-tcpip", "tcpip", "otg", "kill-adb-on-close", "no-cleanup", "help", "version", "pause-on-exit", "record", "record-format", "no-playback", "no-video-playback", "no-audio-playback"];
    for arg in &p.extra_args {
        if !arg.starts_with("--") || arg.chars().any(char::is_control) { return Err("高级参数每行一个完整长参数，例如 --print-fps".into()); }
        let key = arg[2..].split('=').next().unwrap_or_default();
        if reserved.contains(&key) || key.starts_with("list-") || a.iter().any(|x| x.trim_start_matches('-').split('=').next() == Some(key)) {
            return Err(format!("高级参数不允许覆盖或使用 --{key}"));
        }
        a.push(arg.clone());
    }
    let command = format!("{} {}", crate::runtime::SCRCPY_BIN, a.iter().map(|s| format!("\"{}\"", s.replace('"', "\\\""))).collect::<Vec<_>>().join(" "));
    Ok(Preview { args: a, command })
}