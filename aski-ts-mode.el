;;; aski-ts-mode.el --- Tree-sitter mode for aski -*- lexical-binding: t; -*-

;; Author: Li
;; Version: 0.2.0
;; Keywords: languages
;; Package-Requires: ((emacs "29.1"))

;;; Commentary:
;; Tree-sitter powered major mode for .aski files (v0.9).
;; Requires the tree-sitter-aski grammar to be installed.
;;
;; Install grammar: M-x treesit-install-language-grammar RET aski
;; Or via Nix: packages.tree-sitter-aski

;;; Code:

(require 'treesit)

(defgroup aski-ts nil
  "Tree-sitter mode for aski."
  :group 'languages)

(defcustom aski-ts-mode-indent-offset 2
  "Number of spaces for each indentation step in `aski-ts-mode'."
  :type 'integer
  :group 'aski-ts)

;; Grammar source for treesit-install-language-grammar
(add-to-list 'treesit-language-source-alist
             '(aski "https://github.com/Criome/aski" nil "tree-sitter-aski/src"))

;; ── Font-lock — standard faces only (like rust-ts-mode) ──

(defvar aski-ts-mode--font-lock-settings
  (treesit-font-lock-rules
   :language 'aski
   :feature 'comment
   '((comment) @font-lock-comment-face)

   :language 'aski
   :feature 'string
   '((string_literal) @font-lock-string-face
     (string_content) @font-lock-string-face
     (string_escape) @font-lock-escape-face
     (string_interpolation "$" @font-lock-escape-face)
     (string_inline_eval "[" @font-lock-escape-face)
     (string_inline_eval "]" @font-lock-escape-face))

   :language 'aski
   :feature 'number
   '((integer_literal) @font-lock-number-face
     (float_literal) @font-lock-number-face)

   :language 'aski
   :feature 'constant
   '((boolean_literal) @font-lock-constant-face
     (const_ref) @font-lock-constant-face
     (const_decl name: (_) @font-lock-constant-face)
     (stub) @font-lock-warning-face)

   :language 'aski
   :feature 'keyword
   '(;; ^ return — keyword face, control flow
     (return_expr "^" @font-lock-keyword-face)
     ;; > yield — also control flow
     (yield_expr "#" @font-lock-keyword-face)
     ;; (| |) match delimiters — keyword face, replaces match/if/for
     (match_expr "(|" @font-lock-keyword-face)
     (match_expr "|)" @font-lock-keyword-face)
     ;; v0.9: matching method bodies (| |)
     (matching_body "(|" @font-lock-keyword-face)
     (matching_body "|)" @font-lock-keyword-face)
     ;; v0.9: tail-recursive bodies [| |]
     (tail_body "[|" @font-lock-keyword-face)
     (tail_body "|]" @font-lock-keyword-face)
     ;; Pub — keyword-like
     (pub_decl "Pub" @font-lock-keyword-face)
     ;; # contract — preprocessor (compile-time constraint)
     (contract "#" @font-lock-preprocessor-face)
     ;; Macro delimiters < > — keyword face (transformation boundary)
     (macro_application "<" @font-lock-keyword-face)
     (macro_application ">" @font-lock-keyword-face)
)

   :language 'aski
   :feature 'type
   '((type_identifier) @font-lock-type-face
     (self_type) @font-lock-builtin-face
     (generic_type (type_identifier) @font-lock-type-face))

   :language 'aski
   :feature 'definition
   :override t
   '(;; Domain declaration — preprocessor face (defining a new type)
     (domain_decl name: (type_identifier) @font-lock-preprocessor-face)
     ;; Struct — property-name face (defines a structure)
     (struct_decl name: (type_identifier) @font-lock-variable-name-face)
     ;; Trait — function-name face (defines behavior contracts, camelCase verbs)
     (trait_decl name: (identifier) @font-lock-function-name-face)
     ;; Module — preprocessor face (namespace boundary)
     (module_decl name: (type_identifier) @font-lock-preprocessor-face)
     ;; Macro application — preprocessor face (transformation)
     (macro_application (type_identifier) @font-lock-preprocessor-face)
     ;; Alias / refinement — type face (they ARE types)
     (type_alias name: (type_identifier) @font-lock-type-face)
     (refinement_type name: (type_identifier) @font-lock-type-face))

   :language 'aski
   :feature 'constructor
   :override t
   '(;; Variants are constants — fixed identity values
     (variant (type_identifier) @font-lock-constant-face)
     ;; Match patterns in inline (| |) are also variants
     (match_arm_pattern (type_identifier) @font-lock-constant-face)
     ;; v0.9: commit arm patterns
     (commit_arm (type_identifier) @font-lock-constant-face)
     ;; v0.9: backtrack arm patterns
     (backtrack_arm (type_identifier) @font-lock-constant-face)
     ;; v0.9: destructure arm patterns
     (destructure_arm (type_identifier) @font-lock-constant-face))

   :language 'aski
   :feature 'builtin
   :override t
   '((main_block "Main" @font-lock-builtin-face)
     (stdout_expr "StdOut" @font-lock-builtin-face)
     (stderr_expr "StdErr" @font-lock-builtin-face)
     (self_ref) @font-lock-builtin-face
     (wildcard) @font-lock-builtin-face)

   :language 'aski
   :feature 'function
   '(;; v0.9: no function_def — all methods are in impls
     (trait_method_sig name: (identifier) @font-lock-function-name-face)
     (trait_method_default name: (identifier) @font-lock-function-name-face)
     (impl_member name: (identifier) @font-lock-function-name-face)
     (inherent_method name: (identifier) @font-lock-function-name-face))

   :language 'aski
   :feature 'property
   '(;; Struct field declarations
     (struct_field name: (type_identifier) @font-lock-property-name-face)
     ;; Struct construction arguments
     (struct_construction_arg (type_identifier) @font-lock-property-use-face))

   :language 'aski
   :feature 'variable
   '(;; @Instance references — variable face
     (instance_ref) @font-lock-variable-use-face
     ;; Parameters — variable-name face (definition site)
     (param (instance_ref) @font-lock-variable-name-face)
     ;; v0.9: same-type binding — variable-name face (definition site)
     (same_type_new name: (instance_ref) @font-lock-variable-name-face)
     ;; v0.9: sub-type binding — variable-name face
     (sub_type_new name: (instance_ref) @font-lock-variable-name-face)
     ;; v0.9: mutable binding — variable-name face
     (mutable_new name: (instance_ref) @font-lock-variable-name-face)
     ;; v0.9: mutable set — variable-use face
     (mutable_set name: (instance_ref) @font-lock-variable-use-face)
     ;; v0.9: sub-type declaration — variable-name face
     (sub_type_decl name: (type_identifier) @font-lock-variable-name-face)
     ;; Legacy binding declarations
     (binding_decl name: (instance_ref) @font-lock-variable-name-face)
     ;; Loop labels
     (label (identifier) @font-lock-preprocessor-face))

   :language 'aski
   :feature 'operator
   :override t
   '(;; Arithmetic / comparison operators
     (binary_expr "+" @font-lock-operator-face)
     (binary_expr "-" @font-lock-operator-face)
     (binary_expr "*" @font-lock-operator-face)
     (binary_expr "/" @font-lock-operator-face)
     (binary_expr "%" @font-lock-operator-face)
     (binary_expr "==" @font-lock-operator-face)
     (binary_expr "!=" @font-lock-operator-face)
     (binary_expr "<" @font-lock-operator-face)
     (binary_expr ">" @font-lock-operator-face)
     (binary_expr "<=" @font-lock-operator-face)
     (binary_expr ">=" @font-lock-operator-face)
     (binary_expr "&&" @font-lock-operator-face)
     (binary_expr "||" @font-lock-operator-face)
     (range_expr ".." @font-lock-operator-face)
     (range_expr "..=" @font-lock-operator-face)
     ;; ? error propagation — keyword face (control flow)
     (error_propagation_expr "?" @font-lock-keyword-face)
     ;; @ : ~ ! sigils — the unique aski markers
     ;; Use keyword face so they POP visually
     (borrow_ref ":" @font-lock-keyword-face)
     (mutable_borrow_ref "~" @font-lock-keyword-face)
     (instance_ref "@" @font-lock-keyword-face)
     (const_ref "!" @font-lock-keyword-face)
     ;; v0.9: ~ on mutable bindings
     (mutable_new "~" @font-lock-keyword-face)
     (mutable_set "~" @font-lock-keyword-face))

   :language 'aski
   :feature 'punctuation
   :override t
   '(["(" ")" "[" "]" "{" "}" "<" ">" "{|" "|}"] @font-lock-bracket-face
     ["." "|" "&"] @font-lock-delimiter-face))
  "Font-lock settings for `aski-ts-mode'.")

;; ── Indentation ──

(defvar aski-ts-mode--indent-rules
  `((aski
     ((parent-is "source_file") column-0 0)
     ((node-is ")") parent-bol 0)
     ((node-is "]") parent-bol 0)
     ((node-is "}") parent-bol 0)
     ((node-is ">") parent-bol 0)
     ((node-is "|)") parent-bol 0)
     ((parent-is "domain_decl") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "struct_decl") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "function_body") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "tail_body") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "matching_body") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "commit_arm") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "backtrack_arm") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "destructure_arm") parent-bol ,aski-ts-mode-indent-offset)
     ;; closure removed — no closures in aski
     ((parent-is "match_expr") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "match_arm_body") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "module_decl") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "main_block") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "trait_body") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "trait_impl") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "inherent_impl") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "inline_eval") parent-bol ,aski-ts-mode-indent-offset)
     ((parent-is "macro_application") parent-bol ,aski-ts-mode-indent-offset)
     (no-node parent-bol 0)))
  "Indentation rules for `aski-ts-mode'.")

;; ── Navigation (defun movement) ──

(defvar aski-ts-mode--defun-type-regexp
  (regexp-opt '("domain_decl"
                "struct_decl"
                "trait_decl"
                "trait_impl"
                "inherent_impl"
                "main_block"
                "module_decl"
                "const_decl"
                "type_alias"))
  "Regexp matching top-level definition node types.")

;; ── Imenu ──

(defvar aski-ts-mode--imenu-settings
  '(("Domain" "\\`domain_decl\\'" nil nil)
    ("Struct" "\\`struct_decl\\'" nil nil)
    ("Trait" "\\`trait_decl\\'" nil nil)
    ("Impl" "\\`trait_impl\\'" nil nil)
    ("Impl" "\\`inherent_impl\\'" nil nil)
    ("Constant" "\\`const_decl\\'" nil nil)
    ("Module" "\\`module_decl\\'" nil nil)
    ("Alias" "\\`type_alias\\'" nil nil))
  "Imenu settings for `aski-ts-mode'.")

;; ── Mode definition ──

;;;###autoload
(define-derived-mode aski-ts-mode prog-mode "Aski"
  "Tree-sitter major mode for aski (v0.9)."
  :group 'aski-ts

  ;; Comments
  (setq-local comment-start ";; ")
  (setq-local comment-end "")
  (setq-local comment-start-skip ";;+\\s-*")

  ;; Indentation
  (setq-local indent-tabs-mode nil)
  (setq-local tab-width aski-ts-mode-indent-offset)
  (setq-local treesit-simple-indent-rules aski-ts-mode--indent-rules)

  ;; Font-lock — mirrors rust-ts-mode's 4-level structure
  (setq-local treesit-font-lock-feature-list
              '((comment definition)
                (keyword string)
                (builtin constant constructor number type)
                (function operator property punctuation variable)))
  (setq-local treesit-font-lock-settings
              aski-ts-mode--font-lock-settings)

  ;; Navigation
  (setq-local treesit-defun-type-regexp aski-ts-mode--defun-type-regexp)

  ;; Imenu
  (setq-local treesit-simple-imenu-settings aski-ts-mode--imenu-settings)

  ;; Activate tree-sitter
  (treesit-parser-create 'aski)
  (treesit-major-mode-setup))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.aski\\'" . aski-ts-mode))

(provide 'aski-ts-mode)
;;; aski-ts-mode.el ends here
