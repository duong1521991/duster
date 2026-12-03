# 🧹 duster

[![CI](https://github.com/duong1521991/duster/actions/workflows/ci.yml/badge.svg)](https://github.com/duong1521991/duster/actions/workflows/ci.yml)

**A fast terminal disk cleaner with Vim keybindings**, think *CleanMyMac* in your terminal, written in Rust.
It also ships as a **Neovim plugin**.

duster scans a folder, shows you **which folders and files take the most space**, finds
**junk that is safe to delete** (caches, `node_modules`, build outputs, Xcode data, the trash…)
and lets you **delete it right from the UI**, all with the motions your fingers already know.

![Browse](docs/screenshots/1-browse.png)

---

## Contents

- [Features](#features)
- [Installation](#installation)
  - [Homebrew (macOS and Linux)](#homebrew-macos-and-linux)
  - [Standalone with cargo](#standalone-with-cargo)
  - [Neovim plugin](#neovim-plugin)
- [Quick start](#quick-start)
- [User guide](#user-guide)
  - [Screen layout](#screen-layout)
  - [Browse tab](#browse-tab)
  - [Junk tab](#junk-tab)
  - [Large files tab](#large-files-tab)
  - [Marking and deleting](#marking-and-deleting)
  - [Opening and yanking files](#opening-and-yanking-files)
- [Vim keybindings](#vim-keybindings)
- [Ex commands](#ex-commands)
- [Command-line options](#command-line-options)
- [Neovim plugin guide](#neovim-plugin-guide)
- [What counts as junk?](#what-counts-as-junk)
- [Safety](#safety)
- [FAQ & troubleshooting](#faq--troubleshooting)
- [Uninstall](#uninstall)
- [Development](#development)

---

## Features

| | |
|---|---|
| 📂 **Browse** | Walk the folder tree, biggest items first, with a percentage and a colored bar relative to the parent folder. |
| 🤖 **AI cleanup** | Finds what AI apps pile up: Claude Desktop's 10+ GB Cowork VM, old Claude Code versions, Claude/ChatGPT/Cursor caches, and downloaded models (Hugging Face, Ollama, LM Studio). Never touches your conversations. |
| 🗑️ **Junk** | Detects caches, `node_modules`, build outputs, Xcode data, logs and trash, grouped by category with totals. |
| 📄 **Large files** | The 300 largest files anywhere in the scanned tree. |
| ⌨️ **Vim motions** | Counts, `gg`/`G`, `Ctrl-d`/`Ctrl-u`, `H`/`M`/`L`, `zz`, visual line mode, `dd`, `yy`, `/` search with `n`/`N`, `:q`, `gt`… |
| 🟩 **Neovim plugin** | `:Duster` opens a floating window; files you pick open in Neovim. Works with lazy.nvim, packer, vim-plug, mini.deps, paq, pckr, `vim.pack` and native packages. |
| ✅ **Safe deletes** | Mark anything in any tab → confirm → **move to Trash** (recoverable) or **delete permanently**. |
| 🧪 **Dry run** | `--dry-run` simulates every delete. |
| ⚡ **Fast** | Parallel scan on all CPU cores; ~200,000 files in under a second on a warm cache. |
| 📏 **Accurate** | Measures **real disk usage** like `du` (allocated blocks), counts hard links once, never follows symlinks. |
| 💽 **Status bar** | Live used/free space of the disk holding the folder, plus RAM. |

---

## Installation

### Homebrew (macOS and Linux)

```bash
brew tap duong1521991/duster https://github.com/duong1521991/duster
brew install --HEAD duster
```

Homebrew installs Rust as a build dependency and builds duster from the latest `main` (about a
minute the first time). Update with `brew upgrade --fetch-HEAD duster`.

### Standalone with cargo

You need Rust **1.88+**. Install it with [rustup](https://rustup.rs) if you don't have it:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Then install duster straight from GitHub:

```bash
cargo install --git https://github.com/duong1521991/duster
```

Or clone the repo and install from it:

```bash
git clone https://github.com/duong1521991/duster
cd duster
cargo install --path .
```

**Prebuilt binaries:** when a release is published, the
[Releases](https://github.com/duong1521991/duster/releases) page has archives for macOS (Apple Silicon and Intel)
and Linux x86_64. Extract `duster` and put it anywhere on your `PATH`, for example `/usr/local/bin`.
On macOS, if Gatekeeper blocks the first run, run `xattr -d com.apple.quarantine ./duster`.

Check that it works:

```bash
duster --version
```

> **macOS:** to scan all of `~/Library` (where most caches live), give your terminal app
> **Full Disk Access**: *System Settings → Privacy & Security → Full Disk Access → enable your
> terminal* (Terminal, iTerm2, WezTerm, Ghostty, Warp…), then restart the terminal.

### Neovim plugin

Requires **Neovim 0.9+**. The plugin lives in this same repository. On install it builds the binary with
`cargo` (about 1 minute the first time). If `cargo` isn't available, it downloads a prebuilt release instead.
If you already have `duster` on your `PATH`, the plugin uses that and no build is needed.

<details open>
<summary><b>lazy.nvim</b></summary>

```lua
{
  "duong1521991/duster",
  cmd = { "Duster", "DusterInstall" },
  keys = { { "<leader>du", "<cmd>Duster<cr>", desc = "Disk usage (duster)" } },
  opts = {},
}
```

lazy.nvim runs the repo's `build.lua` automatically, so you don't need a `build` key.
</details>

<details>
<summary><b>packer.nvim</b></summary>

```lua
use({
  "duong1521991/duster",
  run = "cargo build --release",
  config = function()
    require("duster").setup({})
  end,
})
```
</details>

<details>
<summary><b>vim-plug</b></summary>

```vim
Plug 'duong1521991/duster', { 'do': 'cargo build --release' }
```

Optional configuration:

```vim
lua require('duster').setup({})
```
</details>

<details>
<summary><b>mini.deps</b></summary>

```lua
local function build_duster(args)
  vim.fn.system({ "cargo", "build", "--release", "--manifest-path", args.path .. "/Cargo.toml" })
end
MiniDeps.add({
  source = "duong1521991/duster",
  hooks = { post_install = build_duster, post_checkout = build_duster },
})
require("duster").setup({})
```
</details>

<details>
<summary><b>paq-nvim</b></summary>

```lua
require("paq")({
  { "duong1521991/duster", build = "cargo build --release" },
})
```
</details>

<details>
<summary><b>pckr.nvim</b></summary>

```lua
require("pckr").add({
  { "duong1521991/duster", run = "cargo build --release" },
})
```
</details>

<details>
<summary><b>vim.pack (Neovim 0.12+, built-in)</b></summary>

```lua
vim.api.nvim_create_autocmd("PackChanged", {
  callback = function(ev)
    local d = ev.data
    if d.spec.name == "duster" and (d.kind == "install" or d.kind == "update") then
      vim.system({ "cargo", "build", "--release" }, { cwd = d.path }):wait()
    end
  end,
})
vim.pack.add({ "https://github.com/duong1521991/duster" })
```
</details>

<details>
<summary><b>Native packages (no plugin manager)</b></summary>

```bash
git clone https://github.com/duong1521991/duster \
  ~/.local/share/nvim/site/pack/plugins/start/duster
```

Then run `:DusterInstall` once inside Neovim, and `:helptags ALL` to enable `:h duster`.
</details>

After installing, run **`:checkhealth duster`** to verify that everything is set up.

---

## Quick start

```bash
duster
```

1. duster scans your **home folder** and shows live progress (files, size, speed).
2. When the scan finishes you are in the **Browse** tab, with the largest folders on top.
   Move with `j`/`k`, open a folder with `l` (or `Enter`), go back with `h` (or `-`).
3. Press `gt` to go to the **Junk** tab. The left column lists the junk categories and their sizes.
4. Press `l` to move into the item list. Mark items with `Space`, mark a range with `V` + `j`,
   or mark everything with `a`.
5. Press `dd`. A confirmation dialog lists exactly what will be removed:
   - `y`: move to the **Trash** (safe, recoverable),
   - `D`: **delete permanently** and free the space now,
   - `n` / `Esc`: cancel.
6. Press `q` (or `ZZ`, or `:q`) to quit.

> 💡 Want to practice without risk? Run `duster --dry-run`, or `make demo` to generate a throw-away
> folder full of fake junk.

In Neovim: run `:Duster` (scans the current working directory) or `:Duster ~`.

---

## User guide

### Screen layout

```
╭ 🧹 duster /Users/me ───────────────────────────╮  ← scanned folder
│ ████████ Disk /  206 GB / 252 GB (82%, 46 GB free)  ← disk that holds it
│ ██       RAM  6.5 GB / 16 GB                   │  ← memory
╰────────────────────────────────────────────────╯
  1 Browse │ 2 Junk (6.3 GB) │ 3 Large files       ← tabs (junk total in brackets)
╭ … tab content … ───────────────────────────────╮
╰────────────────────────────────────────────────╯
 j/k move  l/h open/back  Space mark  V visual …   ← key hints
 -- VISUAL LINE -- ● 3 marked (2.7 GB)  freed 1.2 GB   3j   4/12   ← status line
```

The status line (the last line) shows, from left to right:

- **`-- VISUAL LINE --`** while in visual mode.
- **`● N marked (X)`**: how many items are marked and their total size.
- **`freed X`**: space **permanently deleted** this session (really freed).
- **`in Trash X`**: space **moved to the Trash** this session (not freed until you empty the Trash).
- The result of the last action, a search message or an error (`E486: Pattern not found…`).
- On the right: the pending count/operator (Vim's *showcmd*, e.g. `3d`) and the cursor position (`4/12`).

When you type `/`, `?` or `:`, the status line turns into a command line, just like in Vim.

### Browse tab

Each row shows a mark `●`, the **size**, the **percentage of the parent folder**, a **bar**, the **name**
(folders end with `/`) and the **number of files** inside.

Colors follow the share of the parent: 🔴 ≥ 50% · 🟠 ≥ 20% · 🟡 ≥ 5% · 🟢 < 5%.

- `l` / `Enter` / `→`: open a folder. `h` / `-` / `Backspace` / `←`: parent folder (the cursor lands
  back on the folder you came from).
- `s` or `:sort name` / `:sort size`: change the sort order.
- `o` / `gx`: reveal in Finder (macOS) or your file manager (Linux).
- `[no access]` marks a folder that could not be read (missing permissions). Its size is not counted.


### Junk tab

![Junk](docs/screenshots/2-junk-visual.png)

- **Left: categories.** "All junk" plus one row per category, with total size and item count.
  Move with `j`/`k` to filter. The **Info** box explains what the category is and what deleting it means.
- **Right: items.** `l` / `Enter` moves focus into this list; `h` goes back to the categories.
- `Space` marks, `V` starts a visual selection, `a` marks everything in the current category.
- `f` (or `Enter` while in the item list) jumps to the item in the Browse tab so you can inspect it before deleting.

See [What counts as junk?](#what-counts-as-junk) for the full list of rules.

### Large files tab

![Large files](docs/screenshots/4-large-search.png)

The 300 biggest files in the whole tree: old videos, installers (`.iso`, `.dmg`, `.xip`), backups,
ML models… Search with `/` (`/mp4`, `/dmg`), mark and delete as usual. `f` / `Enter` shows where the file lives.

### Marking and deleting

![Confirm](docs/screenshots/3-confirm.png)

1. **Select** what to delete, in any of these ways:
   - `Space`: mark/unmark the current row (`5 Space` marks 5 rows). Marks survive tab switches,
     so you can mark some junk, add a few large files, and delete everything at once.
   - `V` (or `v`): start a **visual line selection**, extend it with any motion (`j`, `5j`, `G`, `/pat`…).
     Then press `Space` to mark the range, or `d` to delete it directly.
   - `a`: mark/unmark every visible item. `u`: clear all marks. `Esc`: leave visual mode,
     then clear the search highlight, then clear marks.
2. **Delete** with `dd`, `x`, `D` or `Delete`:
   - in visual mode → the selected range;
   - otherwise, if anything is marked → all marked items;
   - otherwise → the current row (`3dd` = 3 rows from the cursor).
3. **Confirm** in the dialog (it lists the first 8 items and the total size):

   | Key | Action |
   |---|---|
   | `y` / `Enter` / `t` | Move to the **Trash** (macOS Trash, Linux `~/.local/share/Trash`). Recoverable. |
   | `D` | **Delete permanently**. Frees the space immediately and **cannot be undone**. |
   | `n` / `Esc` / `q` | Cancel. |

4. The tree, the junk list and the large-file list update **immediately**, with no rescan.
   Press `r` (or `:e`) to rescan from scratch after changing files outside duster.

### Opening and yanking files

- `e` opens the selected **file**:
  - standalone: in `$VISUAL` / `$EDITOR` (default `vi`). duster suspends and comes back when you quit the editor;
  - inside the Neovim plugin: duster closes and the file opens in Neovim (with `open_cmd`, see below).
  - Files over **50 MB** need a second `e`, so you don't freeze your editor on a 5 GB video by accident.
- `yy` / `Y` **yanks the absolute path** to the system clipboard (`3yy` / visual `y` yank several paths,
  one per line). This uses the OSC 52 escape sequence and works in iTerm2, WezTerm, kitty, Alacritty, Ghostty,
  Windows Terminal, over SSH, inside tmux (`set -g set-clipboard on`) and inside Neovim's terminal.
  (macOS Terminal.app does not support OSC 52.)

---

## Vim keybindings

Press `g?` (or `F1`, or `:help`) inside duster to see this list.

![Help](docs/screenshots/5-help.png)

**Motions** (all accept a count, e.g. `5j`, `3Ctrl-d`):

| Keys | Action |
|---|---|
| `j` `k` / `↓` `↑` / `Ctrl-n` `Ctrl-p` | Down / up |
| `gg` / `G` | First / last row. `5G` or `5gg`: row 5 |
| `Ctrl-d` / `Ctrl-u` | Half page down / up |
| `Ctrl-f` / `Ctrl-b` / `PgDn` / `PgUp` | Page down / up |
| `Ctrl-e` / `Ctrl-y` | Scroll the view one row (cursor stays on screen) |
| `H` / `M` / `L` | Top / middle / bottom row of the view (`3H`: 3rd from top) |
| `zz` / `zt` / `zb` | Scroll so the cursor row is centered / at the top / at the bottom |
| `l` / `Enter` / `→` | Open folder. In Junk / Large: reveal the item in the Browse tab |
| `h` / `-` / `Backspace` / `←` | Parent folder. In Junk: back to the category list |
| `gt` / `gT` / `{n}gt` | Next / previous / n-th tab (`3gt` = Large files) |
| `Tab` / `Shift-Tab` | Next / previous tab |
| `Home` / `End` | First / last row |

**Search:**

| Keys | Action |
|---|---|
| `/pattern` `Enter` | Search forward in the current list |
| `?pattern` `Enter` | Search backward |
| `n` / `N` | Next / previous match (wraps around, like `wrapscan`) |
| `Esc` / `:noh` | Clear the match highlight |

Search is a substring match with **smartcase**: case-insensitive unless the pattern contains an uppercase letter.
Matches are underlined. In the prompt, `Ctrl-u` clears the line, `Ctrl-w` deletes a word, and `Backspace` on an
empty prompt cancels it.

**Operators, visual mode and marks:**

| Keys | Action |
|---|---|
| `Space` | Mark / unmark (`5 Space` = 5 rows) |
| `V` / `v` | Visual line mode. Extend with any motion; `Esc` / `V` leaves |
| `d` (visual) / `dd` / `x` / `D` / `Del` | Delete: visual range, else marks, else `count` rows |
| `y` (visual) / `yy` / `Y` | Yank absolute path(s) to the clipboard |
| `a` | Mark / unmark all visible items |
| `u` | Clear all marks |

**Other:**

| Keys | Action |
|---|---|
| `e` | Edit the file in `$EDITOR` (or open it in Neovim when running from the plugin) |
| `o` / `gx` | Reveal in Finder / file manager |
| `f` | Find the selected Junk / Large item in the Browse tab |
| `s` | Toggle sort: size ↔ name |
| `r` / `R` / `Ctrl-l` | Rescan |
| `g?` / `F1` | Help |
| `q` / `ZZ` / `ZQ` / `Ctrl-c` | Quit (while scanning, `q` / `Esc` stops the scan and shows the partial result) |

> **Coming from duster 0.1?** The number keys `1` `2` `3` are now **counts** (as in Vim); switch tabs with
> `gt`, `{n}gt` or `Tab`. Delete is `dd` (or `x`) instead of a single `d`, and help moved from `?` to `g?`,
> because `?` now searches backward.

---

## Ex commands

Type `:` and then the command, followed by `Enter`.

![Command line](docs/screenshots/6-cmdline.png)

| Command | Action |
|---|---|
| `:q` `:q!` `:qa` `:wq` `:x` | Quit |
| `:{n}` | Go to row *n* (e.g. `:20`) |
| `:sort size` / `:sort name` | Sort the Browse list |
| `:noh` | Clear the search highlight |
| `:e` / `:rescan` | Rescan |
| `:d` / `:delete` | Delete (same as `dd`) |
| `:tabn [n]` / `:tabp` / `:tabfirst` / `:tablast` | Switch tabs |
| `:marks` | Show the number and total size of marked items |
| `:h` / `:help` | Help |

Unknown commands report `E492: Not an editor command`.

---

## Command-line options

```
duster [OPTIONS] [PATH]
```

| Option | Meaning |
|---|---|
| `PATH` | Folder to scan. Default: your home folder (`$HOME`). |
| `-x`, `--one-file-system` | Don't descend into other disks / mounts (like `du -x`). Recommended when scanning `/`. |
| `-n`, `--dry-run` | Simulate deletes; nothing is ever touched. Shows `[DRY-RUN]` in the header. |
| `--choose-file FILE` | Editor integration: when a file is opened with `e`, write its path to `FILE` and exit instead of launching `$EDITOR`. Used by the Neovim plugin; handy for scripts. |
| `-h`, `--help` | Help. |
| `-V`, `--version` | Version. |

Examples:

```bash
duster                     # your home folder
duster ~/code              # find old node_modules / target folders
duster ~/Library           # macOS: caches, app data, Xcode
duster -x /                # the whole system disk, without external drives
sudo duster -x /           # including folders only root can read (be careful!)
duster --dry-run ~         # look, don't touch
```

Pick a file from a shell script:

```bash
f=$(mktemp); duster --choose-file "$f" ~/Downloads && [ -s "$f" ] && open "$(cat "$f")"
```

---

## Neovim plugin guide

![duster in Neovim](docs/screenshots/8-neovim.png)

### Commands

| Command | Action |
|---|---|
| `:Duster [dir]` | Open duster in a floating window. Without an argument it scans `default_path` (the current working directory by default). Accepts `~`, `%:h`, relative paths; a file path scans its folder. |
| `:DusterInstall [method]` | Build or download the binary. `method` is `auto` (default: cargo if available, otherwise download), `cargo` or `download`. |
| `:checkhealth duster` | Check the Neovim version, the binary, and the build tools. |
| `:h duster` | Full documentation inside Neovim. |

Inside the window you use duster normally. Press `e` (or `Enter` on a file in Browse) to close duster and open
that file in Neovim. Press `q` to close without opening anything. `Esc` is passed through to duster even if you
have a terminal-mode `<Esc>` mapping.

### Configuration

All options with their defaults. You only need to pass the ones you want to change:

```lua
require("duster").setup({
  -- Path to the duster binary. nil = auto-detect: plugin build (target/release or bin/),
  -- then $PATH, then ~/.cargo/bin.
  cmd = nil,
  -- Extra command-line arguments, e.g. { "-x" }.
  args = {},
  -- Pass --dry-run: never delete anything.
  dry_run = false,
  -- Pass -x: stay on one filesystem.
  one_file_system = false,
  -- How to open a file picked with `e`: "edit", "split", "vsplit", "tabedit", "drop".
  open_cmd = "edit",
  -- Folder scanned by :Duster without an argument: "cwd", "home", or a function returning a path.
  default_path = "cwd",
  window = {
    width = 0.9,    -- fraction of the editor (<= 1) or number of columns (> 1)
    height = 0.85,  -- fraction of the editor (<= 1) or number of lines (> 1)
    border = "rounded", -- "single", "double", "solid", "shadow", "none", …
    title = " duster ",
    winblend = 0,
    winhighlight = "NormalFloat:Normal,FloatBorder:FloatBorder",
  },
})
```

### Keymaps

The plugin doesn't create any global keymaps. Add your own:

```lua
vim.keymap.set("n", "<leader>du", "<cmd>Duster<cr>", { desc = "Disk usage (cwd)" })
vim.keymap.set("n", "<leader>dU", "<cmd>Duster ~<cr>", { desc = "Disk usage (home)" })
vim.keymap.set("n", "<leader>dp", function()
  require("duster").open(vim.fn.expand("%:p:h"))
end, { desc = "Disk usage (current file's folder)" })
-- or map the <Plug> mapping:
vim.keymap.set("n", "<leader>du", "<Plug>(duster)")
```

### Lua API

```lua
require("duster").setup(opts)            -- configure
require("duster").open(path?)            -- open the floating window
require("duster").binary()               -- resolved binary path, or nil
require("duster").install({ sync?, method? }) -- build/download the binary
```

---

## What counts as junk?

Only data that can be **regenerated**. duster **never deletes anything on its own**: you always mark and confirm.

| Category | Folders detected | What happens if you delete it? |
|---|---|---|
| **AI app caches** | `Cache`, `Code Cache`, `GPUCache`, `Dawn*Cache`, `GrShaderCache`, `ShaderCache`, `CachedData`, `CachedExtensionVSIXs`, `Crashpad`, `logs` and `Service Worker/CacheStorage` inside the data folder of Claude, ChatGPT, Cursor, Windsurf, Perplexity and LM Studio (`~/Library/Application Support/<app>`, `~/.config/<app>`, `AppData/Roaming/<app>`); `~/Library/Caches` entries starting with `com.anthropic.`, `com.openai.`, `ai.perplexity.`, Cursor's and Windsurf's bundle ids (`.ShipIt` update downloads included), `claude-cli-nodejs`; Cursor `snapshots/`; Claude Code `~/.claude/{debug,shell-snapshots,statsig,todos,logs,image-cache}` | Rebuilt by the app. Quit the app first. |
| **AI VMs & old versions** | Claude Desktop `vm_bundles/` (the Cowork Linux VM: `claudevm.bundle` with `rootfs.img`, often 10+ GB and never shrunk), `claude-code/` and `claude-code-vm/` (Claude Code builds Desktop downloads for itself); `~/.local/share/claude/versions/*` except the newest | Downloaded again the next time you use Cowork / Claude Code. Files left inside past Cowork sessions are lost. Quit Claude first. |
| **AI models** | `~/.cache/huggingface/hub/models--*` (one row per model, also `datasets--*`, `spaces--*`), `~/.ollama/models`, `~/.lmstudio/models`, `~/.cache/lm-studio/models`, `~/.cache/torch/hub`, `~/.cache/whisper` | Safe, but the model has to be downloaded again (often many GB) before its next use. |
| **App caches** | `~/.cache`, `~/Library/Caches`, `.cache` inside projects | Apps rebuild their caches. Quit the app first. |
| **Package manager caches** | `~/.npm/_cacache`, `~/.cargo/registry`, `~/.cargo/git`, `~/.gradle/caches`, `~/.gradle/wrapper`, `~/.m2/repository`, `~/go/pkg/mod`, `.pnpm-store`, `~/.yarn/cache`, `~/.bun/install`, `~/.cocoapods/repos`, `Library/Caches/{Homebrew,Yarn,pip,pnpm,CocoaPods}` | Packages are downloaded again when needed (the next build is slower). |
| **node_modules** | every `node_modules` folder (nested ones are not listed twice) | Run `npm install` / `pnpm i` / `yarn` again. |
| **Build outputs** | `target/` (only next to a `Cargo.toml`), `build/` (next to `build.gradle`, `CMakeLists.txt` or `pubspec.yaml`), project `.gradle/`, `.next`, `.nuxt`, `.svelte-kit`, `.turbo`, `.parcel-cache`, `.angular`, `.dart_tool`, `DerivedData` | Rebuilt on the next build. |
| **Python caches** | `__pycache__`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.tox`, `.nox` | Recreated automatically. |
| **Xcode data** | `~/Library/Developer/Xcode/{DerivedData, iOS DeviceSupport, watchOS DeviceSupport, Archives}`, `CoreSimulator/Caches` | Xcode rebuilds them. ⚠️ `Archives` holds archived builds you may have submitted to the App Store, so check first. |
| **Logs** | `~/Library/Logs` | Just log files. |
| **Trash** | `~/.Trash`, `.Trashes`, `~/.local/share/Trash` | Already-trashed files. Deleting them here (with `D`) really frees the space. |

![AI junk](docs/screenshots/7-ai-junk.png)

**Never listed (AI):** conversations and settings — Claude Desktop `IndexedDB`, `Local Storage`,
`claude_desktop_config.json`; ChatGPT `~/Library/Application Support/com.openai.chat`; Claude Code
`~/.claude/projects` (transcripts and memory), `file-history` (`/rewind`), `plugins`, settings; Cursor
`User/globalStorage` (`state.vscdb` holds your chats); Codex `~/.codex/sessions`; Gemini CLI `~/.gemini`. These can grow
large too: find them in the Browse tab and decide yourself (e.g. Cursor's *Delete Old Chats*, `claude purge`).

**Not** considered junk: a `target/` or `build/` folder without a matching project file, `venv`, `dist`, documents,
photos, videos… Big media files show up in the Large files tab so you can decide yourself.

---

## Safety

- **Always asks for confirmation**, listing what will be deleted and the total size.
- **Trash is the default** (`y` / `Enter`) and is recoverable. Permanent deletion needs an explicit **`D`**.
- The scanned root folder itself can never be deleted.
- If you mark both a folder and something inside it, only the folder is deleted (no double delete).
- **Symlinks are never followed**: deleting a symlink removes the link, not its target.
- Failed deletes (permissions, locked files…) are reported in the status line, and those items stay in the list.
- Opening a file over 50 MB in an editor requires pressing `e` twice.
- `--dry-run` (or `dry_run = true` in Neovim) lets you rehearse the whole workflow safely.

---

## FAQ & troubleshooting

**I deleted files but the free space didn't change.**
You chose "Move to Trash" (`y`), which only moves files. Empty the Trash (Finder → Empty Trash), or in duster go to
Junk → **Trash**, mark it and delete with `dd` → `D`. Use `D` directly next time if you are sure.
On macOS, local Time Machine snapshots can also hold on to space for a while: `tmutil listlocalsnapshots /`.

**Lots of `[no access]`, or `~/Library` looks too small.**
macOS blocks access. Give your terminal **Full Disk Access** (see [Installation](#installation)) and restart it.
For system folders on macOS or Linux, run `sudo duster -x /`.

**Sizes differ from Finder's "Get Info".**
duster reports real disk usage (like `du`); Finder often shows the logical size. Compressed, sparse and very small
files differ, and hard links are counted once.

**Scanning `/` is slow, or goes into external or network drives.**
Use `-x` to stay on one disk. While scanning, press `q` to stop and browse the partial result.

**`yy` doesn't copy anything.**
Your terminal must support OSC 52 (most modern ones do; macOS Terminal.app doesn't). In tmux add
`set -g set-clipboard on`. The path is also shown in the status line.

**macOS asks "Terminal wants to control Finder".**
duster moves files to the Trash through Finder so that "Put Back" works. Click **OK** once. If you denied it:
*System Settings → Privacy & Security → Automation → enable Finder for your terminal*.

**Neovim: "duster binary not found".**
Run `:DusterInstall`, or install the CLI with `cargo install --git https://github.com/duong1521991/duster`, or set
`cmd = "/path/to/duster"`. Then check `:checkhealth duster`. If your plugin manager's build step failed (for example
Rust wasn't installed yet), just run `:DusterInstall` again.

**Neovim: the floating window has a strange background color.**
Adjust `window.winhighlight`. The default maps `NormalFloat` to `Normal` so the TUI gets your editor's background.

**Colors or box characters look broken.**
Use a terminal with Unicode and 256-color support; any modern terminal works. A window at least ~100 columns wide is recommended.

**I deleted something by mistake.**
If you used `y`, open the Trash and use "Put Back". After a permanent `D` delete, only a backup (Time Machine…) can help.

---

## Uninstall

```bash
cargo uninstall duster          # if installed with cargo
brew uninstall duster           # if installed with Homebrew
brew untap duong1521991/duster
```

For the Neovim plugin, remove it from your plugin manager's spec (the binary lives inside the plugin folder).
duster creates no config files or other data.

---

## Development

```bash
git clone https://github.com/duong1521991/duster && cd duster
cargo run -- ~/code        # run a debug build
make test                  # Rust unit + end-to-end tests
make test-nvim             # headless Neovim plugin test (needs nvim >= 0.9)
make lint                  # rustfmt --check + clippy -D warnings
make demo                  # create /tmp/duster-demo full of fake junk and open it with --dry-run
make release               # optimized binary: target/release/duster
```

Source layout:

```
src/
  main.rs       CLI (clap), terminal setup, event loop, $EDITOR + OSC 52 clipboard
  scanner.rs    parallel scan (rayon), size tree, node removal with ancestor size updates
  junk.rs       junk detection rules, largest-files list
  app.rs        app state, Vim key handling (counts, operators, modes, ex commands), background jobs
  ui.rs         rendering (ratatui)
lua/duster/     Neovim plugin: init.lua (float + config), build.lua, health.lua
plugin/         Neovim command definitions
doc/duster.txt  Vim help file
build.lua       auto-run by lazy.nvim to build the binary
tests/          headless Neovim integration test
```

Tests:

- `cargo test` runs scanner and junk-rule unit tests, plus end-to-end tests that drive a real `App` with Vim key
  sequences (`keys(&mut app, "3j<CR>Vjd")`) on temporary folders and check the files on disk.
- `tests/nvim_spec.lua` starts real Neovim, opens `:Duster`, types into the floating terminal, and checks that
  the picked file opens in Neovim, that options work and that `:checkhealth` passes.

The development environment comes with `rust-toolchain.toml` (stable + rustfmt + clippy), a `.devcontainer/` for
VS Code / Codespaces, and GitHub Actions CI. CI runs fmt, clippy and tests on Linux and macOS, plus the Neovim
test on 0.9.5, 0.10, stable and nightly. Pushing a `v*` tag builds macOS (arm64, x86_64) and Linux binaries and
attaches them to a GitHub Release, which is what `:DusterInstall download` fetches:

```bash
git tag v0.2.0 && git push origin v0.2.0
```

## License

[MIT](LICENSE)
