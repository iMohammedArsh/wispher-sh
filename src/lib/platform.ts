/** The words that differ between a Mac and a Windows PC. */
export function platformWords(platform: "macos" | "windows") {
  return platform === "macos"
    ? {
        computer: "Mac",
        os: "macOS",
        settings: "System Settings",
        micPath: "System Settings → Privacy & Security → Microphone",
        secrets: "your keychain",
        tray: "menu bar",
      }
    : {
        computer: "PC",
        os: "Windows",
        settings: "Windows Settings",
        micPath: "Windows Settings → Privacy & security → Microphone",
        secrets: "Windows Credential Manager",
        tray: "system tray",
      };
}
