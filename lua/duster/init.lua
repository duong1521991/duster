-- duster.nvim — open the duster disk cleaner in a floating terminal.
local M = {}

---@class DusterConfig
M.defaults = {
  -- Path to the duster binary. nil = auto-detect (plugin build, then $PATH, then ~/.cargo/bin).
  cmd = nil,
  -- Extra command-line arguments, e.g. { "-x" }.
  args = {},
  -- Never delete anything (passes --dry-run).
  dry_run = false,
  -- Do not cross filesystem boundaries (passes -x).
  one_file_system = false,
  -- How to open a file picked with `e` / Enter: "edit", "split", "vsplit", "tabedit", "drop".
  open_cmd = "edit",
  -- Folder scanned by :Duster without an argument: "cwd", "home", or a function returning a path.
  default_path = "cwd",
  window = {
    width = 0.9, -- fraction of the editor (<= 1) or columns (> 1)
    height = 0.85, -- fraction of the editor (<= 1) or lines (> 1)
    border = "rounded",
    title = " duster ",
    winblend = 0,
    -- Use the editor background instead of NormalFloat (which is magenta-ish
    -- Pmenu in some colorschemes and would tint the whole TUI).
    winhighlight = "NormalFloat:Normal,FloatBorder:FloatBorder",
  },
}

M.config = vim.deepcopy(M.defaults)


--- Absolute path of the plugin's root folder.
function M.root()
  local src = debug.getinfo(1, "S").source:sub(2)
  return vim.fn.fnamemodify(src, ":p:h:h:h")
end

---@param opts? DusterConfig
function M.setup(opts)
  M.config = vim.tbl_deep_extend("force", vim.deepcopy(M.defaults), opts or {})
end

local function executable(path)
  return path and path ~= "" and vim.fn.executable(path) == 1
end

--- Find the duster binary. Returns the path, or nil.
function M.binary()
  local exe = vim.fn.has("win32") == 1 and "duster.exe" or "duster"
  local root = M.root()
  local candidates = {
    M.config.cmd and vim.fn.expand(M.config.cmd) or nil,
    root .. "/bin/" .. exe, -- downloaded release binary
    root .. "/target/release/" .. exe, -- built with cargo by the plugin manager
    vim.fn.exepath(exe), -- on $PATH
    vim.fn.expand("~/.cargo/bin/" .. exe), -- cargo install
  }
  for _, c in pairs(candidates) do
    if executable(c) then
      return c
    end
  end
  return nil
end

local function resolve_path(path)
  if path == nil or path == "" then
    local d = M.config.default_path
    if type(d) == "function" then
      path = d()
    elseif d == "home" then
      path = "~"
    else
      path = vim.fn.getcwd()
    end
  end
  path = vim.fn.fnamemodify(vim.fn.expand(path), ":p")
  if vim.fn.isdirectory(path) == 0 then
    -- A file was given (e.g. `:Duster %`): scan its folder.
    path = vim.fn.fnamemodify(path, ":h")
  end
  return path
end

local function dimension(value, total)
  if value <= 1 then
    return math.max(1, math.floor(total * value))
  end
  return math.min(math.floor(value), total)
end

local function win_config()
  local w = M.config.window
  local cols, lines = vim.o.columns, vim.o.lines - vim.o.cmdheight - 1
  local width, height = dimension(w.width, cols - 2), dimension(w.height, lines - 2)
  local cfg = {
    relative = "editor",
    width = width,
    height = height,
    col = math.floor((cols - width) / 2),
    row = math.floor((lines - height) / 2),
    style = "minimal",
    border = w.border,
  }
  if w.title and w.border ~= "none" then
    cfg.title = w.title
    cfg.title_pos = "center"
  end
  return cfg
end

local state = { buf = nil, win = nil }

local function close()
  if state.win and vim.api.nvim_win_is_valid(state.win) then
    vim.api.nvim_win_close(state.win, true)
  end
  if state.buf and vim.api.nvim_buf_is_valid(state.buf) then
    vim.api.nvim_buf_delete(state.buf, { force = true })
  end
  state.win, state.buf = nil, nil
end

--- Open duster in a floating terminal.
---@param path? string folder to scan (default: see `default_path`)
function M.open(path)
  -- Already open: just focus it.
  if state.win and vim.api.nvim_win_is_valid(state.win) then
    vim.api.nvim_set_current_win(state.win)
    vim.cmd("startinsert")
    return
  end

  local bin = M.binary()
  if not bin then
    vim.notify(
      "duster: binary not found. Run :DusterInstall, or `cargo install --git https://github.com/duong1521991/duster`.",
      vim.log.levels.ERROR
    )
    return
  end

  local dir = resolve_path(path)
  local chooser = vim.fn.tempname()
  local cmd = { bin, "--choose-file", chooser }
  if M.config.dry_run then
    table.insert(cmd, "--dry-run")
  end
  if M.config.one_file_system then
    table.insert(cmd, "-x")
  end
  vim.list_extend(cmd, M.config.args or {})
  table.insert(cmd, dir)

  local prev_win = vim.api.nvim_get_current_win()
  state.buf = vim.api.nvim_create_buf(false, true)
  state.win = vim.api.nvim_open_win(state.buf, true, win_config())
  vim.wo[state.win].winblend = M.config.window.winblend or 0
  vim.wo[state.win].winhighlight = M.config.window.winhighlight or ""
  vim.bo[state.buf].filetype = "duster"

  local opts = {
    cwd = dir,
    on_exit = function()
      vim.schedule(function()
        vim.cmd("stopinsert")
        close()
        if vim.api.nvim_win_is_valid(prev_win) then
          vim.api.nvim_set_current_win(prev_win)
        end
        local f = io.open(chooser, "r")
        if f then
          local chosen = vim.trim(f:read("*a") or "")
          f:close()
          os.remove(chooser)
          if chosen ~= "" then
            vim.cmd(M.config.open_cmd .. " " .. vim.fn.fnameescape(chosen))
          end
        end
      end)
    end,
  }
  if vim.fn.has("nvim-0.11") == 1 then
    opts.term = true
    vim.fn.jobstart(cmd, opts)
  else
    vim.fn.termopen(cmd, opts)
  end

  -- Let <Esc> reach duster even if the user maps <Esc> in terminal mode.
  vim.keymap.set("t", "<Esc>", "<Esc>", { buffer = state.buf, nowait = true })

  local group = vim.api.nvim_create_augroup("duster_float", { clear = true })
  vim.api.nvim_create_autocmd("VimResized", {
    group = group,
    callback = function()
      if state.win and vim.api.nvim_win_is_valid(state.win) then
        vim.api.nvim_win_set_config(state.win, win_config())
      end
    end,
  })
  vim.api.nvim_create_autocmd("BufEnter", {
    group = group,
    buffer = state.buf,
    command = "startinsert",
  })
  vim.cmd("startinsert")
end

--- Install / update the duster binary (cargo build, or download a release).
---@param opts? { sync?: boolean, method?: "auto"|"cargo"|"download" }
function M.install(opts)
  return require("duster.build").install(opts)
end

M._state = state

return M
