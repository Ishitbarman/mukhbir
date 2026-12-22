//! Who made an app, and what it means when that changes.

/// What Windows says about the digital signature of a program file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Signature {
    Signed {
        /// The company or person in the certificate.
        publisher: String,
    },
    Unsigned,
    /// The file was changed after signing, or Windows doesn't trust the signer.
    Invalid,
    /// We couldn't read the file. This says nothing about the app.
    NotChecked,
}

impl Signature {
    pub(crate) fn state(&self) -> &'static str {
        match self {
            Self::Signed { .. } => "signed",
            Self::Unsigned => "unsigned",
            Self::Invalid => "invalid",
            Self::NotChecked => "notChecked",
        }
    }

    pub(crate) fn publisher(&self) -> Option<&str> {
        match self {
            Self::Signed { publisher } => Some(publisher),
            _ => None,
        }
    }
}

/// A change in a known app that the user should hear about.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Change {
    PublisherChanged,
    SignatureLost,
    SignatureInvalid,
    NowSigned,
}

/// `last_publisher` is the newest one we ever saw, even if the app has lost its signature since.
pub(crate) fn change(
    old_state: &str,
    last_publisher: Option<&str>,
    new: &Signature,
) -> Option<Change> {
    match new {
        Signature::NotChecked => None,
        Signature::Signed { publisher } => match last_publisher {
            Some(last) if last != publisher => Some(Change::PublisherChanged),
            // A signature that was broken for a while is fine again.
            Some(_) if old_state != "unsigned" => None,
            _ => Some(Change::NowSigned),
        },
        Signature::Unsigned => (old_state == "signed").then_some(Change::SignatureLost),
        Signature::Invalid => (old_state == "signed").then_some(Change::SignatureInvalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decides_which_changes_matter() {
        let signed = |publisher: &str| Signature::Signed {
            publisher: publisher.into(),
        };
        let demo = Some("Demo Ltd");
        for (old, last, new, expected) in [
            // An ordinary update, also with a renewed certificate.
            ("signed", demo, signed("Demo Ltd"), None),
            (
                "signed",
                demo,
                signed("Other Ltd"),
                Some(Change::PublisherChanged),
            ),
            (
                "signed",
                demo,
                Signature::Unsigned,
                Some(Change::SignatureLost),
            ),
            (
                "signed",
                demo,
                Signature::Invalid,
                Some(Change::SignatureInvalid),
            ),
            ("signed", demo, Signature::NotChecked, None),
            (
                "unsigned",
                None,
                signed("Demo Ltd"),
                Some(Change::NowSigned),
            ),
            ("unsigned", None, Signature::Unsigned, None),
            ("unsigned", None, Signature::Invalid, None),
            // The signature comes back. Someone else's is still a change.
            (
                "unsigned",
                demo,
                signed("Demo Ltd"),
                Some(Change::NowSigned),
            ),
            (
                "unsigned",
                demo,
                signed("Other Ltd"),
                Some(Change::PublisherChanged),
            ),
            ("invalid", demo, signed("Demo Ltd"), None),
            (
                "invalid",
                demo,
                signed("Other Ltd"),
                Some(Change::PublisherChanged),
            ),
            ("invalid", None, signed("Demo Ltd"), Some(Change::NowSigned)),
            ("invalid", demo, Signature::Unsigned, None),
        ] {
            assert_eq!(change(old, last, &new), expected, "{old} {last:?} {new:?}");
        }
    }
}
