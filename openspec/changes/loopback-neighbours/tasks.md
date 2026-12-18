# Tasks: loopback-neighbours

Owner asked for it directly (2026-12-18): keep winter-blooms on the host.

## 1. Deploy
- [x] 1.1 `network.conf.example`, `network.sh`: optional `LOOPBACK_NEIGHBOURS`, validated.
- [x] 1.2 `check.sh`: restore `listeners="$(ss -H -tulnp)"`; accept the listed neighbours on 127.0.0.1 only.
- [x] 1.3 Test in `deploy_files.rs`, `// spec: server-deployment/host-hardening`.
