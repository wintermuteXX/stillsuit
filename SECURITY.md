# Security

## Reporting a problem

Please report security problems **privately** through GitHub:
[Security → Report a vulnerability](https://github.com/wintermuteXX/stillsuit/security/advisories/new), not as a
public issue. Say what is affected, how to reproduce it, and what an attacker could do with it. You will get an
answer as soon as possible; STILLSUIT is a spare-time project, so please allow a few days. In the app, **report it
privately** (Help, Settings → Diagnostics or Settings → About) opens the same form.

Only the newest release gets fixes.

## How STILLSUIT protects you

STILLSUIT runs on your computer with your Screeps logins. What it does to keep them and your computer safe:

- **Logins** (MMO tokens, private-server passwords) and the Steam key live in the system keychain (Secret Service on
  Linux, Keychain on macOS, Credential Manager on Windows), never in files, logs, URLs or diagnostics. They go only to
  the server of the profile they belong to.
- **Bot output is untrusted.** Console lines are shown as HTML the way the Screeps client does, through DOMPurify with
  a short list of formatting tags. Scripts, event handlers, outside images and dangerous styles are removed; links
  only open rooms, https pages in your browser, or run or fill in a console command when they use one of the
  official client's own idioms, and those say what they do on hover.
- **The app's window** may only load its own code (`script-src 'self'`); every request to a game server goes
  through the Rust side, never from the page. Pages in own tabs are sandboxed frames that cannot move the app away;
  separate web windows have no access to the app's commands. Only https pages and links are opened.
- **Requests to the official server** go through one shared brake that keeps under its limits and stops asking an
  endpoint the server says is used up.
- **Bots fetched for benchmarks** are checked against their recorded checksums or commits, unpacked without links
  or paths outside their folder, never run their install scripts, and are built (if at all) in a throwaway Docker
  container. Their code runs only inside the local Screeps server.
- **Updates** are signed; the app installs only updates signed with the project's key.
- **Speech**: spoken text is passed so it can never be read as a command-line option.

## What STILLSUIT does on purpose

- A profile's *build command* (Settings → Profiles) runs in your shell before code is deployed: it is your command
  for your code, like a script in your project.
- Scenarios and the local server run Docker; the local server runs your bot code.
- The console runs what you type on your account, as the game's console does.
