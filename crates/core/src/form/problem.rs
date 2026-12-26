/// A text to translate, with the values that belong in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub key: &'static str,
    pub field: FieldName,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldName {
    AsSubmitted(String),
    Translated(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Required,
    NotAnObject,
    NotAWholeNumber,
    NotAnOption,
    NotANumberRange,
    TooShort { label: &'static str, minimum: u32 },
    TooLong { label: &'static str, maximum: u32 },
    TooSmall { label: Label, minimum: u32 },
    TooLarge { label: Label, maximum: u32 },
    Explained(&'static str),
}

/// Some fields have a translated name, the others go by their own name.
pub type Label = Option<&'static str>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub field: String,
    pub problem: Problem,
}

impl Issue {
    pub(super) fn about_field(field: &str, problem: Problem) -> Self {
        Self {
            field: field.to_owned(),
            problem,
        }
    }

    pub(super) fn about_whole_form(problem: Problem) -> Self {
        Self::about_field("", problem)
    }

    pub fn message(&self) -> Message {
        let named = |label: Label| match label {
            Some(key) => FieldName::Translated(key),
            None => FieldName::AsSubmitted(self.field.clone()),
        };
        let (key, field, limit) = match self.problem {
            Problem::Required => ("validation.messages.required", named(None), None),
            Problem::NotAnObject => ("validation.body", named(None), None),
            Problem::NotAWholeNumber => ("validation.messages.validNumber", named(None), None),
            Problem::NotAnOption => ("validation.messages.validString", named(None), None),
            Problem::NotANumberRange => ("validation.messages.validNumberRange", named(None), None),
            Problem::TooShort { label, minimum } => (
                "validation.messages.stringMin",
                named(Some(label)),
                Some(minimum),
            ),
            Problem::TooLong { label, maximum } => (
                "validation.messages.stringMax",
                named(Some(label)),
                Some(maximum),
            ),
            Problem::TooSmall { label, minimum } => {
                ("validation.messages.numberMin", named(label), Some(minimum))
            }
            Problem::TooLarge { label, maximum } => {
                ("validation.messages.numberMax", named(label), Some(maximum))
            }
            Problem::Explained(key) => (key, named(None), None),
        };
        Message { key, field, limit }
    }
}
