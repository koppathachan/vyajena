## 1. Proto

- [x] 1.1 `UploadKeyPackagesRequest.replace_one_time = 3` in `keys.proto`; `buf lint`, `buf breaking`; `cargo run -p pbgen` (spec: key-directory/keypackage-upload)

## 2. Server

- [x] 2.1 A replacing upload deletes the device's one-time KeyPackages in the upload's transaction; a rejected one changes nothing (spec: key-directory/keypackage-upload)
- [x] 2.2 `take_key_package` hands out the newest matching one-time KeyPackage first (spec: key-directory/keypackage-fetch)

## 3. Core

- [x] 3.1 Rename the KeyPackage flag to `replaced_key_packages`; until it is set every upload is a full set with `replace_one_time`; end-to-end test (spec: key-directory/an-upgraded-core-replaces-its-keypackages)
- [x] 3.2 `keys::own_leaf_due` shared by the upkeep and `prepare_rotate`, so a fresh leaf without the current markers is committed; fast test (spec: message-padding/the-own-leaf-lists-the-core-s-current-capabilities)

## 4. App

- [x] 4.1 The chat list reloads on `Connection(connected)`; widget test (spec: app-ui/create-affordance)
