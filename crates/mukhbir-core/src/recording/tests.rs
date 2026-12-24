use super::*;

const TERMINAL: ProcessId = (10, 100);
const REGISTRY: &str = "192.0.2.1:443";
const OTHER: &str = "198.51.100.7:443";

fn running(pid: u32, created: i64, parent: u32, program: &str) -> Running {
    Running {
        pid,
        created,
        parent,
        program: format!(r"C:\Demo\{program}"),
    }
}

fn event(time: i64, kind: EventKind) -> Event {
    Event { time, kind }
}

fn started(pid: u32, created: i64, parent: u32, program: &str) -> Event {
    made_by(parent, pid, created, parent, program)
}

fn made_by(creator: u32, pid: u32, created: i64, parent: u32, program: &str) -> Event {
    let process = running(pid, created, parent, program);
    event(created + 1, EventKind::Started { process, creator })
}

fn stopped(time: i64, pid: u32) -> Event {
    event(time, EventKind::Stopped { pid })
}

fn connected(time: i64, pid: u32, to: &str) -> Event {
    let to = to.parse().unwrap();
    event(time, EventKind::Connected { pid, to })
}

fn resolved(time: i64, pid: u32, name: &str, answer: &str) -> Event {
    let answers = vec![answer.parse().unwrap()];
    let name = name.to_string();
    event(time, EventKind::Resolved { pid, name, answers })
}

/// A terminal that starts npm, plus `more`.
fn recording(more: Vec<Event>) -> Recording {
    let mut events = vec![
        started(10, 100, 5, "powershell.exe"),
        started(20, 200, 10, "npm.exe"),
    ];
    events.extend(more);
    Recording {
        events,
        snapshot: vec![
            running(5, 1, 0, "mukhbir.exe"),
            running(6, 2, 0, "browser.exe"),
        ],
        roots: vec![TERMINAL],
        details: [(TERMINAL, ProcessInfo::default())].into(),
        ..Default::default()
    }
}

/// The addresses of `REGISTRY` and `OTHER` belong to networks 1 and 2.
fn link(recording: Recording) -> Linked {
    let mut linked = recording.link(&Locations::default());
    for contact in &mut linked.contacts {
        let ip = contact.to.ip().to_string();
        contact.location.asn = match ip.as_str() {
            _ if ip.starts_with("192.0.2.") => Some(1),
            _ if ip.starts_with("198.51.100.") => Some(2),
            _ => None,
        };
        contact.location.owner = contact.location.asn.map(|asn| format!("Network {asn}"));
    }
    linked
}

fn report(recording: Recording) -> Report {
    link(recording).report(&Known::default())
}

fn titles(report: &Report) -> Vec<(usize, &str)> {
    let processes = report.processes.iter();
    processes
        .map(|process| (process.depth, process.title.as_str()))
        .collect()
}

/// A known site on network 1.
fn known_registry() -> Known {
    Known {
        domains: ["registry.example.com".to_string()].into(),
        ips: ["192.0.2.1".parse().unwrap()].into(),
        networks: [1].into(),
        domain_networks: [("registry.example.com".to_string(), 1)].into(),
    }
}

#[test]
fn a_short_child_gets_credit_for_its_connection() {
    let report = report(recording(vec![
        started(30, 300, 20, "script.exe"),
        started(40, 400, 30, "child.exe"),
        resolved(410, 40, "Example.com.", "192.0.2.1"),
        stopped(420, 40),
        connected(421, 40, REGISTRY), // The last events can come after its end.
    ]));
    let chain = [
        (0, "powershell.exe"),
        (1, "npm.exe"),
        (2, "script.exe"),
        (3, "child.exe"),
    ];
    assert_eq!(titles(&report), chain);
    let [server] = report.servers.as_slice() else {
        panic!("one server");
    };
    assert_eq!(server.name, "example.com");
    assert_eq!(server.domain_source.as_deref(), Some("dns"));
    assert!(server.is_new);
    assert_eq!(server.processes, [3]);
    assert_eq!(report.processes[3].servers, [0]);
    assert!(report.processes[3].ended.is_some());
    assert!(report.processes[3].only_looked_up.is_empty());
}

#[test]
fn a_process_in_the_snapshot_and_the_events_counts_once() {
    let mut recording = recording(vec![started(30, 300, 20, "script.exe")]);
    recording.snapshot.push(running(30, 300, 20, "script.exe"));
    recording
        .snapshot
        .push(running(10, 100, 5, "powershell.exe"));
    let report = report(recording);
    let once = [(0, "powershell.exe"), (1, "npm.exe"), (2, "script.exe")];
    assert_eq!(titles(&report), once);
}

#[test]
fn one_lost_event_makes_the_report_incomplete() {
    let known = known_registry();
    let events = vec![
        resolved(210, 20, "registry.example.com", "192.0.2.1"),
        connected(220, 20, REGISTRY),
    ];
    let says_nothing_new = |report: &Report| {
        report
            .summary
            .iter()
            .any(|line| line.starts_with("Nothing new"))
    };
    let complete = link(recording(events.clone())).report(&known);
    assert!(complete.incomplete.is_empty() && says_nothing_new(&complete));

    let one = |losses: Losses| Recording {
        losses,
        ..recording(events.clone())
    };
    for (losses, reason) in [
        (
            Losses {
                events: 1,
                ..Default::default()
            },
            "1 event got lost.",
        ),
        (
            Losses {
                buffers: 2,
                ..Default::default()
            },
            "2 blocks of events got lost.",
        ),
        (
            Losses {
                dropped: 3,
                ..Default::default()
            },
            "3 events got lost.",
        ),
        (
            Losses {
                unreadable: 1,
                ..Default::default()
            },
            "1 event couldn't be read.",
        ),
        (
            Losses {
                ended_early: true,
                ..Default::default()
            },
            "The recording ended before you stopped it.",
        ),
    ] {
        let report = link(one(losses)).report(&known);
        assert_eq!(report.incomplete, [reason]);
        assert!(!says_nothing_new(&report), "{reason}");
    }
}

#[test]
fn a_connection_without_a_process_makes_it_incomplete() {
    let report = report(recording(vec![connected(300, 99, REGISTRY)]));
    assert_eq!(
        report.incomplete,
        ["1 connection couldn't be linked to a program."]
    );
    assert_eq!(report.unrelated[0].title, "Process has ended");
}

#[test]
fn a_missing_root_makes_it_incomplete() {
    let mut recording = recording(vec![]);
    recording.roots = vec![(10, 999)];
    let report = report(recording);
    assert_eq!(
        report.incomplete,
        ["Mukhbir never saw one of the programs it was recording start."]
    );
}

#[test]
fn every_missing_root_is_counted() {
    let mut recording = recording(vec![]);
    recording.roots = vec![TERMINAL, (6, 2), (77, 777), (88, 888)];
    let report = report(recording);
    assert_eq!(
        report.incomplete,
        ["Mukhbir never saw 2 of the programs it was recording start."]
    );
}

#[test]
fn a_child_starting_with_the_same_time_as_its_parent_stays_in_the_tree() {
    let report = report(recording(vec![
        started(30, 300, 60, "child.exe"),
        started(60, 300, 20, "parent.exe"),
        connected(310, 30, REGISTRY),
    ]));
    assert_eq!(
        titles(&report),
        [
            (0, "powershell.exe"),
            (1, "npm.exe"),
            (2, "parent.exe"),
            (3, "child.exe"),
        ]
    );
    assert_eq!(report.servers[0].processes, [3]);
}

#[test]
fn choices_that_name_each_other_do_not_form_a_loop() {
    let report = report(recording(vec![
        made_by(60, 30, 300, 20, "first.exe"),
        made_by(30, 60, 300, 20, "second.exe"),
    ]));
    assert_eq!(
        titles(&report),
        [
            (0, "powershell.exe"),
            (1, "npm.exe"),
            (2, "second.exe"),
            (3, "first.exe"),
        ]
    );
}

#[test]
fn a_new_server_on_a_known_network_is_still_new() {
    for events in [
        vec![connected(210, 20, "192.0.2.99:443")],
        vec![
            resolved(205, 20, "other.example.org", "192.0.2.99"),
            connected(210, 20, "192.0.2.99:443"),
        ],
    ] {
        let report = link(recording(events)).report(&known_registry());
        let server = &report.servers[0];
        assert!(server.is_new);
        assert!(
            server
                .note
                .as_ref()
                .unwrap()
                .contains("network you've used before (Network 1)")
        );
        assert_eq!(
            report.summary[1],
            "1 server is new: Mukhbir had never seen it before."
        );
    }
}

#[test]
fn a_known_site_at_a_new_address_is_not_new() {
    let events = vec![
        resolved(205, 20, "registry.example.com", "192.0.2.50"),
        connected(210, 20, "192.0.2.50:443"),
    ];
    let report = link(recording(events)).report(&known_registry());
    assert!(!report.servers[0].is_new);
    assert_eq!(report.servers[0].note, None);
}

#[test]
fn a_known_name_on_another_network_is_pointed_out() {
    let events = vec![
        resolved(205, 20, "registry.example.com", "198.51.100.7"),
        connected(210, 20, OTHER),
    ];
    let report = link(recording(events)).report(&known_registry());
    let note = report.servers[0].note.as_ref().unwrap();
    assert!(note.contains("not on this network (Network 2)"), "{note}");
}

#[test]
fn a_name_looked_up_by_another_process_is_only_likely() {
    let events = vec![
        resolved(205, 6, "registry.example.com", "198.51.100.7"),
        connected(210, 20, OTHER),
    ];
    let report = link(recording(events)).report(&known_registry());
    let server = &report.servers[0];
    // So it can't make an unknown address look familiar.
    assert!(server.is_new);
    assert_eq!(server.name, "198.51.100.7");
    assert_eq!(server.domain.as_deref(), Some("registry.example.com"));
    assert_eq!(server.domain_source.as_deref(), Some("likely"));
}

#[test]
fn two_names_for_one_address_are_only_likely() {
    let report = report(recording(vec![
        resolved(205, 20, "one.example.com", "192.0.2.1"),
        resolved(206, 20, "two.example.com", "192.0.2.1"),
        connected(210, 20, REGISTRY),
    ]));
    assert_eq!(report.servers[0].domain.as_deref(), Some("two.example.com"));
    assert_eq!(report.servers[0].domain_source.as_deref(), Some("likely"));
}

#[test]
fn a_lookup_after_the_connection_does_not_name_it() {
    let report = report(recording(vec![
        connected(210, 20, REGISTRY),
        resolved(220, 20, "late.example.com", "192.0.2.1"),
    ]));
    assert_eq!(report.servers[0].domain, None);
}

#[test]
fn a_reused_process_id_does_not_join_the_tree() {
    let report = report(recording(vec![
        stopped(250, 20),
        started(20, 300, 6, "other.exe"),
        connected(310, 20, REGISTRY),
        started(50, 320, 20, "others-child.exe"),
        connected(330, 50, OTHER),
    ]));
    assert_eq!(titles(&report), [(0, "powershell.exe"), (1, "npm.exe")]);
    assert!(report.servers.is_empty());
    let unrelated: Vec<_> = report
        .unrelated
        .iter()
        .map(|app| app.title.as_str())
        .collect();
    assert_eq!(unrelated, ["other.exe", "others-child.exe"]);
}

#[test]
fn naming_another_parent_does_not_hide_a_process() {
    let report = report(recording(vec![
        made_by(20, 30, 300, 6, "sneaky.exe"),
        connected(310, 30, REGISTRY),
    ]));
    let sneaky = &report.processes[2];
    assert_eq!((sneaky.depth, sneaky.title.as_str()), (2, "sneaky.exe"));
    assert!(sneaky.parent_differs && !report.processes[1].parent_differs);
}

#[test]
fn other_apps_are_probably_unrelated() {
    let report = report(recording(vec![
        resolved(205, 6, "news.example.com", "192.0.2.1"),
        connected(210, 6, REGISTRY),
        connected(211, 6, REGISTRY),
    ]));
    assert!(report.servers.is_empty());
    assert_eq!(report.unrelated.len(), 1);
    assert_eq!(report.unrelated[0].servers, ["news.example.com"]);
}

#[test]
fn a_running_app_can_be_recorded_too() {
    let mut recording = recording(vec![
        started(60, 300, 6, "extension.exe"),
        connected(310, 60, REGISTRY),
    ]);
    recording.roots.push((6, 2));
    let report = report(recording);
    assert_eq!(
        titles(&report)[..2],
        [(0, "browser.exe"), (1, "extension.exe")]
    );
    assert_eq!(report.servers[0].processes, [1]);
    assert!(report.incomplete.is_empty());
}

#[test]
fn mukhbirs_own_test_is_left_out() {
    let mut recording = recording(vec![
        started(70, 90, 5, "mukhbir.exe"),
        connected(95, 70, REGISTRY),
    ]);
    recording.hidden = vec![(70, 90)];
    let report = report(recording);
    assert_eq!(report.processes.len(), 2);
    assert!(report.unrelated.is_empty() && report.incomplete.is_empty());
}

#[test]
fn this_computer_and_the_home_network_are_not_new_servers() {
    // Built from numbers, because the privacy check rejects real-looking addresses.
    let everyone = format!("{}:5353", IpAddr::from([224, 0, 0, 251]));
    let router = format!("{}:53", IpAddr::from([192, 168, 0, 1]));
    let report = report(recording(vec![
        connected(210, 20, "127.0.0.1:3000"),
        connected(211, 20, "[::1]:3000"),
        connected(212, 20, "[::ffff:127.0.0.1]:3000"),
        connected(213, 20, &everyone),
        connected(214, 20, &router),
    ]));
    let [router] = report.servers.as_slice() else {
        panic!("only the router: {:?}", report.servers);
    };
    assert!(router.home_network && !router.is_new);
    assert!(report.summary[0].ends_with("contacted 0 servers."));
}

#[test]
fn events_can_arrive_in_any_order() {
    let mut events = recording(vec![
        started(30, 300, 20, "script.exe"),
        resolved(305, 30, "example.com", "192.0.2.1"),
        connected(310, 30, REGISTRY),
    ]);
    let expected = report(events.clone());
    events.events.reverse();
    assert_eq!(report(events), expected);
    assert_eq!(expected.servers[0].name, "example.com");
}

#[test]
fn a_script_that_could_not_be_read_says_so() {
    let mut recording = recording(vec![
        started(30, 300, 20, "node.exe"),
        started(31, 301, 20, "node.exe"),
    ]);
    let script = Script::Identified {
        path: r"C:\Demo\install.js".into(),
        package: Some("demo-package".into()),
    };
    let info = ProcessInfo {
        name: "claims-to-be-another.exe".into(),
        script,
        ..Default::default()
    };
    recording.details.insert((30, 300), info);
    let report = report(recording);
    assert_eq!(report.processes[2].title, "node: demo-package");
    assert_eq!(report.processes[3].title, "node: script not identified");
}

#[test]
fn names_without_a_connection_are_kept() {
    let report = report(recording(vec![resolved(
        210,
        20,
        "quiet.example.com",
        "192.0.2.1",
    )]));
    assert_eq!(report.processes[1].only_looked_up, ["quiet.example.com"]);
}

#[test]
fn hidden_characters_in_names_are_shown() {
    let report = report(recording(vec![
        started(30, 300, 20, "a\u{202E}exe.demo"),
        resolved(305, 30, "a\u{202E}b.example.com", "192.0.2.1"),
        connected(310, 30, REGISTRY),
    ]));
    assert!(report.processes[2].title.contains("[U+202E]"));
    assert!(report.servers[0].name.contains("[U+202E]"));
}

#[test]
fn naming_mukhbirs_own_test_as_the_parent_does_not_hide_a_process() {
    let mut recording = recording(vec![
        started(70, 90, 5, "mukhbir.exe"),
        made_by(20, 30, 300, 70, "sneaky.exe"),
        connected(310, 30, OTHER),
    ]);
    recording.hidden = vec![(70, 90)];
    let report = report(recording);
    assert_eq!(titles(&report)[2], (2, "sneaky.exe"));
    assert!(report.processes[2].parent_differs);
    assert_eq!(report.servers.len(), 1);
}

#[test]
fn a_false_parent_is_pointed_out_even_if_the_real_one_is_unknown() {
    let sneaky = made_by(99, 30, 300, 20, "sneaky.exe");
    assert!(report(recording(vec![sneaky])).processes[2].parent_differs);
}

#[test]
fn a_name_with_an_unused_second_answer_was_still_contacted() {
    let report = report(recording(vec![
        resolved(210, 20, "example.com", "192.0.2.1"),
        resolved(211, 20, "example.com", "2001:db8::1"),
        connected(220, 20, REGISTRY),
    ]));
    assert_eq!(report.servers[0].name, "example.com");
    assert!(report.processes[1].only_looked_up.is_empty());
}

#[test]
fn its_own_later_lookup_makes_a_likely_name_sure() {
    let report = report(recording(vec![
        resolved(205, 6, "example.com", "192.0.2.1"),
        connected(210, 20, REGISTRY),
        resolved(220, 20, "example.com", "192.0.2.1"),
        connected(230, 20, REGISTRY),
    ]));
    assert_eq!(report.servers.len(), 1);
    assert_eq!(report.servers[0].domain_source.as_deref(), Some("dns"));
}
