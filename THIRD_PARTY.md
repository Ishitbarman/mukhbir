# Third-party data

| Data | Source | Licence |
|---|---|---|
| IP to Country Lite and IP to ASN Lite | [IP Geolocation by DB-IP](https://db-ip.com) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| Land shapes and country positions | [Natural Earth](https://www.naturalearthdata.com) | Public domain |

The DB-IP files are used unchanged. They aren't stored in this repo. `scripts/fetch-data.mjs` downloads them and checks their checksums.

`scripts/make-map.mjs` turns the Natural Earth shapes into the small file `ui/src/globe/map.json`.

Software dependencies are listed in `Cargo.lock` and `package-lock.json`. `scripts/make-licences.mjs` collects the licence texts of everything that ends up in the program, and the installer puts them beside it as `licences.txt`. GitHub Actions checks their licences on every push.
