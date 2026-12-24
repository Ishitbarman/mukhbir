//! Turns what was recorded during an install into a report.
//!
//! Nothing here asks Windows anything. The same events always give the same report, so the
//! difficult cases can be tested with made-up ones.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};

use mukhbir_ipc::{Event, EventKind, Losses, Running};
use serde::{Deserialize, Serialize};

use crate::connection::is_home_network;
use crate::view::described;
use crate::{Location, Locations, ProcessInfo, Script, ScriptHost, safe_label};

mod text;

/// The process ID and the time it was created. Windows reuses the ID, but never both.
pub type ProcessId = (u32, i64);

/// Everything one recording collected.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    /// Milliseconds since 1970.
    pub started: i64,
    pub stopped: i64,
    pub events: Vec<Event>,
    /// What was already running when the recording began.
    pub snapshot: Vec<Running>,
    /// The terminal, and any running app that was chosen too.
    pub roots: Vec<ProcessId>,
    /// What the app could find out about a process while it lived, such as its script. The app
    /// starts the terminal itself, so it always knows that one.
    pub details: HashMap<ProcessId, ProcessInfo>,
    /// Mukhbir's own test processes.
    pub hidden: Vec<ProcessId>,
    pub losses: Losses,
}

/// What Mukhbir had seen before the recording began.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// In lower case.
    pub domains: HashSet<String>,
    pub ips: HashSet<IpAddr>,
    /// Network owners by number.
    pub networks: HashSet<u32>,
    /// The owners that each domain has been on.
    pub domain_networks: HashSet<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub started: i64,
    pub stopped: i64,
    /// Why something may be missing. Empty when nothing was lost.
    pub incomplete: Vec<String>,
    pub summary: Vec<String>,
    pub servers: Vec<Server>,
    /// The recorded processes, each after its parent.
    pub processes: Vec<TreeProcess>,
    /// Other apps that were online at the same time.
    pub unrelated: Vec<Unrelated>,
}

/// One place that the install contacted. Every text in it is safe to show.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    /// The domain if we're sure enough of it, otherwise the address.
    pub name: String,
    pub domain: Option<String>,
    /// `dns` when the same process looked it up, otherwise `likely`.
    pub domain_source: Option<String>,
    pub ips: Vec<String>,
    pub ports: Vec<u16>,
    pub owners: Vec<String>,
    pub countries: Vec<String>,
    pub home_network: bool,
    pub is_new: bool,
    pub note: Option<String>,
    /// Places in `Report::processes`.
    pub processes: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeProcess {
    /// The place of its parent in the list. `None` for the terminal.
    pub parent: Option<usize>,
    pub depth: usize,
    pub title: String,
    pub path: Option<String>,
    pub script_path: Option<String>,
    pub started: i64,
    /// `None` when it was still running at the end.
    pub ended: Option<i64>,
    /// Another process made this one, but named its parent as the maker.
    pub parent_differs: bool,
    /// Places in `Report::servers`.
    pub servers: Vec<usize>,
    /// Names that it looked up without connecting to any of the answers.
    pub only_looked_up: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unrelated {
    pub title: String,
    pub path: Option<String>,
    pub servers: Vec<String>,
}

/// A recording with every connection linked to its process.
pub struct Linked {
    started: i64,
    stopped: i64,
    incomplete: Vec<String>,
    processes: Vec<Process>,
    contacts: Vec<Contact>,
}

struct Process {
    id: ProcessId,
    parent_pid: u32,
    creator_pid: Option<u32>,
    /// The first sign of it. An event's clock can be a little behind the creation time.
    from: i64,
    ended: Option<i64>,
    info: ProcessInfo,
    /// The process it's shown under.
    under: Option<usize>,
    parent_differs: bool,
    is_recorded: bool,
    is_hidden: bool,
    lookups: Vec<Lookup>,
}

struct Lookup {
    time: i64,
    name: String,
    answers: Vec<IpAddr>,
}

/// One process and one address, however often it connected.
struct Contact {
    /// `None` when no known process had that ID.
    process: Option<usize>,
    to: SocketAddr,
    location: Location,
    domain: Option<Domain>,
}

struct Domain {
    name: String,
    /// The same process looked it up, and this was the only name for the address.
    is_sure: bool,
}

impl Recording {
    pub fn link(mut self, locations: &Locations) -> Linked {
        // Windows delivers events from several processors, so they can arrive out of order.
        self.events.sort_by_key(|event| event.time);
        let mut processes = self.processes();
        self.build_tree(&mut processes);
        self.add_lookups(&mut processes);
        let contacts = self.contacts(&processes, locations);
        let unlinked = contacts.iter().filter(|c| c.process.is_none()).count();
        let missing_roots = self.missing_roots(&processes);
        Linked {
            started: self.started,
            stopped: self.stopped,
            incomplete: reasons(&self.losses, unlinked, missing_roots, self.roots.is_empty()),
            processes,
            contacts,
        }
    }

    /// Merges the running processes with the start events, so that each counts once.
    fn processes(&self) -> Vec<Process> {
        let mut found: Vec<Process> = Vec::new();
        let mut places: HashMap<ProcessId, usize> = HashMap::new();
        let started = self.events.iter().filter_map(|event| match &event.kind {
            EventKind::Started { process, creator } => Some((process, Some(*creator), event.time)),
            _ => None,
        });
        let running = self
            .snapshot
            .iter()
            .map(|process| (process, None, i64::MAX));
        for (process, creator, time) in started.chain(running) {
            let id = (process.pid, process.created);
            if places.contains_key(&id) {
                continue;
            }
            places.insert(id, found.len());
            found.push(Process {
                id,
                parent_pid: process.parent,
                creator_pid: creator,
                from: process.created.min(time),
                ended: None,
                info: self.info(process),
                under: None,
                parent_differs: false,
                is_recorded: false,
                is_hidden: self.hidden.contains(&id),
                lookups: Vec::new(),
            });
        }
        // Parents first.
        found.sort_by_key(|process| (process.from, process.id));
        for event in &self.events {
            if let EventKind::Stopped { pid } = event.kind
                && let Some(index) = owner(&found, pid, event.time)
            {
                found[index].ended.get_or_insert(event.time);
            }
        }
        found
    }

    fn info(&self, process: &Running) -> ProcessInfo {
        let known = self.details.get(&(process.pid, process.created));
        let name = process.program.rsplit('\\').next().unwrap_or_default();
        let has_path = name.len() < process.program.len();
        let was_not_read = match ScriptHost::from_name(name) {
            Some(_) => Script::NotIdentified,
            None => Script::NotAHost,
        };
        ProcessInfo {
            // Windows' own events decide which program it was.
            name: name.to_string(),
            path: has_path.then(|| process.program.clone()),
            started: Some(to_unix_ms(process.created)),
            services: known.map(|info| info.services.clone()).unwrap_or_default(),
            script: known.map_or(was_not_read, |info| info.script.clone()),
        }
    }

    fn build_tree(&self, processes: &mut [Process]) {
        let count = processes.len();
        let mut chosen_parent = vec![None; count];
        let mut chosen_creator = vec![None; count];
        for (index, process) in processes.iter().enumerate() {
            let found_parent = owner_but(processes, process.parent_pid, process.from, index);
            let found_creator = process
                .creator_pid
                .and_then(|pid| owner_but(processes, pid, process.from, index));
            let creator = found_creator
                .filter(|&creator| !reaches(creator, index, &chosen_parent, &chosen_creator));
            chosen_creator[index] = creator;
            let parent = found_parent
                .filter(|&parent| !reaches(parent, index, &chosen_parent, &chosen_creator));
            chosen_parent[index] = parent;
        }

        let mut recorded: Vec<bool> = processes
            .iter()
            .map(|process| self.roots.contains(&process.id))
            .collect();
        let mut hidden: Vec<bool> = processes
            .iter()
            .map(|process| self.hidden.contains(&process.id))
            .collect();
        loop {
            let mut changed = false;
            for index in 0..count {
                let under = chosen_creator[index]
                    .filter(|&creator| recorded[creator])
                    .or(chosen_parent[index].filter(|&parent| recorded[parent]));
                if under.is_some() && !recorded[index] {
                    recorded[index] = true;
                    changed = true;
                }
                // Whoever really made it counts first. It can't hide by naming another parent.
                let owner = chosen_creator[index].or(chosen_parent[index]);
                if owner.is_some_and(|owner| hidden[owner]) && !hidden[index] {
                    hidden[index] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for (index, process) in processes.iter_mut().enumerate() {
            process.parent_differs = process
                .creator_pid
                .is_some_and(|pid| pid != process.parent_pid);
            process.is_recorded = recorded[index];
            process.is_hidden = hidden[index];
            process.under = chosen_creator[index]
                .filter(|&creator| recorded[creator])
                .or(chosen_parent[index].filter(|&parent| recorded[parent]));
        }
    }

    fn missing_roots(&self, processes: &[Process]) -> usize {
        let is_known = |root: &ProcessId| processes.iter().any(|process| process.id == *root);
        self.roots.iter().filter(|root| !is_known(root)).count()
    }

    fn add_lookups(&self, processes: &mut [Process]) {
        for event in &self.events {
            if let EventKind::Resolved { pid, name, answers } = &event.kind
                && let Some(index) = owner(processes, *pid, event.time)
            {
                processes[index].lookups.push(Lookup {
                    time: event.time,
                    name: name.trim_end_matches('.').to_lowercase(),
                    answers: answers.iter().map(IpAddr::to_canonical).collect(),
                });
            }
        }
    }

    fn contacts(&self, processes: &[Process], locations: &Locations) -> Vec<Contact> {
        let mut seen: HashMap<_, usize> = HashMap::new();
        let mut contacts: Vec<Contact> = Vec::new();
        for event in &self.events {
            let (EventKind::Connected { pid, to } | EventKind::SentUdp { pid, to }) = &event.kind
            else {
                continue;
            };
            let to = SocketAddr::new(to.ip().to_canonical(), to.port());
            let process = owner(processes, *pid, event.time);
            let is_hidden = process.is_some_and(|index| processes[index].is_hidden);
            if is_hidden || !is_another_computer(to.ip()) {
                continue;
            }
            let domain = domain(processes, process, to.ip(), event.time);
            let name = domain.as_ref().map(|domain| domain.name.clone());
            if let Some(&index) = seen.get(&(process, to, name.clone())) {
                // The process may have looked the name up itself since then.
                if domain.as_ref().is_some_and(|domain| domain.is_sure) {
                    contacts[index].domain = domain;
                }
                continue;
            }
            seen.insert((process, to, name), contacts.len());
            contacts.push(Contact {
                process,
                to,
                location: locations.find(to.ip()),
                domain,
            });
        }
        contacts
    }
}

/// The newest process with this ID at that moment. It may already have ended, because the last
/// events of a very short process can come after its end.
fn owner(processes: &[Process], pid: u32, time: i64) -> Option<usize> {
    owner_but(processes, pid, time, usize::MAX)
}

fn owner_but(processes: &[Process], pid: u32, time: i64, skip: usize) -> Option<usize> {
    processes
        .iter()
        .enumerate()
        .rev()
        .find(|&(index, process)| index != skip && process.id.0 == pid && process.from <= time)
        .map(|(index, _)| index)
}

fn reaches(
    start: usize,
    target: usize,
    parent: &[Option<usize>],
    creator: &[Option<usize>],
) -> bool {
    let mut seen = vec![false; parent.len()];
    let mut next = vec![start];
    while let Some(index) = next.pop() {
        if index == target {
            return true;
        }
        if seen[index] {
            continue;
        }
        seen[index] = true;
        next.extend(parent[index]);
        next.extend(creator[index]);
    }
    false
}

/// Finds the name behind an address, from the lookups that came before the connection.
fn domain(processes: &[Process], process: Option<usize>, ip: IpAddr, time: i64) -> Option<Domain> {
    let names = |process: &Process| {
        let fits = |l: &&Lookup| l.time <= time && l.answers.contains(&ip);
        let found = process.lookups.iter().filter(fits);
        found.map(|l| (l.time, l.name.clone())).collect::<Vec<_>>()
    };
    let own = process
        .map(|index| names(&processes[index]))
        .unwrap_or_default();
    let is_own = !own.is_empty();
    let found = if is_own {
        own
    } else {
        processes.iter().flat_map(names).collect()
    };
    let different: HashSet<&String> = found.iter().map(|(_, name)| name).collect();
    let is_sure = is_own && different.len() == 1;
    let (_, name) = found.into_iter().max()?;
    Some(Domain { name, is_sure })
}

/// False for this computer, and for messages to every device at once.
fn is_another_computer(ip: IpAddr) -> bool {
    let is_for_everyone = match ip {
        IpAddr::V4(ip) => ip.is_broadcast(),
        IpAddr::V6(_) => false,
    };
    !(ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || is_for_everyone)
}

fn reasons(losses: &Losses, unlinked: usize, missing_roots: usize, no_roots: bool) -> Vec<String> {
    let mut reasons = Vec::new();
    let mut add = |is_true: bool, reason: String| {
        if is_true {
            reasons.push(reason);
        }
    };
    add(
        losses.ended_early,
        "The recording ended before you stopped it.".into(),
    );
    add(no_roots, "Mukhbir never saw the terminal start.".into());
    let missing = if missing_roots == 1 {
        "one".to_string()
    } else {
        missing_roots.to_string()
    };
    add(
        missing_roots > 0,
        format!("Mukhbir never saw {missing} of the programs it was recording start."),
    );
    let lost = losses.events + losses.dropped;
    add(lost > 0, format!("{} got lost.", count(lost, "event")));
    let buffers = losses.buffers;
    add(
        buffers > 0,
        format!("{} of events got lost.", count(buffers, "block")),
    );
    let unreadable = losses.unreadable;
    add(
        unreadable > 0,
        format!("{} couldn't be read.", count(unreadable, "event")),
    );
    let unlinked = unlinked as u64;
    add(
        unlinked > 0,
        format!(
            "{} couldn't be linked to a program.",
            count(unlinked, "connection")
        ),
    );
    reasons
}

fn count(number: u64, what: &str) -> String {
    format!("{number} {what}{}", if number == 1 { "" } else { "s" })
}

impl Linked {
    pub fn started(&self) -> i64 {
        self.started
    }

    /// Every domain, address and network owner in it, to ask the history about.
    #[cfg(test)]
    pub(crate) fn set_network(&mut self, asn: u32) {
        for contact in &mut self.contacts {
            contact.location.asn = Some(asn);
        }
    }

    pub fn places(&self) -> impl Iterator<Item = (Option<&str>, IpAddr, Option<u32>)> {
        self.contacts.iter().map(|contact| {
            let domain = contact.domain.as_ref().filter(|domain| domain.is_sure);
            let name = domain.map(|domain| domain.name.as_str());
            (name, contact.to.ip(), contact.location.asn)
        })
    }

    pub fn report(&self, known: &Known) -> Report {
        let recorded: Vec<usize> = self.in_tree_order();
        let place: HashMap<usize, usize> = recorded
            .iter()
            .enumerate()
            .map(|(place, index)| (*index, place))
            .collect();
        let mut servers = self.servers(&place, known);
        servers.sort_by_key(|server| (!server.is_new, server.home_network, server.name.clone()));

        let mut processes: Vec<TreeProcess> = Vec::new();
        for (own_place, index) in recorded.iter().enumerate() {
            let process = &self.processes[*index];
            let row = described(Some(&process.info), &Location::default(), None);
            let parent = process.under.map(|parent| place[&parent]);
            processes.push(TreeProcess {
                parent,
                depth: parent.map_or(0, |parent| processes[parent].depth + 1),
                title: row.title,
                path: row.app_path,
                script_path: row.script_path,
                started: to_unix_ms(process.id.1),
                ended: process.ended.map(to_unix_ms),
                parent_differs: process.parent_differs,
                servers: (0..servers.len())
                    .filter(|server| servers[*server].processes.contains(&own_place))
                    .collect(),
                only_looked_up: self.only_looked_up(*index),
            });
        }
        let mut report = Report {
            started: self.started,
            stopped: self.stopped,
            incomplete: self.incomplete.clone(),
            summary: Vec::new(),
            servers,
            processes,
            unrelated: self.unrelated(),
        };
        report.summary = summary(&report);
        report
    }

    /// Each process, directly followed by everything it started.
    fn in_tree_order(&self) -> Vec<usize> {
        let mut children: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
        for (index, process) in self.processes.iter().enumerate() {
            if process.is_recorded && !process.is_hidden {
                children.entry(process.under).or_default().push(index);
            }
        }
        let mut order = Vec::new();
        let mut next = children.remove(&None).unwrap_or_default();
        next.reverse();
        while let Some(index) = next.pop() {
            order.push(index);
            let below = children.remove(&Some(index)).unwrap_or_default();
            next.extend(below.into_iter().rev());
        }
        order
    }

    fn servers(&self, place: &HashMap<usize, usize>, known: &Known) -> Vec<Server> {
        // Only a name we're sure of can stand for a server. Otherwise its address does.
        let mut groups: Vec<(String, Vec<&Contact>)> = Vec::new();
        let ours = |contact: &&Contact| contact.process.is_some_and(|p| place.contains_key(&p));
        for contact in self.contacts.iter().filter(ours) {
            let key = match &contact.domain {
                Some(domain) if domain.is_sure => domain.name.clone(),
                _ => contact.to.ip().to_string(),
            };
            match groups.iter_mut().find(|(name, _)| *name == key) {
                Some((_, contacts)) => contacts.push(contact),
                None => groups.push((key, vec![contact])),
            }
        }
        let to_server = |(name, contacts): (String, Vec<&Contact>)| {
            let domain = contacts.iter().find_map(|contact| contact.domain.as_ref());
            let sure = domain.filter(|domain| domain.is_sure);
            let home_network = contacts.iter().all(|c| is_home_network(c.to.ip()));
            let is_known = match sure {
                Some(domain) => known.domains.contains(&domain.name),
                None => contacts.iter().all(|c| known.ips.contains(&c.to.ip())),
            };
            let is_new = !is_known && !home_network;
            Server {
                name: safe_label(&name),
                domain: domain.map(|domain| safe_label(&domain.name)),
                domain_source: domain.map(|d| if d.is_sure { "dns" } else { "likely" }.into()),
                ips: sorted(contacts.iter().map(|c| c.to.ip())),
                ports: unique(contacts.iter().map(|c| c.to.port())),
                owners: sorted(contacts.iter().filter_map(|c| label(&c.location.owner))),
                countries: sorted(contacts.iter().filter_map(|c| label(&c.location.country))),
                home_network,
                is_new,
                note: note(sure, &contacts, is_new, known),
                processes: unique(contacts.iter().filter_map(|c| Some(place[&c.process?]))),
            }
        };
        groups.into_iter().map(to_server).collect()
    }

    fn only_looked_up(&self, index: usize) -> Vec<String> {
        let contacted = |lookup: &&Lookup| {
            self.contacts.iter().any(|contact| {
                contact.process == Some(index) && lookup.answers.contains(&contact.to.ip())
            })
        };
        // Windows reports IPv4 and IPv6 answers for one name separately, so the name counts.
        let lookups = &self.processes[index].lookups;
        let used: HashSet<_> = lookups.iter().filter(contacted).map(|l| &l.name).collect();
        let unused = lookups.iter().filter(|l| !used.contains(&l.name));
        sorted(unused.map(|l| safe_label(&l.name)))
    }

    fn unrelated(&self) -> Vec<Unrelated> {
        let mut found: Vec<Unrelated> = Vec::new();
        for contact in &self.contacts {
            let process = contact.process.map(|index| &self.processes[index]);
            if process.is_some_and(|process| process.is_recorded) {
                continue;
            }
            let row = match process {
                Some(process) => described(Some(&process.info), &Location::default(), None),
                None => described(None, &Location::default(), None),
            };
            let ip = contact.to.ip().to_string();
            let server = contact.domain.as_ref().map_or(ip, |d| safe_label(&d.name));
            let same = |app: &&mut Unrelated| app.title == row.title && app.path == row.app_path;
            match found.iter_mut().find(same) {
                Some(app) if app.servers.contains(&server) => {}
                Some(app) => app.servers.push(server),
                None => found.push(Unrelated {
                    title: row.title,
                    path: row.app_path,
                    servers: vec![server],
                }),
            }
        }
        found.sort_by_cached_key(|app| app.title.to_lowercase());
        found
    }
}

/// What to say beside a server. A familiar owner never makes a server less new, because anyone
/// can rent space from Amazon or Cloudflare.
fn note(
    domain: Option<&Domain>,
    contacts: &[&Contact],
    is_new: bool,
    known: &Known,
) -> Option<String> {
    let owned = contacts
        .iter()
        .filter_map(|c| Some((c.location.asn?, &c.location.owner)));
    let name = |owner: &Option<String>| label(owner).unwrap_or("an unnamed owner".into());
    if is_new {
        let (_, owner) = owned
            .clone()
            .find(|(asn, _)| known.networks.contains(asn))?;
        let what = if domain.is_some() { "site" } else { "address" };
        return Some(format!(
            "New {what} on a network you've used before ({}).",
            name(owner)
        ));
    }
    // A program can claim any name, so a known name in an unusual place is worth a look.
    let domain = &domain?.name;
    let on_this = |asn: u32| known.domain_networks.contains(&(domain.clone(), asn));
    let (_, owner) = owned.clone().find(|(asn, _)| !on_this(*asn))?;
    Some(format!(
        "You've seen this name before, but not on this network ({}).",
        name(owner)
    ))
}

fn summary(report: &Report) -> Vec<String> {
    let outside = report.servers.iter().filter(|server| !server.home_network);
    let new = outside.clone().filter(|server| server.is_new).count() as u64;
    let is_complete = report.incomplete.is_empty();
    let mut lines = vec![format!(
        "{} ran, and contacted {}.",
        count(report.processes.len() as u64, "program"),
        count(outside.count() as u64, "server")
    )];
    if new > 0 {
        let is = if new == 1 { "is" } else { "are" };
        lines.push(format!(
            "{} {is} new: Mukhbir had never seen {} before.",
            count(new, "server"),
            if new == 1 { "it" } else { "them" }
        ));
    } else if is_complete {
        lines.push("Nothing new: Mukhbir had seen every server before.".into());
    } else {
        lines.push("Something may be missing, so this can't say that nothing was new.".into());
    }
    lines
}

fn label(text: &Option<String>) -> Option<String> {
    text.as_deref().map(safe_label)
}

fn unique<T: Ord>(items: impl Iterator<Item = T>) -> Vec<T> {
    items.collect::<BTreeSet<T>>().into_iter().collect()
}

fn sorted(items: impl Iterator<Item = impl ToString>) -> Vec<String> {
    unique(items.map(|item| item.to_string()))
}

/// Windows counts 100 nanoseconds from 1601. We count milliseconds from 1970.
fn to_unix_ms(time: i64) -> i64 {
    time / 10_000 - 11_644_473_600_000
}

#[cfg(test)]
mod tests;
