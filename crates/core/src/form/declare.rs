/// Declares a form next to the name and rule of every field:
/// `rust_name: Type = required("submittedName", rule)`.
/// A group after `..` reads several fields with one function.
macro_rules! form {
    (
        $(#[$attribute:meta])*
        pub struct $form:ident {
            $($field:ident: $type:ty = $presence:ident($name:literal, $rule:expr),)*
            $(..$group:ident: $group_type:ty = $read_group:expr,)*
        }
    ) => {
        $(#[$attribute])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $form {
            $(pub $field: $type,)*
            $(pub $group: $group_type,)*
        }

        impl $crate::form::Form for $form {
            fn read(fields: &mut $crate::form::Fields) -> $crate::form::Valid<Self> {
                $(let $field = fields.$presence($name, $rule);)*
                $(let $group = $read_group(fields);)*
                Some(Self {
                    $($field: $field?,)*
                    $($group: $group?,)*
                })
            }
        }
    };
}
