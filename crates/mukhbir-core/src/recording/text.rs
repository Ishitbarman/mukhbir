//! The report as plain text, for the file you can save and share.

use super::{Report, Server, count};

impl Report {
    /// `home` is your own folder. Its name usually holds yours, so it becomes `~`.
    ///
    /// Other apps are only counted, because they are nobody else's business.
    pub fn text(&self, home: Option<&str>) -> String {
        let mut lines = vec!["Mukhbir Install Watch report".to_string()];
        lines.push(format!(
            "{} to {}",
            moment(self.started),
            moment(self.stopped)
        ));
        if !self.incomplete.is_empty() {
            lines.push(String::new());
            lines.push("INCOMPLETE: this report may be missing something.".into());
            lines.extend(self.incomplete.iter().map(|reason| format!("- {reason}")));
        }
        lines.push(String::new());
        lines.extend(self.summary.iter().cloned());

        lines.push("\nServers".into());
        if self.servers.is_empty() {
            lines.push("- none".into());
        }
        for server in &self.servers {
            lines.push(format!("- {}", describe(server)));
            lines.extend(server.note.iter().map(|note| format!("    {note}")));
            for index in &server.processes {
                lines.push(format!("    contacted by {}", self.processes[*index].title));
            }
        }

        lines.push("\nPrograms".into());
        for process in &self.processes {
            let indent = "  ".repeat(process.depth);
            let place = process.script_path.as_ref().or(process.path.as_ref());
            let place = place.map(|place| format!(" ({place})")).unwrap_or_default();
            lines.push(format!("{indent}- {}{place}", process.title));
            if process.parent_differs {
                lines.push(format!(
                    "{indent}    It named another program as the one that started it."
                ));
            }
            for name in &process.only_looked_up {
                lines.push(format!(
                    "{indent}    looked up {name}, without a connection we saw"
                ));
            }
        }
        let others = self.unrelated.len() as u64;
        if others > 0 {
            let others = count(others, "other program");
            lines.push(format!(
                "\nProbably unrelated: {others} went online too. Not listed here."
            ));
        }
        lines.push(String::new());
        lines.push(
            "\"New\" means new to Mukhbir on this computer. It can't see what was sent.".into(),
        );
        without_home(&(lines.join("\n") + "\n"), home)
    }
}

fn describe(server: &Server) -> String {
    let mut parts = vec![server.name.clone()];
    if server.is_new {
        parts.push("NEW".into());
    }
    if server.domain_source.as_deref() == Some("likely") {
        parts.extend(server.domain.iter().map(|name| format!("likely {name}")));
    }
    if server.home_network {
        parts.push("your own network".into());
    }
    parts.extend(server.owners.iter().cloned());
    parts.extend(
        server
            .countries
            .iter()
            .map(|country| format!("{country} (approximate)")),
    );
    if server.ips != [server.name.clone()] {
        parts.push(server.ips.join(" "));
    }
    let ports: Vec<_> = server.ports.iter().map(u16::to_string).collect();
    parts.push(format!("port {}", ports.join(" ")));
    parts.join(", ")
}

/// Windows ignores capitals in paths, so this does too.
fn without_home(text: &str, home: Option<&str>) -> String {
    let home = home
        .map(|home| home.trim_end_matches('\\'))
        .filter(|home| home.len() > 3);
    let Some(home) = home else {
        return text.into();
    };
    let mut result = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let after = rest.get(home.len()..).filter(|after| {
            let is_same = rest[..home.len()].to_lowercase() == home.to_lowercase();
            is_same && !after.starts_with(|c: char| c.is_alphanumeric() || "-_.".contains(c))
        });
        if let Some(after) = after {
            result.push('~');
            rest = after;
        } else {
            result.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    result
}

/// Such as `2026-01-31 09:05 UTC`.
fn moment(ms: i64) -> String {
    let minutes = ms.div_euclid(60_000);
    let (days, minute) = (minutes.div_euclid(1440), minutes.rem_euclid(1440));
    // Counts from 1 March of the year 0, so that the leap day comes last.
    // <https://howardhinnant.github.io/date_algorithms.html#civil_from_days>
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year}-{month:02}-{day:02} {:02}:{:02} UTC",
        minute / 60,
        minute % 60
    )
}

#[cfg(test)]
mod tests {
    use super::super::{TreeProcess, Unrelated};
    use super::*;

    #[test]
    fn writes_dates() {
        assert_eq!(moment(0), "1970-01-01 00:00 UTC");
        assert_eq!(moment(951_782_400_000), "2000-02-29 00:00 UTC");
        assert_eq!(moment(1_800_000_000_000), "2027-01-15 08:00 UTC");
    }

    fn report() -> Report {
        Report {
            incomplete: vec!["1 event got lost.".into()],
            servers: vec![Server {
                name: "example.com".into(),
                is_new: true,
                ..Default::default()
            }],
            processes: vec![TreeProcess {
                title: "node: demo".into(),
                script_path: Some(r"C:\homes\SAM\work\demo.js".into()),
                ..Default::default()
            }],
            unrelated: vec![Unrelated {
                title: "Private App.exe".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn leaves_out_your_name_and_your_other_apps() {
        let text = report().text(Some(r"C:\Homes\Sam"));
        assert!(text.contains(r"node: demo (~\work\demo.js)"), "{text}");
        assert!(!text.to_lowercase().contains("sam") && !text.contains("Private App"));
        assert!(text.contains("1 other program went online too"));
    }

    #[test]
    fn only_the_whole_folder_name_is_replaced() {
        assert_eq!(
            without_home(r"C:\Homes\Samuel\a", Some(r"C:\Homes\Sam")),
            r"C:\Homes\Samuel\a"
        );
        assert_eq!(
            without_home("é C:\\Homes\\Sam", Some(r"C:\Homes\Sam\")),
            "é ~"
        );
        let sibling = r"C:\Homes\Sam-backup\a";
        assert_eq!(without_home(sibling, Some(r"C:\Homes\Sam")), sibling);
        assert_eq!(without_home(r"C:\a", Some(r"C:\")), r"C:\a");
    }

    #[test]
    fn says_incomplete_before_the_servers() {
        let text = report().text(None);
        assert!(text.find("INCOMPLETE").unwrap() < text.find("example.com, NEW").unwrap());
    }
}
