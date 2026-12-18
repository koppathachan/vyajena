## Decisions

**D1. Named per process, loopback only.** A neighbour is allowed by its process name
as `ss` shows it, and only on `127.0.0.1`. That keeps the hardening promise that
nothing on the host is reachable from the network, while letting the owner run other
programs. Rejected: allowing by port (ports change, and a port says nothing about
which program holds it), and dropping the check (it is the one guard against an
exposed listener).

**D2. The names live in the private network settings.** Like addresses and ports, what
else runs on the owner's host is deployment detail, kept out of the public repo.
