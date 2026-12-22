//! Looks up the approximate country and the network owner of an address, in files stored on
//! this computer. No address is ever sent anywhere.

use std::net::IpAddr;
use std::path::Path;

use maxminddb::Reader;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Location {
    pub country_code: Option<String>,
    pub country: Option<String>,
    /// The company that runs the network. Often a host such as Cloudflare, not the website.
    pub owner: Option<String>,
    /// The number that identifies the network on the internet.
    pub asn: Option<u32>,
}

/// The two DB-IP files. Either can be missing, and then its details are left out.
#[derive(Default)]
pub struct Locations {
    countries: Option<Reader<Vec<u8>>>,
    owners: Option<Reader<Vec<u8>>>,
}

#[derive(Deserialize)]
struct CountryRecord {
    country: Option<Country>,
}

#[derive(Deserialize)]
struct Country {
    iso_code: Option<String>,
    names: Option<Names>,
}

#[derive(Deserialize)]
struct Names {
    en: Option<String>,
}

#[derive(Deserialize)]
struct OwnerRecord {
    autonomous_system_number: Option<u32>,
    autonomous_system_organization: Option<String>,
}

impl Locations {
    pub fn open(folder: &Path) -> Self {
        // A damaged file is treated like a missing one. The list still works without it.
        let open = |name| Reader::open_readfile(folder.join(name)).ok();
        Self {
            countries: open("dbip-country.mmdb"),
            owners: open("dbip-asn.mmdb"),
        }
    }

    pub fn is_complete(&self) -> bool {
        self.countries.is_some() && self.owners.is_some()
    }

    pub fn find(&self, ip: IpAddr) -> Location {
        let ip = ip.to_canonical();
        let country = find::<CountryRecord>(&self.countries, ip).and_then(|found| found.country);
        let owner = find::<OwnerRecord>(&self.owners, ip);
        let mut location = Location::default();
        // ZZ, "Undefined", is how the file says that it doesn't know.
        if let Some(country) = country.filter(|found| found.iso_code.as_deref() != Some("ZZ")) {
            location.country_code = country.iso_code;
            location.country = country.names.and_then(|names| names.en);
        }
        if let Some(owner) = owner {
            location.asn = owner.autonomous_system_number;
            location.owner = owner.autonomous_system_organization;
        }
        location
    }
}

fn find<'a, T: Deserialize<'a>>(file: &'a Option<Reader<Vec<u8>>>, ip: IpAddr) -> Option<T> {
    file.as_ref()?.lookup(ip).ok()?.decode().ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a tiny made-up location file. It has one record, for every address that starts
    /// with `first_byte`. <https://maxmind.github.io/MaxMind-DB/>
    fn fake_file(first_byte: u8, record: &[u8]) -> Vec<u8> {
        const NODES: u32 = 8;
        let mut file = Vec::new();
        for depth in 0..NODES {
            let is_last = depth == NODES - 1;
            let next = if is_last { NODES + 16 } else { depth + 1 };
            let bit = first_byte >> (7 - depth) & 1;
            // Each node says where to go for a 0 and for a 1. `NODES` means "not found".
            for side in 0..2 {
                let target = if side == bit { next } else { NODES };
                file.extend_from_slice(&target.to_be_bytes()[1..]);
            }
        }
        file.extend_from_slice(&[0; 16]);
        file.extend_from_slice(record);
        file.extend_from_slice(b"\xab\xcd\xefMaxMind.com");
        file.extend(map(&[
            ("binary_format_major_version", number(2)),
            ("binary_format_minor_version", number(0)),
            ("build_epoch", vec![0x01, 0x02, 1]), // A 64-bit number.
            ("database_type", text("Fake")),
            ("description", map(&[])),
            ("ip_version", number(4)),
            ("languages", vec![0x00, 0x04]),         // An empty list.
            ("node_count", vec![0xC1, NODES as u8]), // A 32-bit number.
            ("record_size", number(24)),
        ]));
        file
    }

    fn number(value: u8) -> Vec<u8> {
        vec![0xA1, value]
    }

    fn text(value: &str) -> Vec<u8> {
        let mut bytes = if value.len() < 29 {
            vec![0x40 | value.len() as u8]
        } else {
            vec![0x40 | 29, (value.len() - 29) as u8]
        };
        bytes.extend_from_slice(value.as_bytes());
        bytes
    }

    fn map(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = vec![0xE0 | entries.len() as u8];
        for (key, value) in entries {
            bytes.extend(text(key));
            bytes.extend(value);
        }
        bytes
    }

    fn fake_folder() -> tempfile::TempDir {
        fake_folder_with("XE", "Exampleland")
    }

    fn fake_folder_with(code: &str, name: &str) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        let names = map(&[("de", text("Beispielland")), ("en", text(name))]);
        let country = map(&[(
            "country",
            map(&[("iso_code", text(code)), ("names", names)]),
        )]);
        let owner = map(&[
            ("autonomous_system_number", vec![0xC2, 0xFD, 0xE8]),
            ("autonomous_system_organization", text("Example Networks")),
        ]);
        std::fs::write(
            folder.path().join("dbip-country.mmdb"),
            fake_file(203, &country),
        )
        .unwrap();
        std::fs::write(folder.path().join("dbip-asn.mmdb"), fake_file(203, &owner)).unwrap();
        folder
    }

    #[test]
    fn finds_country_and_owner() {
        let folder = fake_folder();
        let locations = Locations::open(folder.path());
        assert!(locations.is_complete());
        let expected = Location {
            country_code: Some("XE".into()),
            country: Some("Exampleland".into()),
            owner: Some("Example Networks".into()),
            asn: Some(65000),
        };
        for ip in ["203.0.113.5", "::ffff:203.0.113.5"] {
            assert_eq!(locations.find(ip.parse().unwrap()), expected);
        }
    }

    #[test]
    fn unknown_addresses_have_no_location() {
        let folder = fake_folder();
        let locations = Locations::open(folder.path());
        for ip in ["192.0.2.1", "2001:db8::1"] {
            assert_eq!(locations.find(ip.parse().unwrap()), Location::default());
        }
    }

    #[test]
    fn an_undefined_country_is_unknown() {
        let folder = fake_folder_with("ZZ", "Undefined");
        let found = Locations::open(folder.path()).find("203.0.113.5".parse().unwrap());
        assert_eq!((found.country_code, found.country), (None, None));
        assert_eq!(found.owner.as_deref(), Some("Example Networks"));
    }

    #[test]
    fn works_without_the_files() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("dbip-asn.mmdb"), "damaged").unwrap();
        let locations = Locations::open(folder.path());
        assert!(!locations.is_complete());
        assert_eq!(
            locations.find("203.0.113.5".parse().unwrap()),
            Location::default()
        );
    }
}
