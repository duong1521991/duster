-- Build or download the duster binary for the Neovim plugin.
local M = {}

M.repo = "duong1521991/duster"

local function root()
  local src = debug.getinfo(1, "S").source:sub(2)
  return vim.fn.fnamemodify(src, ":p:h:h:h")
end

local function notify(msg, level)
  -- Inside a plugin manager's build step there may be no UI; print as well.
  if #vim.api.nvim_list_uis() == 0 then
    io.stdout:write("duster: " .. msg .. "\n")
  else
    vim.notify("duster: " .. msg, level or vim.log.levels.INFO)
  end
end

--- Rust target triple of a prebuilt release for this machine, or nil.
function M.target()
  local u = (vim.uv or vim.loop).os_uname()
  local arch = ({ x86_64 = "x86_64", amd64 = "x86_64", arm64 = "aarch64", aarch64 = "aarch64" })[u.machine]
  if u.sysname == "Darwin" and arch then
    return arch .. "-apple-darwin"
  elseif u.sysname == "Linux" and arch == "x86_64" then
    return "x86_64-unknown-linux-gnu"
  end
  return nil
end

--- Shell steps for each method, as lists of argv tables.
function M.steps(method)
  local dir = root()
  if method == "cargo" then
    return { { "cargo", "build", "--release", "--locked", "--manifest-path", dir .. "/Cargo.toml" } }
  end
  local target = M.target()
  if not target then
    return nil, "no prebuilt binary for this platform; install Rust (https://rustup.rs) and retry"
  end
  local url = ("https://github.com/%s/releases/latest/download/duster-%s.tar.gz"):format(M.repo, target)
  local archive = dir .. "/bin/duster.tar.gz"
  return {
    { "mkdir", "-p", dir .. "/bin" },
    { "curl", "-fsSL", "-o", archive, url },
    { "tar", "-xzf", archive, "-C", dir .. "/bin" },
    { "rm", "-f", archive },
  }
end

local function pick_method(method)
  if method and method ~= "auto" then
    return method
  end
  if vim.fn.executable("cargo") == 1 then
    return "cargo"
  end
  return "download"
end

--- Run steps one after another. `done(ok, err)` is called at the end.
local function run_async(steps, done)
  local i = 0
  local output = {}
  local function next_step()
    i = i + 1
    if i > #steps then
      return done(true)
    end
    local job = vim.fn.jobstart(steps[i], {
      stdout_buffered = true,
      stderr_buffered = true,
      on_stderr = function(_, data)
        vim.list_extend(output, data or {})
      end,
      on_exit = function(_, code)
        if code ~= 0 then
          done(false, table.concat(steps[i], " ") .. " failed:\n" .. table.concat(output, "\n"))
        else
          next_step()
        end
      end,
    })
    if job <= 0 then
      done(false, "cannot run " .. steps[i][1])
    end
  end
  next_step()
end

local function cleanup()
  vim.fn.delete(root() .. "/bin/duster.tar.gz")
end

local function run_sync(steps)
  for _, step in ipairs(steps) do
    local out = vim.fn.system(step)
    if vim.v.shell_error ~= 0 then
      return false, table.concat(step, " ") .. " failed:\n" .. out
    end
  end
  return true
end

---@param opts? { sync?: boolean, method?: "auto"|"cargo"|"download" }
---@return boolean|nil ok (only for sync installs)
function M.install(opts)
  opts = opts or {}
  local method = pick_method(opts.method)
  local steps, err = M.steps(method)
  if not steps then
    notify(err, vim.log.levels.ERROR)
    if opts.sync then
      error("duster: " .. err)
    end
    return false
  end

  local what = method == "cargo" and "building with cargo (first build takes ~1 min)…"
    or "downloading prebuilt binary…"
  notify(what)

  if opts.sync then
    local ok, e = run_sync(steps)
    if not ok then
      cleanup()
      error("duster: " .. e)
    end
    notify("installed " .. (require("duster").binary() or "?"))
    return true
  end

  run_async(steps, function(ok, e)
    vim.schedule(function()
      if ok then
        notify("installed " .. (require("duster").binary() or "?"))
      else
        cleanup()
        notify(e, vim.log.levels.ERROR)
      end
    end)
  end)
end

return M
