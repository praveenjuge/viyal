cask "viyal" do
  version "@VERSION@"
  sha256 "@SHA256@"

  url "https://github.com/praveenjuge/viyal/releases/download/v#{version}/@DMG@"
  name "Viyal"
  desc "Icon library manager for designers and developers"
  homepage "https://github.com/praveenjuge/viyal"

  auto_updates true
  depends_on arch: :arm64
  depends_on macos: :sequoia

  app "Viyal.app"

  zap trash: [
    "~/Library/Application Support/Viyal",
    "~/Library/Caches/com.praveenjuge.viyal",
    "~/Library/Preferences/com.praveenjuge.viyal.plist",
  ]
end
