# vyajena-bot

A headless, scriptable vyajena2 client: a thin driver over the device core
(`client::Client`) for end-to-end tests and dev use. It is **not** the shipped
app — it is a test driver and a way to poke a server from the command line.

It builds directly on `client/` (the device core), never on `bridge/`, and does
no MLS / membership / transport of its own — the core does all of it.

## Build

```
cargo build -p bot
```

The binary is `vyajena-bot`.

## Run a script

```
vyajena-bot <script-file>
vyajena-bot -              # read the script from stdin
```

The process exits non-zero on the first failure — a failed `expect`, a `wait`
timeout, or any core error — so CI reads success from the exit code.

### Commands

One line is one command; `#` starts a comment; blank lines are ignored. The
chat that `send`/`history`/`members` act on is the lobby until an `open-dm` /
`named-group` / `select-chat` changes it.

```
open <data-dir>                 open a device (keys in a 0600 file under <data-dir>/keys)
register <invite-file>          register this device from an invite (base64url text or raw bytes)
link-request <out-file>         write this device's link request
approve-link <req-file> <out>   (identity device) approve a link, write the approval
complete-link <approval-file>   finish linking on the new device
start | stop                    run / stop the engine
whoami                          print user id, device id, admin flag

invite <username> <out-file>    (admin) create an invite, write it as base64url text
add-user <user@server>          (admin) add a user to the lobby
remove-user <user@server>       (admin) remove a user
create-group                    (admin) create the lobby group (first run)
named-group <name> [user...]    (admin) create a named group, select it
add-to-group <user@server>      (admin) add a user to the selected named group
remove-from-group <user@server> (admin) remove a user from the selected named group

open-dm <user@server>           open/get a DM and select it
select-lobby | select-chat <id> choose the chat send/history/members act on
send <text...>                  send text to the selected chat
send-image <file> [caption...]  send an image file to the selected chat
download-last <out-file>        download the last received image to a file
history [n]                     print the last n messages of the selected chat
members                         print the selected chat's members
chats                           print the chat list

wait <kind> [secs]              block for an event: message|connected|joined|members|chats|removed
expect <substring...>           assert the last received message contains the text
sleep <ms> | echo <text...>     test-script helpers
```

### Example

```
open ./alice-data
register ./alice.invite
start
wait connected
wait message
expect hello
send hi back
```

## Run against a local server (throwaway, never the server / never local.toml)

1. Start a throwaway server in a git-ignored directory with its own config:

```
cat > clients-local/server.toml <<'TOML'
server_id = "chat"
admin_username = "akira"
listen_address = "127.0.0.1:8443"
public_address = "127.0.0.1:8443"
database_path = "clients-local/server.sqlite"
key_dir = "clients-local/keys"

[blob_store]
backend = "filesystem"
path = "clients-local/blobs"
TOML
mkdir -p clients-local/blobs
cargo run -p server -- --config clients-local/server.toml
```

2. On its **first** start the server logs a one-time bootstrap invite payload.
   Save it to a file and register the admin bot from it. Delete
   `clients-local/` to start fresh.

Do **not** use `server/local.toml` (that burns the owner's own local bootstrap
invite) and never point a client at the deployed relay / host server.

## Tests

```
cargo test -p bot
```

The tests start the real server in-process (via `bot/tests/support`, which
includes the client tests' harness), so they need no external process.
