export const RELEASE_VERSION = "0.3.0";
export const RELEASE_TAG = "v0.3.0";
export const RELEASES_LATEST_URL = "https://github.com/Huckcity/bifolio/releases/latest";
export const RELEASE_TAG_URL = "https://github.com/Huckcity/bifolio/releases/tag/v0.3.0";
export const GITHUB_REPO_URL = "https://github.com/Huckcity/bifolio";

export interface ReleaseDownload {
  id: string;
  label: string;
  shortLabel: string;
  platform: string;
  filename: string;
  url: string;
}

const BASE = `https://github.com/Huckcity/bifolio/releases/download/${RELEASE_TAG}`;

export const RELEASE_DOWNLOADS: ReleaseDownload[] = [
  {
    id: "desktop-installers",
    label: "Native Desktop App (macOS · Windows · Linux)",
    shortLabel: "Desktop App",
    platform: "Tauri v2 installers (.dmg · .msi · .deb · .AppImage)",
    filename: "Bifolio 0.3.0 Desktop Installers",
    url: RELEASE_TAG_URL,
  },
  {
    id: "macos-arm64",
    label: "macOS CLI (Apple Silicon)",
    shortLabel: "macOS arm64",
    platform: "Notarised binary · Apple Silicon",
    filename: "bifolio-v0.3.0-aarch64-apple-darwin.tar.gz",
    url: `${BASE}/bifolio-v0.3.0-aarch64-apple-darwin.tar.gz`,
  },
  {
    id: "macos-x64",
    label: "macOS CLI (Intel x64)",
    shortLabel: "macOS x64",
    platform: "Notarised binary · Intel Mac",
    filename: "bifolio-v0.3.0-x86_64-apple-darwin.tar.gz",
    url: `${BASE}/bifolio-v0.3.0-x86_64-apple-darwin.tar.gz`,
  },
  {
    id: "windows-x64",
    label: "Windows CLI (x64)",
    shortLabel: "Windows x64",
    platform: "Signed executable · Windows 10/11",
    filename: "bifolio-v0.3.0-x86_64-pc-windows-msvc.zip",
    url: `${BASE}/bifolio-v0.3.0-x86_64-pc-windows-msvc.zip`,
  },
  {
    id: "linux-x64",
    label: "Linux CLI (x64 musl)",
    shortLabel: "Linux x64",
    platform: "Static musl binary · Any distro",
    filename: "bifolio-v0.3.0-x86_64-unknown-linux-musl.tar.gz",
    url: `${BASE}/bifolio-v0.3.0-x86_64-unknown-linux-musl.tar.gz`,
  },
  {
    id: "linux-arm64",
    label: "Linux CLI (arm64 musl)",
    shortLabel: "Linux arm64",
    platform: "Static musl binary · ARM64 servers",
    filename: "bifolio-v0.3.0-aarch64-unknown-linux-musl.tar.gz",
    url: `${BASE}/bifolio-v0.3.0-aarch64-unknown-linux-musl.tar.gz`,
  },
  {
    id: "vscode",
    label: "VS Code Extension (.vsix)",
    shortLabel: "VS Code .vsix",
    platform: "Inline ICU, Fluent & LQA diagnostics",
    filename: "bifolio-vscode-v0.3.0.vsix",
    url: `${BASE}/bifolio-vscode-v0.3.0.vsix`,
  },
];

export const SHA256SUMS_URL = `${BASE}/SHA256SUMS.txt`;
