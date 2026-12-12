# ysa-sol-utils

Small Solana tools in a single package. `cargo install` installs every binary.

## Installation

Rust 1.88 or newer.

```bash
cargo install --git https://github.com/ysaxyz/ysa-sol-utils
```

The binaries land in `~/.cargo/bin`.

## sol-next-leader-slots

Print a validator's upcoming leader slots, with an estimated local time.

```bash
sol-next-leader-slots
sol-next-leader-slots --validator <PUBKEY>
sol-next-leader-slots -n 50
sol-next-leader-slots --all
sol-next-leader-slots --rpc-url <URL>
```

| Option | Short | Default | Description |
|---|---|---|---|
| `--validator` | `-v` | `2t53Lv…` | Validator identity pubkey |
| `--count` | `-n` | `20` | Number of slots to show |
| `--rpc-url` | `-r` | public mainnet | Solana RPC endpoint |
| `--all` | — | off | Every slot in the epoch |

Time is estimated at 400 ms per slot. Skipped slots make that estimate drift.

## sol-keypair-viewer

Read a Solana JSON keypair file and print the public key and the private key in base58.

The JSON is an array of 64 integers (full keypair) or 32 integers (seed). For a seed, the printed private key is the 64-byte `Keypair::to_bytes()` format.

```bash
sol-keypair-viewer ~/.config/solana/id.json
```

The private key is printed in the clear.
