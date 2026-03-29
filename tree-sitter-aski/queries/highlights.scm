;; Aski v0.7 — syntax highlighting queries
;; Modeled after tree-sitter-rust's highlights.scm for deep highlighting.

;; =============================================================
;; Comments
;; =============================================================

(comment) @comment

;; =============================================================
;; Literals
;; =============================================================

(integer_literal) @number
(float_literal) @number.float
(string_literal) @string
(string_content) @string
(string_escape) @string.escape
(string_interpolation) @string.special
(string_inline_eval "[" @string.escape)
(string_inline_eval "]" @string.escape)
(boolean_literal) @constant.builtin

;; =============================================================
;; Stub placeholder
;; =============================================================

(stub) @error

;; =============================================================
;; Instance references: @Name
;; =============================================================

(self_ref) @variable.builtin
(instance_ref "@" @punctuation.special)
(instance_ref) @variable

;; Parameters — override with .parameter
(param (instance_ref) @variable.parameter)
(param (borrow_ref (instance_ref) @variable.parameter))
(param (mutable_borrow_ref (instance_ref) @variable.parameter))

;; Binding declarations
(binding_decl name: (instance_ref) @variable)
(binding_init (instance_ref) @variable)

;; =============================================================
;; Borrow / mutable borrow symbols
;; =============================================================

(borrow_ref ":" @punctuation.special)
(mutable_borrow_ref "~" @punctuation.special)

;; =============================================================
;; Constants
;; =============================================================

(const_ref "!" @punctuation.special)
(const_ref) @constant

(const_decl "!" @punctuation.special)
(const_decl name: (_) @constant)

;; =============================================================
;; Type definitions
;; =============================================================

;; Domain declaration
(domain_decl name: (type_identifier) @type.definition)

;; Struct declaration
(struct_decl name: (type_identifier) @type.definition)

;; Struct fields
(struct_field name: (type_identifier) @property)
(struct_field type: (type_identifier) @type)

;; Type alias
(type_alias name: (type_identifier) @type.definition)

;; Refinement type
(refinement_type name: (type_identifier) @type.definition)

;; =============================================================
;; Domain variants / constructors
;; =============================================================

(variant (type_identifier) @constructor)

;; Match arm patterns — variants
(match_arm_pattern (type_identifier) @constructor)

;; =============================================================
;; Built-in types
;; =============================================================

((type_identifier) @type.builtin
  (#any-of? @type.builtin
    "U8" "U16" "U32" "U64" "U128"
    "I8" "I16" "I32" "I64" "I128"
    "F32" "F64"
    "Bool" "String" "Self"
    "Vec" "Map" "Option" "Result"
    "Iterator" "Pair" "Triple"
    "Degree" "Orb"))

;; Self type
(self_type) @type.builtin

;; =============================================================
;; Type expressions
;; =============================================================

(generic_type (type_identifier) @type)
(borrow_type ":" @punctuation.special)

;; Trait bound type: {@Display}
(trait_bound_type "{" @punctuation.bracket)
(trait_bound_type "}" @punctuation.bracket)
(trait_bound "@" @punctuation.special)
(trait_bound (type_identifier) @type)
(trait_bound "&" @punctuation.special)

;; =============================================================
;; Functions
;; =============================================================

;; Function definition
(function_def name: (identifier) @function)

;; Function call
(function_call_expr (identifier) @function.call)

;; Method access (camelCase after .)
(access_expr (_) @function.method
  (#match? @function.method "^[a-z]"))

;; Method call
(method_call_expr (_) @function.method.call
  (#match? @function.method.call "^[a-z]"))

;; Field access (PascalCase after .)
(access_expr (_) @property
  (#match? @property "^[A-Z]"))
(method_call_expr (_) @property
  (#match? @property "^[A-Z]"))

;; =============================================================
;; Trait declarations
;; =============================================================

(trait_decl name: (type_identifier) @type.interface)

;; Supertraits (type_identifiers inside trait_decl before trait_body)
(trait_decl (type_identifier) @type.interface)

;; Trait method signatures
(trait_method_sig name: (identifier) @function)
(trait_method_default name: (identifier) @function)

;; =============================================================
;; Trait impl
;; =============================================================

(trait_impl trait_name: (type_identifier) @type.interface)
(trait_impl for_type: (type_identifier) @type)

;; Impl methods
(impl_member name: (identifier) @function)
(inherent_method name: (identifier) @function)

;; =============================================================
;; Inherent impl
;; =============================================================

(inherent_impl for_type: (type_identifier) @type)
(inherent_impl for_type: (generic_type (type_identifier) @type))

;; =============================================================
;; Module
;; =============================================================

(module_decl name: (type_identifier) @module)

;; =============================================================
;; Main
;; =============================================================

(main_block "Main" @function.builtin)

;; =============================================================
;; Singleton calls
;; =============================================================

(stdout_expr "StdOut" @function.builtin)
(stderr_expr "StdErr" @function.builtin)

;; =============================================================
;; Struct construction
;; =============================================================

(struct_construction (type_identifier) @type)
(struct_construction_arg (type_identifier) @property)

;; =============================================================
;; Collection construction
;; =============================================================

(collection_construction (type_identifier) @type.builtin)

;; =============================================================
;; Return / Yield
;; =============================================================

(return_expr "^" @keyword.return)
(yield_expr ">" @keyword.yield)

;; =============================================================
;; Match / dispatch delimiters
;; =============================================================

(match_expr "(|" @keyword.control)
(match_expr "|)" @keyword.control)
(for_each_expr "(|" @keyword.control)
(for_each_expr "|)" @keyword.control)

;; Match arm or-patterns
(match_arm_pattern "|" @punctuation.delimiter)

;; =============================================================
;; Operators
;; =============================================================

(binary_expr "+" @operator)
(binary_expr "-" @operator)
(binary_expr "*" @operator)
(binary_expr "/" @operator)
(binary_expr "%" @operator)
(binary_expr "==" @operator.comparison)
(binary_expr "!=" @operator.comparison)
(binary_expr "<" @operator.comparison)
(binary_expr ">" @operator.comparison)
(binary_expr "<=" @operator.comparison)
(binary_expr ">=" @operator.comparison)
(binary_expr "&&" @operator.logical)
(binary_expr "||" @operator.logical)

;; Range
(range_expr ".." @operator)
(range_expr "..=" @operator)

;; Error propagation
(error_propagation_expr "?" @punctuation.special)

;; =============================================================
;; Contracts
;; =============================================================

(contract "#" @attribute)
(contract "(" @attribute)
(contract ")" @attribute)

;; =============================================================
;; Pub
;; =============================================================

(pub_decl "Pub" @keyword)

;; =============================================================
;; Labels / lifetimes
;; =============================================================

(label "'" @label)
(label (identifier) @label)

;; =============================================================
;; Loop constructs
;; =============================================================

(break_expr "^" @keyword.return)
(continue_expr ">" @keyword.yield)

;; =============================================================
;; Generic params
;; =============================================================

(generic_params) @punctuation.bracket

;; =============================================================
;; Punctuation — delimiters
;; =============================================================

(function_body "[" @punctuation.bracket)
(function_body "]" @punctuation.bracket)
(param_list "(" @punctuation.bracket)
(param_list ")" @punctuation.bracket)
(trait_body "[" @punctuation.bracket)
(trait_body "]" @punctuation.bracket)
(inline_eval "[" @punctuation.bracket)
(inline_eval "]" @punctuation.bracket)
(closure "[" @punctuation.bracket)
(closure "]" @punctuation.bracket)
(closure "|" @punctuation.delimiter)
(paren_expr "(" @punctuation.bracket)
(paren_expr ")" @punctuation.bracket)
(collection_construction "[" @punctuation.bracket)
(collection_construction "]" @punctuation.bracket)

;; Dot access
"." @punctuation.delimiter

;; Wildcard
(wildcard) @variable.builtin
