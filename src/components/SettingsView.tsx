import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import {
  isTauriEnvironment,
  openOutputFolder,
  resetOutputDirectory,
  setOutputDirectory,
} from "../api/tauri";
import type { AppSettings } from "../types/converter";
import { extractErrorMessage } from "../utils/youtubeUrl";

interface SettingsViewProps {
  settings: AppSettings;
  onSettingsChange: (next: AppSettings) => void;
}

const SUBFOLDERS = [
  "youtube\\mp3, youtube\\mp4",
  "tiktok\\mp3, tiktok\\mp4",
  "facebook\\mp3, facebook\\mp4",
  "instagram\\mp3, instagram\\mp4",
  "twitter\\mp4, twitter\\gif, twitter\\mp3",
  "local\\<format>",
  "cutter\\mp4, cutter\\gif",
];

export function SettingsView({
  settings,
  onSettingsChange,
}: SettingsViewProps) {
  const [busy, setBusy] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const handleChooseFolder = async () => {
    setErrorMessage(null);
    setStatusMessage(null);
    if (!isTauriEnvironment()) {
      setErrorMessage("Folder picker requires the GegeMedia desktop app.");
      return;
    }

    try {
      const selected = await open({
        directory: true,
        multiple: false,
        defaultPath: settings.baseOutputDir,
        title: "Choose GegeMedia output folder",
      });
      if (typeof selected === "string" && selected) {
        setBusy(true);
        const updated = await setOutputDirectory(selected);
        onSettingsChange(updated);
        setStatusMessage("Output folder updated.");
      }
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleReset = async () => {
    setBusy(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const updated = await resetOutputDirectory();
      onSettingsChange(updated);
      setStatusMessage("Output folder reset to default.");
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleOpenFolder = async () => {
    setErrorMessage(null);
    try {
      await openOutputFolder(settings.baseOutputDir);
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
    }
  };

  const isDefault =
    settings.baseOutputDir.toLowerCase() ===
    settings.defaultOutputDir.toLowerCase();

  return (
    <div className="converter-shell">
      <header className="view-header">
        <h1 className="view-title">Settings</h1>
        <p className="view-subtitle">
          Choose where GegeMedia saves all downloaded and converted files.
        </p>
      </header>

      <section className="settings-section">
        <div className="field-block">
          <span className="field-label">Base output folder</span>
          <div className="path-block">
            <code className="path-value">{settings.baseOutputDir}</code>
          </div>
          <p className="toggle-hint">
            Default on this PC: <code className="mono-id">{settings.defaultOutputDir}</code>{" "}
            (uses D:\converter_output when a D: drive exists, otherwise Downloads\GegeMedia).
          </p>
        </div>

        <div className="action-row">
          <button
            type="button"
            className="btn-primary"
            onClick={() => void handleChooseFolder()}
            disabled={busy}
          >
            Change folder
          </button>
          <button
            type="button"
            className="btn-secondary"
            onClick={() => void handleOpenFolder()}
            disabled={busy}
          >
            Open folder
          </button>
          <button
            type="button"
            className="btn-secondary"
            onClick={() => void handleReset()}
            disabled={busy || isDefault}
          >
            Reset to default
          </button>
        </div>

        {statusMessage && <p className="settings-ok">{statusMessage}</p>}
        {errorMessage && (
          <div className="error-panel" role="alert">
            <p className="error-detail">{errorMessage}</p>
          </div>
        )}
      </section>

      <section className="stage-section">
        <p className="field-label">Subfolders created automatically</p>
        <ul className="subfolder-list">
          {SUBFOLDERS.map((item) => (
            <li key={item}>
              <code className="path-value">{item}</code>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
