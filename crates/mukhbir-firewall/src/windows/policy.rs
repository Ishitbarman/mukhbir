//! Reads and changes the rules of Windows Firewall.

use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, VARIANT_TRUE};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRules, NET_FW_ACTION_ALLOW, NET_FW_ACTION_BLOCK,
    NET_FW_PROFILE_TYPE2, NET_FW_PROFILE2_ALL, NET_FW_RULE_DIR_IN, NET_FW_RULE_DIR_OUT,
    NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateGuid, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IDispatch,
};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Interface};

use crate::{FirewallError, Rule, RuleId};

/// The number Windows uses for "any protocol".
const ANY_PROTOCOL: i32 = 256;

/// Windows needs this once per thread before the firewall can be asked anything.
struct Com {
    must_close: bool,
}

impl Com {
    fn open() -> Result<Self, FirewallError> {
        // SAFETY: the call takes no pointers. `drop` closes it on the same thread.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result == RPC_E_CHANGED_MODE {
            // The thread already uses the other mode, which works just as well.
            return Ok(Self { must_close: false });
        }
        result.ok()?;
        Ok(Self { must_close: true })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.must_close {
            // SAFETY: matches the successful `CoInitializeEx` in `open`.
            unsafe { CoUninitialize() };
        }
    }
}

/// Every firewall rule on this computer.
pub fn all_rules() -> Result<Vec<Rule>, FirewallError> {
    let _com = Com::open()?;
    read_all(&rules()?)
}

/// Whether Windows Firewall is on for every network that is connected now.
pub fn is_on() -> Result<bool, FirewallError> {
    let _com = Com::open()?;
    let policy = policy()?;
    // SAFETY: plain questions to a valid object.
    let active = unsafe { policy.CurrentProfileTypes() }?;
    for profile in [1, 2, 4]
        .into_iter()
        .filter(|profile| active & profile != 0)
    {
        // SAFETY: as above.
        let is_on = unsafe { policy.get_FirewallEnabled(NET_FW_PROFILE_TYPE2(profile)) }?;
        if is_on != VARIANT_TRUE {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn new_id() -> Result<RuleId, FirewallError> {
    // SAFETY: the call takes no pointers.
    let id = unsafe { CoCreateGuid() }?;
    RuleId::parse(&format!("{:032x}", id.to_u128())).ok_or(FirewallError::System(0))
}

/// Adds one of our rules, then reads it back to be sure that Windows saved exactly that.
pub fn add(rule: &Rule) -> Result<(), FirewallError> {
    let id = rule.id().filter(|_| rule.is_ours());
    let id = id.ok_or(FirewallError::NotOurs)?;
    // Nothing but our one kind of rule, whatever the caller put in it.
    if *rule != Rule::block(&id, &rule.program) {
        return Err(FirewallError::NotOurs);
    }
    let _com = Com::open()?;
    let rules = rules()?;
    let existing = read_all(&rules)?;
    if existing.iter().any(|other| other.name == rule.name) {
        return Err(FirewallError::NotOurs);
    }
    let is_same = |other: &&Rule| other.is_ours() && same_program(other, rule);
    if existing.iter().any(|other| is_same(&other)) {
        return Err(FirewallError::AlreadyBlocked);
    }
    // SAFETY: all values are valid for the whole call, and Windows copies them.
    unsafe {
        let new: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
        new.SetName(&BSTR::from(&rule.name))?;
        new.SetGrouping(&BSTR::from(&rule.group))?;
        new.SetDescription(&BSTR::from(&rule.description))?;
        new.SetApplicationName(&BSTR::from(&rule.program))?;
        new.SetDirection(NET_FW_RULE_DIR_OUT)?;
        new.SetAction(NET_FW_ACTION_BLOCK)?;
        new.SetProfiles(NET_FW_PROFILE2_ALL.0)?;
        new.SetProtocol(ANY_PROTOCOL)?;
        new.SetEnabled(VARIANT_TRUE)?;
        rules.Add(&new)?;
    }
    let problem = match read_all(&rules) {
        Ok(saved) if saved.contains(rule) => return Ok(()),
        Ok(_) => FirewallError::SavedDifferently,
        Err(error) => error,
    };
    // If this fails too, the rule is still listed in the window, where it can be undone.
    take_away(&rules, &rule.name)?;
    Err(problem)
}

fn same_program(a: &Rule, b: &Rule) -> bool {
    a.program.to_lowercase() == b.program.to_lowercase()
}

pub fn remove(id: &RuleId) -> Result<(), FirewallError> {
    let _com = Com::open()?;
    take_away(&rules()?, &id.rule_name())
}

pub fn remove_all() -> Result<(), FirewallError> {
    let _com = Com::open()?;
    let rules = rules()?;
    let mut result = Ok(());
    for rule in read_all(&rules)?.iter().filter(|rule| rule.is_ours()) {
        // One problem must not leave the others behind.
        result = take_away(&rules, &rule.name).and(result);
    }
    result
}

/// Windows removes rules by name only. So this first makes sure that exactly one rule has that
/// name, and that it's ours.
fn take_away(rules: &INetFwRules, name: &str) -> Result<(), FirewallError> {
    let all = read_all(rules)?;
    let mut same_name = all
        .iter()
        .filter(|rule| rule.name.eq_ignore_ascii_case(name));
    match (same_name.next(), same_name.next()) {
        // SAFETY: the name is valid for the whole call.
        (Some(rule), None) if rule.is_ours() => Ok(unsafe { rules.Remove(&BSTR::from(name)) }?),
        _ => Err(FirewallError::NotOurs),
    }
}

fn policy() -> Result<INetFwPolicy2, FirewallError> {
    // SAFETY: COM is open on this thread, because every caller holds a `Com`.
    Ok(unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }?)
}

fn rules() -> Result<INetFwRules, FirewallError> {
    // SAFETY: a plain question to a valid object.
    Ok(unsafe { policy()?.Rules() }?)
}

fn read_all(rules: &INetFwRules) -> Result<Vec<Rule>, FirewallError> {
    // SAFETY: a plain question to a valid object.
    let list: IEnumVARIANT = unsafe { rules._NewEnum() }?.cast()?;
    let mut all = Vec::new();
    loop {
        let mut next = [VARIANT::default()];
        let mut count = 0;
        // SAFETY: `next` has room for the one rule we ask for, and `count` is writable.
        unsafe { list.Next(&mut next, &mut count) }.ok()?;
        if count == 0 {
            return Ok(all);
        }
        let rule: INetFwRule = IDispatch::try_from(&next[0])?.cast()?;
        all.push(read_one(&rule)?);
    }
}

fn read_one(rule: &INetFwRule) -> Result<Rule, FirewallError> {
    // Some rules of other programs have no value for some of these. Windows then reports an error
    // or nothing at all.
    let text =
        |value: windows::core::Result<BSTR>| String::from_utf16_lossy(&value.unwrap_or_default());
    // SAFETY: plain questions to a valid object.
    unsafe {
        let direction = rule.Direction()?;
        let action = rule.Action()?;
        let profiles = rule.Profiles()?;
        let protocol = rule.Protocol()?;
        // Everything that could make a rule apply to less than the whole program.
        // Empty unless the rule is only for certain network adapters.
        let adapters = match rule.Interfaces() {
            Ok(adapters) if adapters.is_empty() => "",
            _ => "some",
        };
        let limits = [
            ("network adapters", adapters.to_string()),
            ("service", text(rule.ServiceName())),
            ("local ports", text(rule.LocalPorts())),
            ("remote ports", text(rule.RemotePorts())),
            ("local addresses", text(rule.LocalAddresses())),
            ("remote addresses", text(rule.RemoteAddresses())),
            ("interfaces", text(rule.InterfaceTypes())),
        ];
        let limits: Vec<_> = limits
            .into_iter()
            .filter(|(_, value)| !["", "*", "All"].contains(&value.as_str()))
            .map(|(name, value)| format!("{name}: {value}"))
            .collect();
        Ok(Rule {
            name: text(rule.Name()),
            group: text(rule.Grouping()),
            description: text(rule.Description()),
            program: text(rule.ApplicationName()),
            direction: match direction {
                NET_FW_RULE_DIR_OUT => "Outgoing".into(),
                NET_FW_RULE_DIR_IN => "Incoming".into(),
                other => other.0.to_string(),
            },
            action: match action {
                NET_FW_ACTION_BLOCK => "Block".into(),
                NET_FW_ACTION_ALLOW => "Allow".into(),
                other => other.0.to_string(),
            },
            // Windows sometimes answers with only the three kinds that exist.
            profiles: match profiles {
                all if all == NET_FW_PROFILE2_ALL.0 || all & 7 == 7 => "All networks".into(),
                other => other.to_string(),
            },
            protocol: match protocol {
                ANY_PROTOCOL => "Any".into(),
                other => other.to_string(),
            },
            enabled: rule.Enabled()? == VARIANT_TRUE,
            limits: limits.join(", "),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_rules_without_admin_rights() {
        assert!(all_rules().unwrap().len() > 10);
        is_on().unwrap();
    }

    #[test]
    fn every_id_is_new() {
        assert_ne!(new_id().unwrap(), new_id().unwrap());
    }

    #[test]
    fn adds_only_our_own_kind_of_rule() {
        let good = Rule::block(&new_id().unwrap(), r"C:\Demo\demo.exe");
        let change = |change: fn(&mut Rule)| {
            let mut rule = good.clone();
            change(&mut rule);
            assert_eq!(add(&rule), Err(FirewallError::NotOurs));
        };
        change(|rule| rule.name = "Mukhbir".into());
        change(|rule| rule.group = "Other".into());
        change(|rule| rule.action = "Allow".into());
        change(|rule| rule.direction = "Incoming".into());
        change(|rule| rule.enabled = false);
        change(|rule| rule.limits = "remote ports: 80".into());
    }

    #[test]
    fn does_not_remove_a_rule_that_is_not_there() {
        assert_eq!(remove(&new_id().unwrap()), Err(FirewallError::NotOurs));
    }
}
