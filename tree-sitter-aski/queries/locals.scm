;; Aski v0.9 — scope and local variable tracking

;; =============================================================
;; Scopes
;; =============================================================

;; Function bodies create new scopes
(function_body) @local.scope

;; Closures create new scopes
(closure) @local.scope

;; Loop bodies
(loop_expr) @local.scope

;; For-each iteration bodies
(for_each_expr) @local.scope

;; Module declarations
(module_decl) @local.scope

;; Trait impl bodies
(trait_impl) @local.scope

;; Inherent impl bodies
(inherent_impl) @local.scope

;; Trait bodies
(trait_body) @local.scope

;; =============================================================
;; Definitions
;; =============================================================

;; Binding declarations: @Name Type
(binding_decl name: (instance_ref) @local.definition)

;; Function parameters
(param (instance_ref) @local.definition)
(param (borrow_ref (instance_ref)) @local.definition)
(param (mutable_borrow_ref (instance_ref)) @local.definition)

;; Closure inputs
(closure (instance_ref) @local.definition)

;; =============================================================
;; References
;; =============================================================

;; Instance references in expressions
(instance_ref) @local.reference
(self_ref) @local.reference

;; Borrow references
(borrow_ref (instance_ref) @local.reference)
(mutable_borrow_ref (instance_ref) @local.reference)
