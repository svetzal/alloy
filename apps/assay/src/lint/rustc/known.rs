//! What rustc 1.101 does with its lints when no setting says so, as
//! `rustc -W help` tells it. Both change with the version of rustc.
//!
//! A test that runs on purpose compares this with the installed compiler:
//! `cargo test -p assay --lib -- --ignored`.
use super::super::cargo::Level;

/// The level of a lint that no setting names, in an edition. None when it is off,
/// or when this version does not have it.
pub fn default_level(lint: &str, edition: u16) -> Option<Level> {
    let newer = FROM_2024.iter().find(|(name, _)| edition >= 2024 && *name == lint);
    if let Some((_, level)) = newer {
        return Some(*level);
    }
    if DENIES.contains(&lint) {
        return Some(Level::Deny);
    }
    WARNS.contains(&lint).then_some(Level::Warn)
}

/// True when a group of lints holds this one.
pub fn holds(group: &str, lint: &str) -> bool {
    GROUPS.iter().any(|(name, lints)| *name == group && lints.contains(&lint))
}

/// The lints with another level from edition 2024 on. None is weaker than before.
const FROM_2024: &[(&str, Level)] = &[
    ("static_mut_refs", Level::Deny),
    ("unsafe_op_in_unsafe_fn", Level::Warn),
];

/// What it warns about when nothing sets a level.
const WARNS: &[&str] = &[
    "ambiguous_derive_helpers",
    "ambiguous_glob_imported_traits",
    "ambiguous_glob_reexports",
    "ambiguous_import_visibilities",
    "ambiguous_panic_imports",
    "ambiguous_wide_pointer_comparisons",
    "anonymous_parameters",
    "array_into_iter",
    "asm_sub_register",
    "async_fn_in_trait",
    "bad_asm_style",
    "bare_trait_objects",
    "boxed_slice_into_iter",
    "break_with_label_and_loop",
    "c_void_returns",
    "clashing_extern_declarations",
    "coherence_leak_check",
    "confusable_idents",
    "const_evaluatable_unchecked",
    "const_item_interior_mutations",
    "const_item_mutation",
    "dangling_pointers_from_locals",
    "dangling_pointers_from_temporaries",
    "dead_code",
    "deprecated",
    "deprecated_where_clause_location",
    "double_negations",
    "drop_bounds",
    "dropping_copy_types",
    "dropping_references",
    "duplicate_macro_attributes",
    "dyn_drop",
    "ellipsis_inclusive_range_patterns",
    "exported_private_dependencies",
    "float_literal_f32_fallback",
    "for_loops_over_fallibles",
    "forbidden_lint_groups",
    "forgetting_copy_types",
    "forgetting_references",
    "function_casts_as_integer",
    "function_item_references",
    "hidden_glob_reexports",
    "improper_ctypes",
    "improper_ctypes_definitions",
    "improper_gpu_kernel_arg",
    "incomplete_features",
    "inline_no_sanitize",
    "integer_to_ptr_transmutes",
    "internal_eq_trait_method_impls",
    "internal_features",
    "invalid_doc_attributes",
    "invalid_from_utf8",
    "invalid_nan_comparisons",
    "invalid_value",
    "irrefutable_let_patterns",
    "large_assignments",
    "late_bound_lifetime_arguments",
    "linker_messages",
    "malformed_diagnostic_attributes",
    "malformed_diagnostic_filters",
    "malformed_diagnostic_format_literals",
    "map_unit_fn",
    "method_call_on_diverging_infer_var",
    "mismatched_lifetime_syntaxes",
    "misplaced_diagnostic_attributes",
    "missing_abi",
    "missing_gpu_kernel_export_name",
    "mixed_script_confusables",
    "named_arguments_used_positionally",
    "non_camel_case_types",
    "non_contiguous_range_endpoints",
    "non_fmt_panics",
    "non_local_definitions",
    "non_shorthand_field_patterns",
    "non_snake_case",
    "non_upper_case_globals",
    "noop_method_call",
    "opaque_hidden_inferred_bound",
    "overlapping_range_endpoints",
    "partial_stack_protector",
    "path_statements",
    "private_bounds",
    "private_interfaces",
    "ptr_to_integer_transmute_in_consts",
    "recursion_depth_exceeding_limit",
    "redundant_semicolons",
    "refining_impl_trait_internal",
    "refining_impl_trait_reachable",
    "renamed_and_removed_lints",
    "repeated_reprs",
    "repr_c_enums_larger_than_int",
    "rtsan_nonblocking_async",
    "self_constructor_from_outer_item",
    "semicolon_in_expressions_from_non_local_macros",
    "special_module_name",
    "stable_features",
    "static_mut_refs",
    "suspicious_double_ref_op",
    "suspicious_runtime_symbol_definitions",
    "tail_call_track_caller",
    "trivial_bounds",
    "type_alias_bounds",
    "tyvar_behind_raw_pointer",
    "uncommon_codepoints",
    "unconditional_recursion",
    "uncovered_param_in_projection",
    "unevaluated_default_field_value",
    "unexpected_cfgs",
    "unfulfilled_lint_expectations",
    "ungated_async_fn_track_caller",
    "unknown_diagnostic_attributes",
    "unknown_lints",
    "unnameable_test_items",
    "unnecessary_transmutes",
    "unpredictable_function_pointer_comparisons",
    "unreachable_cfg_select_predicates",
    "unreachable_code",
    "unreachable_patterns",
    "unstable_name_collisions",
    "unstable_syntax_pre_expansion",
    "unsupported_calling_conventions",
    "unused_allocation",
    "unused_assignments",
    "unused_associated_type_bounds",
    "unused_attributes",
    "unused_braces",
    "unused_comparisons",
    "unused_doc_comments",
    "unused_features",
    "unused_imports",
    "unused_labels",
    "unused_macros",
    "unused_must_use",
    "unused_mut",
    "unused_parens",
    "unused_unsafe",
    "unused_variables",
    "unused_visibilities",
    "useless_ptr_null_checks",
    "uses_power_alignment",
    "warnings",
    "while_true",
];

/// What it refuses when nothing sets a level.
const DENIES: &[&str] = &[
    "aarch64_softfloat_neon",
    "aligned_fields_in_packed",
    "ambiguous_associated_items",
    "ambiguous_glob_imports",
    "arithmetic_overflow",
    "binary_asm_labels",
    "bindings_with_variant_name",
    "conflicting_repr_hints",
    "dangerous_implicit_autorefs",
    "default_overrides_default_fields",
    "deref_nullptr",
    "duplicate_features",
    "duplicate_tools",
    "enum_intrinsics_non_enums",
    "explicit_builtin_cfgs_in_flags",
    "ill_formed_attribute_input",
    "incomplete_include",
    "ineffective_unstable_reexports",
    "ineffective_unstable_trait_impl",
    "invalid_atomic_ordering",
    "invalid_from_utf8_unchecked",
    "invalid_macro_export_arguments",
    "invalid_null_arguments",
    "invalid_reference_casting",
    "invalid_runtime_symbol_definitions",
    "invalid_type_param_default",
    "legacy_derive_helpers",
    "let_underscore_drop_guard",
    "let_underscore_lock",
    "long_running_const_eval",
    "macro_expanded_macro_exports_accessed_by_absolute_paths",
    "mutable_transmutes",
    "named_asm_labels",
    "never_type_fallback_flowing_into_unsafe",
    "no_link_attributes",
    "no_mangle_const_items",
    "out_of_scope_macro_calls",
    "overflowing_literals",
    "patterns_in_fns_without_body",
    "proc_macro_derive_resolution_fallback",
    "pub_use_of_private_extern_crate",
    "semicolon_in_expressions_from_macros",
    "test_unstable_lint",
    "text_direction_codepoint_in_comment",
    "text_direction_codepoint_in_literal",
    "unconditional_panic",
    "undropped_manually_drops",
    "uninhabited_static",
    "unknown_crate_types",
    "unstable_imports",
    "useless_deprecated",
    "varargs_without_pattern",
    "x86_softfloat_sse",
];

/// The groups, and what each holds. `warnings` is not one of these: it holds
/// whatever ends at `warn`.
const GROUPS: &[(&str, &[&str])] = &[
    ("deprecated_safe", &["deprecated_safe_2024"]),
    ("edition_future_compatibility", &["unmarked_unchecked_type_aliases"]),
    (
        "future_incompatible",
        &[
            "aarch64_softfloat_neon",
            "ambiguous_associated_items",
            "ambiguous_derive_helpers",
            "ambiguous_glob_imported_traits",
            "ambiguous_glob_imports",
            "ambiguous_import_visibilities",
            "ambiguous_panic_imports",
            "coherence_leak_check",
            "conflicting_repr_hints",
            "const_evaluatable_unchecked",
            "float_literal_f32_fallback",
            "forbidden_lint_groups",
            "ill_formed_attribute_input",
            "internal_eq_trait_method_impls",
            "invalid_macro_export_arguments",
            "invalid_type_param_default",
            "late_bound_lifetime_arguments",
            "legacy_derive_helpers",
            "macro_expanded_macro_exports_accessed_by_absolute_paths",
            "method_call_on_diverging_infer_var",
            "no_link_attributes",
            "out_of_scope_macro_calls",
            "partial_stack_protector",
            "patterns_in_fns_without_body",
            "proc_macro_derive_resolution_fallback",
            "pub_use_of_private_extern_crate",
            "recursion_depth_exceeding_limit",
            "repr_c_enums_larger_than_int",
            "self_constructor_from_outer_item",
            "semicolon_in_expressions_from_macros",
            "semicolon_in_expressions_from_non_local_macros",
            "uncovered_param_in_projection",
            "uninhabited_static",
            "unstable_imports",
            "unstable_name_collisions",
            "unstable_syntax_pre_expansion",
            "unsupported_calling_conventions",
            "varargs_without_pattern",
            "x86_softfloat_sse",
        ],
    ),
    ("keyword_idents", &["keyword_idents_2018", "keyword_idents_2024"]),
    ("let_underscore", &["let_underscore_drop", "let_underscore_lock"]),
    (
        "nonstandard_style",
        &[
            "non_camel_case_types",
            "non_snake_case",
            "non_upper_case_globals",
        ],
    ),
    (
        "refining_impl_trait",
        &[
            "refining_impl_trait_internal",
            "refining_impl_trait_reachable",
        ],
    ),
    (
        "rust_2018_compatibility",
        &[
            "absolute_paths_not_starting_with_crate",
            "anonymous_parameters",
            "keyword_idents_2018",
            "tyvar_behind_raw_pointer",
        ],
    ),
    (
        "rust_2018_idioms",
        &[
            "bare_trait_objects",
            "elided_lifetimes_in_paths",
            "ellipsis_inclusive_range_patterns",
            "explicit_outlives_requirements",
            "unused_extern_crates",
        ],
    ),
    (
        "rust_2021_compatibility",
        &[
            "array_into_iter",
            "bare_trait_objects",
            "ellipsis_inclusive_range_patterns",
            "non_fmt_panics",
            "rust_2021_incompatible_closure_captures",
            "rust_2021_incompatible_or_patterns",
            "rust_2021_prefixes_incompatible_syntax",
            "rust_2021_prelude_collisions",
        ],
    ),
    (
        "rust_2024_compatibility",
        &[
            "boxed_slice_into_iter",
            "deprecated_safe_2024",
            "edition_2024_expr_fragment_specifier",
            "if_let_rescope",
            "impl_trait_overcaptures",
            "keyword_idents_2024",
            "missing_unsafe_on_extern",
            "rust_2024_guarded_string_incompatible_syntax",
            "rust_2024_incompatible_pat",
            "rust_2024_prelude_collisions",
            "static_mut_refs",
            "tail_expr_drop_order",
            "unsafe_attr_outside_unsafe",
            "unsafe_op_in_unsafe_fn",
        ],
    ),
    (
        "unknown_or_malformed_diagnostic_attributes",
        &[
            "malformed_diagnostic_attributes",
            "malformed_diagnostic_format_literals",
            "misplaced_diagnostic_attributes",
            "unknown_diagnostic_attributes",
        ],
    ),
    (
        "unused",
        &[
            "dead_code",
            "map_unit_fn",
            "path_statements",
            "redundant_semicolons",
            "repeated_reprs",
            "unreachable_cfg_select_predicates",
            "unreachable_code",
            "unreachable_patterns",
            "unused_allocation",
            "unused_assignments",
            "unused_attributes",
            "unused_braces",
            "unused_doc_comments",
            "unused_extern_crates",
            "unused_features",
            "unused_imports",
            "unused_labels",
            "unused_macro_rules",
            "unused_macros",
            "unused_must_use",
            "unused_mut",
            "unused_parens",
            "unused_unsafe",
            "unused_variables",
            "unused_visibilities",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, process::Command};

    #[test]
    fn what_a_lint_does_by_itself_can_change_with_the_edition() {
        for (lint, edition, level) in [
            ("unused_must_use", 2015, Some(Level::Warn)),
            ("overflowing_literals", 2021, Some(Level::Deny)),
            ("missing_docs", 2024, None),
            ("no_such_lint", 2024, None),
            ("unsafe_op_in_unsafe_fn", 2021, None),
            ("unsafe_op_in_unsafe_fn", 2024, Some(Level::Warn)),
            ("static_mut_refs", 2021, Some(Level::Warn)),
            ("static_mut_refs", 2024, Some(Level::Deny)),
        ] {
            assert_eq!(default_level(lint, edition), level, "{lint} in {edition}");
        }
    }

    #[test]
    fn a_group_holds_its_lints_and_no_others() {
        assert!(holds("unused", "unused_must_use"));
        assert!(holds("rust_2024_compatibility", "unsafe_op_in_unsafe_fn"));
        assert!(!holds("unused", "unsafe_op_in_unsafe_fn"));
        assert!(!holds("unused_must_use", "unused_must_use"));
    }

    /// The levels and the groups in what `rustc -W help` prints.
    fn read(help: &str) -> (BTreeMap<String, Level>, BTreeMap<String, Vec<String>>) {
        let (lints, groups) = help.split_once("Lint groups provided by rustc").unwrap();
        let named = |text: &str| -> Vec<Vec<String>> {
            text.lines()
                .filter(|line| line.starts_with(' '))
                .map(|line| line.replace('-', "_").replace(',', " "))
                .map(|line| line.split_whitespace().map(str::to_owned).collect())
                .collect()
        };
        let levels = named(lints).into_iter().filter_map(|words| {
            let level = match words.get(1)?.as_str() {
                "allow" => Level::Allow,
                "warn" => Level::Warn,
                "deny" => Level::Deny,
                _ => return None,
            };
            Some((words[0].clone(), level))
        });
        let groups = named(groups)
            .into_iter()
            .filter(|words| !["name", "____", "warnings"].contains(&words[0].as_str()))
            .map(|mut words| {
                let name = words.remove(0);
                words.sort();
                (name, words)
            });
        (levels.collect(), groups.collect())
    }

    #[test]
    #[ignore = "integration: needs rustc 1.101"]
    fn this_is_what_the_compiler_says_of_itself() {
        for edition in [2015, 2018, 2021, 2024] {
            let told = Command::new("rustc")
                .args(["--edition", &edition.to_string(), "-W", "help"])
                .output()
                .unwrap();
            let (levels, groups) = read(&String::from_utf8(told.stdout).unwrap());
            assert!(levels.len() > 100, "{}", levels.len());
            let on = levels.iter().filter(|(_, level)| **level != Level::Allow);
            for (lint, level) in on {
                assert_eq!(default_level(lint, edition), Some(*level), "{lint} in {edition}");
            }
            for lint in WARNS.iter().chain(DENIES) {
                assert_ne!(levels.get(*lint), Some(&Level::Allow), "{lint} in {edition}");
                assert!(levels.contains_key(*lint), "{lint} is gone");
            }
            let known: BTreeMap<String, Vec<String>> = GROUPS
                .iter()
                .map(|(name, lints)| {
                    ((*name).to_owned(), lints.iter().map(|lint| (*lint).to_owned()).collect())
                })
                .collect();
            assert_eq!(known, groups);
        }
    }
}
