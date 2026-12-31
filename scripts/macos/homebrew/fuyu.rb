cask "fuyu" do
  version "0.3.19"
  sha256 "9cd1d06bdf1305cbc383d7b7f0dc750b3865873bbd02e8b0a9a22d35e362e256"

  url "https://github.com/TixXin/fuyu/releases/download/v#{version}/Fuyu_#{version}_aarch64.dmg",
      verified: "github.com/TixXin/fuyu/"
  name "Fuyu"
  desc "Floating desktop island for tasks, clipboard, messages, music and AI agents"
  homepage "https://fuyu.tix.xin/"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on arch: :arm64
  depends_on macos: :sequoia

  app "Fuyu.app"

  uninstall quit: "com.tixxin.fuyu"

  zap trash: [
    "~/.fuyu",
    "~/Library/Application Support/com.tixxin.fuyu",
    "~/Library/Caches/com.tixxin.fuyu",
    "~/Library/Preferences/com.tixxin.fuyu.plist",
    "~/Library/Saved Application State/com.tixxin.fuyu.savedState",
    "~/Library/WebKit/com.tixxin.fuyu",
  ]
end
