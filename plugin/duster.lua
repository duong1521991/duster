if vim.g.loaded_duster then
  return
end
vim.g.loaded_duster = true

vim.api.nvim_create_user_command("Duster", function(cmd)
  require("duster").open(cmd.args)
end, {
  nargs = "?",
  complete = "dir",
  desc = "Open the duster disk cleaner (optionally on a folder)",
})

vim.api.nvim_create_user_command("DusterInstall", function(cmd)
  local method = cmd.args ~= "" and cmd.args or "auto"
  require("duster").install({ method = method })
end, {
  nargs = "?",
  complete = function()
    return { "auto", "cargo", "download" }
  end,
  desc = "Build (cargo) or download the duster binary",
})

vim.keymap.set("n", "<Plug>(duster)", function()
  require("duster").open()
end, { desc = "Open duster" })
