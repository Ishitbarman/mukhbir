//! What a rule looks like.

use serde::Serialize;

/// Every rule of ours is in this group, which Windows shows beside the rule.
pub(crate) const GROUP: &str = "Mukhbir";
const DESCRIPTION: &str = "Added by Mukhbir, because you chose to block this app.";

/// 32 random letters and digits, so that no other rule has the same name by accident.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleId(String);

impl RuleId {
    /// `None` unless it looks exactly like one of ours.
    pub fn parse(text: &str) -> Option<Self> {
        let is_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        (text.len() == 32 && text.bytes().all(is_hex)).then(|| Self(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn rule_name(&self) -> String {
        format!("{GROUP} {}", self.0)
    }
}

/// The parts of a Windows Firewall rule that matter here, in words that the window can show.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub name: String,
    pub group: String,
    pub description: String,
    pub program: String,
    pub direction: String,
    pub action: String,
    /// The kinds of network it applies to.
    pub profiles: String,
    pub protocol: String,
    pub enabled: bool,
    /// Limits such as ports, addresses or services. Ours have none, or a block would leak.
    pub limits: String,
}

impl Rule {
    /// The one kind of rule that Mukhbir makes.
    pub fn block(id: &RuleId, program: &str) -> Self {
        Self {
            name: id.rule_name(),
            group: GROUP.into(),
            description: DESCRIPTION.into(),
            program: program.into(),
            direction: "Outgoing".into(),
            action: "Block".into(),
            profiles: "All networks".into(),
            protocol: "Any".into(),
            enabled: true,
            limits: String::new(),
        }
    }

    /// Both the name and the group have to match.
    pub fn is_ours(&self) -> bool {
        self.id().is_some() && self.group == GROUP
    }

    pub fn id(&self) -> Option<RuleId> {
        RuleId::parse(self.name.strip_prefix(GROUP)?.strip_prefix(' ')?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn rule(name: &str, group: &str) -> Rule {
        Rule {
            name: name.into(),
            group: group.into(),
            ..Rule::block(&RuleId::parse(ID).unwrap(), r"C:\Demo\demo.exe")
        }
    }

    #[test]
    fn only_exact_ids_count() {
        assert_eq!(RuleId::parse(ID).unwrap().as_str(), ID);
        for bad in [
            "",
            "0123",
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef0123456789abcdeg",
            "0123456789abcdef0123456789abcdef0",
            "0123456789abcdef0123456789abcde ",
            "*",
        ] {
            assert_eq!(RuleId::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_rule_is_ours_only_when_name_and_group_match() {
        let name = format!("Mukhbir {ID}");
        assert!(rule(&name, "Mukhbir").is_ours());
        assert!(!rule(&name, "").is_ours());
        assert!(!rule(&name, "mukhbir").is_ours());
        assert!(!rule("Mukhbir", "Mukhbir").is_ours());
        assert!(!rule("My rule", "Mukhbir").is_ours());
        assert!(!rule(&format!("Mukhbir  {ID}"), "Mukhbir").is_ours());
        assert!(!rule(ID, "Mukhbir").is_ours());
    }
}
