-- Run automatically by lazy.nvim after install/update (and usable from any
-- plugin manager build hook): builds the binary with cargo, or downloads a
-- prebuilt release when Rust is not installed.
local root = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h")
package.path = root .. "/lua/?.lua;" .. root .. "/lua/?/init.lua;" .. package.path
require("duster.build").install({ sync = true })
