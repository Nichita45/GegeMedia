import type { VideoInfo } from "../types/converter";
import { formatDuration } from "../utils/youtubeUrl";

interface ResolutionPickerProps {
  videoInfo: VideoInfo;
  selectedHeight: number;
  onSelectHeight: (height: number) => void;
  onConfirm: () => void;
  onBack: () => void;
  disabled: boolean;
}

export function ResolutionPicker({
  videoInfo,
  selectedHeight,
  onSelectHeight,
  onConfirm,
  onBack,
  disabled,
}: ResolutionPickerProps) {
  const duration = formatDuration(videoInfo.durationSeconds);

  return (
    <section className="stage-section" aria-label="Choose MP4 resolution">
      <div className="video-preview">
        {videoInfo.thumbnail && (
          <img
            src={videoInfo.thumbnail}
            alt=""
            className={`video-thumb ${videoInfo.isVertical ? "is-vertical" : ""}`}
          />
        )}
        <div className="video-meta">
          <h2 className="video-title">{videoInfo.title}</h2>
          <p className="video-sub">
            {[
              videoInfo.uploader,
              duration,
              videoInfo.isVertical ? "Vertical format" : null,
            ]
              .filter(Boolean)
              .join(", ")}
          </p>
        </div>
      </div>

      <div className="resolution-group">
        <p className="field-label">Select resolution (capped at 1080p)</p>
        <div className="resolution-grid" role="radiogroup" aria-label="Video resolution">
          {videoInfo.resolutions.map((opt) => {
            const isSelected = opt.height === selectedHeight;
            return (
              <label
                key={opt.height}
                className={`res-option ${isSelected ? "is-selected" : ""} ${
                  !opt.available ? "is-unavailable" : ""
                }`}
              >
                <input
                  type="radio"
                  name="mp4-resolution"
                  value={opt.height}
                  checked={isSelected}
                  disabled={!opt.available || disabled}
                  onChange={() => onSelectHeight(opt.height)}
                />
                <span className="res-label">{opt.label}</span>
                {!opt.available && <span className="res-hint">Unavailable</span>}
              </label>
            );
          })}
        </div>
      </div>

      <div className="action-row">
        <button
          type="button"
          className="btn-primary"
          onClick={onConfirm}
          disabled={disabled}
        >
          Download MP4
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={onBack}
          disabled={disabled}
        >
          Back
        </button>
      </div>
    </section>
  );
}
