-- TextForge for Neovim. Put this file in ~/.config/nvim/plugin/ (Linux/macOS)
-- or %LOCALAPPDATA%\nvim\plugin\ (Windows).

vim.filetype.add({
  extension = { textforge = "textforge", tft = "textforge" },
  -- Files without an extension that start with `#!/usr/bin/env txf`.
  pattern = {
    [".*"] = {
      function(_, bufnr)
        local first = vim.api.nvim_buf_get_lines(bufnr, 0, 1, false)[1] or ""
        if first:match("^#!.*txf") then
          return "textforge"
        end
      end,
      { priority = -math.huge },
    },
  },
})

vim.api.nvim_create_autocmd("FileType", {
  pattern = "textforge",
  callback = function()
    vim.bo.commentstring = "// %s"
  end,
})

if vim.lsp.config then
  -- Neovim 0.11+
  vim.lsp.config("textforge", {
    cmd = { "textforge-lsp" },
    filetypes = { "textforge" },
    root_markers = { ".txfrc", ".git" },
  })
  vim.lsp.enable("textforge")
else
  -- Neovim 0.9 / 0.10
  vim.api.nvim_create_autocmd("FileType", {
    pattern = "textforge",
    callback = function(args)
      vim.lsp.start({
        name = "textforge",
        cmd = { "textforge-lsp" },
        root_dir = vim.fs.dirname(vim.fs.find({ ".txfrc", ".git" }, { upward = true, path = args.file })[1] or args.file),
      })
    end,
  })
end
