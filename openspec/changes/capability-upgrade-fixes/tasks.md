## 1. Core

- [x] 1.1 `keys::own_leaf_due` shared by the upkeep and `prepare_rotate`, so a fresh leaf without the current markers is committed; fast test (spec: message-padding/the-own-leaf-lists-the-core-s-current-capabilities)

## 2. App

- [x] 2.1 The chat list reloads on `Connection(connected)`; widget test (spec: app-ui/create-affordance)

## 3. CI flakes

- [x] 3.1 `EngineGuard` releases the OS lock before leaving the registry; restart loop test (spec: client-runtime/one-running-core-per-database)
- [x] 3.2 `a_silent_only_backlog_is_not_swept` reconnects the admin after moving the clock past the idle timeout
