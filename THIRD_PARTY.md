# Third-party data

| Data | Source | Licence |
|---|---|---|
| IP to Country Lite and IP to ASN Lite | [IP Geolocation by DB-IP](https://db-ip.com) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |

The files are used unchanged. They aren't stored in this repo. `scripts/fetch-data.mjs` downloads them and checks their checksums.

Software dependencies are listed in `Cargo.lock` and `package-lock.json`. GitHub Actions checks their licences on every push.
