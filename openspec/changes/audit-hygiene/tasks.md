## 1. Spec

- [x] 1.1 Add server-deployment: Deploy leaves no staged secrets; Private configs
      stay private

## 2. Deploy and CI

- [x] 2.1 `deploy.sh` and `provision.sh`: the exit trap removes the staging folder
- [x] 2.2 `deploy.sh`: `refereed.toml` installed `0640 root:refereed`
- [x] 2.3 `ci.yml`: pin every action to a full commit SHA

## 3. Text

- [x] 3.1 Placeholders for real usernames and device details in specs and changes
- [x] 3.2 Remove owner-private procedure detail from archived changes

## 4. Tests

- [x] 4.1 Fix the spec tag in `notifier/tests/notifier/roles.rs`
- [ ] 4.2 Move logic checks from slow tests to fast tests
- [ ] 4.3 Replace fixed sleeps with waits on a condition
- [ ] 4.4 Drop duplicate slow flows
