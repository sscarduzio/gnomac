# Security

## Reporting
Please report vulnerabilities privately through GitHub: **Security → Report a vulnerability** on this repository.
Do not open a public issue for them. You should get a first answer within a week.

## Trust model (by design)
Gnomac treats your Mac account as the security boundary. Inside its Linux machine:
- polkit grants every action to the machine's user (it already has passwordless sudo),
- the GNOME login keyring is not encrypted,
- there is no lock screen or user switching.

Anything that can run code as your Mac user can already control the machine (its disk and its SSH key are files of that user), so these
settings remove prompts without opening a new path in. Do not expose the machine's services to other networks.

Releases before Developer ID signing are ad-hoc signed; check the `.sha256` next to each DMG on the release page.
