-- :checkhealth duster
local M = {}

local h = vim.health
local start = h.start or h.report_start
local ok = h.ok or h.report_ok
local warn = h.warn or h.report_warn
local err = h.error or h.report_error
local info = h.info or h.report_info

function M.check()
  start("duster")

  if vim.fn.has("nvim-0.9") == 1 then
    ok("Neovim " .. tostring(vim.version()))
  else
    err("Neovim 0.9 or newer is required")
  end

  local duster = require("duster")
  local bin = duster.binary()
  if bin then
    local version = vim.trim(vim.fn.system({ bin, "--version" }))
    if vim.v.shell_error == 0 then
      ok(("binary: %s (%s)"):format(bin, version))
    else
      err(("binary %s does not run: %s"):format(bin, version))
    end
  else
    err("duster binary not found", {
      "Run :DusterInstall",
      "or: cargo install --git https://github.com/duong1521991/duster",
      "or set `cmd` in require('duster').setup({ cmd = '/path/to/duster' })",
    })
  end

  if vim.fn.executable("cargo") == 1 then
    ok("cargo found: :DusterInstall builds from source")
  else
    local target = require("duster.build").target()
    if target and vim.fn.executable("curl") == 1 and vim.fn.executable("tar") == 1 then
      info("cargo not found: :DusterInstall downloads the prebuilt " .. target .. " binary")
    else
      warn("neither cargo nor a prebuilt binary for this platform is available", {
        "Install Rust: https://rustup.rs",
      })
    end
  end

  local c = duster.config
  info(("config: open_cmd=%s, default_path=%s, dry_run=%s"):format(
    c.open_cmd,
    type(c.default_path) == "function" and "<function>" or tostring(c.default_path),
    tostring(c.dry_run)
  ))
end

return M
