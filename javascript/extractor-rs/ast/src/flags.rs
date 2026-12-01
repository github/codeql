//! Declaration flags of member definitions and variable declarators.

/// Bitmasks for the `flags` of [`crate::MemberDefinition`] and [`crate::VariableDeclarator`].
///
/// Port of `com.semmle.js.ast.DeclarationFlags`.
pub struct DeclarationFlags;

impl DeclarationFlags {
    pub const COMPUTED: i32 = 1 << 0;
    pub const ABSTRACT: i32 = 1 << 1;
    pub const STATIC: i32 = 1 << 2;
    pub const READONLY: i32 = 1 << 3;
    pub const PUBLIC: i32 = 1 << 4;
    pub const PRIVATE: i32 = 1 << 5;
    pub const PROTECTED: i32 = 1 << 6;
    pub const OPTIONAL: i32 = 1 << 7;
    pub const DEFINITE_ASSIGNMENT_ASSERTION: i32 = 1 << 8;
    pub const DECLARE_KEYWORD: i32 = 1 << 9;
    pub const NONE: i32 = 0;
    pub const NUMBER_OF_FLAGS: usize = 10;

    /// The name of each flag, by bit index.
    pub const NAMES: [&'static str; Self::NUMBER_OF_FLAGS] = [
        "computed",
        "abstract",
        "static",
        "readonly",
        "public",
        "private",
        "protected",
        "optional",
        "definiteAssignmentAssertion",
        "declare",
    ];

    /// The database relation of each flag, by bit index.
    pub const RELATION_NAMES: [&'static str; Self::NUMBER_OF_FLAGS] = [
        "is_computed",
        "is_abstract_member",
        "is_static",
        "has_readonly_keyword",
        "has_public_keyword",
        "has_private_keyword",
        "has_protected_keyword",
        "is_optional_member",
        "has_definite_assignment_assertion",
        "has_declare_keyword",
    ];

    /// Returns `flag` if `enable` holds, and 0 otherwise (Java `getComputed`, `getStatic`, ...).
    pub fn get(flag: i32, enable: bool) -> i32 {
        if enable { flag } else { 0 }
    }

    // Port of com.semmle.js.ast.DeclarationFlags#hasNthFlag.
    pub fn has_nth_flag(flags: i32, n: usize) -> bool {
        flags & (1 << n) != 0
    }

    // Port of com.semmle.js.ast.DeclarationFlags#getFlagNames.
    pub fn flag_names(flags: i32) -> String {
        let names: Vec<_> = (0..Self::NUMBER_OF_FLAGS)
            .filter(|&i| Self::has_nth_flag(flags, i))
            .map(|i| Self::NAMES[i])
            .collect();
        names.join(", ")
    }
}
