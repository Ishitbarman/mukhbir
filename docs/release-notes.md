Mukhbir shows which apps on your Windows computer are online and where they connect. It tells you when something new goes online, can block an app, and can record what an install does.

**To install:** download the file that ends in `-setup.exe` and open it. You need 64-bit Windows 10 or 11. If you already have Mukhbir, this updates it and keeps your blocks and history.

**Windows will warn you**, because this file has no paid code signature. Check first that it's the real one, in PowerShell. Use the exact name of the file you downloaded:

```
Get-FileHash .\Mukhbir_VERSION_x64-setup.exe
```

The result must be the same as in `SHA256SUMS.txt`, apart from capital letters. If you have the [GitHub CLI](https://cli.github.com), this also proves that GitHub built the file from this repo:

```
gh attestation verify .\Mukhbir_VERSION_x64-setup.exe --repo Ishitbarman/mukhbir
```

Then choose **More info** and **Run anyway**.

- [What it can't see](https://github.com/Ishitbarman/mukhbir#what-it-cant-see)
- [Privacy](https://github.com/Ishitbarman/mukhbir/blob/main/PRIVACY.md)
- [How to remove it](https://github.com/Ishitbarman/mukhbir#remove-it)
