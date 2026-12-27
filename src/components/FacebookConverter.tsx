import { useEffect, useMemo, useState } from "react";
import {
  cancelConversion,
  convertFacebookToMp3,
  convertFacebookToMp4,
  onFacebookConversionProgress,
  openOutputFolder,
} from "../api/tauri";
import type {
  ConversionProgressEvent,
  ConvertResult,
  OutputFormat,
} from "../types/converter";
import {
  classifyFacebookUrl,
  facebookOutputDirPreview,
} from "../utils/facebookUrl";
import { extractErrorMessage } from "../utils/youtubeUrl";
import { ProgressConsole } from "./ProgressConsole";

type DirectPhase = "idle" | "resolving" | "converting" | "done" | "error";

interface FacebookConverterProps {
  dependenciesReady: boolean;
  baseOutputDir: string;
}

export function FacebookConverter({
  dependenciesReady,
  baseOutputDir,
}: FacebookConverterProps) {
  const [url, setUrl] = useState("");
  const [format, setFormat] = useState<OutputFormat>("mp4");
  const [phase, setPhase] = useState<DirectPhase>("idle");
  const [stageLabel, setStageLabel] = useState("");
  const [progress, setProgress] = useState<ConversionProgressEvent | null>(null);
  const [result, setResult] = useState<ConvertResult | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);

  const classification = useMemo(() => classifyFacebookUrl(url), [url]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    void onFacebookConversionProgress((event) => {
      setProgress(event);
      if (event.stage === "resolving") {
        setPhase("resolving");
        setStageLabel("Resolving Facebook link");
      } else if (event.stage === "downloading") {
        setPhase("converting");
        setStageLabel("Downloading Facebook video");
      } else if (event.stage === "converting") {
        setPhase("converting");
        setStageLabel(format === "mp3" ? "Encoding MP3" : "Saving MP4");
      }
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, [format]);

  const isBusy = phase === "resolving" || phase === "converting";

  const clearFeedback = () => {
    setErrorMessage(null);
    setResult(null);
    setProgress(null);
    setCancelling(false);
  };

  const handleSubmit = async (e?: React.FormEvent) => {
    e?.preventDefault();
    if (isBusy || !dependenciesReady) return;

    if (!classification.valid) {
      setPhase("error");
      setErrorMessage(
        classification.error || "Enter a valid Facebook video or Reel URL."
      );
      return;
    }

    clearFeedback();
    setPhase("resolving");
    setStageLabel("Resolving Facebook link");

    try {
      const res =
        format === "mp3"
          ? await convertFacebookToMp3(url.trim())
          : await convertFacebookToMp4(url.trim());
      setResult(res);
      setPhase("done");
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    } finally {
      setCancelling(false);
    }
  };

  const handleCancel = async () => {
    setCancelling(true);
    try {
      await cancelConversion();
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setCancelling(false);
    }
  };

  const handleOpenFolder = async (path: string) => {
    try {
      await openOutputFolder(path);
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    }
  };

  const handleReset = () => {
    clearFeedback();
    setPhase("idle");
  };

  return (
    <div className="converter-shell">
      <header className="view-header">
        <h1 className="view-title">Facebook converter</h1>
        <p className="view-subtitle">
          Save public Facebook videos and Reels as MP4 or 192 kbps MP3 audio.
        </p>
      </header>

      <form className="converter-form" onSubmit={handleSubmit} noValidate>
        <div className="field-block">
          <div className="field-label-row">
            <label htmlFor="fb-url-input" className="field-label">
              Facebook video or Reel URL
            </label>
            {classification.kind !== "empty" && (
              <span
                className={`url-tag ${
                  classification.valid ? "is-valid" : "is-invalid"
                }`}
              >
                {classification.label}
              </span>
            )}
          </div>
          <input
            id="fb-url-input"
            type="url"
            className={`url-input ${
              classification.kind === "invalid" ? "has-error" : ""
            }`}
            placeholder="https://www.facebook.com/watch/?v=... or /reel/... or https://fb.watch/..."
            value={url}
            onChange={(e) => {
              setUrl(e.target.value);
              if (phase === "error" || phase === "done") {
                setPhase("idle");
                setErrorMessage(null);
              }
            }}
            disabled={isBusy}
            autoComplete="off"
            spellCheck={false}
          />
          {classification.kind === "invalid" && classification.error && (
            <p className="field-error">{classification.error}</p>
          )}
        </div>

        <div className="controls-rule">
          <fieldset className="format-fieldset" disabled={isBusy}>
            <legend className="field-label">Format</legend>
            <div className="format-radios">
              <label
                className={`format-option ${format === "mp3" ? "is-selected" : ""}`}
              >
                <input
                  type="radio"
                  name="facebook-output-format"
                  value="mp3"
                  checked={format === "mp3"}
                  onChange={() => setFormat("mp3")}
                />
                <span className="format-name">MP3</span>
                <span className="format-spec">192 kbps audio</span>
              </label>

              <label
                className={`format-option ${format === "mp4" ? "is-selected" : ""}`}
              >
                <input
                  type="radio"
                  name="facebook-output-format"
                  value="mp4"
                  checked={format === "mp4"}
                  onChange={() => setFormat("mp4")}
                />
                <span className="format-name">MP4</span>
                <span className="format-spec">Best available / HD</span>
              </label>
            </div>
          </fieldset>
        </div>

        <div className="submit-row">
          <div className="dest-preview">
            <span className="dest-label">Saves to</span>
            <code className="dest-path">
              {facebookOutputDirPreview(baseOutputDir, format)}
            </code>
          </div>

          <button
            type="submit"
            className="btn-primary"
            disabled={isBusy || !dependenciesReady || !classification.valid}
          >
            {phase === "resolving"
              ? "Resolving..."
              : phase === "converting"
                ? "Converting..."
                : "Convert"}
          </button>
        </div>
      </form>

      {isBusy && (
        <ProgressConsole
          mode="single"
          stageLabel={stageLabel}
          singleProgress={progress}
          playlistProgress={null}
          playlistCounts={{ downloaded: 0, skipped: 0, failed: 0 }}
          playlistFeed={[]}
          onCancel={handleCancel}
          cancelling={cancelling}
        />
      )}

      {phase === "done" && result && (
        <section className="stage-section" aria-live="polite">
          <div className="done-row">
            <div>
              <h2 className="done-title">
                {result.alreadyExisted ? "Already downloaded" : "Saved"}
              </h2>
              {result.title && <p className="video-sub">{result.title}</p>}
            </div>
            <div className="action-row-inline">
              <button
                type="button"
                className="btn-primary"
                onClick={() => handleOpenFolder(result.outputDir)}
              >
                Open folder
              </button>
              <button
                type="button"
                className="btn-secondary"
                onClick={handleReset}
              >
                New download
              </button>
            </div>
          </div>

          <div className="path-block">
            <div className="path-row">
              <span className="path-key">File</span>
              <code className="path-value">{result.outputPath}</code>
            </div>
          </div>
        </section>
      )}

      {phase === "error" && errorMessage && (
        <section className="stage-section" role="alert">
          <div className="error-panel">
            <p className="error-title">Could not complete request</p>
            <p className="error-detail">{errorMessage}</p>
          </div>
        </section>
      )}
    </div>
  );
}
