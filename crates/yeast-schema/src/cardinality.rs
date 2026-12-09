use serde::Deserialize;

/// Multiplicity and optionality of a field, query pattern, or capture.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct Cardinality {
    /// Whether more than one node may be present.
    pub multiple: bool,
    /// Whether at least one node must be present.
    pub required: bool,
}

impl Cardinality {
    pub const SINGLE: Self = Self {
        multiple: false,
        required: true,
    };
    pub const OPTIONAL: Self = Self {
        multiple: false,
        required: false,
    };
    pub const ZERO_OR_MORE: Self = Self {
        multiple: true,
        required: false,
    };
    pub const ONE_OR_MORE: Self = Self {
        multiple: true,
        required: true,
    };

    /// Parse an explicit cardinality suffix. No suffix means [`Self::SINGLE`].
    pub fn from_suffix(suffix: char) -> Option<Self> {
        match suffix {
            '?' => Some(Self::OPTIONAL),
            '*' => Some(Self::ZERO_OR_MORE),
            '+' => Some(Self::ONE_OR_MORE),
            _ => None,
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Self::SINGLE => "",
            Self::OPTIONAL => "?",
            Self::ZERO_OR_MORE => "*",
            Self::ONE_OR_MORE => "+",
        }
    }

    /// Cardinality of a child nested within a parent of this cardinality.
    #[must_use]
    pub fn combine(self, child: Self) -> Self {
        Self {
            multiple: self.multiple || child.multiple,
            required: self.required && child.required,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_suffixes() {
        for (suffix, cardinality) in [
            ('?', Cardinality::OPTIONAL),
            ('*', Cardinality::ZERO_OR_MORE),
            ('+', Cardinality::ONE_OR_MORE),
        ] {
            assert_eq!(Cardinality::from_suffix(suffix), Some(cardinality));
            assert_eq!(cardinality.suffix(), suffix.to_string());
        }
        assert_eq!(Cardinality::from_suffix('!'), None);
        assert_eq!(Cardinality::from_suffix(' '), None);
        assert_eq!(Cardinality::SINGLE.suffix(), "");
    }
}
