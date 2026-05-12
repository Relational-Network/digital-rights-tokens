# digital_rights_tokens

On-chain Digital Rights Tokens (DRTs) for enclave-mediated code execution on Solana.

A pool owner registers a *Right* — an immutable `(code_hash, code_repo_url)` pair with a fixed token supply. Each token represents one authorized execution of that code against the pool's data inside an enclave. The enclave burns one DRT per execution and records a `Grant` PDA keyed by `sha256(analyst_id ‖ pool_uuid ‖ right_id)`. The analyst identity itself never touches the chain.

Supply is structurally fixed: `register_drt` mints the full supply to the holder ATA and then permanently revokes the mint authority. Pool composition can additionally be frozen with `seal_pool`, after which no further DRTs can be added.

## Instructions

| Instruction     | Signer            | Effect                                                                              |
| --------------- | ----------------- | ----------------------------------------------------------------------------------- |
| `create_pool`   | pool owner        | Creates a `Pool` PDA with immutable owner.                                          |
| `register_drt`  | pool owner        | Creates SPL mint, mints full supply to holder ATA, revokes mint authority.          |
| `seal_pool`     | pool owner        | Permanently locks the pool's DRT composition. Grants and revokes are unaffected.    |
| `grant_right`   | holder (enclave)  | Burns 1 DRT, opens `Grant` PDA at `["grant", commitment]`.                          |
| `revoke_grant`  | pool owner        | Closes `Grant` PDA, refunds rent to owner.                                          |

## Verifying grants

Current authorization can be checked without an indexer. The enclave computes
`commitment = sha256(analyst_id || pool_uuid || right_id)`, derives the `Grant`
PDA at `["grant", commitment]`, and fetches that account with `getAccountInfo`.
The grant is valid only if the account exists, is owned by this program, decodes
as `Grant`, and its `drt_config` field matches the expected `DrtConfig` PDA for
the pool and right.

Indexers or event subscribers are still required for discovery and history:
listing grants by pool, right, or analyst; building audit trails; and
distinguishing "never granted" from "granted then revoked" after a `Grant` PDA
has been closed.

Program ID: `8N5hVnK81rWhwfhxt9LfjrbeVT83Jjgy4dKyy4q6HKjk`
Deployed on devnet — [view on Solana Explorer](https://explorer.solana.com/address/8N5hVnK81rWhwfhxt9LfjrbeVT83Jjgy4dKyy4q6HKjk?cluster=devnet).

## Events

Every state-changing instruction emits a typed Anchor event. Indexers and
services that need discovery or history should subscribe to these rather than
polling account state. Source: [events.rs](programs/digital_rights_tokens/src/events.rs).

| Event           | Emitted By      | Fields                                                                  |
| --------------- | --------------- | ----------------------------------------------------------------------- |
| `PoolCreated`   | `create_pool`   | `pool`, `uuid`, `owner`, `created_at`                                   |
| `DrtRegistered` | `register_drt`  | `pool`, `drt_config`, `mint`, `right_id`, `supply`, `code_hash`, `created_at` |
| `PoolSealed`    | `seal_pool`     | `pool`, `sealed_at`                                                     |
| `RightGranted`  | `grant_right`   | `pool`, `drt_config`, `commitment`, `granted_at`                        |
| `RightRevoked`  | `revoke_grant`  | `pool`, `drt_config`, `commitment`, `revoked_at`                        |

`commitment` is the 32-byte `sha256(analyst_id ‖ pool_uuid ‖ right_id)` — the analyst identity itself is never on chain.

## Build

```bash
anchor build
```

Toolchain is pinned to Rust 1.89.0 ([rust-toolchain.toml](rust-toolchain.toml)) and Anchor 1.0.2.

## Test

Tests are pure-Rust [LiteSVM](https://github.com/LiteSVM/litesvm) tests that load the compiled `.so` directly via `include_bytes!`, so `anchor build` must run first. They are fully self-contained — no validator, no network, no `yarn`.

```bash
anchor build
anchor test
# or a single test:
cargo test --manifest-path programs/digital_rights_tokens/Cargo.toml -- happy_path
```

## Deploy on localnet

1) Configure Solana CLI for localnet

```bash
solana config set --url http://127.0.0.1:8899
solana config set --keypair ~/.config/solana/id.json
solana config get
```

2) Start a local validator (separate terminal)

```bash
solana-test-validator -r
```

3) Fund the deployer wallet

```bash
solana airdrop 10
solana balance
```

4) Sync program IDs (only needed if `anchor keys list` differs from `declare_id!`), build, and deploy

```bash
anchor keys sync
anchor build
anchor program deploy --provider.cluster localnet
```

5) Stream events from the running program

```bash
solana logs 8N5hVnK81rWhwfhxt9LfjrbeVT83Jjgy4dKyy4q6HKjk
```

## Deploy on devnet

1) Configure CLI for devnet, with a cluster-scoped keypair so a slip can't touch mainnet

```bash
solana-keygen new --outfile ~/.config/solana/devnet.json
solana config set --url devnet --keypair ~/.config/solana/devnet.json
solana config get
```

2) Fund the deployer wallet

```bash
solana airdrop 2
solana balance
```

3) Sync IDs and build

```bash
anchor keys sync
anchor build
```

4) Deploy (also uploads the IDL to chain under PDA seed `idl`)

```bash
anchor program deploy --provider.cluster devnet
```

Notes:
- `anchor keys sync` rewrites `declare_id!` in [lib.rs](programs/digital_rights_tokens/src/lib.rs) and the `[programs.*]` block in [Anchor.toml](Anchor.toml) to match the deploy keypair at `target/deploy/digital_rights_tokens-keypair.json`. Run it whenever those drift; always rebuild after.
- `anchor deploy` (without `program`) is deprecated; both wrap `solana program deploy` plus IDL upload.
- Devnet airdrops are rate-limited; if `solana airdrop` fails, try the web faucet at <https://faucet.solana.com>.

## Security audit

`cargo audit` is clean against [audit.toml](.cargo/audit.toml), which allowlists six advisories that originate entirely from upstream `anchor-spl`, `litesvm`, and `agave-syscalls` transitive deps (unmaintained `bincode 1.x`, `ansi_term`, `derivative`, `libsecp256k1`, `paste`, and unsound `rand 0.7`). None are reachable from the program's `.so` — they live in dev-deps, proc-macros, or unused Solana wire-format paths. Revisit the list whenever `anchor-spl` or `litesvm` is bumped and drop entries that no longer appear.

## License

AGPL-3.0-or-later. © 2026 Relational Network.
