/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

// Aski tree-sitter grammar (v0.13 — needs update to v0.16)
// Current spec: spec/syntax.aski

const PREC = {
  RETURN:      1,
  LOGICAL_OR:  2,
  LOGICAL_AND: 3,
  COMPARE:     4,
  RANGE:       5,
  ADD:         6,
  MULTIPLY:    7,
  PREFIX:      8,
  ACCESS:      9,
  PROPAGATE:  10,
  CALL:       11,
};

module.exports = grammar({
  name: 'aski',

  extras: $ => [
    /\s/,
    $.comment,
  ],

  word: $ => $._lower_ident,

  conflicts: $ => [
    [$.variant, $.trait_decl, $.module_decl],
    [$.variant, $.module_decl],
    [$.binding_decl, $._primary_expr],
    [$.sub_type_new, $.binding_decl, $._primary_expr],
    [$.binding_init, $._primary_expr],
    [$.param],
    [$.associated_type],
    [$.match_arm_pattern, $._primary_expr],
    [$.trait_method_sig, $.trait_method_default],
    [$.impl_member],
    [$.struct_construction_arg],
    [$.sub_type_decl, $._primary_expr],
    [$.sub_type_new, $.same_type_new],
    [$.sub_type_new, $._primary_expr],
    [$.sub_type_new, $.binding_decl, $._primary_expr],
    [$.same_type_new, $.binding_init, $._primary_expr],
    [$.same_type_new, $.binding_init],
    [$.mutable_borrow_ref, $.mutable_new],
    [$.mutable_borrow_ref, $.mutable_set],
    [$.sub_type_decl, $._primary_expr],
    [$.commit_arm],
    [$.backtrack_arm],
    [$.backtrack_arm, $.destructure_arm],
    [$._arm_pattern, $._primary_expr],
    [$._arm_pattern, $.sub_type_decl, $._primary_expr],
    [$._arm_pattern, $.sub_type_new, $.binding_decl, $._primary_expr],
    [$.type_alias, $.refinement_type],
    [$.file_header],
  ],

  rules: {
    source_file: $ => seq(
      optional($.file_header),
      repeat($._top_level_item),
    ),

    // (Name Export1 Export2) [Import1(items) Import2(_)] {Constraints}
    file_header: $ => seq(
      $.header_identity,
      optional($.header_imports),
      optional($.header_constraints),
    ),

    // (ModuleName Export1 Export2 ...)
    header_identity: $ => prec.dynamic(4, seq(
      '(',
      field('name', $.type_identifier),
      repeat(choice($.type_identifier, $.identifier)),
      ')',
    )),

    // [Module1(Item1 Item2) Module2(_)]
    header_imports: $ => seq(
      '[',
      repeat($.import_entry),
      ']',
    ),

    import_entry: $ => seq(
      $.type_identifier,
      '(',
      choice('_', repeat1(choice($.type_identifier, $.identifier))),
      ')',
    ),

    // {Constraint1 Constraint2}
    header_constraints: $ => seq(
      '{',
      repeat(choice($.type_identifier, $.identifier)),
      '}',
    ),

    _top_level_item: $ => choice(
      $.domain_decl,
      $.struct_decl,
      $.const_decl,
      $.trait_decl,
      $.trait_impl,
      $.grammar_rule,
      $.ffi_block,
      $.main_block,
      $.module_decl,
      $.type_alias,
      $.refinement_type,
      $.pub_decl,
      $.delimiter_protocol,
    ),

    // =========================================================
    // Comments: ;; to end of line
    // =========================================================

    comment: $ => token(seq(';;', /.*/)),

    // =========================================================
    // Atomic identifiers
    // =========================================================

    // PascalCase — types, domains, variants, fields
    _upper_ident: $ => /[A-Z][a-zA-Z0-9_]*/,

    // camelCase — functions, methods
    _lower_ident: $ => /[a-z][a-zA-Z0-9_]*/,

    type_identifier: $ => $._upper_ident,
    identifier: $ => $._lower_ident,

    // =========================================================
    // Special references
    // =========================================================

    // @Name — instance reference
    instance_ref: $ => seq(
      '@',
      $._upper_ident,
    ),

    // @Self — special
    self_ref: $ => '@Self',

    // :@Name — immutable borrow reference
    borrow_ref: $ => seq(':', choice($.instance_ref, $.self_ref)),

    // ~@Name — mutable borrow reference
    mutable_borrow_ref: $ => seq('~', choice($.instance_ref, $.self_ref)),

    // !Name — constant reference
    const_ref: $ => seq('!', choice($._upper_ident, $._lower_ident)),

    // 'name — label
    label: $ => seq("'", $.identifier),

    // _ — wildcard
    wildcard: $ => '_',

    // ___ — stub placeholder
    stub: $ => '___',

    // Self — the type
    self_type: $ => 'Self',

    // =========================================================
    // Literals
    // =========================================================

    float_literal: $ => /[0-9]+\.[0-9]+/,
    integer_literal: $ => /[0-9]+/,
    boolean_literal: $ => choice('True', 'False'),

    string_literal: $ => seq(
      '"',
      repeat(choice(
        $.string_content,
        $.string_escape,
        $.string_interpolation,
        $.string_inline_eval,
      )),
      '"',
    ),

    // Unescaped string text
    string_content: $ => token.immediate(prec(-1, /[^"$\[\]\\]+/)),

    // Escape sequences: \n, \t, \\, \", etc.
    string_escape: $ => token.immediate(/\\[nrt\\\"0]/),

    // $Name or $(expr)
    string_interpolation: $ => choice(
      seq(token.immediate('$'), $._upper_ident),
      seq(token.immediate('$'), '(', $._expr, ')'),
    ),

    // [expr] inside a string
    string_inline_eval: $ => seq(
      token.immediate('['),
      $._expr,
      ']',
    ),

    // =========================================================
    // Type expressions
    // =========================================================

    _type: $ => choice(
      $.generic_type,
      $.type_identifier,
      $.self_type,
      $.borrow_type,
      $.trait_bound_type,
      $.trait_bound,  // display, display&classify as type parameters
      // closure_type intentionally omitted — causes ambiguity with [] bodies
      // Closure types in signatures are parsed as inline_eval/closure instead
    ),

    // Name{T U ...}
    generic_type: $ => prec(PREC.CALL, seq(
      $._upper_ident,
      token.immediate('{'),
      repeat1($._type),
      '}',
    )),

    // :Type — borrowed type in struct fields
    borrow_type: $ => seq(':', $._type),

    // {|trait|} or {|trait&other|}
    trait_bound_type: $ => seq('{|', $.trait_bound, '|}'),

    // trait or trait&other — trait names are camelCase verbs, no @ prefix
    trait_bound: $ => seq(
      $.identifier,
      repeat(seq('&', $.identifier)),
    ),

    // =========================================================
    // Generic parameters: {T} or {T U} or {T} {constraints}
    // =========================================================

    generic_params: $ => seq(
      token.immediate('{'),
      repeat1(choice($.trait_bound, $.type_identifier)),
      '}',
    ),

    // =========================================================
    // Parameters: (@Name), (@Name Type), (:@Self), (~@Vec{T})
    // =========================================================

    param_list: $ => seq(
      '(',
      repeat($.param),
      ')',
    ),

    param: $ => choice(
      seq(choice($.instance_ref, $.self_ref), optional($._type)),
      seq($.borrow_ref, optional($._type)),
      seq($.mutable_borrow_ref, optional($._type)),
    ),

    // Contracts removed — they are a bad type system.
    // # is now yield (partial return, generators).

    // =========================================================
    // Domain: Name (Variant1 Variant2 ...)
    //   Space before ( distinguishes from construction.
    //   In the grammar we rely on GLR + conflicts.
    // =========================================================

    domain_decl: $ => prec.dynamic(1, seq(
      field('name', $.type_identifier),
      '(',
      repeat1($.variant),
      ')',
    )),

    variant: $ => seq(
      $.type_identifier,
      optional(choice(
        // Newtype variant: Variant (Type) — space before ( = declaration
        seq('(', $._type, ')'),
        // Struct variant: Variant { Field Type ... } — space before { = declaration
        seq('{', repeat1($.struct_field), '}'),
      )),
    ),

    // =========================================================
    // Struct: Name { Field1 Type1 Field2 Type2 }
    // =========================================================

    struct_decl: $ => seq(
      field('name', $.type_identifier),
      '{',
      repeat1($.struct_field),
      '}',
    ),

    struct_field: $ => choice(
      seq(field('name', $.type_identifier), field('type', $._type)),
      $.const_decl,
      $.domain_decl,
      $.struct_decl,
    ),

    // =========================================================
    // Constants: !Name Type {value}
    // Also const functions: !name{T}(params) Type [body]
    // =========================================================

    const_decl: $ => seq(
      '!',
      field('name', choice($._upper_ident, $._lower_ident)),
      choice(
        // Const value: !Name Type {value}
        seq(field('type', $._type), '{', $._expr, '}'),
        // Const function: !name(params) Type [body]
        seq(
          optional($.generic_params),
          $.param_list,
          optional(field('return_type', $._type)),
          $.function_body,
        ),
        // Const generic: !Name{T U} { ___ }
        seq($.generic_params, '{', $.stub, '}'),
      ),
    ),

    // =========================================================
    // Function: name(params) ReturnType [body]
    // Also: name{T}(params) ReturnType [body]
    // =========================================================

    function_def: $ => prec.dynamic(-1, seq(
      field('name', $.identifier),
      optional($.generic_params),
      $.param_list,
      optional(field('return_type', $._type)),
      $.function_body,
    )),

    function_body: $ => seq('[', repeat($._statement), ']'),

    // Tail-recursive body: [| stmts |] — codegen generates loop
    tail_body: $ => seq('[|', repeat($._statement), '|]'),

    // Matching body: (| arms |) — pattern dispatch, each arm returns
    matching_body: $ => seq('(|', repeat1($.match_method_arm), '|)'),

    // Method body: computed [...], matching (| ... |), or tail-recursive [| ... |]
    _method_body: $ => choice($.matching_body, $.tail_body, $.function_body),

    // Match method arm: commit (patterns), backtrack [patterns], or destructure {patterns}
    match_method_arm: $ => choice($.commit_arm, $.backtrack_arm, $.destructure_arm),

    // (patterns) result
    commit_arm: $ => seq(
      '(',
      repeat1($._arm_pattern),
      ')',
      $._expr,
    ),

    // [patterns] result
    backtrack_arm: $ => seq(
      '[',
      repeat1($._arm_pattern),
      ']',
      $._expr,
    ),

    // [pattern | @Rest] result — Saturn, split sequence
    destructure_arm: $ => seq(
      '[',
      repeat1($._arm_pattern),
      '|',
      $.instance_ref,
      ']',
      $._expr,
    ),

    // Patterns inside match arms
    _arm_pattern: $ => choice(
      $.type_identifier,
      $.wildcard,
      $.instance_ref,
      $.boolean_literal,
      $.string_literal,
      $.grammar_ref,
    ),

    // =========================================================
    // Statements (inside [] bodies)
    // =========================================================

    _statement: $ => choice(
      $.same_type_new,
      $.sub_type_new,
      $.mutable_new,
      $.mutable_set,
      $.sub_type_decl,
      $.binding_decl,
      $.binding_init,
      $.return_expr,
      $.yield_expr,
      $.stdout_expr,
      $.stderr_expr,
      $._expr,
    ),

    // v0.8: @Name.new(args) — same-type binding (name matches existing type)
    same_type_new: $ => seq(
      field('name', $.instance_ref),
      token.immediate('.'),
      'new',
      token.immediate('('),
      repeat($._expr),
      ')',
    ),

    // v0.8: @Name Type.new(args) — sub-type binding (creates wrapper)
    sub_type_new: $ => seq(
      field('name', $.instance_ref),
      field('type', $._type),
      token.immediate('.'),
      'new',
      token.immediate('('),
      repeat($._expr),
      ')',
    ),

    // v0.8: ~@Name Type.new(args) — mutable binding
    mutable_new: $ => seq(
      '~',
      field('name', $.instance_ref),
      field('type', $._type),
      token.immediate('.'),
      'new',
      token.immediate('('),
      repeat($._expr),
      ')',
    ),

    // v0.8: ~@Name.set(expr) — mutable set
    mutable_set: $ => seq(
      '~',
      field('name', $.instance_ref),
      token.immediate('.'),
      'set',
      token.immediate('('),
      $._expr,
      ')',
    ),

    // v0.8: Name Type — two-step sub-type declaration (no @)
    sub_type_decl: $ => prec.dynamic(2, seq(
      field('name', $.type_identifier),
      field('type', $._type),
    )),

    // Legacy: @Name Type — declare a local binding (kept for compat)
    binding_decl: $ => prec.dynamic(1, seq(
      field('name', choice($.instance_ref, $.self_ref)),
      field('type', $._type),
    )),

    // Legacy: @Name.new(expr) — initialize (kept for compat)
    binding_init: $ => seq(
      choice($.instance_ref, $.self_ref),
      token.immediate('.'),
      'new',
      token.immediate('('),
      optional($._expr),
      ')',
    ),

    // ^expr
    return_expr: $ => prec.right(PREC.RETURN, seq('^', $._expr)),

    // #expr
    yield_expr: $ => prec.right(PREC.RETURN, seq('#', $._expr)),

    // StdOut expr
    stdout_expr: $ => seq('StdOut', $._expr),

    // StdErr expr
    stderr_expr: $ => seq('StdErr', $._expr),

    // =========================================================
    // Expressions
    // =========================================================

    _expr: $ => choice(
      $._primary_expr,
      $.binary_expr,
      $.access_expr,
      $.method_call_expr,
      $.error_propagation_expr,
      $.struct_construction,
      $.function_call_expr,
      $.inline_eval,
      $.match_expr,
      $.range_expr,
      $.index_read_expr,
      $.index_write_expr,
    ),

    _primary_expr: $ => choice(
      $.instance_ref,
      $.self_ref,
      $.borrow_ref,
      $.mutable_borrow_ref,
      $.const_ref,
      $.float_literal,
      $.integer_literal,
      $.boolean_literal,
      $.string_literal,
      $.type_identifier,
      $.identifier,
      $.stub,
      $.wildcard,
      $.paren_expr,
      $.collection_construction,
      $.grammar_ref,
    ),

    paren_expr: $ => seq('(', $._expr, ')'),

    // =========================================================
    // Binary operators
    // =========================================================

    binary_expr: $ => choice(
      prec.left(PREC.MULTIPLY, seq($._expr, choice('*', '/', '%'), $._expr)),
      prec.left(PREC.ADD, seq($._expr, choice('+', '-'), $._expr)),
      prec.left(PREC.COMPARE, seq($._expr, choice('==', '!=', '<=', '>=', '<', '>'), $._expr)),
      prec.left(PREC.LOGICAL_AND, seq($._expr, '&&', $._expr)),
      prec.left(PREC.LOGICAL_OR, seq($._expr, '||', $._expr)),
    ),

    // =========================================================
    // Access: expr.field or expr.method (no call parens)
    // =========================================================

    access_expr: $ => prec.left(PREC.ACCESS, seq(
      $._expr,
      token.immediate('.'),
      choice($._upper_ident, $._lower_ident),
    )),

    // =========================================================
    // Method call: expr.method(args) or expr.method[closure]
    // =========================================================

    method_call_expr: $ => prec.left(PREC.CALL, seq(
      $._expr,
      token.immediate('.'),
      choice($._lower_ident, $._upper_ident),
      choice(
        seq(token.immediate('('), optional($._call_args), ')'),
        seq(token.immediate('['), repeat($._statement), ']'),
      ),
    )),

    _call_args: $ => repeat1($._expr),

    // =========================================================
    // Function call: name(args)
    // =========================================================

    function_call_expr: $ => prec(PREC.CALL, seq(
      $._lower_ident,
      token.immediate('('),
      optional($._call_args),
      ')',
    )),

    // =========================================================
    // Index read: @Name(index)
    // =========================================================

    index_read_expr: $ => prec(PREC.CALL, seq(
      choice($.instance_ref, $.self_ref),
      token.immediate('('),
      $._expr,
      ')',
    )),

    // @Name{key value} — mutation/write on collection
    index_write_expr: $ => prec(PREC.CALL, seq(
      choice($.instance_ref, $.self_ref),
      token.immediate('{'),
      repeat1($._expr),
      '}',
    )),

    // =========================================================
    // Struct construction: Name(Field(val) ...)
    // =========================================================

    struct_construction: $ => prec(PREC.CALL, seq(
      $.type_identifier,
      token.immediate('('),
      repeat($.struct_construction_arg),
      ')',
    )),

    struct_construction_arg: $ => choice(
      // Field(value)
      seq(
        $.type_identifier,
        token.immediate('('),
        $._expr,
        ')',
      ),
      // Bare value
      $._expr,
    ),

    // =========================================================
    // Error propagation: expr?
    // =========================================================

    error_propagation_expr: $ => prec(PREC.PROPAGATE, seq(
      $._expr,
      token.immediate('?'),
    )),

    // =========================================================
    // Range: start..end or start..=end
    // =========================================================

    range_expr: $ => prec.left(PREC.RANGE, choice(
      seq($._expr, '..', $._expr),
      seq($._expr, '..=', $._expr),
    )),

    // =========================================================
    // Collection construction
    // =========================================================

    // Vec[items] or Map[k1 v1 k2 v2]
    // Uses type_identifier + immediate [ so Vec/Map are normal identifiers
    collection_construction: $ => seq(
      $.type_identifier,
      token.immediate('['),
      repeat($._expr),
      ']',
    ),

    // =========================================================
    // Inline eval: [statements]
    // =========================================================

    inline_eval: $ => seq('[', repeat1($._statement), ']'),

    // No closures — no free functions means no anonymous functions.
    // Collection methods infer element binding from type.
    // Matching bodies (| |) replace closures for complex dispatch.

    // =========================================================
    // Match: (| targets (Pattern) result ... |)
    // =========================================================

    match_expr: $ => seq(
      '(|',
      repeat($.match_content),
      '|)',
    ),

    match_content: $ => choice(
      $.match_arm,
      $._expr,
    ),

    match_arm: $ => seq(
      $.match_arm_pattern,
      $.match_arm_body,
    ),

    match_arm_pattern: $ => seq(
      '(',
      choice(
        $.wildcard,
        $.string_literal,
        $.boolean_literal,
        // Single or or-pattern: (Variant | Variant | ...)
        seq(
          choice($.type_identifier, $.wildcard),
          repeat(seq('|', choice($.type_identifier, $.wildcard))),
        ),
        // Multi-value: (Variant1 Variant2) or (Variant _)
        seq(
          choice($.type_identifier, $.wildcard),
          repeat1(choice($.type_identifier, $.wildcard)),
        ),
      ),
      ')',
    ),

    match_arm_body: $ => choice(
      $._expr,
      $.stdout_expr,
      $.stderr_expr,
    ),

    // =========================================================
    // Trait declaration: traitName (supertraits? [methods])
    // Trait names are camelCase — they are verbs (behavior).
    // =========================================================

    trait_decl: $ => prec.dynamic(2, seq(
      field('name', $.identifier),
      '(',
      repeat($.identifier),  // supertraits (also camelCase traits)
      $.trait_body,
      ')',
    )),

    trait_body: $ => seq(
      '[',
      repeat($.trait_member),
      ']',
    ),

    trait_member: $ => choice(
      $.trait_method_default,
      $.trait_method_sig,
      $.associated_type,
      $.const_decl,
    ),

    // Required method (no body)
    trait_method_sig: $ => seq(
      field('name', $.identifier),
      $.param_list,
      optional(field('return_type', $._type)),
    ),

    // Default method (has body)
    trait_method_default: $ => seq(
      field('name', $.identifier),
      $.param_list,
      optional(field('return_type', $._type)),
      $.function_body,
    ),

    // Bare PascalCase or PascalCase Type — associated type
    associated_type: $ => seq(
      field('name', $.type_identifier),
      optional($._type),
    ),

    // =========================================================
    // Trait impl: traitName [Type [methods]]
    // =========================================================

    trait_impl: $ => prec.dynamic(1, seq(
      field('trait_name', $.identifier),
      '[',
      field('for_type', choice($.type_identifier, $.generic_type, $.trait_bound_type)),
      '[',
      repeat($.impl_member),
      ']',
      ']',
    )),

    impl_member: $ => choice(
      // Method impl (possibly with body — computed or matching)
      seq(
        field('name', $.identifier),
        $.param_list,
        optional(field('return_type', $._type)),
        optional($._method_body),
      ),
      // Associated type: TypeName ConcreteType
      seq($.type_identifier, $._type),
      $.const_decl,
    ),

    // =========================================================
    // Grammar rule: <Name> [arms]
    // =========================================================

    grammar_rule: $ => seq(
      '<', $.type_identifier, '>',
      '[',
      repeat1($.match_method_arm),
      ']',
    ),

    // <Name> — non-terminal reference in grammar patterns
    grammar_ref: $ => seq('<', $.type_identifier, '>'),

    // =========================================================
    // FFI block: Name {| func(params) RetType externName |}
    // v0.13: name before delimiters
    // =========================================================

    ffi_block: $ => seq(
      field('library', choice($.type_identifier, $.identifier)),
      '{|',
      repeat($.ffi_function),
      '|}',
    ),

    ffi_function: $ => seq(
      field('name', $.identifier),
      $.param_list,
      field('return_type', $._type),
      field('extern_name', $.identifier),
    ),

    // =========================================================
    // Main block
    // =========================================================

    main_block: $ => seq('Main', $.function_body),

    // =========================================================
    // Module: Name (exports) { body }
    // =========================================================

    module_decl: $ => prec.dynamic(3, seq(
      field('name', $.type_identifier),
      '(',
      repeat(choice($.type_identifier, $.identifier)),
      ')',
      '{',
      repeat($._module_item),
      '}',
    )),

    _module_item: $ => choice(
      $.domain_decl,
      $.struct_decl,
      $.const_decl,
      $.function_def,
      $.trait_decl,
      $.trait_impl,
      $.grammar_rule,
      $.module_decl,
      $.type_alias,
      $.refinement_type,
      $.stub,
    ),

    // =========================================================
    // Type alias: Name Type or Name{T} Type{T}
    // =========================================================

    type_alias: $ => prec.dynamic(-2, seq(
      field('name', $.type_identifier),
      optional($.generic_params),
      field('aliased', $._type),
    )),

    // =========================================================
    // Refinement type: Name BaseType #(cond) ...
    // =========================================================

    refinement_type: $ => prec.dynamic(-1, seq(
      field('name', $.type_identifier),
      field('base', $._type),
      // Refinement constraint syntax TBD — contracts removed
    )),

    // =========================================================
    // Pub: Pub(Name) or Pub(@Name(value))
    // =========================================================

    pub_decl: $ => seq(
      'Pub',
      token.immediate('('),
      choice(
        $.type_identifier,
        $.identifier,
        seq($.instance_ref, '(', $._expr, ')'),
      ),
      ')',
    ),

    // =========================================================
    // Delimiter Protocol: (Type (...) [...]) etc
    // =========================================================

    delimiter_protocol: $ => choice(
      seq('(', $.type_identifier, $.param_list, $.function_body, ')'),
      seq('[', $.type_identifier, $.param_list, $.function_body, ']'),
      seq('{', $.type_identifier, $.param_list, $.function_body, '}'),
    ),
  },
});
