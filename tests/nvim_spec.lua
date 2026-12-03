-- Headless Neovim integration test for the duster plugin.
-- Run from the repo root (after `cargo build --release`):
--   nvim --headless --clean -c "luafile tests/nvim_spec.lua"
local root = vim.fn.getcwd()
vim.opt.rtp:prepend(root)
vim.cmd("runtime plugin/duster.lua")
vim.o.columns, vim.o.lines = 140, 40

local failures = 0
local function check(cond, msg)
  if cond then
    io.stdout:write("ok   - " .. msg .. "\n")
  else
    failures = failures + 1
    io.stdout:write("FAIL - " .. msg .. "\n")
  end
end

local function buf_text(buf)
  if not (buf and vim.api.nvim_buf_is_valid(buf)) then
    return ""
  end
  return table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n")
end

local function floats()
  local n = 0
  for _, w in ipairs(vim.api.nvim_list_wins()) do
    if vim.api.nvim_win_get_config(w).relative ~= "" then
      n = n + 1
    end
  end
  return n
end

local duster = require("duster")
duster.setup({})

-- 1. commands & binary
check(vim.fn.exists(":Duster") == 2, ":Duster command exists")
check(vim.fn.exists(":DusterInstall") == 2, ":DusterInstall command exists")
local bin = duster.binary()
check(bin ~= nil, "binary auto-detected: " .. tostring(bin))

-- fixture: a folder with a big file and a small one
local tmp = vim.fn.tempname()
vim.fn.mkdir(tmp .. "/sub", "p")
vim.fn.writefile({ string.rep("x", 200000) }, tmp .. "/big.txt")
vim.fn.writefile({ "small" }, tmp .. "/sub/small.txt")

-- 2. :Duster opens a floating terminal running the TUI
vim.cmd("Duster " .. tmp)
local buf = duster._state.buf
check(floats() == 1, "floating window opened")
check(vim.bo[buf].buftype == "terminal", "buffer is a terminal")
check(vim.bo[buf].filetype == "duster", "filetype=duster")
local scanned = vim.wait(10000, function()
  return buf_text(buf):find("Scanned") ~= nil
end, 50)
check(scanned, "TUI rendered and finished scanning")
check(buf_text(buf):find("big.txt", 1, true) ~= nil, "TUI lists big.txt")

-- 3. vim motions inside the float: 3gt -> Large files tab, `e` -> pick file
local chan = vim.bo[buf].channel
vim.api.nvim_chan_send(chan, "3gt")
vim.wait(2000, function()
  return buf_text(buf):find("largest files") ~= nil
end, 50)
check(buf_text(buf):find("largest files") ~= nil, "3gt switched to the Large files tab")
vim.api.nvim_chan_send(chan, "e")
local opened = vim.wait(5000, function()
  return vim.api.nvim_buf_get_name(0):find("big.txt", 1, true) ~= nil
end, 50)
check(opened, "`e` opened the chosen file in Neovim: " .. vim.api.nvim_buf_get_name(0))
check(floats() == 0, "float closed after choosing")

-- 4. :Duster with no argument uses the cwd; q quits without opening anything
vim.cmd("cd " .. tmp .. "/sub")
local before = vim.api.nvim_buf_get_name(0)
vim.cmd("Duster")
buf = duster._state.buf
vim.wait(10000, function()
  return buf_text(buf):find("Scanned") ~= nil
end, 50)
check(buf_text(buf):find("small.txt", 1, true) ~= nil, ":Duster without args scans the cwd")
vim.api.nvim_chan_send(vim.bo[buf].channel, ":q\r")
vim.wait(5000, function()
  return floats() == 0
end, 50)
check(floats() == 0, ":q inside duster closes the float")
check(vim.api.nvim_buf_get_name(0) == before, "no file opened after :q")

-- 5. options are passed through
duster.setup({ dry_run = true, open_cmd = "vsplit" })
vim.cmd("Duster " .. tmp)
buf = duster._state.buf
vim.wait(10000, function()
  return buf_text(buf):find("Scanned") ~= nil
end, 50)
check(buf_text(buf):find("DRY-RUN", 1, true) ~= nil, "dry_run = true shows [DRY-RUN]")
vim.api.nvim_chan_send(vim.bo[buf].channel, "3gte")
vim.wait(5000, function()
  return floats() == 0 and #vim.api.nvim_tabpage_list_wins(0) == 2
end, 50)
check(#vim.api.nvim_tabpage_list_wins(0) == 2, "open_cmd = vsplit opens a split")

-- 6. build helpers & health check
local build = require("duster.build")
local steps = build.steps("cargo")
check(steps[1][1] == "cargo" and vim.tbl_contains(steps[1], "--release"), "cargo build step")
local dl = build.steps("download")
check(dl and dl[2][#dl[2]]:find("releases/latest/download/duster%-") ~= nil, "download URL for " .. tostring(build.target()))
vim.cmd("checkhealth duster")
-- Newer Neovim fills the health buffer asynchronously: wait for it.
local health = ""
vim.wait(5000, function()
  for _, b in ipairs(vim.api.nvim_list_bufs()) do
    if vim.bo[b].filetype == "checkhealth" then
      health = buf_text(b)
      if health:find("duster", 1, true) and (health:find("binary:", 1, true) or health:find("ERROR")) then
        return true
      end
    end
  end
  return false
end, 50)
check(health:find("binary:", 1, true) ~= nil and health:find("ERROR") == nil, ":checkhealth duster passes")

io.stdout:write(failures == 0 and "\nALL PASSED\n" or ("\n" .. failures .. " FAILED\n"))
vim.cmd(failures == 0 and "qa!" or "cquit 1")
