# Contributing to STILLSUIT

Thanks for helping. Bug reports and ideas go into [issues](https://github.com/wintermuteXX/stillsuit/issues) (there
are templates); security problems go privately, see [SECURITY.md](SECURITY.md).

## Building and testing

How to build STILLSUIT, work on the UI with canned data, and run the tests is in [DEVELOPMENT.md](DEVELOPMENT.md).
Before a pull request, please run the checks CI runs ([DEVELOPMENT.md](DEVELOPMENT.md#tests)). When you add or update
a dependency that ships with the app, regenerate the licence list
([DEVELOPMENT.md](DEVELOPMENT.md#third-party-licences)).

## Some ground rules

- **No secrets, no personal data.** Tokens, passwords and the Steam key belong in the system keychain, never in
  files, logs, URLs or tests. Test data uses made-up names, not real players or rooms.
- **Be kind to the official server.** Every request to the MMO goes through the shared request brake
  (`crates/core/src/ratelimit.rs`); keep answers cached where the server limits an endpoint (market, rankings).
- **Bot code is the player's.** STILLSUIT shows, records and tests; it never plays on its own. What it does by hand
  (a trade, a room action) the player sees and confirms first.
- Plain English in the UI and docs; short sentences.
- New behaviour gets a test where it can: Rust logic in `crates/core`, UI logic in `ui/src/**/*.test.ts`.
- One topic per pull request; say in the description how you checked it. A change players notice gets a line in
  the unreleased section of [CHANGELOG.md](CHANGELOG.md).

By contributing you agree that your work is published under the project's [MIT licence](LICENSE).
