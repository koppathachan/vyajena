## 1. Ops tooling

- [x] 1.1 Move the private deployment tooling out of the repository
- [x] 1.2 Move public build and local scripts to `tools/`; repoint CI and the Makefile
- [x] 1.3 Make the README, docs and specs generic about deployment

## 2. CI

- [x] 2.1 Pin every action in `ci.yml` to a full commit SHA
- [x] 2.2 The pin check covers every workflow

## 3. Text

- [x] 3.1 Placeholders for real usernames and device details in specs and changes
- [x] 3.2 Remove owner-private procedure detail from archived changes

## 4. Tests

- [x] 4.1 Fix the spec tag in `notifier/tests/notifier/roles.rs`
- [x] 4.2 Move logic checks from slow tests to fast tests
- [x] 4.3 Replace fixed sleeps with waits on a condition
- [x] 4.4 Drop duplicate slow flows
