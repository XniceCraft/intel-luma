# Forms

- [ALWAYS!] Use `components/ui/` field components (a `gui::Label`, `gui::Edit` and error `gui::Label`)
- Validation is a pure function in `lib/validators/{domain}.rs`. No validation crate unless approved
- The `Edit` controls hold the input; build the input struct from them on submit

## Validator

```rust
// src/lib/validators/user.rs
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FieldError {
    #[error("{0} is too short")]
    TooShort(&'static str),
    #[error("{0} is too long")]
    TooLong(&'static str),
    #[error("Invalid email")]
    InvalidEmail,
    #[error("Password and confirmation password must be same")]
    PasswordMismatch,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SignUpErrors {
    pub name: Option<FieldError>,
    pub email: Option<FieldError>,
    pub password: Option<FieldError>,
    pub password_confirmation: Option<FieldError>,
}

impl SignUpErrors {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Default)]
pub struct SignUp {
    pub name: String,
    pub email: String,
    pub password: String,
    pub password_confirmation: String,
}

pub fn validate_sign_up(input: &SignUp) -> Result<(), SignUpErrors> {
    let mut errors = SignUpErrors::default();

    if input.name.chars().count() < 3 {
        errors.name = Some(FieldError::TooShort("Name"));
    }
    if !input.email.contains('@') {
        errors.email = Some(FieldError::InvalidEmail);
    }
    if input.password.chars().count() < 8 {
        errors.password = Some(FieldError::TooShort("Password"));
    }
    if input.password != input.password_confirmation {
        errors.password_confirmation = Some(FieldError::PasswordMismatch);
    }

    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
```

## Field component

- `new(parent, label, position)` creates the three controls in tab order
- Exposes `value()` and `set_error(Option<&FieldError>)`
- Password fields set the password edit style (check `EditOpts` and `co::ES`)

## Submit

1. Read every field into the input struct
2. Validate; set or clear **every** field error
3. On success disable the button, then run submission on a thread (`rust.md`, section D)
4. On finish or failure, re-enable the button on the UI thread
5. Server/IO failures show in the same error labels or the status bar
- Every validator has unit tests for each rule (`rejects_short_password`, …)
