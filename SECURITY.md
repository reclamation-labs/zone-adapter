# Security

## Supported scope

Version 0.2.0 is a developer preview. No stable supported version or security response SLA is established.

The bot is **staff in your zone** and reads what everybody types. So:

- Commands to the zone have a way of their own in the code. A line that repeats what a pilot typed always begins in a way that the zone does not take for a command.
- Pilots cannot make it shout: five commands in ten seconds each, two of them with a long answer, and a limit for all lines together. Lines about matches go before answers, and answers that would come too late are dropped.
- What the zone writes under `texts` goes the way of chat, so it cannot become a command either.
- Lengths, sizes and counts of what comes over the network are checked. There is no unsafe code. Maps are unpacked up to a limit.
- The password and the token come from the environment or a file, never from the settings file, and are not written to logs or errors.

What to know before you let it in:

- **Give it no more rights than it needs**, and a password that you use nowhere else. The encryption of the game's protocol is from 1997 and hides a password from a glance only. Run the bot on the computer of the zone, or near it.
- Two names of the zone are never taken for one, also with control characters or strange spaces in them, and a bar in a name, which begins a command on some servers, is shown as another sign.
- Names are identities. The bot believes the zone that a pilot is who the name says. Without passwords for names, ratings and `staff` belong to whoever comes first.
- The names under `staff` can call off matches, and name the winner in modes that staff decides. Nothing else.
- Deaths, goals and who left come from the zone. Whoever can cheat there can cheat here.
- The connection to Match Engine Server is not encrypted either. Keep both on one computer, or use a tunnel.

## Reporting a vulnerability

Do not disclose exploit details, secrets or private player data in public issues. Use the repository's private vulnerability reporting feature (Security tab, "Report a vulnerability"). If it is unavailable, write to support@subspacereclamation.com and ask for a private channel, without the details of the vulnerability.

Provide the affected version or revision, a minimal synthetic reproduction, expected and observed behavior, and potential impact. Never include real credentials or personal information. Coordinate disclosure with maintainers before releasing exploit details.
