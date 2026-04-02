;; Aski v0.9 — indentation rules

;; Function/method bodies
(function_body "[" @indent.begin "]" @indent.end)

;; Struct declarations
(struct_decl "{" @indent.begin "}" @indent.end)

;; Domain declarations (multiline)
(domain_decl "(" @indent.begin ")" @indent.end)

;; Module bodies
(module_decl "{" @indent.begin "}" @indent.end)

;; Trait bodies
(trait_body "[" @indent.begin "]" @indent.end)

;; Trait impl inner bodies
(trait_impl "[" @indent.begin "]" @indent.end)

;; Inherent impl
(inherent_impl "[" @indent.begin "]" @indent.end)

;; Match / iteration
(match_expr "(|" @indent.begin "|)" @indent.end)
(for_each_expr "(|" @indent.begin "|)" @indent.end)

;; Closures
(closure "[" @indent.begin "]" @indent.end)

;; Loops
(loop_expr "[" @indent.begin "]" @indent.end)

;; Inline eval
(inline_eval "[" @indent.begin "]" @indent.end)

;; Struct construction (multiline)
(struct_construction "(" @indent.begin ")" @indent.end)

;; Collection construction
(collection_construction "[" @indent.begin "]" @indent.end)
