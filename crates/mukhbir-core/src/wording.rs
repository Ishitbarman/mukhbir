//! The words of every alert. To change one, change it here and in its test below.

/// What an alert is about. The names are saved in the database, so they never change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    NewApp,
    NewScript,
    UnidentifiedScript,
    PublisherChanged,
    SignatureLost,
    SignatureInvalid,
    NowSigned,
}

impl Kind {
    const ALL: [Self; 7] = [
        Self::NewApp,
        Self::NewScript,
        Self::UnidentifiedScript,
        Self::PublisherChanged,
        Self::SignatureLost,
        Self::SignatureInvalid,
        Self::NowSigned,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::NewApp => "newApp",
            Self::NewScript => "newScript",
            Self::UnidentifiedScript => "unidentifiedScript",
            Self::PublisherChanged => "publisherChanged",
            Self::SignatureLost => "signatureLost",
            Self::SignatureInvalid => "signatureInvalid",
            Self::NowSigned => "nowSigned",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// The facts that an alert can mention. Names must already be safe to show.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts {
    /// Such as `demo.exe`.
    pub app: String,
    /// The package, or the file name of the script.
    pub script: String,
    /// `signed`, `unsigned`, `invalid` or `notChecked`.
    pub signature: String,
    pub publisher: String,
    pub old_publisher: String,
    pub count: i64,
}

/// A title and one more sentence.
pub(crate) fn alert(kind: Kind, facts: &Facts) -> (String, String) {
    let Facts {
        app,
        script,
        publisher,
        old_publisher,
        count,
        ..
    } = facts;
    match kind {
        Kind::NewApp => (
            format!("{app} went online for the first time"),
            made_by(facts),
        ),
        Kind::NewScript => (
            format!("{app} ran a new script: {script}"),
            "Mukhbir hasn't seen this script online before.".into(),
        ),
        Kind::UnidentifiedScript => (
            format!("{app} ran a script that can't be identified"),
            match count {
                1 => "It was typed or piped in, so there is no file to name.".into(),
                _ => format!("This happened {count} times within an hour."),
            },
        ),
        Kind::PublisherChanged => (
            format!("{app} has a different publisher"),
            format!("It was {old_publisher}. Now it is {publisher}."),
        ),
        Kind::SignatureLost => (
            format!("{app} is no longer signed"),
            format!("It was signed by {old_publisher}. Someone may have replaced the file."),
        ),
        Kind::SignatureInvalid => (
            format!("{app} has a signature that Windows doesn't trust"),
            format!("It was signed by {old_publisher}. Someone may have changed the file."),
        ),
        Kind::NowSigned => (
            format!("{app} is now signed"),
            format!("The publisher is {publisher}."),
        ),
    }
}

fn made_by(facts: &Facts) -> String {
    match facts.signature.as_str() {
        "signed" => format!("The publisher is {}.", facts.publisher),
        "unsigned" => "It isn't signed, so nobody vouches for it.".into(),
        "invalid" => "Windows doesn't trust its signature.".into(),
        _ => "Its signature couldn't be checked.".into(),
    }
}

/// One notification for several alerts of the same sort.
pub(crate) fn several_apps(names: &[String]) -> (String, String) {
    (
        format!("{} new apps went online", names.len()),
        names.join(", "),
    )
}

pub(crate) fn several_scripts(app: &str, names: &[String]) -> (String, String) {
    (
        format!("{app} ran {} new scripts", names.len()),
        names.join(", "),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            app: "demo.exe".into(),
            script: "a.js".into(),
            signature: "signed".into(),
            publisher: "Demo Ltd".into(),
            old_publisher: "Old Ltd".into(),
            count: 1,
        }
    }

    fn says(kind: Kind, title: &str, text: &str) {
        assert_eq!(alert(kind, &facts()), (title.into(), text.into()));
    }

    #[test]
    fn new_app() {
        says(
            Kind::NewApp,
            "demo.exe went online for the first time",
            "The publisher is Demo Ltd.",
        );
    }

    #[test]
    fn new_app_without_a_good_signature() {
        for (signature, text) in [
            ("unsigned", "It isn't signed, so nobody vouches for it."),
            ("invalid", "Windows doesn't trust its signature."),
            ("notChecked", "Its signature couldn't be checked."),
        ] {
            let signature = signature.into();
            let facts = Facts {
                signature,
                ..facts()
            };
            assert_eq!(alert(Kind::NewApp, &facts).1, text);
        }
    }

    #[test]
    fn new_script() {
        says(
            Kind::NewScript,
            "demo.exe ran a new script: a.js",
            "Mukhbir hasn't seen this script online before.",
        );
    }

    #[test]
    fn unidentified_script() {
        says(
            Kind::UnidentifiedScript,
            "demo.exe ran a script that can't be identified",
            "It was typed or piped in, so there is no file to name.",
        );
        let facts = Facts {
            count: 3,
            ..facts()
        };
        assert_eq!(
            alert(Kind::UnidentifiedScript, &facts).1,
            "This happened 3 times within an hour."
        );
    }

    #[test]
    fn publisher_changed() {
        says(
            Kind::PublisherChanged,
            "demo.exe has a different publisher",
            "It was Old Ltd. Now it is Demo Ltd.",
        );
    }

    #[test]
    fn signature_lost() {
        says(
            Kind::SignatureLost,
            "demo.exe is no longer signed",
            "It was signed by Old Ltd. Someone may have replaced the file.",
        );
    }

    #[test]
    fn signature_invalid() {
        says(
            Kind::SignatureInvalid,
            "demo.exe has a signature that Windows doesn't trust",
            "It was signed by Old Ltd. Someone may have changed the file.",
        );
    }

    #[test]
    fn now_signed() {
        says(
            Kind::NowSigned,
            "demo.exe is now signed",
            "The publisher is Demo Ltd.",
        );
    }

    #[test]
    fn several_at_once() {
        let names = ["a".to_string(), "b".to_string()];
        assert_eq!(
            several_apps(&names),
            ("2 new apps went online".into(), "a, b".into())
        );
        assert_eq!(
            several_scripts("node.exe", &names),
            ("node.exe ran 2 new scripts".into(), "a, b".into())
        );
    }
}
