;;; textforge.el --- TextForge pipelines with Eglot (Emacs 29+)

(define-derived-mode textforge-mode prog-mode "TextForge"
  "Major mode for TextForge pipelines (.textforge, .tft)."
  (setq-local comment-start "// ")
  (setq-local comment-start-skip "\\(//+\\|#\\)\\s-*")
  (setq-local font-lock-defaults
              '((("^\\s-*\\(//\\|#\\).*$" . font-lock-comment-face)
                 ("^\\s-*\\([A-Za-z]+\\)\\b" 1 font-lock-keyword-face)
                 ("\\_<\\(do\\|assoc\\|apply\\|times\\|in\\|add\\)\\_>" . font-lock-builtin-face)
                 ("{{[^}]*}}" . font-lock-variable-name-face)
                 ("\\[\\[[^]]*\\]\\]" . font-lock-preprocessor-face)))))

(add-to-list 'auto-mode-alist '("\\.\\(textforge\\|tft\\)\\'" . textforge-mode))

(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(textforge-mode . ("textforge-lsp"))))

(add-hook 'textforge-mode-hook #'eglot-ensure)

(provide 'textforge)
;;; textforge.el ends here
