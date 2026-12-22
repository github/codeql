use std::fmt;

/// A primitive QL type that can be stored in a database column.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum ScalarType {
    Int,
    Float,
    Boolean,
    String,
}

impl ScalarType {
    pub fn name(self) -> &'static str {
        match self {
            Self::Int => "Int",
            Self::Float => "Float",
            Self::Boolean => "Boolean",
            Self::String => "String",
        }
    }

    /// Parse the schema name of a primitive scalar type.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Int" => Some(Self::Int),
            "Float" => Some(Self::Float),
            "Boolean" => Some(Self::Boolean),
            "String" => Some(Self::String),
            _ => None,
        }
    }
}

impl fmt::Display for ScalarType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Int => "int",
            Self::Float => "float",
            Self::Boolean => "boolean",
            Self::String => "string",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_scalar_type_names() {
        for name in ["Int", "Float", "Boolean", "String"] {
            assert!(ScalarType::from_name(name).is_some());
        }
        for name in ["", "string", "Bool", "identifier", " Int", "string_literal"] {
            assert!(ScalarType::from_name(name).is_none());
        }
    }
}
