export const RELEASE_VERSION = "0.3.1";
export const RELEASE_TAG = "v0.3.1";
export const RELEASES_LATEST_URL = "https://github.com/Huckcity/bifolio/releases/latest";
export const RELEASE_TAG_URL = "https://github.com/Huckcity/bifolio/releases/tag/v0.3.1";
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
    id: "desktop-windows",
    label: "Desktop app for Windows",
    shortLabel: "Windows",
    platform: "Signed installer · Windows 10/11",
    filename: "Bifolio_0.3.1_x64-setup.exe",
    url: `${BASE}/Bifolio_0.3.1_x64-setup.exe`,
  },
  {
    id: "desktop-mac-arm64",
    label: "Desktop app for Mac (Apple chip)",
    shortLabel: "Mac (Apple chip)",
    platform: "Notarised by Apple",
    filename: "Bifolio_0.3.1_aarch64.dmg",
    url: `${BASE}/Bifolio_0.3.1_aarch64.dmg`,
  },
  {
    id: "desktop-mac-x64",
    label: "Desktop app for Mac (Intel chip)",
    shortLabel: "Mac (Intel chip)",
    platform: "Notarised by Apple",
    filename: "Bifolio_0.3.1_x64.dmg",
    url: `${BASE}/Bifolio_0.3.1_x64.dmg`,
  },
  {
    id: "desktop-linux",
    label: "Desktop app for Linux",
    shortLabel: "Linux",
    platform: "Debian and Ubuntu package · AppImage on the release page",
    filename: "Bifolio_0.3.1_amd64.deb",
    url: `${BASE}/Bifolio_0.3.1_amd64.deb`,
  },
  {
    id: "macos-arm64",
    label: "Command line for Mac (Apple chip)",
    shortLabel: "macOS arm64",
    platform: "Notarised binary · Apple Silicon",
    filename: "bifolio-v0.3.1-aarch64-apple-darwin.tar.gz",
    url: `${BASE}/bifolio-v0.3.1-aarch64-apple-darwin.tar.gz`,
  },
  {
    id: "macos-x64",
    label: "Command line for Mac (Intel chip)",
    shortLabel: "macOS x64",
    platform: "Notarised binary · Intel Mac",
    filename: "bifolio-v0.3.1-x86_64-apple-darwin.tar.gz",
    url: `${BASE}/bifolio-v0.3.1-x86_64-apple-darwin.tar.gz`,
  },
  {
    id: "windows-x64",
    label: "Command line for Windows",
    shortLabel: "Windows x64",
    platform: "Signed executable · Windows 10/11",
    filename: "bifolio-v0.3.1-x86_64-pc-windows-msvc.zip",
    url: `${BASE}/bifolio-v0.3.1-x86_64-pc-windows-msvc.zip`,
  },
  {
    id: "linux-x64",
    label: "Command line for Linux (x64)",
    shortLabel: "Linux x64",
    platform: "Static musl binary · Any distro",
    filename: "bifolio-v0.3.1-x86_64-unknown-linux-musl.tar.gz",
    url: `${BASE}/bifolio-v0.3.1-x86_64-unknown-linux-musl.tar.gz`,
  },
  {
    id: "linux-arm64",
    label: "Command line for Linux (arm64)",
    shortLabel: "Linux arm64",
    platform: "Static musl binary · ARM64 servers",
    filename: "bifolio-v0.3.1-aarch64-unknown-linux-musl.tar.gz",
    url: `${BASE}/bifolio-v0.3.1-aarch64-unknown-linux-musl.tar.gz`,
  },
  {
    id: "vscode",
    label: "VS Code Extension (.vsix)",
    shortLabel: "VS Code .vsix",
    platform: "Inline ICU, Fluent & LQA diagnostics",
    filename: "bifolio-vscode-v0.3.1.vsix",
    url: `${BASE}/bifolio-vscode-v0.3.1.vsix`,
  },
];

export const DESKTOP_DOWNLOADS = RELEASE_DOWNLOADS.filter((d) => d.id.startsWith("desktop-"));

export const SHA256SUMS_URL = `${BASE}/SHA256SUMS.txt`;
