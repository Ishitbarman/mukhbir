// Where the window gets its data. Demo mode swaps this one object, so every tab changes at once.
import { invoke } from "@tauri-apps/api/core";
import type {
  Alerts,
  BlockedApps,
  BlockPreview,
  HistoryPage,
  LiveView,
  RecordingStatus,
  Report,
  SavedRecording,
  Settings,
} from "./types";

export interface Source {
  /** null until the first look has finished. */
  live: () => Promise<LiveView | null>;
  history: (text: string, hideHomeNetwork: boolean) => Promise<HistoryPage>;
  deleteEverything: () => Promise<unknown>;
  settings: () => Promise<Settings>;
  saveSettings: (settings: Settings) => Promise<unknown>;
  alerts: () => Promise<Alerts>;
  /** null dismisses all of them. */
  dismissAlerts: (id: number | null) => Promise<unknown>;
  muteApp: (appId: number, muted: boolean) => Promise<unknown>;
  blockedApps: () => Promise<BlockedApps>;
  /** Changes nothing. It answers with the exact rule. */
  previewBlock: (rowId: string) => Promise<BlockPreview>;
  /** Windows asks you first. The ID comes from the preview. */
  blockApp: (id: string) => Promise<unknown>;
  unblockApp: (id: string) => Promise<unknown>;
  recordingStatus: () => Promise<RecordingStatus>;
  /** Windows asks you first. `alsoRow` is a connection of an app to record too. */
  startRecording: (alsoRow: string | null) => Promise<unknown>;
  stopRecording: () => Promise<{ id: number; report: Report }>;
  recordings: () => Promise<SavedRecording[]>;
  recording: (id: number) => Promise<Report>;
  /** Exactly what `exportRecording` would save. */
  recordingText: (id: number) => Promise<string>;
  /** Answers with the path of the new file. */
  exportRecording: (id: number) => Promise<string>;
  /** null when this copy isn't installed. */
  startWithWindows: () => Promise<boolean | null>;
  setStartWithWindows: (on: boolean) => Promise<unknown>;
}

/** Asks the Rust side. */
export const realSource: Source = {
  live: () => invoke("live_view"),
  history: (text, hideHomeNetwork) => invoke("search_history", { text, hideHomeNetwork }),
  deleteEverything: () => invoke("delete_everything"),
  settings: () => invoke("settings"),
  saveSettings: (settings) => invoke("save_settings", { settings }),
  alerts: () => invoke("alerts"),
  dismissAlerts: (id) => invoke("dismiss_alerts", { id }),
  muteApp: (appId, muted) => invoke("mute_app", { appId, muted }),
  blockedApps: () => invoke("blocked_apps"),
  previewBlock: (rowId) => invoke("preview_block", { rowId }),
  blockApp: (id) => invoke("block_app", { id }),
  unblockApp: (id) => invoke("unblock_app", { id }),
  recordingStatus: () => invoke("recording_status"),
  startRecording: (alsoRow) => invoke("start_recording", { alsoRow }),
  stopRecording: () => invoke("stop_recording"),
  recordings: () => invoke("recordings"),
  recording: (id) => invoke("recording", { id }),
  recordingText: (id) => invoke("recording_text", { id }),
  exportRecording: (id) => invoke("export_recording", { id }),
  startWithWindows: () => invoke("start_with_windows"),
  setStartWithWindows: (on) => invoke("set_start_with_windows", { on }),
};
