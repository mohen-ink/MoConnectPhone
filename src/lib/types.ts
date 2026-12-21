export interface Profile {
  id: string;
  name: string;
  video: boolean;
  audio: boolean;
  window: boolean;
  control: boolean;
  videoSource: string;
  maxSize: string;
  maxFps: string;
  videoBitRate: string;
  videoCodec: string;
  videoEncoder: string;
  crop: string;
  orientation: string;
  videoBuffer: string;
  audioSource: string;
  audioCodec: string;
  audioBitRate: string;
  audioBuffer: string;
  audioDup: boolean;
  requireAudio: boolean;
  alwaysOnTop: boolean;
  fullscreen: boolean;
  borderless: boolean;
  windowTitle: string;
  windowWidth: string;
  windowHeight: string;
  disableScreensaver: boolean;
  keyboard: string;
  mouse: string;
  clipboard: boolean;
  showTouches: boolean;
  stayAwake: boolean;
  turnScreenOff: boolean;
  powerOffOnClose: boolean;
  displayId: string;
  newDisplay: string;
  startApp: string;
  cameraId: string;
  record: string;
  recordFormat: string;
  timeLimit: string;
  verbosity: string;
  extraArgs: string[];
}
export interface Settings {
  closeToTray: boolean; adbPort: number; theme: string; recordingDirectory: string;
  updateProxyMode: "auto" | "off" | "custom"; updateProxy: string;
}
export interface HistoryDevice { address: string; alias: string }
export interface Recording { id: string; path: string; deviceName: string; startedAt: number; finishedAt: number; audioOnly: boolean }
export interface Store { schemaVersion: number; profiles: Profile[]; history: HistoryDevice[]; settings: Settings; recordings: Recording[] }
export interface Device { serial: string; status: string; model: string; product: string; connection: string }
export interface Session {
  id: string; serial: string; profileName: string; audioOnly: boolean; pid: number;
  startedAt: number; status: string; message: string; args: string[];
  recordPath: string | null; recordingState: "starting" | "recording" | "finalizing" | "saved" | "error" | null; endedAt: number | null;
}
export interface LogEntry { timestamp: number; sessionId: string; serial: string; level: string; message: string }
export interface Snapshot {
  appVersion: string;
  systemProxy: string | null;
  store: Store; devices: Device[]; sessions: Session[]; logs: LogEntry[]; deviceError: string | null;
  runtimeDirectory: string; runtimeMissing: string[]; dataDirectory: string;
}
export interface UpdateInfo {
  currentVersion: string; latestVersion: string; hasUpdate: boolean; notes: string;
  releaseUrl: string; publishedAt: string; assetName: string; assetUrl: string; assetSize: number;
  sha256Url: string | null; installMode: "dmg" | "nsis" | "portable";
}
export interface UpdateProgress {
  phase: "downloading" | "verifying" | "installing"; downloaded: number; total: number;
}
export interface RuntimeInfo {
  directory: string; missing: string[]; adbVersion: string; scrcpyVersion: string; dataDirectory: string;
}
export interface PairTicket { id: string; qr: string; expiresAt: number }
export interface PairProgress { id: string; phase: string; message: string; address: string | null }
export interface PairResult { paired: boolean; connected: boolean; message: string; address: string | null }
export interface MdnsService { name: string; kind: string; address: string }
export interface Preview { args: string[]; command: string }
export type Notice = (message: string, tone?: "success" | "error" | "info") => void;
export const activeSession = (s: Session) => ["starting", "running", "stopping"].includes(s.status);
export const sessionLabels: Record<string, string> = {
  starting: "连接中", running: "运行中", stopping: "停止中", stopped: "已结束", error: "异常退出",
};
export const deviceLabels: Record<string, string> = {
  device: "已连接", unauthorized: "等待手机授权", offline: "设备离线", recovery: "Recovery",
  sideload: "Sideload", bootloader: "Bootloader", rescue: "救援模式",
};
