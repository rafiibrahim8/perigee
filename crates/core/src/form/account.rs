use super::{Fields, Form, Valid, problem::Problem, rule};
use crate::secret::Secret;

form! {
    pub struct Login {
        username: String = required("username", rule::username),
        password: Secret = required("password", rule::password),
        remember: bool = required("remember", rule::switch),
    }
}

form! {
    pub struct Profile {
        name: String = required("name", rule::filled_text("validation.user.name")),
        email: Option<String> = required("email", rule::nullable(rule::email)),
    }
}

form! {
    pub struct TwoFactorCode {
        code: Secret = required("totpCode", rule::two_factor_code),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountSetup {
    pub username: String,
    pub password: Secret,
}

impl Form for AccountSetup {
    fn read(fields: &mut Fields) -> Valid<Self> {
        let username = fields.required("username", rule::username);
        let password = read_new_password(fields, "password");
        Some(Self {
            username: username?,
            password: password?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PasswordChange {
    /// Accounts that only sign in through OAuth have no password yet.
    pub current: Option<Secret>,
    pub new: Secret,
}

form! {
    /// Proves again who is using a session.
    pub struct Confirmation {
        password: Secret = required("currentPassword", rule::password),
    }
}

impl Form for PasswordChange {
    fn read(fields: &mut Fields) -> Valid<Self> {
        let current = fields.required("currentPassword", rule::nullable(rule::password));
        let new = read_new_password(fields, "newPassword");
        Some(Self {
            current: current?,
            new: new?,
        })
    }
}

fn read_new_password(fields: &mut Fields, name: &str) -> Valid<Secret> {
    let password = fields.required(name, rule::password);
    let confirmation = fields.required("confirmPassword", rule::password);
    let (password, confirmation) = (password?, confirmation?);
    if password != confirmation {
        let mismatch = Problem::Explained("validation.user.passwordMatch");
        fields.report("confirmPassword", mismatch);
    }
    Some(password)
}

#[derive(Debug, Clone, PartialEq)]
pub enum TwoFactorRequest {
    Prepare,
    Enable { code: Secret },
    Disable { password: Secret },
}

impl Form for TwoFactorRequest {
    fn read(fields: &mut Fields) -> Valid<Self> {
        #[derive(Clone, Copy)]
        enum Kind {
            Prepare,
            Enable,
            Disable,
        }
        let kinds = [
            ("setup", Kind::Prepare),
            ("create", Kind::Enable),
            ("delete", Kind::Disable),
        ];
        match fields.required("type", rule::choice(&kinds))? {
            Kind::Prepare => Some(Self::Prepare),
            Kind::Enable => {
                let code = fields.required("code", rule::two_factor_code)?;
                Some(Self::Enable { code })
            }
            Kind::Disable => {
                let password = fields.required("currentPassword", rule::password)?;
                Some(Self::Disable { password })
            }
        }
    }
}
