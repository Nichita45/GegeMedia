import { useCallback, useEffect, useState } from "react";
import { checkDependencies, getSettings } from "./api/tauri";
import { DependencyBanner } from "./components/DependencyBanner";
import { FacebookConverter } from "./components/FacebookConverter";
import { InstagramConverter } from "./components/InstagramConverter";
import { LocalConverter } from "./components/LocalConverter";
import { SettingsView } from "./components/SettingsView";
import { Sidebar, type PlatformItem } from "./components/Sidebar";
import { TikTokConverter } from "./components/TikTokConverter";
import { TwitterConverter } from "./components/TwitterConverter";
import { VideoCutter } from "./components/VideoCutter";
import { YouTubeConverter } from "./components/YouTubeConverter";
import type { AppSettings, DependencyStatus } from "./types/converter";
import { extractErrorMessage } from "./utils/youtubeUrl";

const FALLBACK_SETTINGS: AppSettings = {
  baseOutputDir: "D:\\converter_output",
  defaultOutputDir: "D:\\converter_output",
};

export function App() {
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [activePlatform, setActivePlatform] =
    useState<PlatformItem["id"]>("youtube");
  const [deps, setDeps] = useState<DependencyStatus | null>(null);
  const [checkingDeps, setCheckingDeps] = useState(true);
  const [runtimeError, setRuntimeError] = useState<string | null>(null);
  const [settings, setSettings] = useState<AppSettings>(FALLBACK_SETTINGS);
  const [cutterPreload, setCutterPreload] = useState<{
    path: string;
    token: number;
  } | null>(null);

  const runDependencyCheck = useCallback(async () => {
    setCheckingDeps(true);
    setRuntimeError(null);
    try {
      const result = await checkDependencies();
      setDeps(result);
    } catch (err) {
      setDeps(null);
      setRuntimeError(extractErrorMessage(err));
    } finally {
      setCheckingDeps(false);
    }
  }, []);

  useEffect(() => {
    void runDependencyCheck();
    void getSettings()
      .then((loaded) => setSettings(loaded))
      .catch(() => {
        // Keep fallback display when opened outside Tauri runtime.
      });
  }, [runDependencyCheck]);

  const handleCutDownloadedVideo = useCallback((filePath: string) => {
    setCutterPreload({ path: filePath, token: Date.now() });
    setActivePlatform("cutter");
  }, []);

  const baseDir = settings.baseOutputDir;
  const ready = Boolean(deps?.allReady);

  return (
    <div className="app-frame">
      <Sidebar
        collapsed={sidebarCollapsed}
        onToggleCollapse={() => setSidebarCollapsed((c) => !c)}
        activePlatform={activePlatform}
        onSelectPlatform={setActivePlatform}
        deps={deps}
        checkingDeps={checkingDeps}
        onRecheckDeps={() => void runDependencyCheck()}
      />

      <main className="main-pane">
        <div className="main-inner">
          <DependencyBanner
            deps={deps}
            runtimeError={runtimeError}
            checking={checkingDeps}
            onRecheck={() => void runDependencyCheck()}
          />

          <div hidden={activePlatform !== "youtube"}>
            <YouTubeConverter
              dependenciesReady={ready}
              baseOutputDir={baseDir}
              onCutVideo={handleCutDownloadedVideo}
            />
          </div>

          <div hidden={activePlatform !== "tiktok"}>
            <TikTokConverter dependenciesReady={ready} baseOutputDir={baseDir} />
          </div>

          <div hidden={activePlatform !== "facebook"}>
            <FacebookConverter dependenciesReady={ready} baseOutputDir={baseDir} />
          </div>

          <div hidden={activePlatform !== "instagram"}>
            <InstagramConverter dependenciesReady={ready} baseOutputDir={baseDir} />
          </div>

          <div hidden={activePlatform !== "twitter"}>
            <TwitterConverter dependenciesReady={ready} baseOutputDir={baseDir} />
          </div>

          <div hidden={activePlatform !== "local"}>
            <LocalConverter
              active={activePlatform === "local"}
              ffmpegReady={Boolean(deps?.ffmpeg.installed)}
              baseOutputDir={baseDir}
            />
          </div>

          <div hidden={activePlatform !== "cutter"}>
            <VideoCutter
              active={activePlatform === "cutter"}
              ffmpegReady={Boolean(deps?.ffmpeg.installed)}
              baseOutputDir={baseDir}
              preloadRequest={cutterPreload}
            />
          </div>

          <div hidden={activePlatform !== "settings"}>
            <SettingsView settings={settings} onSettingsChange={setSettings} />
          </div>
        </div>
      </main>
    </div>
  );
}

export default App;
