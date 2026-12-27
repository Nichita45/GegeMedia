# GegeMedia

Free to use app that allows you to download videos from many platforms, supporting YouTube (videos, Shorts, playlists), TikTok, Facebook, Instagram, Twitter/X. It also includes a Local File Converter (video, audio, pictures), and a Video Cutter / GIF Maker.

## Install

Download the latest `GegeMedia_*_x64-setup.exe` installer from the **Releases** page and run it. Don't forget to check the prerequisites section.

To build from source instead:

```powershell
npm install
npm run tauri build
```

*(In Windows PowerShell, use `npm.cmd` if script execution policy blocks `npm.ps1`.)*

## Prerequisites

URL downloads and video/audio conversions require **`yt-dlp`** and **`ffmpeg`** on `PATH`:

```powershell
winget install yt-dlp.yt-dlp Gyan.FFmpeg
```

Restart your terminal or GegeMedia after installing so `PATH` refreshes. Still image conversions in the **Local Converter** run natively without `ffmpeg`.

## Quick Usage

1. Choose a platform or tool from the collapsible left sidebar.
2. Paste a public link (or drag-and-drop / choose a local file).
3. Select the output format (and resolution cap, trim range, or quality if applicable).
4. Click **Convert** (or **Export as MP4** / **Export as GIF** in **Video Cutter**), then click **Open Folder** when done.

### Output Folder

- **Default:** `D:\converter_output` if a `D:\` drive exists, otherwise `%USERPROFILE%\Downloads\GegeMedia`.
- **Change anytime:** Open **Settings** in the sidebar to pick a custom base folder.
- Subfolders (`youtube/`, `tiktok/`, `facebook/`, `instagram/`, `twitter/`, `local/`, `cutter/`) are created automatically, and existing files are never silently overwritten.

## Troubleshooting

- **Missing `yt-dlp` or `ffmpeg`:** Install both using `winget install yt-dlp.yt-dlp Gyan.FFmpeg`, make sure they are on `PATH`, and click **Re-check** in the app banner.
- **Downloads failing on a site:** Update `yt-dlp` with `yt-dlp -U` and retry.
- **Private, login-gated, or geo-restricted links:** Only public links are supported without sign-in. For large YouTube playlists, unavailable tracks are skipped and listed in the summary; `archive.txt` inside the playlist folder lets interrupted runs resume cleanly.
- **Video cut or container swap errors:** Uncheck **Fast copy** / **Fast stream copy** to re-encode cleanly when a source codec is incompatible with the target container.

## License & Disclaimer

Licensed under the [MIT License](LICENSE).

GegeMedia is provided for personal use with media you own or have permission to download and convert. Users are responsible for complying with copyright laws and the Terms of Service of any third-party platforms they access.
