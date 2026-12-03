# Homebrew formula. Install with:
#   brew tap duong1521991/duster https://github.com/duong1521991/duster
#   brew install --HEAD duster
class Duster < Formula
  desc "Terminal disk cleaner with Vim keybindings (CleanMyMac for the terminal)"
  homepage "https://github.com/duong1521991/duster"
  license "MIT"
  head "https://github.com/duong1521991/duster.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "duster", shell_output("#{bin}/duster --version")
    # A bad path must fail cleanly with exit code 2, not panic.
    assert_match "duster", shell_output("#{bin}/duster #{testpath}/missing 2>&1", 2)
  end
end
