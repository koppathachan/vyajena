# Tasks: keep-unstored-messages

- [x] 1. Core: an envelope neither stored nor recorded drops the connection, with growing
  waits (D1). Tests `// spec: client-runtime/no-envelope-is-skipped`
- [x] 2. Core: an unusable database never counts as a try, for envelopes and for the own
  commit (D2)
- [x] 3. Core: database failures inside OpenMLS are reported as such (D3)
- [x] 4. Core: a group that cannot be reloaded is read again first (D4)
